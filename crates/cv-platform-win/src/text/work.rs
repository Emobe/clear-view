//! What the text thread does each time it wakes (ADR 0067, 0071): it looks at the view and at the newest
//! frame, decides whether a read is due (cv-core's `ReadAgain`), has the text read, checks it against
//! the picture and hands the render thread a scene. It asks no program and draws nothing itself:
//! [`Reads`] and [`Draws`] do, so the tests run it with made-up ones and a clock of their own.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use cv_core::{
    Frame, FrameState, OutputInfo, ScreenRect,
    read_again::{CutShort, Gave, ReadAgain, STILL, Why},
    screen_text::{
        CheckedRun, PAGE_ZOOM_CHARS, PAGE_ZOOM_RUNS, TextRun, TextScene, TextShare, TextView, has_changed, keep_runs,
        page_scale, same_pixels, same_runs,
    },
    text_check::{Cut, Drawn, check_run},
    text_walk::with_margin,
};

use super::{
    draw::{NotDrawn, Placed, TextDrawer},
    read::{Part, Reads, Report},
};

/// How often it looks while there is a view.
const POLL: Duration = Duration::from_millis(30);

/// Draws runs at 1x for the check and at the zoomed size for the scene.
pub(super) trait Draws {
    fn width_ratio(&self, run: &TextRun) -> Option<f32>;
    fn draw(&self, run: &TextRun, scale: f32) -> Result<Drawn, NotDrawn>;
    fn draw_resized(&self, run: &TextRun, drawn: &Drawn) -> Vec<Drawn>;
    fn place(&mut self, runs: &[CheckedRun], scale: f32) -> Placed;
}

impl Draws for TextDrawer {
    fn width_ratio(&self, run: &TextRun) -> Option<f32> {
        TextDrawer::width_ratio(self, run)
    }

    fn draw(&self, run: &TextRun, scale: f32) -> Result<Drawn, NotDrawn> {
        TextDrawer::draw(self, run, scale)
    }

    fn draw_resized(&self, run: &TextRun, drawn: &Drawn) -> Vec<Drawn> {
        TextDrawer::draw_resized(self, run, drawn)
    }

    fn place(&mut self, runs: &[CheckedRun], scale: f32) -> Placed {
        TextDrawer::place(self, runs, scale)
    }
}

/// What the thread works with, besides what it reads and draws with.
pub(super) struct Shared {
    pub share: Arc<TextShare>,
    /// The capture thread's newest frame.
    pub frames: FrameState,
    /// The app is closing.
    pub stop: Arc<AtomicBool>,
}

impl Shared {
    /// The newest frame, when it shows all of `output`.
    fn frame_of(&self, output: &OutputInfo) -> Option<Arc<Frame>> {
        // The lock guards one pointer: a thread that panicked while holding it left nothing broken.
        let newest = self.frames.lock().unwrap_or_else(|e| e.into_inner()).clone();
        newest.filter(|f| (f.output, f.width, f.height) == (output.idx, output.width, output.height))
    }

    /// Whether a scene for `epoch` is still wanted.
    fn is_wanted(&self, epoch: u64) -> bool {
        !self.stop.load(Ordering::Relaxed) && self.share.view().is_some_and(|v| v.epoch == epoch)
    }
}

pub(super) struct Worker<R, D, C> {
    reads: R,
    draws: D,
    clock: C,
    shared: Shared,
    /// What it knows since the view came back.
    since: Option<Since>,
    /// The last scene's.
    id: u64,
    log: bool,
}

/// What is known since the view came back.
struct Since {
    epoch: u64,
    output: OutputInfo,
    again: ReadAgain,
    /// The newest frame, and the caret and the view when the picture was last compared.
    frame: Option<Arc<Frame>>,
    caret: Option<ScreenRect>,
    view: ScreenRect,
    /// The picture changed since the last read began.
    changed: bool,
    /// The frame and the caret of when it began.
    read: Option<(Arc<Frame>, Option<ScreenRect>)>,
    texts: Texts,
    /// The display scale times the page's own zoom, as last told by its longer texts.
    page: Option<f32>,
    /// The magnification, and since when it is that.
    scale: (f32, Instant),
    /// The one the last scene's masks were made for; `None` when there is no scene.
    masks: Option<f32>,
}

/// The runs that matched the picture, and the frame they were checked against.
#[derive(Clone, Default)]
struct Texts {
    runs: Vec<CheckedRun>,
    frame: Option<Arc<Frame>>,
}

impl Texts {
    /// Whether the picture at `rect` is still that of when they were checked.
    fn unchanged(&self, now: &Frame, output: &OutputInfo, rect: &ScreenRect) -> bool {
        self.frame.as_ref().is_some_and(|then| same_pixels(then, now, output, rect))
    }
}

/// One read on its way.
struct Reading {
    /// The view with its margin: where what was there stays.
    around: ScreenRect,
    /// The newest frame before it began.
    before: Arc<Frame>,
    /// What was there when it began.
    old: Texts,
    /// What is left of that, and what this read has added so far.
    earlier: Vec<CheckedRun>,
    fresh: Vec<CheckedRun>,
    /// The frame both were compared with.
    frame: Option<Arc<Frame>>,
    counts: Counts,
}

/// What became of a read's texts.
#[derive(Debug, Default, Clone, Copy)]
struct Counts {
    texts: usize,
    /// Matched the picture.
    passed: usize,
    /// Did not.
    failed: usize,
    /// Pixels changed while it was read.
    changed: usize,
    /// Under the caret.
    caret: usize,
    /// An icon, no font named, a line through it: no run.
    no_run: usize,
    /// The font is not installed, or the letters do not fit or have colours.
    not_drawn: usize,
    /// Partly outside the frame, or there twice.
    left_out: usize,
    checking: Duration,
    /// Making the scenes.
    masks: Duration,
}

impl<R: Reads, D: Draws, C: Fn() -> Instant> Worker<R, D, C> {
    pub fn new(reads: R, draws: D, clock: C, shared: Shared, log: bool) -> Self {
        Self { reads, draws, clock, shared, since: None, id: 0, log }
    }

    /// One look. How long to sleep after it; `None`: until a view comes back.
    pub fn tick(&mut self) -> Option<Duration> {
        let now = (self.clock)();
        let Some(view) = self.shared.share.view() else {
            if self.since.take().is_some() {
                self.shared.share.set_scene(None);
                // The masks of the letters drawn last.
                self.draws.place(&[], 1.0);
            }
            return None;
        };
        self.look(&view, now);
        let since = self.since.as_ref().expect("look has made it");
        // Nothing can be checked before there is a frame.
        if let Some(frame) = since.frame.clone() {
            match since.again.due(now, &view.view) {
                // It stays due.
                Some(_) if self.reads.is_left_alone(&view, now) => {}
                Some(why) => {
                    self.read(&view, why, frame, now);
                    return Some(POLL);
                }
                None => {}
            }
        }
        self.follow_zoom(now);
        Some(POLL)
    }

    /// Takes the newest frame and notes whether the picture in the view changed.
    fn look(&mut self, view: &TextView, now: Instant) {
        if self.since.as_ref().is_none_or(|s| s.epoch != view.epoch) {
            self.shared.share.set_scene(None);
            self.since = Some(Since {
                epoch: view.epoch,
                output: view.output.clone(),
                again: ReadAgain::new(now),
                frame: None,
                caret: None,
                view: view.view,
                changed: false,
                read: None,
                texts: Texts::default(),
                page: None,
                scale: (view.scale, now),
                masks: None,
            });
        }
        let since = self.since.as_mut().expect("just made");
        if since.scale.0 != view.scale {
            since.scale = (view.scale, now);
        }
        // Another monitor: nothing that was seen or read there holds here.
        if since.output != view.output {
            since.output = view.output.clone();
            (since.frame, since.read, since.texts, since.masks) = (None, None, Texts::default(), None);
            since.page = None;
            self.shared.share.set_scene(None);
        }

        let Some(frame) = self.shared.frame_of(&view.output) else { return };
        let is_new = since.frame.as_ref().is_none_or(|last| !Arc::ptr_eq(last, &frame));
        let differs = |(then, caret): (&Arc<Frame>, Option<ScreenRect>)| {
            !Arc::ptr_eq(then, &frame) && has_changed(then, &frame, &view.output, &view.view, caret, view.caret)
        };
        let mut changed = match &since.frame {
            _ if !is_new => false,
            Some(last) => differs((last, since.caret)),
            None => true,
        };
        // What the view has come to may have changed while it was somewhere else: that is a change
        // since the last read too.
        if !changed && !since.changed && since.view != view.view {
            changed = since.read.as_ref().is_some_and(|(then, caret)| differs((then, *caret)));
        }
        if changed {
            since.again.changed(now);
            since.changed = true;
        }
        if is_new {
            (since.frame, since.caret) = (Some(frame), view.caret);
        }
        since.view = view.view;
    }

    /// One read of the text in and around the view, and the scenes it gives.
    fn read(&mut self, view: &TextView, why: Why, before: Arc<Frame>, now: Instant) {
        let Self { reads, draws, clock, shared, since, id, log } = self;
        let since = since.as_mut().expect("a read has a view");
        let area = since.again.began(now, view.view, why);
        since.changed = false;
        since.read = Some((before.clone(), view.caret));

        let old = since.texts.clone();
        let mut reading = Reading {
            // Also when only the view is read: the runs in the margin stay.
            around: with_margin(&view.view),
            before,
            earlier: old.runs.clone(),
            fresh: Vec::new(),
            frame: old.frame.clone(),
            old,
            counts: Counts::default(),
        };
        let go_on = || shared.is_wanted(view.epoch);
        let report = reads.read(view, &area, &go_on, &mut |part| {
            let Some(frame) = shared.frame_of(&view.output).filter(|_| go_on()) else { return };
            since.page = scale_of(&part, draws).or(since.page);
            reading.check(&part, since.page.unwrap_or(part.scale), frame, &view.output, draws);
            since.texts = Texts {
                runs: reading.earlier.iter().chain(&reading.fresh).cloned().collect(),
                frame: reading.frame.clone(),
            };
            let began = Instant::now();
            publish(since, view.epoch, shared, draws, id);
            reading.counts.masks += began.elapsed();
        });

        let counts = reading.counts;
        since.again.done(
            clock(),
            Gave {
                found: counts.texts > 0,
                failed: counts.failed > 0,
                same: same_runs(&reading.old.runs, &since.texts.runs),
                cut: report.cut,
                timed_out: report.timed_out,
                changed: counts.changed > 0,
            },
        );
        since.changed |= counts.changed > 0;
        if *log {
            eprintln!("{}", line(why, &report, &counts, since.texts.runs.len()));
        }
    }

    /// New masks for the runs it has, once the magnification has stood still for a moment. No read.
    fn follow_zoom(&mut self, now: Instant) {
        let Self { shared, draws, since, id, .. } = self;
        let Some(since) = since else { return };
        let (scale, from) = since.scale;
        if since.masks.is_some_and(|m| m != scale) && now.saturating_duration_since(from) >= STILL {
            publish(since, since.epoch, shared, draws, id);
        }
    }
}

/// Hands the render thread the runs in `since`, drawn for the magnification of now.
fn publish(since: &mut Since, epoch: u64, shared: &Shared, draws: &mut impl Draws, id: &mut u64) {
    // An empty scene only takes the place of another one.
    if since.texts.runs.is_empty() && since.masks.is_none() {
        return;
    }
    let Some(frame) = since.texts.frame.clone() else { return };
    let scale = shared.share.view().filter(|v| v.epoch == epoch).map_or(since.scale.0, |v| v.scale);
    let Placed { runs, masks } = draws.place(&since.texts.runs, scale);
    *id += 1;
    since.masks = Some(scale);
    shared.share.set_scene(Some(Arc::new(TextScene { id: *id, epoch, output: since.output.idx, scale, runs, masks, frame })));
}

/// The scale of the page a part's texts are on, from the longest of them.
fn scale_of(part: &Part, draws: &impl Draws) -> Option<f32> {
    let mut runs: Vec<(usize, &TextRun)> =
        part.pieces.iter().filter_map(|p| p.run.as_ref().ok()).map(|r| (r.text.trim().chars().count(), r)).collect();
    runs.retain(|(chars, _)| *chars >= PAGE_ZOOM_CHARS);
    runs.sort_by_key(|(chars, _)| std::cmp::Reverse(*chars));
    let mut ratios: Vec<f32> =
        runs.iter().filter_map(|(_, run)| draws.width_ratio(run)).take(PAGE_ZOOM_RUNS).collect();
    page_scale(&mut ratios, part.scale)
}

impl Reading {
    /// Checks a part's texts, on a page at `scale`, against `frame`, the newest there is after they were
    /// read, and drops what it has already that no longer holds in it.
    fn check(&mut self, part: &Part, scale: f32, frame: Arc<Frame>, output: &OutputInfo, draws: &impl Draws) {
        let began = Instant::now();
        let given: Vec<ScreenRect> = part.pieces.iter().map(|p| p.rect).collect();
        let last = self.frame.take();
        let unchanged = |rect: &ScreenRect| last.as_ref().is_some_and(|last| same_pixels(last, &frame, output, rect));
        keep_runs(&mut self.earlier, &given, &self.around, unchanged);
        self.fresh.retain(|run| unchanged(&run.run.rect));

        self.counts.texts += part.pieces.len();
        for piece in &part.pieces {
            let run = match &piece.run {
                Ok(run) => run,
                Err(super::rows::Left::Caret) => {
                    self.counts.caret += 1;
                    continue;
                }
                Err(super::rows::Left::No(_)) => {
                    self.counts.no_run += 1;
                    continue;
                }
            };
            if !same_pixels(&self.before, &frame, output, &run.rect) {
                self.counts.changed += 1;
                continue;
            }
            // A page can hold a text twice at one place. Drawn twice it would be bolder.
            if self.fresh.iter().any(|f| f.run.rect == run.rect) {
                self.counts.left_out += 1;
                continue;
            }
            // The same run over the same pixels was checked before.
            if let Some(known) = self.old.runs.iter().find(|o| o.run == *run)
                && self.old.unchanged(&frame, output, &run.rect)
            {
                self.counts.passed += 1;
                self.fresh.push(known.clone());
                continue;
            }
            let Some(cut) = Cut::of(&frame, output, &run.rect) else {
                self.counts.left_out += 1;
                continue;
            };
            let Ok(drawn) = draws.draw(run, scale) else {
                self.counts.not_drawn += 1;
                continue;
            };
            let verdict = check_run(&cut, run, &drawn, || draws.draw_resized(run, &drawn));
            match verdict.fit {
                Some(fit) => {
                    self.counts.passed += 1;
                    self.fresh.push(CheckedRun { run: run.clone(), fit, background: verdict.background });
                }
                None => self.counts.failed += 1,
            }
        }
        self.frame = Some(frame);
        self.counts.checking += began.elapsed();
    }
}

/// The `CV_TEXT_LOG` line of a read: counts and ms. No text, no font name.
fn line(why: Why, report: &Report, counts: &Counts, shown: usize) -> String {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let t = &report.times;
    let asked = t.find + t.points + t.walk + t.rects + t.enclosing + t.attributes + t.text;
    let why = match why {
        Why::First => "first",
        Why::View => "new place",
        Why::Change => "change",
        Why::Nothing => "nothing found before",
        Why::Cut => "cut short before",
        Why::Failed => "a run failed before",
    };
    let Counts { texts, passed, failed, changed, caret, no_run, not_drawn, left_out, checking, masks } = counts;
    let mut line = format!(
        "[text] read ({why}): {:.0} ms (find {:.0}, points {:.0}, walk {:.0}, rects {:.0}, enclosing {:.0}, attributes \
         {:.0}, text {:.0}), check {:.0}, masks {:.0}; {} elements, {} password, {} text elements ({} without a place, {} \
         foreign, {} in lines, {} split), {} failed calls; {texts} texts: {passed} match, {failed} don't, {changed} changed, \
         {caret} caret, {no_run} no run, {not_drawn} not drawn, {left_out} left out; {shown} shown",
        ms(asked),
        ms(t.find),
        ms(t.points),
        ms(t.walk),
        ms(t.rects),
        ms(t.enclosing),
        ms(t.attributes),
        ms(t.text),
        ms(*checking),
        ms(*masks),
        report.elements,
        report.passwords,
        report.leaves,
        report.without_rect,
        report.foreign,
        report.in_lines,
        report.split,
        report.failed,
    );
    for (is, what) in [(report.asked_points, "nine points asked"), (report.cut == CutShort::View, "CUT"), (report.cut == CutShort::Margin, "CUT in the margin"), (report.timed_out, "TIMED OUT")] {
        if is {
            line += ", ";
            line += what;
        }
    }
    if let Some(nothing) = report.nothing {
        line += ", nothing read: ";
        line += nothing;
    }
    line
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        collections::VecDeque,
        rc::Rc,
        sync::Mutex,
    };

    use cv_core::{
        ScreenPoint,
        screen_text::{GlyphMask, Look, NoRun},
        text_check::Coverage,
    };

    use super::{
        super::rows::{Left, Piece},
        *,
    };

    const OUTPUT: OutputInfo = OutputInfo { idx: 0, left: 0, top: 0, width: 400, height: 200 };
    const VIEW: ScreenRect = ScreenRect { left: 100, top: 50, width: 100, height: 50 };
    /// Two places in the view.
    const HERE: ScreenRect = ScreenRect { left: 110, top: 55, width: 40, height: 16 };
    const THERE: ScreenRect = ScreenRect { left: 110, top: 75, width: 40, height: 16 };
    /// One in the margin.
    const BESIDE: ScreenRect = ScreenRect { left: 205, top: 55, width: 40, height: 16 };
    const INK: [u8; 3] = [0; 3];

    /// The letters of every made-up run: bars that leave most of the ground empty.
    fn has_ink(x: usize, y: usize) -> bool {
        x % 5 == 2 && (3..13).contains(&y)
    }

    fn paint(frame: &mut Frame, rect: &ScreenRect, colour: impl Fn(usize, usize) -> Option<[u8; 3]>) {
        for y in 0..rect.height as usize {
            for x in 0..rect.width as usize {
                if let Some([r, g, b]) = colour(x, y) {
                    let at = ((rect.top as usize + y) * frame.width as usize + rect.left as usize + x) * 4;
                    frame.data[at..at + 4].copy_from_slice(&[b, g, r, 255]);
                }
            }
        }
    }

    /// A white picture with the letters of a run at each of `texts`.
    fn picture(texts: &[ScreenRect]) -> Frame {
        let (width, height) = (OUTPUT.width, OUTPUT.height);
        let mut frame = Frame { width, height, data: vec![255; (width * height * 4) as usize], output: OUTPUT.idx };
        for rect in texts {
            paint(&mut frame, rect, |x, y| has_ink(x, y).then_some(INK));
        }
        frame
    }

    fn run_at(rect: ScreenRect) -> Piece {
        text_at(rect, "made up text")
    }

    fn text_at(rect: ScreenRect, text: &str) -> Piece {
        let look = Look { font: Some("Made".into()), points: Some(9.0), colour: Some(INK), ..Look::default() };
        Piece { rect, run: TextRun::new(text, rect, &look).map_err(Left::No) }
    }

    /// What one read gives, part by part. Each part first does something, as the world goes on
    /// while a program is asked.
    type Answer = Vec<(Box<dyn Fn(&World)>, Vec<Piece>)>;

    /// What the thread sees of the rest: the slots, the clock and the program.
    struct World {
        share: Arc<TextShare>,
        frames: FrameState,
        now: Cell<Instant>,
        answers: RefCell<VecDeque<Answer>>,
        reads: Cell<usize>,
        drawn: Cell<usize>,
        /// How much wider the page's texts are than drawn, and the scales they were drawn with.
        ratio: Cell<f32>,
        scales: RefCell<Vec<f32>>,
        left_alone: Cell<bool>,
        /// Where a limit ends the next reads, and the areas that were asked for.
        cuts: RefCell<VecDeque<CutShort>>,
        areas: RefCell<Vec<ScreenRect>>,
        /// The runs match the picture only when drawn at this size, not at the reported one.
        only_at: Cell<Option<f32>>,
    }

    impl World {
        fn show(&self, frame: Frame) {
            *self.frames.lock().unwrap() = Some(Arc::new(frame));
        }

        fn view(&self, change: impl FnOnce(&mut TextView)) {
            let mut view = self.share.view().unwrap_or(TextView {
                epoch: 1,
                output: OUTPUT,
                view: VIEW,
                scale: 10.0,
                target: ScreenPoint { x: 150, y: 75 },
                caret: None,
            });
            change(&mut view);
            self.share.set_view(Some(view));
        }

        /// The next read gives `pieces` in one part.
        fn answer(&self, pieces: Vec<Piece>) {
            self.answer_after(|_| {}, pieces);
        }

        fn answer_after(&self, first: impl Fn(&World) + 'static, pieces: Vec<Piece>) {
            self.answers.borrow_mut().push_back(vec![(Box::new(first), pieces)]);
        }

        /// The places of the runs in the scene, `None` without a scene.
        fn shown(&self) -> Option<Vec<ScreenRect>> {
            self.share.scene().map(|s| s.runs.iter().map(|r| r.rect).collect())
        }
    }

    struct Program(Rc<World>);

    impl Reads for Program {
        fn is_left_alone(&mut self, _: &TextView, _: Instant) -> bool {
            self.0.left_alone.get()
        }

        fn read(
            &mut self,
            _: &TextView,
            area: &ScreenRect,
            go_on: &dyn Fn() -> bool,
            part: &mut dyn FnMut(Part),
        ) -> Report {
            self.0.reads.set(self.0.reads.get() + 1);
            self.0.areas.borrow_mut().push(*area);
            let answer = self.0.answers.borrow_mut().pop_front().unwrap_or_default();
            for (first, pieces) in answer {
                first(&self.0);
                part(Part { pieces, scale: 1.0 });
                if !go_on() {
                    return Report { cut: CutShort::View, ..Report::default() };
                }
            }
            Report { cut: self.0.cuts.borrow_mut().pop_front().unwrap_or_default(), ..Report::default() }
        }
    }

    struct Pen(Rc<World>);

    impl Draws for Pen {
        fn width_ratio(&self, _: &TextRun) -> Option<f32> {
            Some(self.0.ratio.get())
        }

        fn draw(&self, run: &TextRun, scale: f32) -> Result<Drawn, NotDrawn> {
            self.0.scales.borrow_mut().push(scale);
            self.0.drawn.set(self.0.drawn.get() + 1);
            let (width, height) = (run.rect.width as usize, run.rect.height as usize);
            // Two columns off is no match.
            let off = if self.0.only_at.get().is_some() { 2 } else { 0 };
            let ink = |i| if has_ink(i % width + off, i / width) { 1.0 } else { 0.0 };
            let coverage = Coverage { width, height, values: (0..width * height).map(ink).collect() };
            Ok(Drawn { coverage, baseline: 13, size_px: run.size_px, spread: 0.0 })
        }

        fn draw_resized(&self, run: &TextRun, drawn: &Drawn) -> Vec<Drawn> {
            let Some(size_px) = self.0.only_at.take() else { return Vec::new() };
            let right = self.draw(run, 1.0).unwrap();
            self.0.only_at.set(Some(size_px));
            vec![drawn.clone(), Drawn { size_px, ..right }]
        }

        fn place(&mut self, runs: &[CheckedRun], scale: f32) -> Placed {
            let place = |c: &CheckedRun| cv_core::screen_text::PlacedRun {
                rect: c.run.rect,
                background: c.background,
                colour: c.run.colour,
                glyphs: Vec::new(),
                underline: None,
            };
            let side = scale as u32;
            let mask = GlyphMask { width: side, height: side, data: vec![255; (side * side) as usize] };
            Placed { runs: runs.iter().map(place).collect(), masks: vec![Arc::new(mask)] }
        }
    }

    type Made = Worker<Program, Pen, Box<dyn Fn() -> Instant>>;

    fn rig(frame: Frame) -> (Rc<World>, Made) {
        let world = Rc::new(World {
            share: Arc::default(),
            frames: Arc::new(Mutex::new(None)),
            now: Cell::new(Instant::now()),
            answers: RefCell::default(),
            reads: Cell::new(0),
            drawn: Cell::new(0),
            ratio: Cell::new(1.0),
            scales: RefCell::default(),
            left_alone: Cell::new(false),
            cuts: RefCell::default(),
            areas: RefCell::default(),
            only_at: Cell::new(None),
        });
        world.show(frame);
        world.view(|_| {});
        let shared = Shared { share: world.share.clone(), frames: world.frames.clone(), stop: Arc::default() };
        let clock = world.clone();
        let clock: Box<dyn Fn() -> Instant> = Box::new(move || clock.now.get());
        let worker = Worker::new(Program(world.clone()), Pen(world.clone()), clock, shared, false);
        (world, worker)
    }

    /// Looks every 30 ms for `ms`.
    fn go(world: &World, worker: &mut Made, ms: u64) {
        let end = world.now.get() + Duration::from_millis(ms);
        while world.now.get() < end {
            worker.tick();
            world.now.set(world.now.get() + POLL);
        }
    }

    /// A rig whose first read has shown the text at `HERE`.
    fn showing() -> (Rc<World>, Made) {
        let (world, mut worker) = rig(picture(&[HERE]));
        world.answer(vec![run_at(HERE)]);
        go(&world, &mut worker, 240);
        assert_eq!((world.shown(), world.reads.get()), (Some(vec![HERE]), 1));
        (world, worker)
    }

    #[test]
    fn it_reads_once_the_picture_is_still_and_shows_what_matches() {
        let (world, mut worker) = rig(picture(&[HERE]));
        world.answer(vec![run_at(HERE), run_at(THERE)]);
        go(&world, &mut worker, 150);
        assert_eq!((world.reads.get(), world.shown()), (0, None));
        go(&world, &mut worker, 60);
        // Nothing is drawn at the second place, so that text is not shown.
        assert_eq!((world.reads.get(), world.shown()), (1, Some(vec![HERE])));
        let scene = world.share.scene().unwrap();
        assert_eq!((scene.epoch, scene.output, scene.scale), (1, 0, 10.0));
        assert!(Arc::ptr_eq(&scene.frame, world.frames.lock().unwrap().as_ref().unwrap()));
    }

    #[test]
    fn a_still_picture_is_read_once_and_one_with_a_misfit_once_more() {
        let (world, mut worker) = showing();
        go(&world, &mut worker, 5000);
        assert_eq!(world.reads.get(), 1);
        let (world, mut worker) = rig(picture(&[]));
        for _ in 0..5 {
            world.answer(vec![run_at(HERE)]);
        }
        go(&world, &mut worker, 5000);
        assert_eq!((world.reads.get(), world.shown()), (2, None));
    }

    #[test]
    fn a_change_is_read_and_what_was_checked_before_is_not_drawn_again() {
        let (world, mut worker) = showing();
        world.show(picture(&[HERE, THERE]));
        world.answer(vec![run_at(HERE), run_at(THERE)]);
        go(&world, &mut worker, 600);
        assert_eq!((world.reads.get(), world.shown()), (2, Some(vec![HERE, THERE])));
        assert_eq!(world.drawn.get(), 2);
    }

    #[test]
    fn a_new_frame_with_the_same_picture_and_a_blinking_caret_are_no_change() {
        let (world, mut worker) = showing();
        let caret = ScreenRect { left: 170, top: 55, width: 2, height: 16 };
        world.view(|v| v.caret = Some(caret));
        world.show(picture(&[HERE]));
        go(&world, &mut worker, 90);
        for i in 0..10 {
            let mut frame = picture(&[HERE]);
            if i % 2 == 0 {
                paint(&mut frame, &caret, |_, _| Some(INK));
            }
            world.show(frame);
            go(&world, &mut worker, 300);
        }
        assert_eq!(world.reads.get(), 1);
    }

    #[test]
    fn text_that_changed_while_it_was_read_is_left_out_and_read_again() {
        let (world, mut worker) = rig(picture(&[HERE]));
        world.answer_after(|w| w.show(picture(&[HERE, THERE])), vec![run_at(HERE), run_at(THERE)]);
        world.answer(vec![run_at(HERE), run_at(THERE)]);
        go(&world, &mut worker, 240);
        assert_eq!(world.shown(), Some(vec![HERE]));
        go(&world, &mut worker, 600);
        assert_eq!((world.reads.get(), world.shown()), (2, Some(vec![HERE, THERE])));
    }

    #[test]
    fn a_read_in_two_parts_drops_what_changed_between_them() {
        let (world, mut worker) = rig(picture(&[HERE, THERE]));
        let first: Box<dyn Fn(&World)> = Box::new(|_| {});
        let second: Box<dyn Fn(&World)> = Box::new(|w| w.show(picture(&[THERE])));
        world.answers.borrow_mut().push_back(vec![(first, vec![run_at(HERE)]), (second, vec![run_at(THERE)])]);
        go(&world, &mut worker, 180);
        assert_eq!(world.shown(), Some(vec![THERE]));
    }

    #[test]
    fn earlier_text_stays_when_a_read_gives_other_text_only() {
        let (world, mut worker) = showing();
        world.show(picture(&[HERE, THERE]));
        world.answer(vec![run_at(THERE)]);
        go(&world, &mut worker, 600);
        assert_eq!(world.shown(), Some(vec![HERE, THERE]));
        // The read found something else at its place, which is not drawn.
        let mut frame = picture(&[HERE, THERE]);
        paint(&mut frame, &ScreenRect { left: 190, top: 90, width: 5, height: 5 }, |_, _| Some(INK));
        world.show(frame);
        world.answer(vec![Piece { rect: HERE, run: Err(Left::No(NoRun::Icon)) }]);
        go(&world, &mut worker, 600);
        assert_eq!((world.reads.get(), world.shown()), (3, Some(vec![THERE])));
    }

    #[test]
    fn text_a_page_holds_twice_at_one_place_is_shown_once() {
        let (world, mut worker) = rig(picture(&[HERE]));
        world.answer(vec![run_at(HERE), run_at(HERE)]);
        go(&world, &mut worker, 240);
        assert_eq!(world.shown(), Some(vec![HERE]));
    }

    #[test]
    fn another_zoom_gets_new_masks_without_a_read_once_it_stands_still() {
        let (world, mut worker) = showing();
        for scale in [11.0, 12.0, 13.0] {
            world.view(|v| v.scale = scale);
            go(&world, &mut worker, 90);
            assert_eq!(world.share.scene().unwrap().scale, 10.0);
        }
        go(&world, &mut worker, 120);
        let scene = world.share.scene().unwrap();
        assert_eq!((scene.scale, scene.runs.len(), world.reads.get()), (13.0, 1, 1));
    }

    #[test]
    fn it_reads_again_when_the_view_leaves_the_area_and_not_inside_it() {
        let (world, mut worker) = showing();
        world.view(|v| v.view.left += 40);
        go(&world, &mut worker, 1000);
        assert_eq!(world.reads.get(), 1);
        world.view(|v| v.view.left += 40);
        go(&world, &mut worker, 90);
        assert_eq!(world.reads.get(), 2);
    }

    #[test]
    fn a_read_cut_short_in_the_view_goes_on_with_the_view_alone() {
        let (world, mut worker) = rig(picture(&[HERE, THERE, BESIDE]));
        world.cuts.borrow_mut().push_back(CutShort::View);
        world.answer(vec![run_at(HERE), run_at(BESIDE)]);
        world.answer(vec![run_at(HERE), run_at(THERE)]);
        go(&world, &mut worker, 5000);
        assert_eq!(*world.areas.borrow(), [with_margin(&VIEW), VIEW]);
        // What the first read showed in the margin stays.
        assert_eq!(world.shown(), Some(vec![BESIDE, HERE, THERE]));
        // The margin was not read to its end: a small move asks for it.
        world.view(|v| v.view.left += 10);
        go(&world, &mut worker, 90);
        assert_eq!((world.reads.get(), world.areas.borrow()[2].left), (3, 60));
    }

    #[test]
    fn a_read_that_is_always_cut_short_ends_after_three_more() {
        let (world, mut worker) = rig(picture(&[HERE]));
        for _ in 0..9 {
            world.cuts.borrow_mut().push_back(CutShort::View);
            world.answer(vec![run_at(HERE)]);
        }
        go(&world, &mut worker, 9000);
        assert_eq!((world.reads.get(), world.shown()), (4, Some(vec![HERE])));
        // Cut in the margin only: not repeated at all.
        let (world, mut worker) = rig(picture(&[HERE]));
        world.cuts.borrow_mut().push_back(CutShort::Margin);
        world.answer(vec![run_at(HERE)]);
        go(&world, &mut worker, 9000);
        assert_eq!((world.reads.get(), world.shown()), (1, Some(vec![HERE])));
    }

    #[test]
    fn a_run_that_matches_only_at_another_size_is_drawn_at_that() {
        let (world, mut worker) = rig(picture(&[HERE, THERE]));
        world.only_at.set(Some(12.2));
        // Seven characters are not tried.
        world.answer(vec![run_at(HERE), text_at(THERE, "made up")]);
        go(&world, &mut worker, 240);
        assert_eq!(world.shown(), Some(vec![HERE]));
        assert_eq!(worker.since.as_ref().unwrap().texts.runs[0].fit.size_px, 12.2);
    }

    #[test]
    fn without_a_view_it_lets_go_of_everything_and_sleeps() {
        let (world, mut worker) = showing();
        world.share.set_view(None);
        assert_eq!((worker.tick(), world.shown()), (None, None));
        assert!(worker.since.is_none());
        // The view comes back: it reads afresh.
        world.view(|v| v.epoch = 2);
        world.answer(vec![run_at(HERE)]);
        go(&world, &mut worker, 240);
        assert_eq!((world.reads.get(), world.share.scene().unwrap().epoch), (2, 2));
    }

    #[test]
    fn a_read_that_ends_after_the_view_went_shows_nothing() {
        let (world, mut worker) = rig(picture(&[HERE]));
        world.answer_after(|w| w.share.set_view(None), vec![run_at(HERE)]);
        go(&world, &mut worker, 240);
        assert_eq!((world.reads.get(), world.shown()), (1, None));
        // It went and came back while the program was asked: the answer is for the old view.
        let (world, mut worker) = rig(picture(&[HERE]));
        let away_and_back = |w: &World| {
            w.share.set_view(None);
            w.view(|v| v.epoch = 2);
        };
        world.answer_after(away_and_back, vec![run_at(HERE)]);
        go(&world, &mut worker, 240);
        assert_eq!(world.shown(), None);
    }

    #[test]
    fn another_monitor_takes_the_text_away_until_it_is_captured() {
        let (world, mut worker) = showing();
        let other = OutputInfo { idx: 1, left: 400, ..OUTPUT };
        world.view(|v| (v.output, v.view.left, v.target.x) = (other, 500, 550));
        go(&world, &mut worker, 600);
        // The newest frame still shows the first one.
        assert_eq!((world.reads.get(), world.shown()), (1, None));
        world.show(Frame { output: 1, ..picture(&[HERE]) });
        let there = ScreenRect { left: 400 + HERE.left, ..HERE };
        world.answer(vec![run_at(there)]);
        go(&world, &mut worker, 240);
        assert_eq!((world.shown(), world.share.scene().unwrap().output), (Some(vec![there]), 1));
    }

    #[test]
    fn a_window_that_is_left_alone_is_read_later() {
        let (world, mut worker) = rig(picture(&[HERE]));
        world.left_alone.set(true);
        world.answer(vec![run_at(HERE)]);
        go(&world, &mut worker, 5000);
        assert_eq!(world.reads.get(), 0);
        world.left_alone.set(false);
        go(&world, &mut worker, 60);
        assert_eq!((world.reads.get(), world.shown()), (1, Some(vec![HERE])));
    }

    #[test]
    fn a_pages_own_zoom_is_told_from_long_texts_and_kept_for_short_ones() {
        let (world, mut worker) = rig(picture(&[HERE]));
        world.ratio.set(1.49);
        world.answer(vec![text_at(HERE, "short")]);
        go(&world, &mut worker, 240);
        world.answer(vec![run_at(HERE), text_at(THERE, "short")]);
        world.show(picture(&[HERE, THERE]));
        go(&world, &mut worker, 600);
        world.view(|v| v.view.left += 80);
        world.answer(vec![text_at(THERE, "other")]);
        go(&world, &mut worker, 600);
        // Too short to tell; the page's; kept.
        assert_eq!(*world.scales.borrow(), [1.0, 1.5, 1.5, 1.5]);
    }

    #[test]
    fn beside_a_film_it_reads_less_and_less_often() {
        let (world, mut worker) = rig(picture(&[HERE]));
        let film = ScreenRect { left: 160, top: 55, width: 30, height: 30 };
        for i in 0..600u32 {
            world.answers.borrow_mut().clear();
            world.answer(vec![run_at(HERE)]);
            let mut frame = picture(&[HERE]);
            paint(&mut frame, &film, |x, _| Some([(i as usize * 7 + x) as u8; 3]));
            world.show(frame);
            go(&world, &mut worker, 30);
        }
        // 18 seconds: at about 1.0, 1.5, 2.5, 4.5, 8.5, 12.5 and 16.5.
        assert_eq!((world.reads.get(), world.shown()), (7, Some(vec![HERE])));
    }

    #[test]
    fn the_log_line_says_what_was_read_and_no_text() {
        let counts = Counts { texts: 3, passed: 2, failed: 1, ..Counts::default() };
        let report = Report { cut: CutShort::View, nothing: Some("no window"), ..Report::default() };
        let line = line(Why::View, &report, &counts, 2);
        assert!(line.starts_with("[text] read (new place): 0 ms"), "{line}");
        assert!(line.contains("3 texts: 2 match, 1 don't") && line.ends_with("2 shown, CUT, nothing read: no window"), "{line}");
    }
}

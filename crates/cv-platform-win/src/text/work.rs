//! What the text thread does each time it wakes (ADR 0067): it looks at the view and at the newest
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
    read_again::{Gave, ReadAgain, STILL, Why},
    screen_text::{CheckedRun, TextRun, TextScene, TextShare, TextView, has_changed, keep_runs, same_pixels, same_runs},
    text_check::{Cut, Drawn, check},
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
    fn draw(&self, run: &TextRun, scale: f32) -> Result<Drawn, NotDrawn>;
    fn place(&mut self, runs: &[CheckedRun], scale: f32) -> Placed;
}

impl Draws for TextDrawer {
    fn draw(&self, run: &TextRun, scale: f32) -> Result<Drawn, NotDrawn> {
        TextDrawer::draw(self, run, scale)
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
    area: ScreenRect,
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
        // Not cut to the element that holds the text: a view that sticks out of it would be due for ever.
        let area = with_margin(&view.view);
        since.again.began(now, area, why);
        since.changed = false;
        since.read = Some((before.clone(), view.caret));

        let old = since.texts.clone();
        let mut reading = Reading {
            area,
            before,
            earlier: old.runs.clone(),
            fresh: Vec::new(),
            frame: old.frame.clone(),
            old,
            counts: Counts::default(),
        };
        let go_on = || shared.is_wanted(view.epoch);
        let report = reads.read(view, &go_on, &mut |part| {
            let Some(frame) = shared.frame_of(&view.output).filter(|_| go_on()) else { return };
            reading.check(&part, frame, &view.output, draws);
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

impl Reading {
    /// Checks a part's texts against `frame`, the newest there is after they were read, and drops what
    /// it has already that no longer holds in it.
    fn check(&mut self, part: &Part, frame: Arc<Frame>, output: &OutputInfo, draws: &impl Draws) {
        let began = Instant::now();
        let given: Vec<ScreenRect> = part.pieces.iter().map(|p| p.rect).collect();
        let last = self.frame.take();
        let unchanged = |rect: &ScreenRect| last.as_ref().is_some_and(|last| same_pixels(last, &frame, output, rect));
        keep_runs(&mut self.earlier, &given, &self.area, unchanged);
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
            let Ok(drawn) = draws.draw(run, part.scale) else {
                self.counts.not_drawn += 1;
                continue;
            };
            let verdict = check(&cut, run.colour, &drawn, run.underline);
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
    for (is, what) in [(report.asked_points, "nine points asked"), (report.cut, "CUT"), (report.timed_out, "TIMED OUT")] {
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

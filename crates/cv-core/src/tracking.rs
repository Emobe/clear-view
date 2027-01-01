//! Tracking policy (roadmap 4.5): what the view follows, the pointer or the caret.
//! Pure logic over the pointer sample and [`CoreEvent`]s; the magnifier eases toward the
//! returned target with `geometry::lerp_toward`, so a switch between targets is smoothed there.
//!
//! - The pointer is followed by default.
//! - `CaretMoved` switches to the caret, but only once the pointer has been still for
//!   [`POINTER_QUIET`], so dragging a selection or clicking into a box never fights the mouse.
//! - While on the caret, the pointer moving more than [`POINTER_RETURN_PX`] from where it rested
//!   switches back to the pointer. A caret event re-anchors that rest point only while the
//!   pointer is still, so bumps while typing don't add up but a slow, deliberate move does.
//! - The view holds while the caret stays inside the middle of the view ([`CARET_MARGIN`] off
//!   each side) and re-centres on it when it leaves, per axis.
//! - `CaretLost` holds the view where it is until the pointer moves or a new caret arrives.
//! - With [`Tracker::set_follow_focus`] on (roadmap 9.9), a `FocusChanged` whose control has a
//!   rectangle is handled as a `FocusRect` event for that rectangle, by every rule below and
//!   above, unless the control is bigger than the view in both directions (a page or a pane is a
//!   surface, not a control). With it off a `FocusChanged` changes nothing.
//! - A `FocusRect` event that comes while the pointer is still moving, as when clicking into a
//!   box, is kept for [`PENDING_FOR`] and takes the view once the pointer has been still for
//!   [`POINTER_QUIET`]. The source sends it once and never repeats it, so dropping it would lose
//!   it for good (Explorer address bar, roadmap 4.8a).
//! - While on the pointer, a `FocusRect` with the pointer inside it is a click into that box:
//!   the view is already where the user clicked, so it stays on the pointer. Showing the box's
//!   start instead pulled the view away from a click on the right of a wide box (roadmap 4.8a,
//!   your choice 2026-10-11). Keyboard focus (Ctrl+L, Tab) with the pointer elsewhere, or while
//!   on the caret, still moves the view to the box.
//! - With [`Tracker::set_follow_reading`] on (ADR 0030), a `ReadingWord` moves the view as a caret
//!   does, except that all of the word must be inside the middle area for the view to hold, and one
//!   too wide for it shows its start.
//! - While such words come (ADR 0033), caret and focus events don't move the view: scrolling to the
//!   word may have caused them. The newest is held, and is handled when reading ends if it came at
//!   most [`HELD_FRESH`] ago: an arrow key stops reading and moves the caret at once.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::events::{CaretSource, CoreEvent};
use crate::{ScreenPoint, ScreenRect};

/// How long the pointer must be still before a caret event takes the view.
pub const POINTER_QUIET: Duration = Duration::from_millis(250);
/// Pointer movement up to this many physical pixels (either axis) is jitter, not motion.
pub const POINTER_JITTER_PX: i32 = 2;
/// While on the caret, the pointer moving farther than this (physical pixels, either axis) from
/// where it rested switches back to the pointer.
pub const POINTER_RETURN_PX: i32 = 24;
/// Fraction of the view on each side outside the middle area. The view holds while the caret is
/// inside the middle area. 0.5 always centres on the caret.
pub const CARET_MARGIN: f32 = 0.2;
/// How long a `FocusRect` event that came while the pointer was moving waits for the pointer to
/// settle. After this the control is no longer what the user just went to.
pub const PENDING_FOR: Duration = Duration::from_secs(1);

/// Without a word for this long, reading is no longer followed, so a reader that hangs can't stop
/// caret tracking for good.
pub const READING_FOR: Duration = Duration::from_secs(10);
/// How old a caret event held while reading may be to take the view when reading ends.
pub const HELD_FRESH: Duration = Duration::from_millis(500);

/// True when `CV_TRACK_LOG=1`: the caret thread logs every event it publishes and the magnifier
/// logs every event it drains and every tracking decision (roadmap 4.8a diagnostic). Read once.
pub fn log_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("CV_TRACK_LOG").is_ok_and(|v| v == "1"))
}

/// What the view follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Following {
    Pointer,
    Caret,
}

#[derive(Debug, Clone, Copy, Default)]
enum Mode {
    #[default]
    Pointer,
    Caret {
        /// Where the pointer rested when caret tracking began, or at the last caret event that
        /// came while it was still.
        anchor: ScreenPoint,
        /// Virtual-screen point the view is centred on.
        target: (f32, f32),
    },
}

/// A `FocusRect` event held back until the pointer is still.
#[derive(Debug, Clone, Copy)]
struct Pending {
    rect: ScreenRect,
    /// When the event arrived.
    since: Instant,
    /// Where the pointer was then. Moving past [`POINTER_RETURN_PX`] from here drops the event.
    pointer: ScreenPoint,
}

/// A document is being read and followed (ADR 0033).
#[derive(Debug)]
struct Reading {
    /// The last word's rectangle.
    word: ScreenRect,
    /// When it came.
    last: Instant,
    /// The newest caret or focus event since reading began, and when it came.
    held: Option<(CoreEvent, Instant)>,
}

impl Reading {
    /// Whether `event` is about the document being read, and not somewhere the user went: the
    /// rectangle of a whole control with the word in it.
    fn is_document(&self, event: &CoreEvent) -> bool {
        let centre = ScreenPoint {
            x: self.word.left.saturating_add((self.word.width / 2) as i32),
            y: self.word.top.saturating_add((self.word.height / 2) as i32),
        };
        match event {
            CoreEvent::CaretMoved { rect, source: CaretSource::FocusRect, .. } => rect.contains(centre),
            CoreEvent::FocusChanged { control: Some(control), .. } => {
                control.rect.is_some_and(|rect| rect.contains(centre))
            }
            _ => false,
        }
    }
}

/// The tracking policy. One per view; call [`update`](Self::update) once per tick.
#[derive(Debug, Default)]
pub struct Tracker {
    mode: Mode,
    /// Where the pointer was when it last counted as moving. `None` before the first sample.
    rest: Option<ScreenPoint>,
    /// When the pointer last moved more than [`POINTER_JITTER_PX`] from `rest`. `None`: never.
    moved_at: Option<Instant>,
    pending: Option<Pending>,
    /// Whether a `FocusChanged` moves the view (roadmap 9.9). Set by the caller each tick from
    /// the setting.
    follow_focus: bool,
    /// Whether a `ReadingWord` moves the view (ADR 0030). Set like `follow_focus`.
    follow_reading: bool,
    /// Set from the first `ReadingWord` with a rectangle until one without, or [`READING_FOR`].
    reading: Option<Reading>,
    /// What was followed before the toolbar took the view (ADR 0076). `None` while it has not, or
    /// when something else has taken the view since.
    toolbar: Option<Mode>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// One tick. `pointer` is this tick's sample, `events` the core events drained this tick in
    /// order, `view` the size of the magnified area in screen pixels (window size / zoom).
    /// Returns the virtual-screen point the view should ease toward.
    ///
    /// The pointer is looked at before the events, so when both move in one tick the pointer
    /// wins.
    pub fn update(
        &mut self,
        now: Instant,
        pointer: ScreenPoint,
        events: impl IntoIterator<Item = CoreEvent>,
        view: (f32, f32),
    ) -> (f32, f32) {
        if self.reading.as_ref().is_some_and(|r| now.saturating_duration_since(r.last) > READING_FOR) {
            self.reading = None;
        }
        self.observe_pointer(now, pointer);
        if let Mode::Caret { anchor, .. } = self.mode
            && distance(pointer, anchor) > POINTER_RETURN_PX
        {
            self.mode = Mode::Pointer;
            self.toolbar = None;
        }
        self.apply_pending(now, pointer, view);
        for event in events {
            self.handle(&event, now, pointer, view);
        }
        match self.mode {
            Mode::Pointer => point(pointer),
            Mode::Caret { target, .. } => target,
        }
    }

    /// Whether keyboard focus moves the view (roadmap 9.9). Call it before each
    /// [`update`](Self::update); turning it off forgets a focus rectangle that was held back.
    pub fn set_follow_focus(&mut self, on: bool) {
        if self.follow_focus && !on {
            self.pending = None;
        }
        self.follow_focus = on;
    }

    /// Whether the word being read aloud moves the view (ADR 0030). Call it before each
    /// [`update`](Self::update); turning it off gives the caret back at once.
    pub fn set_follow_reading(&mut self, on: bool) {
        if !on {
            self.reading = None;
        }
        self.follow_reading = on;
    }

    pub fn following(&self) -> Following {
        match self.mode {
            Mode::Pointer => Following::Pointer,
            Mode::Caret { .. } => Following::Caret,
        }
    }

    /// When the `FocusRect` held back for the pointer to settle arrived; `None` when none is
    /// held. For the `CV_TRACK_LOG` lines.
    pub fn pending_since(&self) -> Option<Instant> {
        self.pending.map(|p| p.since)
    }

    /// Whether the pointer has been still for [`POINTER_QUIET`] as of the last
    /// [`update`](Self::update), measured at `now`.
    pub fn pointer_still(&self, now: Instant) -> bool {
        self.moved_at.is_none_or(|t| now.saturating_duration_since(t) >= POINTER_QUIET)
    }

    fn observe_pointer(&mut self, now: Instant, pointer: ScreenPoint) {
        match self.rest {
            Some(rest) if distance(pointer, rest) <= POINTER_JITTER_PX => {}
            Some(_) => {
                self.rest = Some(pointer);
                self.moved_at = Some(now);
            }
            None => self.rest = Some(pointer),
        }
    }

    /// Gives a held `FocusRect` the view once the pointer is still, or drops it when it is stale
    /// or the pointer has gone elsewhere.
    fn apply_pending(&mut self, now: Instant, pointer: ScreenPoint, view: (f32, f32)) {
        let Some(pending) = self.pending else { return };
        if now.saturating_duration_since(pending.since) > PENDING_FOR
            || distance(pointer, pending.pointer) > POINTER_RETURN_PX
            || pending.rect.contains(pointer)
            || !matches!(self.mode, Mode::Pointer)
        {
            self.pending = None;
        } else if self.pointer_still(now) {
            self.pending = None;
            self.mode = Mode::Caret {
                anchor: pointer,
                target: caret_target(
                    point(pointer),
                    pending.rect,
                    CaretSource::FocusRect,
                    view,
                    CARET_MARGIN,
                ),
            };
        }
    }

    /// While reading is followed, keeps a caret or focus event for later instead of handling it.
    fn hold(&mut self, event: &CoreEvent, now: Instant) -> bool {
        let Some(reading) = &mut self.reading else { return false };
        let holds = match event {
            CoreEvent::CaretMoved { .. } => true,
            CoreEvent::FocusChanged { control: Some(control), .. } => self.follow_focus && control.rect.is_some(),
            _ => false,
        };
        if holds {
            reading.held = Some((event.clone(), now));
        }
        holds
    }

    fn handle(&mut self, event: &CoreEvent, now: Instant, pointer: ScreenPoint, view: (f32, f32)) {
        if self.hold(event, now) {
            return;
        }
        match event {
            CoreEvent::ToolbarFocus { rect: Some(rect), .. } => self.show_toolbar(*rect, now, pointer, view),
            CoreEvent::ToolbarFocus { rect: None, .. } => {
                if let Some(before) = self.toolbar.take() {
                    self.pending = None;
                    self.mode = match before {
                        Mode::Pointer => Mode::Pointer,
                        Mode::Caret { target, .. } => Mode::Caret { anchor: pointer, target },
                    };
                }
            }
            CoreEvent::CaretMoved { rect, source, .. } => {
                // Another program has the keyboard: there is nothing to give back any more.
                self.toolbar = None;
                self.caret_at(*rect, *source, now, pointer, view);
            }
            // Hold: the view stays where the caret was until the pointer moves or a caret
            // comes back.
            CoreEvent::CaretLost { .. } => {
                // The toolbar coming to the front loses the caret, sometimes after its first event.
                if self.toolbar.is_none() {
                    self.pending = None;
                }
                if let Some(reading) = &mut self.reading {
                    reading.held = None;
                }
            }
            // With the toolbar in front the last words of the reading don't take the view from it.
            CoreEvent::ReadingWord { rect: Some(rect), .. } if self.follow_reading && self.toolbar.is_none() => {
                let held = self.reading.take().and_then(|r| r.held);
                self.reading = Some(Reading { word: *rect, last: now, held });
                self.pending = None;
                let still = self.pointer_still(now);
                self.mode = match self.mode {
                    Mode::Pointer if still => {
                        Mode::Caret { anchor: pointer, target: word_target(point(pointer), *rect, view, CARET_MARGIN) }
                    }
                    Mode::Pointer => Mode::Pointer,
                    Mode::Caret { anchor, target } => Mode::Caret {
                        anchor: if still { pointer } else { anchor },
                        target: word_target(target, *rect, view, CARET_MARGIN),
                    },
                };
            }
            // Reading is over. Any session ends it.
            CoreEvent::ReadingWord { rect: None, .. } => {
                if let Some(mut reading) = self.reading.take()
                    && let Some((held, since)) = reading.held.take()
                    && now.saturating_duration_since(since) <= HELD_FRESH
                    && !reading.is_document(&held)
                {
                    self.handle(&held, now, pointer, view);
                }
            }
            // Keyboard focus (roadmap 9.9): the focused control's rectangle, handled like the focus
            // rectangle the caret thread sends for a control with a caret. One too big for the
            // view in both directions is a page or a pane, not something to go to.
            CoreEvent::FocusChanged { at, app, control: Some(control), .. } if self.follow_focus => {
                if let Some(rect) = control.rect
                    && !(rect.width as f32 > view.0 && rect.height as f32 > view.1)
                {
                    let as_caret = CoreEvent::CaretMoved {
                        at: *at,
                        rect,
                        source: CaretSource::FocusRect,
                        app: app.clone(),
                    };
                    self.handle(&as_caret, now, pointer, view);
                }
            }
            // Without the setting the view does not follow focus (ADR 0015), and a window read, a
            // typed key, the text at the caret and what lies under the pointer are for speech only
            // (ADR 0019, 0020, 0021, 0022), as is what the toolbar says (0077): the view follows the
            // caret's own `CaretMoved`.
            CoreEvent::FocusChanged { .. }
            | CoreEvent::WindowRead { .. }
            | CoreEvent::KeyTyped { .. }
            | CoreEvent::CaretText { .. }
            | CoreEvent::PointerText { .. }
            | CoreEvent::ToolbarControl { .. }
            | CoreEvent::ReadingText { .. }
            | CoreEvent::ReadingState { .. }
            | CoreEvent::ReadingStop { .. }
            | CoreEvent::ReadingStep { .. }
            | CoreEvent::ReadingWord { .. }
            | CoreEvent::ReadingNote { .. } => {}
        }
    }

    /// A caret or a focused control is at `rect`: takes the view there, unless the pointer has it.
    fn caret_at(&mut self, rect: ScreenRect, source: CaretSource, now: Instant, pointer: ScreenPoint, view: (f32, f32)) {
        let still = self.pointer_still(now);
        let clicked = source == CaretSource::FocusRect && rect.contains(pointer);
        // The newest event is the one that counts.
        self.pending = (!still
            && !clicked
            && source == CaretSource::FocusRect
            && matches!(self.mode, Mode::Pointer))
        .then_some(Pending { rect, since: now, pointer });
        self.mode = match self.mode {
            // Clicked into a box: the view is already on the click.
            Mode::Pointer if clicked => Mode::Pointer,
            // The view is on the pointer, so the caret is measured from there.
            Mode::Pointer if still => Mode::Caret {
                anchor: pointer,
                target: caret_target(point(pointer), rect, source, view, CARET_MARGIN),
            },
            Mode::Pointer => Mode::Pointer,
            Mode::Caret { anchor, target } => Mode::Caret {
                anchor: if still { pointer } else { anchor },
                target: caret_target(target, rect, source, view, CARET_MARGIN),
            },
        };
    }

    /// The keyboard is on a control of the toolbar: shows it as the caret thread's focus rectangle
    /// is shown, whatever `follow_focus` says, and ends following a word (ADR 0076).
    fn show_toolbar(&mut self, rect: ScreenRect, now: Instant, pointer: ScreenPoint, view: (f32, f32)) {
        let before = self.toolbar.take().unwrap_or(self.mode);
        self.reading = None;
        self.caret_at(rect, CaretSource::FocusRect, now, pointer, view);
        self.toolbar = Some(before);
    }
}

/// Where to centre the view for a caret `rect`, given the current centre.
fn caret_target(
    current: (f32, f32),
    rect: ScreenRect,
    source: CaretSource,
    view: (f32, f32),
    margin: f32,
) -> (f32, f32) {
    match source {
        // A whole control, not a caret: show it, or its start when it is too big.
        CaretSource::FocusRect => (
            show_span(rect.left, rect.width, view.0, margin),
            show_span(rect.top, rect.height, view.1, margin),
        ),
        CaretSource::Msaa | CaretSource::Uia | CaretSource::Gui => (
            keep_in_middle(current.0, rect.left as f32 + rect.width as f32 / 2.0, view.0, margin),
            keep_in_middle(current.1, rect.top as f32 + rect.height as f32 / 2.0, view.1, margin),
        ),
    }
}

/// Where to centre the view for a word being read, given the current centre.
fn word_target(current: (f32, f32), rect: ScreenRect, view: (f32, f32), margin: f32) -> (f32, f32) {
    (
        keep_span_in_middle(current.0, rect.left, rect.width, view.0, margin),
        keep_span_in_middle(current.1, rect.top, rect.height, view.1, margin),
    )
}

/// One axis: keep the centre while the whole span is inside the middle area, else show it.
fn keep_span_in_middle(current: f32, start: i32, len: u32, size: f32, margin: f32) -> f32 {
    let half_middle = (size * (0.5 - margin)).max(0.0);
    let (start_at, end_at) = (start as f32, start as f32 + len as f32);
    if start_at >= current - half_middle && end_at <= current + half_middle {
        current
    } else {
        show_span(start, len, size, margin)
    }
}

/// One axis: keep the centre while `caret` is inside the middle area of a view of `size`
/// centred on `current`, else centre on `caret`.
fn keep_in_middle(current: f32, caret: f32, size: f32, margin: f32) -> f32 {
    let half_middle = (size * (0.5 - margin)).max(0.0);
    if (caret - current).abs() <= half_middle { current } else { caret }
}

/// One axis: centre on a span that fits inside the middle area; otherwise put its start
/// (left or top, where text starts) at the start of the middle area.
fn show_span(start: i32, len: u32, size: f32, margin: f32) -> f32 {
    let middle = (size * (1.0 - 2.0 * margin)).max(0.0);
    if len as f32 <= middle {
        start as f32 + len as f32 / 2.0
    } else {
        start as f32 + size * (0.5 - margin).max(0.0)
    }
}

/// The larger of the x and y distances.
fn distance(a: ScreenPoint, b: ScreenPoint) -> i32 {
    let dx = (i64::from(a.x) - i64::from(b.x)).abs();
    let dy = (i64::from(a.y) - i64::from(b.y)).abs();
    dx.max(dy).min(i64::from(i32::MAX)) as i32
}

fn point(p: ScreenPoint) -> (f32, f32) {
    (p.x as f32, p.y as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::AppId;

    /// 2560x1440 at 10x. The middle area reaches 76.8 px either side in x and 43.2 px in y.
    const VIEW: (f32, f32) = (256.0, 144.0);

    fn approx(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    fn app() -> AppId {
        AppId { pid: 7, exe: "notepad.exe".into() }
    }

    fn p(x: i32, y: i32) -> ScreenPoint {
        ScreenPoint { x, y }
    }

    /// A 2x20 caret centred on (x, y).
    fn caret(x: i32, y: i32) -> CoreEvent {
        CoreEvent::CaretMoved {
            at: Instant::now(),
            rect: ScreenRect { left: x - 1, top: y - 10, width: 2, height: 20 },
            source: CaretSource::Msaa,
            app: app(),
        }
    }

    fn focus(left: i32, top: i32, width: u32, height: u32) -> CoreEvent {
        CoreEvent::CaretMoved {
            at: Instant::now(),
            rect: ScreenRect { left, top, width, height },
            source: CaretSource::FocusRect,
            app: app(),
        }
    }

    fn lost() -> CoreEvent {
        CoreEvent::CaretLost { at: Instant::now(), app: app() }
    }

    struct Rig {
        tracker: Tracker,
        now: Instant,
    }

    impl Rig {
        /// A tracker that has seen the pointer resting at (1000, 500).
        fn new() -> Self {
            let mut rig = Self { tracker: Tracker::new(), now: Instant::now() };
            rig.tick(0, p(1000, 500), []);
            rig
        }

        /// Advances `ms` and runs one update.
        fn tick(
            &mut self,
            ms: u64,
            pointer: ScreenPoint,
            events: impl IntoIterator<Item = CoreEvent>,
        ) -> (f32, f32) {
            self.now += Duration::from_millis(ms);
            self.tracker.update(self.now, pointer, events, VIEW)
        }

        /// From the rest at (1000, 500), onto a caret far to the right: the view centres on
        /// (1500, 500).
        fn on_far_caret(&mut self) {
            let t = self.tick(300, p(1000, 500), [caret(1500, 500)]);
            assert_eq!(self.tracker.following(), Following::Caret);
            assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        }

        fn following(&self) -> Following {
            self.tracker.following()
        }
    }

    /// A control of the toolbar, 112 by 80.
    fn toolbar(left: i32, top: i32) -> CoreEvent {
        let rect = ScreenRect { left, top, width: 112, height: 80 };
        CoreEvent::ToolbarFocus { at: Instant::now(), rect: Some(rect) }
    }

    fn toolbar_left() -> CoreEvent {
        CoreEvent::ToolbarFocus { at: Instant::now(), rect: None }
    }

    #[test]
    fn the_toolbar_takes_the_view_and_gives_it_back_to_the_pointer() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [toolbar(2000, 100)]);
        assert!(approx(t, (2056.0, 140.0)), "follow_focus is off: {t:?}");
        let t = rig.tick(300, p(1000, 500), [toolbar(2200, 100)]);
        assert!(approx(t, (2256.0, 140.0)), "{t:?}");
        let t = rig.tick(300, p(1000, 500), [toolbar_left()]);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn the_toolbar_gives_the_view_back_to_the_caret() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        rig.tick(300, p(1000, 500), [toolbar(2000, 100), lost()]);
        let t = rig.tick(300, p(1000, 500), [toolbar(2200, 100)]);
        assert!(approx(t, (2256.0, 140.0)), "{t:?}");
        let t = rig.tick(300, p(1000, 500), [toolbar_left()]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn a_pointer_that_took_the_view_keeps_it_when_the_toolbar_goes() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        rig.tick(300, p(1000, 500), [toolbar(2000, 100)]);
        rig.tick(300, p(2050, 150), []);
        assert_eq!(rig.following(), Following::Pointer);
        let t = rig.tick(300, p(2050, 150), [toolbar_left()]);
        assert!(approx(t, (2050.0, 150.0)), "{t:?}");
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn the_next_programs_caret_wins_over_what_was_followed_before() {
        let mut rig = Rig::new();
        rig.tick(300, p(1000, 500), [toolbar(2000, 100)]);
        // Its caret can come before the toolbar has noticed that it is no longer in front.
        rig.tick(300, p(1000, 500), [caret(1500, 900)]);
        let t = rig.tick(16, p(1000, 500), [toolbar_left()]);
        assert!(approx(t, (1500.0, 900.0)), "{t:?}");
    }

    #[test]
    fn a_toolbar_control_under_the_pointer_leaves_the_view_on_the_pointer() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [toolbar(950, 450)]);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
        let t = rig.tick(300, p(1000, 500), [toolbar_left()]);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
    }

    #[test]
    fn a_toolbar_control_waits_for_a_moving_pointer_even_when_the_caret_is_lost() {
        let mut rig = Rig::new();
        rig.tick(300, p(1020, 500), [toolbar(2000, 100)]);
        assert_eq!(rig.following(), Following::Pointer);
        rig.tick(16, p(1020, 500), [lost()]);
        let t = rig.tick(400, p(1020, 500), []);
        assert!(approx(t, (2056.0, 140.0)), "{t:?}");
    }

    #[test]
    fn the_toolbar_ends_following_a_word() {
        let mut rig = Rig::new();
        rig.tracker.set_follow_reading(true);
        let word = |left| CoreEvent::ReadingWord {
            at: Instant::now(),
            session: 1,
            rect: Some(ScreenRect { left, top: 900, width: 60, height: 20 }),
        };
        rig.tick(300, p(1000, 500), [word(1500)]);
        let t = rig.tick(300, p(1000, 500), [toolbar(2000, 100), word(1600)]);
        assert!(approx(t, (2056.0, 140.0)), "{t:?}");
        // Once it is gone, reading that goes on is followed again.
        let t = rig.tick(300, p(1000, 500), [toolbar_left(), word(2300)]);
        assert!(approx(t, (2330.0, 910.0)), "{t:?}");
    }

    #[test]
    fn leaving_a_toolbar_that_never_took_the_view_changes_nothing() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(16, p(1000, 500), [toolbar_left()]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn starts_on_the_pointer() {
        let mut rig = Rig::new();
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(rig.tick(16, p(1000, 500), []), (1000.0, 500.0)));
    }

    #[test]
    fn a_caret_while_the_pointer_is_still_takes_the_view() {
        let mut rig = Rig::new();
        rig.on_far_caret();
    }

    fn focus_changed() -> CoreEvent {
        use crate::focus::{Control, FocusSource, Role, WindowInfo};
        let mut control = Control::new("OK", Role::Button, FocusSource::Both);
        control.rect = Some(ScreenRect { left: 1800, top: 900, width: 80, height: 24 });
        CoreEvent::FocusChanged {
            at: Instant::now(),
            app: app(),
            window: WindowInfo::new("Untitled"),
            window_changed: true,
            dialog_changed: false,
            control: Some(control),
        }
    }

    #[test]
    fn a_focus_event_changes_neither_the_mode_nor_the_target() {
        // On the pointer.
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [focus_changed()]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");

        // On a caret.
        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), [focus_changed()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    fn window_read() -> CoreEvent {
        use crate::focus::{DialogNode, ReadOutcome, Role, WindowInfo};
        CoreEvent::WindowRead {
            at: Instant::now(),
            app: Some(app()),
            window: WindowInfo::new("Untitled"),
            nodes: vec![DialogNode::new("OK", Role::Button, 0)],
            outcome: ReadOutcome::Complete,
        }
    }

    #[test]
    fn a_window_read_changes_neither_the_mode_nor_the_target() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [window_read()]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");

        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), [window_read()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn a_typed_key_changes_neither_the_mode_nor_the_target() {
        let typed = || CoreEvent::KeyTyped {
            at: Instant::now(),
            app: app(),
            key: crate::typing::TypedKey::Char("a".into()),
        };
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [typed()]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");

        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), [typed()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn caret_text_is_ignored() {
        let text = || CoreEvent::CaretText {
            at: Instant::now(),
            app: app(),
            unit: crate::typing::CaretUnit::Line,
            text: crate::events::HiddenText("a line".into()),
        };
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [text()]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");

        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), [text()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn pointer_text_is_ignored() {
        let text = || CoreEvent::PointerText {
            at: Instant::now(),
            app: app(),
            target: crate::events::PointerTarget::Text {
                unit: crate::events::PointerUnit::Word,
                text: crate::events::HiddenText("word".into()),
            },
            key: 1,
        };
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [text()]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");

        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), [text()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn reading_stop_moves_no_view() {
        let stop = || CoreEvent::ReadingStop { at: Instant::now(), session: 1 };
        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), [stop()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn tracker_ignores_reading_events() {
        use crate::events::{HiddenText, ReadNote, ReadProgress};
        let at = Instant::now();
        let events = || {
            [
                CoreEvent::ReadingText {
                    at,
                    app: app(),
                    session: 1,
                    index: 0,
                    text: HiddenText("A sentence.".into()),
                    last: false,
                },
                CoreEvent::ReadingState { at, session: 1, state: ReadProgress::Started(0) },
                CoreEvent::ReadingStep {
                    at,
                    app: app(),
                    session: 2,
                    unit: crate::reading::ReadUnit::Sentence,
                    text: HiddenText("A sentence.".into()),
                },
                CoreEvent::ReadingNote { at, note: ReadNote::End },
            ]
        };
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), events());
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");

        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), events());
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn a_focus_event_does_not_cancel_a_pending_focus_rect() {
        let mut with = Rig::new();
        let mut without = Rig::new();
        // The pointer moved a moment ago, so the focus rectangle waits (pending).
        with.tick(100, p(1100, 500), [focus(1500, 480, 200, 40)]);
        without.tick(100, p(1100, 500), [focus(1500, 480, 200, 40)]);
        let a = with.tick(20, p(1100, 500), [focus_changed()]);
        let b = without.tick(20, p(1100, 500), []);
        assert_eq!(with.following(), without.following());
        assert!(approx(a, b), "{a:?} {b:?}");
    }

    #[test]
    fn a_caret_on_first_sight_takes_the_view() {
        // No pointer motion seen yet counts as still.
        let mut tracker = Tracker::new();
        tracker.update(Instant::now(), p(0, 0), [caret(900, 0)], VIEW);
        assert_eq!(tracker.following(), Following::Caret);
    }

    #[test]
    fn a_caret_inside_the_middle_of_the_pointer_view_does_not_move_it() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [caret(1070, 540)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
    }

    #[test]
    fn a_caret_soon_after_pointer_motion_is_ignored() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []);
        let t = rig.tick(249, p(1100, 500), [caret(1500, 500)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)));
        // Once the pointer has been still long enough, the next caret event takes the view.
        rig.tick(1, p(1100, 500), [caret(1500, 500)]);
        assert_eq!(rig.following(), Following::Caret);
    }

    #[test]
    fn jitter_is_not_motion() {
        let mut rig = Rig::new();
        rig.tick(100, p(1002, 498), []);
        rig.tick(16, p(1000, 500), [caret(1500, 500)]);
        assert_eq!(rig.following(), Following::Caret);
    }

    #[test]
    fn creeping_past_the_jitter_is_motion() {
        let mut rig = Rig::new();
        for x in 1001..=1003 {
            rig.tick(16, p(x, 500), []);
        }
        rig.tick(16, p(1003, 500), [caret(1500, 500)]);
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn the_pointer_takes_the_view_back_past_the_threshold() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(16, p(1000 + POINTER_RETURN_PX, 500), []);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)));
        let t = rig.tick(16, p(1000, 500 - POINTER_RETURN_PX - 1), []);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 475.0)), "{t:?}");
    }

    #[test]
    fn a_bump_then_stillness_is_re_anchored_by_the_next_caret() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        rig.tick(16, p(1020, 500), []); // bumped while typing
        rig.tick(300, p(1020, 500), [caret(1510, 500)]); // still again: re-anchored at 1020
        rig.tick(16, p(1040, 500), []); // 40 from the first rest, 20 from the new one
        assert_eq!(rig.following(), Following::Caret);
    }

    #[test]
    fn a_slow_move_while_carets_arrive_is_not_re_anchored() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        let mut x = 1000;
        while x <= 1000 + POINTER_RETURN_PX {
            assert_eq!(rig.following(), Following::Caret, "at {x}");
            x += 5;
            rig.tick(50, p(x, 500), [caret(1500 + x - 1000, 500)]);
        }
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn the_pointer_wins_when_both_move_in_one_tick() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(16, p(1030, 500), [caret(1600, 500)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1030.0, 500.0)));
    }

    #[test]
    fn typing_holds_the_view_until_the_caret_leaves_the_middle() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        // Right by 76 px and down by 43: inside the middle area.
        let t = rig.tick(100, p(1000, 500), [caret(1576, 543)]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        // Past it on x only: x re-centres, y holds.
        let t = rig.tick(100, p(1000, 500), [caret(1580, 540)]);
        assert!(approx(t, (1580.0, 500.0)), "{t:?}");
        // A new line far down: y re-centres.
        let t = rig.tick(100, p(1000, 500), [caret(1580, 560)]);
        assert!(approx(t, (1580.0, 560.0)), "{t:?}");
    }

    #[test]
    fn a_margin_of_one_half_always_centres() {
        assert_eq!(keep_in_middle(100.0, 101.0, 256.0, 0.5), 101.0);
        assert_eq!(keep_in_middle(100.0, 99.0, 256.0, 0.5), 99.0);
        assert_eq!(keep_in_middle(100.0, 101.0, 256.0, CARET_MARGIN), 100.0);
    }

    #[test]
    fn a_focus_rect_that_fits_is_centred() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [focus(2000, 800, 100, 30)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (2050.0, 815.0)), "{t:?}");
    }

    #[test]
    fn a_focus_rect_too_big_shows_its_start() {
        let mut rig = Rig::new();
        // Wider than the 153.6 px middle: the left edge goes 76.8 px left of centre.
        let t = rig.tick(300, p(1000, 500), [focus(2000, 800, 1000, 30)]);
        assert!(approx(t, (2076.8, 815.0)), "{t:?}");
        // Taller than the 86.4 px middle: the top edge goes 43.2 px above centre.
        let t = rig.tick(16, p(1000, 500), [focus(2000, 800, 50, 500)]);
        assert!(approx(t, (2025.0, 843.2)), "{t:?}");
    }

    #[test]
    fn a_focus_rect_ignores_the_current_view() {
        // Inside the pointer view's middle, but still centred on: it is a control, not a caret.
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [focus(1010, 495, 40, 20)]);
        assert!(approx(t, (1030.0, 505.0)), "{t:?}");
    }

    #[test]
    fn a_focus_rect_under_the_resting_pointer_leaves_the_view_on_the_pointer() {
        // Clicked on the right of a box wider than the view: no jump to its left edge.
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [focus(600, 490, 442, 32)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
        // Typing in the box keeps it there; a caret elsewhere later still takes the view.
        rig.tick(300, p(1000, 500), [focus(600, 490, 442, 33)]);
        assert_eq!(rig.following(), Following::Pointer);
        rig.tick(300, p(1000, 500), [caret(1500, 500)]);
        assert_eq!(rig.following(), Following::Caret);
    }

    #[test]
    fn a_focus_rect_under_the_moving_pointer_is_not_held() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []); // moving to click
        rig.tick(20, p(1100, 500), [focus(1000, 490, 442, 32)]);
        assert_eq!(rig.tracker.pending_since(), None);
        rig.tick(400, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn a_held_focus_rect_is_dropped_when_the_pointer_settles_inside_it() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []);
        rig.tick(20, p(1100, 500), [focus(1110, 490, 400, 32)]);
        assert!(rig.tracker.pending_since().is_some());
        rig.tick(16, p(1115, 500), []); // drifts into the box
        rig.tick(300, p(1115, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
        assert_eq!(rig.tracker.pending_since(), None);
    }

    #[test]
    fn a_focus_rect_with_the_pointer_far_away_still_takes_the_view() {
        // Ctrl+L with the mouse parked elsewhere: the box's start is shown.
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [focus(1241, 203, 442, 32)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1241.0 + 76.8, 219.0)), "{t:?}");
    }

    #[test]
    fn on_the_caret_a_focus_rect_under_the_pointer_still_takes_the_view() {
        // Typing in Notepad with the mouse resting over the address bar, then Ctrl+L.
        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(300, p(1000, 500), [focus(900, 490, 442, 32)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (976.8, 506.0)), "{t:?}");
    }

    #[test]
    fn a_lost_caret_holds_the_view_until_the_pointer_moves() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        let t = rig.tick(16, p(1000, 500), [lost()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)));
        let t = rig.tick(500, p(1000, 500), []);
        assert!(approx(t, (1500.0, 500.0)));
        let t = rig.tick(16, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)));
    }

    #[test]
    fn a_lost_caret_on_the_pointer_changes_nothing() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [lost()]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)));
    }

    #[test]
    fn moved_then_lost_in_one_tick_holds_on_the_caret() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [caret(1500, 500), lost()]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)));
    }

    #[test]
    fn back_on_the_pointer_a_later_caret_takes_the_view_again() {
        let mut rig = Rig::new();
        rig.on_far_caret();
        rig.tick(16, p(1200, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
        let t = rig.tick(300, p(1200, 500), [caret(1700, 500)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1700.0, 500.0)));
    }

    #[test]
    fn a_focus_rect_during_pointer_motion_takes_the_view_once_the_pointer_settles() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []); // moving to click
        let t = rig.tick(20, p(1100, 500), [focus(2000, 800, 100, 30)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)));
        rig.tick(200, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
        let t = rig.tick(50, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (2050.0, 815.0)), "{t:?}");
        // Applied once: the pointer going back is not undone by it.
        rig.tick(16, p(1100, 600), []);
        assert_eq!(rig.following(), Following::Pointer);
        rig.tick(600, p(1100, 600), []);
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn a_held_focus_rect_expires() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []);
        rig.tick(20, p(1100, 500), [focus(2000, 800, 100, 30)]);
        // The pointer keeps twitching within the return distance, so it never settles.
        for i in 0..70 {
            rig.tick(16, p(1100 + (i % 2) * 5, 500), []);
        }
        rig.tick(300, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn a_held_focus_rect_is_dropped_when_the_pointer_goes_elsewhere() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []);
        rig.tick(20, p(1100, 500), [focus(2000, 800, 100, 30)]);
        rig.tick(100, p(1100 + POINTER_RETURN_PX + 1, 500), []);
        rig.tick(400, p(1100 + POINTER_RETURN_PX + 1, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn a_held_focus_rect_is_replaced_by_a_newer_event_and_cleared_by_caret_lost() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []);
        rig.tick(20, p(1100, 500), [focus(2000, 800, 100, 30)]);
        rig.tick(20, p(1100, 500), [focus(3000, 800, 100, 30)]);
        let t = rig.tick(300, p(1100, 500), []);
        assert!(approx(t, (3050.0, 815.0)), "{t:?}");

        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []);
        rig.tick(20, p(1100, 500), [focus(2000, 800, 100, 30)]);
        rig.tick(20, p(1100, 500), [lost()]);
        rig.tick(300, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn pending_since_and_pointer_still_report_the_held_focus_rect() {
        let mut rig = Rig::new();
        assert!(rig.tracker.pointer_still(rig.now));
        assert_eq!(rig.tracker.pending_since(), None);
        rig.tick(100, p(1100, 500), []);
        assert!(!rig.tracker.pointer_still(rig.now));
        rig.tick(20, p(1100, 500), [focus(2000, 800, 100, 30)]);
        assert_eq!(rig.tracker.pending_since(), Some(rig.now));
        rig.tick(300, p(1100, 500), []);
        assert!(rig.tracker.pointer_still(rig.now));
        assert_eq!(rig.tracker.pending_since(), None);
        assert_eq!(rig.following(), Following::Caret);
    }

    #[test]
    fn a_real_caret_during_pointer_motion_is_still_dropped() {
        let mut rig = Rig::new();
        rig.tick(100, p(1100, 500), []);
        rig.tick(20, p(1100, 500), [caret(1500, 500)]);
        rig.tick(400, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
    }

    #[test]
    fn a_caret_on_a_monitor_left_of_the_primary_is_followed() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [caret(-1500, 300)]);
        assert!(approx(t, (-1500.0, 300.0)), "{t:?}");
        // And the return threshold works across negative coordinates.
        let mut tracker = Tracker::new();
        let now = Instant::now();
        tracker.update(now, p(-1000, -200), [caret(-1500, 300)], VIEW);
        tracker.update(now, p(-1000 - POINTER_RETURN_PX - 1, -200), [], VIEW);
        assert_eq!(tracker.following(), Following::Pointer);
    }

    /// A keyboard focus move to a control with this rectangle.
    fn focus_moved(left: i32, top: i32, width: u32, height: u32) -> CoreEvent {
        use crate::focus::{Control, FocusSource, Role, WindowInfo};
        let mut control = Control::new("OK", Role::Button, FocusSource::Both);
        control.rect = Some(ScreenRect { left, top, width, height });
        CoreEvent::FocusChanged {
            at: Instant::now(),
            app: app(),
            window: WindowInfo::new("Untitled"),
            window_changed: false,
            dialog_changed: false,
            control: Some(control),
        }
    }

    fn following_focus() -> Rig {
        let mut rig = Rig::new();
        rig.tracker.set_follow_focus(true);
        rig
    }

    #[test]
    fn with_the_setting_off_a_focus_move_does_nothing() {
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [focus_moved(1500, 480, 80, 24)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
    }

    #[test]
    fn with_the_setting_on_a_focus_move_takes_the_view_to_the_control_once_the_pointer_is_still() {
        let mut rig = following_focus();
        // A button 80x24 at (1500, 480) fits the middle area: the view centres on it.
        let t = rig.tick(300, p(1000, 500), [focus_moved(1500, 480, 80, 24)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1540.0, 492.0)), "{t:?}");
    }

    #[test]
    fn a_focus_move_is_handled_exactly_like_a_focus_rect_from_the_caret_thread() {
        let mut a = following_focus();
        let mut b = Rig::new();
        let ta = a.tick(300, p(1000, 500), [focus_moved(1500, 480, 400, 24)]);
        let tb = b.tick(300, p(1000, 500), [focus(1500, 480, 400, 24)]);
        assert_eq!(a.following(), b.following());
        assert!(approx(ta, tb), "{ta:?} {tb:?}");
    }

    #[test]
    fn a_focus_move_while_the_pointer_moves_waits_for_it_to_settle() {
        let mut rig = following_focus();
        let t = rig.tick(100, p(1100, 500), [focus_moved(1500, 480, 80, 24)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)), "{t:?}");
        let t = rig.tick(300, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1540.0, 492.0)), "{t:?}");
    }

    #[test]
    fn a_click_that_moves_focus_leaves_the_view_on_the_pointer() {
        let mut rig = following_focus();
        // The pointer is inside the control it clicked.
        let t = rig.tick(300, p(1000, 500), [focus_moved(960, 488, 80, 24)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
    }

    #[test]
    fn a_surface_bigger_than_the_view_both_ways_is_not_gone_to() {
        let mut rig = following_focus();
        // A page: wider and taller than the 256x144 view.
        let t = rig.tick(300, p(1000, 500), [focus_moved(0, 0, 2000, 1000)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
        // A wide text box (wider only) is.
        let t = rig.tick(300, p(1000, 500), [focus_moved(1400, 480, 600, 24)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1400.0 + 256.0 * 0.3, 492.0)), "{t:?}");
    }

    #[test]
    fn a_focus_move_with_no_control_or_no_rect_changes_nothing() {
        use crate::focus::{Control, FocusSource, Role, WindowInfo};
        let mut rig = following_focus();
        let no_control = CoreEvent::FocusChanged {
            at: Instant::now(),
            app: app(),
            window: WindowInfo::new("Task Manager"),
            window_changed: true,
            dialog_changed: false,
            control: None,
        };
        let no_rect = CoreEvent::FocusChanged {
            at: Instant::now(),
            app: app(),
            window: WindowInfo::new("x"),
            window_changed: false,
            dialog_changed: false,
            control: Some(Control::new("OK", Role::Button, FocusSource::Msaa)),
        };
        let t = rig.tick(300, p(1000, 500), [no_control, no_rect]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
    }

    #[test]
    fn the_pointer_moving_away_returns_the_view_to_it_after_a_focus_move() {
        let mut rig = following_focus();
        rig.tick(300, p(1000, 500), [focus_moved(1500, 480, 80, 24)]);
        assert_eq!(rig.following(), Following::Caret);
        let t = rig.tick(16, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)), "{t:?}");
    }

    #[test]
    fn turning_the_setting_off_forgets_a_held_focus_rect_and_stops_following() {
        let mut rig = following_focus();
        rig.tick(100, p(1100, 500), [focus_moved(1500, 480, 80, 24)]);
        assert!(rig.tracker.pending_since().is_some());
        rig.tracker.set_follow_focus(false);
        assert!(rig.tracker.pending_since().is_none());
        let t = rig.tick(300, p(1100, 500), [focus_moved(1500, 480, 80, 24)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)), "{t:?}");
    }

    // ── Following the word being read (ADR 0030, 0033) ──────────────────────────

    /// A 40x20 word centred on (x, y).
    fn word(x: i32, y: i32) -> CoreEvent {
        word_at(x - 20, y - 10, 40)
    }

    fn word_at(left: i32, top: i32, width: u32) -> CoreEvent {
        let rect = Some(ScreenRect { left, top, width, height: 20 });
        CoreEvent::ReadingWord { at: Instant::now(), session: 1, rect }
    }

    fn no_word() -> CoreEvent {
        CoreEvent::ReadingWord { at: Instant::now(), session: 1, rect: None }
    }

    /// The setting is on.
    fn following_reading() -> Rig {
        let mut rig = Rig::new();
        rig.tracker.set_follow_reading(true);
        rig
    }

    /// The view is on a word at (1500, 500), the pointer still at (1000, 500).
    fn on_a_word() -> Rig {
        let mut rig = following_reading();
        let t = rig.tick(300, p(1000, 500), [word(1500, 500)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        rig
    }

    #[test]
    fn reading_word_takes_the_view_when_the_pointer_is_still() {
        on_a_word();
        // Not with the setting off, and nothing is held then either.
        let mut rig = Rig::new();
        let t = rig.tick(300, p(1000, 500), [word(1500, 500)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1000.0, 500.0)), "{t:?}");
        assert!(rig.tracker.reading.is_none());
    }

    #[test]
    fn reading_word_waits_for_a_moving_pointer() {
        let mut rig = on_a_word();
        let t = rig.tick(16, p(1100, 500), [word(1540, 500)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)), "{t:?}");
        // The next word after it has been still takes the view back.
        rig.tick(300, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
        let t = rig.tick(16, p(1100, 500), [word(1600, 500)]);
        assert_eq!(rig.following(), Following::Caret);
        assert!(approx(t, (1600.0, 500.0)), "{t:?}");
    }

    #[test]
    fn reading_word_holds_while_all_of_it_is_in_the_middle() {
        let mut rig = on_a_word();
        // The middle area reaches 1576.8. This word ends at 1576.
        let t = rig.tick(200, p(1000, 500), [word_at(1536, 490, 40)]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        // The centre of this one is inside it, but its end is not.
        let t = rig.tick(200, p(1000, 500), [word_at(1540, 490, 40)]);
        assert!(approx(t, (1560.0, 500.0)), "{t:?}");
    }

    #[test]
    fn reading_word_wider_than_the_middle_shows_its_start() {
        let mut rig = on_a_word();
        let t = rig.tick(200, p(1000, 500), [word_at(1600, 490, 200)]);
        assert!(approx(t, (1600.0 + 256.0 * 0.3, 500.0)), "{t:?}");
        // The same word again changes nothing.
        let again = rig.tick(200, p(1000, 500), [word_at(1600, 490, 200)]);
        assert!(approx(t, again), "{again:?}");
    }

    #[test]
    fn caret_move_while_reading_does_not_take_the_view() {
        let mut rig = on_a_word();
        let t = rig.tick(100, p(1000, 500), [caret(300, 900)]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        // Also in the same tick as a word, in either order.
        let t = rig.tick(100, p(1000, 500), [caret(300, 900), word(1700, 500), caret(300, 800)]);
        assert!(approx(t, (1700.0, 500.0)), "{t:?}");
    }

    #[test]
    fn focus_rect_of_the_document_while_reading_does_not_take_the_view() {
        let mut rig = on_a_word();
        let t = rig.tick(100, p(1000, 500), [focus(100, 100, 1800, 900)]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn focus_change_while_reading_is_held_only_with_follow_focus() {
        let mut rig = on_a_word();
        rig.tick(100, p(1000, 500), [focus_moved(300, 900, 80, 24)]);
        assert!(rig.tracker.reading.as_ref().unwrap().held.is_none());
        let t = rig.tick(100, p(1000, 500), [no_word()]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");

        let mut rig = on_a_word();
        rig.tracker.set_follow_focus(true);
        let t = rig.tick(100, p(1000, 500), [focus_moved(300, 900, 80, 24)]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        let t = rig.tick(100, p(1000, 500), [no_word()]);
        assert!(approx(t, (340.0, 912.0)), "{t:?}");
    }

    #[test]
    fn fresh_held_caret_takes_the_view_when_reading_ends() {
        let mut rig = on_a_word();
        rig.tick(100, p(1000, 500), [caret(300, 900)]);
        // The newest one counts.
        rig.tick(100, p(1000, 500), [caret(300, 920)]);
        let t = rig.tick(400, p(1000, 500), [no_word()]);
        assert!(approx(t, (300.0, 920.0)), "{t:?}");
        // The caret works as always from here on.
        let t = rig.tick(100, p(1000, 500), [caret(900, 920)]);
        assert!(approx(t, (900.0, 920.0)), "{t:?}");
    }

    #[test]
    fn old_held_caret_is_dropped_when_reading_ends() {
        let mut rig = on_a_word();
        rig.tick(100, p(1000, 500), [caret(300, 900)]);
        let t = rig.tick(501, p(1000, 500), [no_word()]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        assert!(rig.tracker.reading.is_none());
    }

    #[test]
    fn held_document_rect_is_dropped_when_reading_ends() {
        let mut rig = on_a_word();
        rig.tick(100, p(1000, 500), [focus(100, 100, 1800, 900)]);
        let t = rig.tick(100, p(1000, 500), [no_word()]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        // As a focus change too.
        let mut rig = on_a_word();
        rig.tracker.set_follow_focus(true);
        rig.tick(100, p(1000, 500), [focus_moved(1400, 400, 200, 200)]);
        let t = rig.tick(100, p(1000, 500), [no_word()]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        // Another control's rectangle is somewhere the user went.
        let mut rig = on_a_word();
        rig.tick(100, p(1000, 500), [focus(300, 890, 80, 20)]);
        let t = rig.tick(100, p(1000, 500), [no_word()]);
        assert!(approx(t, (340.0, 900.0)), "{t:?}");
    }

    #[test]
    fn held_caret_still_waits_for_the_pointer() {
        let mut rig = on_a_word();
        rig.tick(16, p(1100, 500), [caret(300, 900)]);
        let t = rig.tick(16, p(1100, 500), [no_word()]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)), "{t:?}");
    }

    #[test]
    fn caret_lost_while_reading_drops_the_held_caret() {
        let mut rig = on_a_word();
        rig.tick(100, p(1000, 500), [caret(300, 900), lost()]);
        let t = rig.tick(100, p(1000, 500), [no_word()]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
    }

    #[test]
    fn caret_is_held_while_the_mouse_has_the_view() {
        let mut rig = on_a_word();
        rig.tick(16, p(1100, 500), []);
        assert_eq!(rig.following(), Following::Pointer);
        // Still for long enough that a caret would take the view.
        let t = rig.tick(400, p(1100, 500), [caret(300, 900)]);
        assert_eq!(rig.following(), Following::Pointer);
        assert!(approx(t, (1100.0, 500.0)), "{t:?}");
    }

    #[test]
    fn caret_works_again_after_reading_for_without_a_word() {
        let mut rig = on_a_word();
        let ten = READING_FOR.as_millis() as u64;
        let t = rig.tick(ten, p(1000, 500), [caret(300, 900)]);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        // What was held is not released.
        let t = rig.tick(1, p(1000, 500), []);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        let t = rig.tick(1, p(1000, 500), [caret(300, 900)]);
        assert!(approx(t, (300.0, 900.0)), "{t:?}");
    }

    #[test]
    fn turning_follow_reading_off_gives_the_caret_back() {
        let mut rig = on_a_word();
        rig.tick(100, p(1000, 500), [caret(300, 900)]);
        rig.tracker.set_follow_reading(false);
        let t = rig.tick(16, p(1000, 500), []);
        assert!(approx(t, (1500.0, 500.0)), "{t:?}");
        let t = rig.tick(16, p(1000, 500), [caret(300, 900)]);
        assert!(approx(t, (300.0, 900.0)), "{t:?}");
    }

    #[test]
    fn without_reading_words_the_tracker_is_unchanged() {
        let mut on = following_reading();
        let mut off = Rig::new();
        for rig in [&mut on, &mut off] {
            rig.tracker.set_follow_focus(true);
        }
        let steps: Vec<(u64, ScreenPoint, Vec<CoreEvent>)> = vec![
            (300, p(1000, 500), vec![caret(1500, 500)]),
            (16, p(1000, 500), vec![caret(1560, 500)]),
            (16, p(1000, 500), vec![focus(100, 100, 1800, 900)]),
            (16, p(1000, 500), vec![lost()]),
            (16, p(1100, 500), vec![focus(1500, 480, 80, 24)]),
            (100, p(1100, 500), vec![]),
            (200, p(1100, 500), vec![no_word()]),
            (300, p(1100, 500), vec![focus_moved(300, 900, 80, 24)]),
            (16, p(1200, 500), vec![caret(700, 700)]),
            (300, p(1200, 500), vec![caret(700, 700), lost()]),
        ];
        for (i, (ms, pointer, events)) in steps.into_iter().enumerate() {
            let a = on.tick(ms, pointer, events.clone());
            let b = off.tick(ms, pointer, events);
            assert_eq!((a, on.following()), (b, off.following()), "step {i}");
        }
    }
}

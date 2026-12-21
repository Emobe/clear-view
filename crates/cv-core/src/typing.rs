//! Typing echo (roadmap 10.2a, ADR 0020). Pure logic with no Windows types:
//!
//! - The platform turns each raw key down into a [`KeyStroke`] (10.2b1).
//! - The focus thread runs the strokes through the [`TypingGate`], which is how the password rule
//!   is kept, and publishes what passes as `CoreEvent::KeyTyped` (10.2b1).
//! - The speech thread turns those events into `Kind::Typing` utterances with [`TypingEcho`]
//!   (10.2b2, words 10.3).
//!
//! No typed character is ever logged or formatted: `Debug` on [`StrokeKey`] and [`TypedKey`] (and
//! so on [`KeyStroke`], [`TypingGate`] and `CoreEvent::KeyTyped`) gives the kind of key only.
//!
//! [`HOLD`], [`BARRIER`], [`READING_MAX`] and [`NO_ECHO`] are starting values. A step may tune the
//! numbers with a measurement and add rows to the list; removing a rule needs a new ADR.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt;
use std::time::{Duration, Instant};

use crate::events::{AppId, CoreEvent};
use crate::focus::Password;
use crate::speech::{Kind, SpeechSettings, Utterance};
use crate::wording;

/// A stroke is held at least this long, so the focus event of a key typed just before it has time
/// to arrive (ADR 0020, rule 1).
pub const HOLD: Duration = Duration::from_millis(100);
/// After a key that can move focus, this long for its focus event before a read is forced.
pub const BARRIER: Duration = Duration::from_millis(500);
/// A reading older than this is read again before a stroke is let through.
pub const READING_MAX: Duration = Duration::from_secs(2);
/// The gate holds at most this many strokes; the oldest are dropped beyond it.
pub const HELD_MAX: usize = 64;
/// WinEvents kept until a reading covers them; the oldest are forgotten beyond it.
const EVENTS_MAX: usize = 64;

// ── Keys ─────────────────────────────────────────────────────────────────────────────────────

/// The eight navigation keys (ADR 0021). The numpad's with Num Lock off count as the same keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavKeyName {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

/// A navigation key with the Ctrl and Shift it was pressed with (ADR 0021). With Alt or the
/// Windows key it is a `Shortcut` instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavKey {
    pub key: NavKeyName,
    pub ctrl: bool,
    pub shift: bool,
}

/// What a caret move speaks: UI Automation's text unit of the same name (ADR 0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretUnit {
    Character,
    Word,
    Line,
}

impl CaretUnit {
    /// For logs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Word => "word",
            Self::Line => "line",
        }
    }
}

impl NavKey {
    pub fn new(key: NavKeyName) -> Self {
        Self { key, ctrl: false, shift: false }
    }

    /// What moving the caret with this key speaks (ADR 0021's table): `None` for nothing. Shift
    /// variants select, and selection speech is not in 10.4. Ctrl+Page Up and Ctrl+Page Down are
    /// not in the table (browsers switch tabs with them) and speak nothing.
    pub fn unit(self) -> Option<CaretUnit> {
        use NavKeyName::*;
        if self.shift {
            return None;
        }
        match (self.ctrl, self.key) {
            (false, Left | Right | Home | End) => Some(CaretUnit::Character),
            (false, Up | Down | PageUp | PageDown) => Some(CaretUnit::Line),
            (true, Left | Right) => Some(CaretUnit::Word),
            (true, Up | Down | Home | End) => Some(CaretUnit::Line),
            (true, PageUp | PageDown) => None,
        }
    }
}

/// One key down, as the platform translated it. Shift, Ctrl, Alt, the Windows key and the locking
/// keys pressed alone make no stroke.
#[derive(Clone, PartialEq, Eq)]
pub enum StrokeKey {
    /// What the layout typed (more than one character is allowed).
    Char(String),
    /// A dead key: the spacing accent the layout wrote for it, for example U+00B4.
    Dead(char),
    Backspace,
    Delete,
    Enter,
    Tab,
    Escape,
    /// Arrows, Home, End, Page Up, Page Down, alone or with Ctrl and Shift (ADR 0021).
    Navigation(NavKey),
    /// A key with the Windows key, Alt or Ctrl down (not AltGr), or an AltGr key that typed nothing.
    Shortcut,
    /// Function keys, Print Screen, Pause, the Application key.
    Other,
}

impl StrokeKey {
    /// Every key but a character, a dead key, Backspace and Delete can move focus, so later strokes
    /// wait for focus to settle (ADR 0020, the barrier).
    pub fn is_barrier(&self) -> bool {
        !matches!(self, Self::Char(_) | Self::Dead(_) | Self::Backspace | Self::Delete)
    }

    pub fn is_navigation(&self) -> bool {
        matches!(self, Self::Navigation(_))
    }

    fn typed(self) -> TypedKey {
        match self {
            Self::Char(s) => TypedKey::Char(s),
            Self::Dead(c) => TypedKey::Dead(c),
            Self::Backspace => TypedKey::Backspace,
            Self::Delete => TypedKey::Delete,
            Self::Enter => TypedKey::Enter,
            Self::Tab => TypedKey::Tab,
            Self::Escape => TypedKey::Escape,
            Self::Navigation(k) => TypedKey::Navigation(k),
            Self::Shortcut | Self::Other => TypedKey::Break,
        }
    }
}

/// Never the character.
impl fmt::Debug for StrokeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Char(_) => "Char",
            Self::Dead(_) => "Dead",
            Self::Backspace => "Backspace",
            Self::Delete => "Delete",
            Self::Enter => "Enter",
            Self::Tab => "Tab",
            Self::Escape => "Escape",
            Self::Navigation(_) => "Navigation",
            Self::Shortcut => "Shortcut",
            Self::Other => "Other",
        })
    }
}

/// A key down from the platform's keyboard source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyStroke {
    /// When the platform received it.
    pub at: Instant,
    /// The input's own time in milliseconds since boot (on Windows the `WM_INPUT` message time),
    /// on the same clock as the time passed to [`TypingGate::winevent`]. Wraps.
    pub time_ms: u32,
    pub key: StrokeKey,
}

/// A key that passed the gate, as `CoreEvent::KeyTyped` carries it.
#[derive(Clone, PartialEq, Eq)]
pub enum TypedKey {
    Char(String),
    Dead(char),
    Backspace,
    Delete,
    Enter,
    Tab,
    Escape,
    /// A navigation key: clears the word, and its caret move may be spoken (ADR 0021).
    Navigation(NavKey),
    /// A shortcut or another non-text key, or a run of dropped strokes: ends the word.
    Break,
}

impl TypedKey {
    /// The kind of key, for logs. Never the character.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Char(_) => "char",
            Self::Dead(_) => "dead key",
            Self::Backspace => "backspace",
            Self::Delete => "delete",
            Self::Enter => "enter",
            Self::Tab => "tab",
            Self::Escape => "escape",
            Self::Navigation(_) => "navigation",
            Self::Break => "break",
        }
    }
}

/// Never the character.
impl fmt::Debug for TypedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Char(_) => "Char",
            Self::Dead(_) => "Dead",
            Self::Backspace => "Backspace",
            Self::Delete => "Delete",
            Self::Enter => "Enter",
            Self::Tab => "Tab",
            Self::Escape => "Escape",
            Self::Navigation(_) => "Navigation",
            Self::Break => "Break",
        })
    }
}

// ── The no-echo list ─────────────────────────────────────────────────────────────────────────

/// One row of [`NO_ECHO`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoEcho {
    /// A program file name, matched without case.
    Program(&'static str),
    /// A foreground window class, matched without case.
    Class(&'static str),
}

/// Apps where every stroke counts as "can't tell", because a password typed there goes into a
/// control that says it is not one: terminals and consoles, and remote desktop and virtual machine
/// windows (ADR 0020). Focus echo there is unchanged. The names are to be confirmed in 10.2b1.
pub const NO_ECHO: &[NoEcho] = &[
    // Terminals and consoles.
    NoEcho::Program("WindowsTerminal.exe"),
    NoEcho::Program("OpenConsole.exe"),
    NoEcho::Program("conhost.exe"),
    NoEcho::Program("cmd.exe"),
    NoEcho::Program("powershell.exe"),
    NoEcho::Program("pwsh.exe"),
    NoEcho::Program("wsl.exe"),
    NoEcho::Program("ssh.exe"),
    NoEcho::Class("ConsoleWindowClass"),
    NoEcho::Class("CASCADIA_HOSTING_WINDOW_CLASS"),
    // Remote desktop and virtual machines.
    NoEcho::Program("mstsc.exe"),
    NoEcho::Program("msrdc.exe"),
    NoEcho::Class("TscShellContainerClass"),
    NoEcho::Program("vmconnect.exe"),
    NoEcho::Program("VirtualBoxVM.exe"),
    NoEcho::Program("vmware.exe"),
    NoEcho::Program("vmplayer.exe"),
    NoEcho::Program("wfica32.exe"),
    NoEcho::Program("CDViewer.exe"),
];

/// Whether typing echo is always off for this program and foreground window class.
pub fn no_echo(exe: &str, class: &str) -> bool {
    NO_ECHO.iter().any(|row| match row {
        NoEcho::Program(p) => p.eq_ignore_ascii_case(exe),
        NoEcho::Class(c) => !class.is_empty() && c.eq_ignore_ascii_case(class),
    })
}

// ── The gate ─────────────────────────────────────────────────────────────────────────────────

/// What one focus read found, as the gate needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct GateReading {
    /// The foreground program; `None` when the window has no program name.
    pub app: Option<AppId>,
    /// The foreground window's class, for [`NO_ECHO`]. Empty when unknown.
    pub class: String,
    /// The focused control's password flag; `None` when no source could read a control.
    pub password: Option<Password>,
}

/// What [`TypingGate::poll`] asks the focus thread to do.
#[derive(Debug, Default, PartialEq)]
pub struct GateStep {
    /// `CoreEvent::KeyTyped` events to publish, in order.
    pub publish: Vec<CoreEvent>,
    /// Read the focused control now, as on a focus event, and pass the reading to
    /// [`TypingGate::reading`]. A forced read always gives a reading, `None` control included.
    pub read: bool,
    /// Read the text at the caret (ADR 0021): the last navigation stroke let through in this poll
    /// whose key speaks a unit, while caret reads are on. A read gives the caret where it is now,
    /// so earlier strokes in the same poll would speak the same place.
    pub caret: Option<CaretRead>,
}

/// A caret text read the gate asks for (ADR 0021). The read checks the element's own password
/// flag, type and process again before anything is published.
#[derive(Debug, Clone, PartialEq)]
pub struct CaretRead {
    /// When the navigation key was received.
    pub at: Instant,
    /// The app the stroke was let through for.
    pub app: AppId,
    pub unit: CaretUnit,
}

#[derive(Debug, Clone, Copy)]
struct WinEvent {
    at: Instant,
    time_ms: u32,
}

#[derive(Debug)]
struct Latest {
    started: Instant,
    /// The app to publish in when the reading lets strokes through; `None` drops them.
    echo_in: Option<AppId>,
}

#[derive(Debug, Clone, Copy)]
struct Barrier {
    at: Instant,
    time_ms: u32,
}

impl Barrier {
    /// Whether a read that started at `started` clears it: a focus event stamped at or after the
    /// key arrived before the read started, or the read started `BARRIER` after the key. Both get
    /// easier the older the key, so a read that clears a barrier clears every earlier one too.
    fn cleared_by(&self, started: Instant, events: &VecDeque<WinEvent>) -> bool {
        events.iter().any(|e| e.at < started && at_or_after(e.time_ms, self.time_ms))
            || started >= self.at + BARRIER
    }
}

/// A stroke waiting in the gate.
#[derive(Debug)]
struct Held {
    stroke: KeyStroke,
    /// The newest barrier open when it arrived that can hold it (rule 3): opened by any key, or
    /// for a navigation stroke by a key other than navigation. Cleared by a reading. Every earlier
    /// barrier clears with it, so waiting for this one is waiting for all of them (B-001).
    behind: Option<Barrier>,
}

/// The password gate for typing echo (ADR 0020), run on the focus thread. Every input takes its
/// time from the caller. The thread:
///
/// - passes every stroke to [`stroke`](Self::stroke), every foreground or focus WinEvent to
///   [`winevent`](Self::winevent) and every merged reading (before the focus filter drops any) to
///   [`reading`](Self::reading);
/// - pumps its queued WinEvents, then calls [`poll`](Self::poll) after each input and at
///   [`next_deadline`](Self::next_deadline), publishing what it returns;
/// - calls [`reset`](Self::reset) when typing echo is switched on or off and when its session is
///   reset.
///
/// A stroke is let through only when all of these hold, else it waits or is dropped:
///
/// 1. [`HOLD`] has passed since it was received.
/// 2. No WinEvent stamped at or after it has arrived since the newest reading started. If one has,
///    every held stroke is dropped: focus may have moved to a password field before the app
///    handled the key.
/// 3. No barrier opened by an earlier stroke is open. A navigation stroke is held only by a
///    barrier that a key other than a navigation key opened (ADR 0021).
/// 4. The newest reading started after the newest WinEvent and is younger than [`READING_MAX`].
///    With no reading, or a stale one, a read is forced.
/// 5. That reading has a control whose password flag is `No`, in an app not on [`NO_ECHO`].
/// 6. The foreground window is not ours.
///
/// A dropped stroke is gone: it is not counted or kept. A run of dropped strokes is followed by one
/// `Break`, published just before the next stroke that passes.
#[derive(Debug, Default)]
pub struct TypingGate {
    held: VecDeque<Held>,
    /// WinEvents received since the newest reading started.
    events: VecDeque<WinEvent>,
    newest_event: Option<Instant>,
    reading: Option<Latest>,
    /// The newest open barrier: a stroke that arrives now, but a navigation stroke, waits for it.
    barrier: Option<Barrier>,
    /// The newest open barrier opened by a key other than a navigation key: a navigation stroke
    /// that arrives now waits for it (ADR 0021). A navigation stroke's own caret read checks the
    /// password flag of the element it reads, so a barrier opened by navigation does not hold the
    /// next one.
    hard: Option<Barrier>,
    /// Whether a navigation stroke that passes asks for a caret read (`tts_caret_echo`).
    caret_reads: bool,
    /// A forced read was asked for at this time and its reading has not arrived.
    forced: Option<Instant>,
    /// Strokes were dropped since the last one that passed.
    dropped: bool,
    /// Strokes were dropped since [`take_any_dropped`](TypingGate::take_any_dropped) last asked.
    /// Yes or no only: how many is never kept (ADR 0020).
    any_dropped: bool,
}

/// Whether message time `a` is at or after `b`, across the wrap.
fn at_or_after(a: u32, b: u32) -> bool {
    a.wrapping_sub(b) as i32 >= 0
}

impl TypingGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets everything held and seen. Keeps whether caret reads are on.
    pub fn reset(&mut self) {
        let caret_reads = self.caret_reads;
        *self = Self::default();
        self.caret_reads = caret_reads;
    }

    /// Whether navigation strokes that pass ask for a caret read (ADR 0021: while
    /// `tts_caret_echo` is on). Off at first. With it off they still pass, to clear the word.
    pub fn set_caret_reads(&mut self, on: bool) {
        self.caret_reads = on;
    }

    /// Whether any stroke was dropped since the last call, for a log line that says so without a
    /// number (a count of dropped keys would give a password's length).
    pub fn take_any_dropped(&mut self) -> bool {
        std::mem::take(&mut self.any_dropped)
    }

    fn mark_dropped(&mut self) {
        self.dropped = true;
        self.any_dropped = true;
    }

    /// A key down. A key that can move focus opens a barrier for the strokes after it.
    pub fn stroke(&mut self, stroke: KeyStroke) {
        // Taken before this stroke's own barrier: a stroke never waits for itself.
        let behind = if stroke.key.is_navigation() { self.hard } else { self.barrier };
        if stroke.key.is_barrier() {
            let b = Barrier { at: stroke.at, time_ms: stroke.time_ms };
            self.barrier = Some(b);
            if !stroke.key.is_navigation() {
                self.hard = Some(b);
            }
        }
        if self.held.len() == HELD_MAX {
            self.held.pop_front();
            self.mark_dropped();
        }
        self.held.push_back(Held { stroke, behind });
    }

    /// A foreground or focus WinEvent: `at` when the thread received it, `time_ms` its own time
    /// (on Windows `dwmsEventTime`).
    pub fn winevent(&mut self, at: Instant, time_ms: u32) {
        if self.events.len() == EVENTS_MAX {
            self.events.pop_front();
        }
        self.events.push_back(WinEvent { at, time_ms });
        self.newest_event = Some(self.newest_event.map_or(at, |n| n.max(at)));
    }

    /// A reading of the focused control, from a read that started at `started`.
    pub fn reading(&mut self, started: Instant, reading: GateReading) {
        if self.reading.as_ref().is_some_and(|r| r.started > started) {
            return;
        }
        // Focus moved after the barrier key and this read saw where to, or no focus event came and
        // this read was made after the barrier's time ran out.
        let events = &self.events;
        let clear = |b: &mut Option<Barrier>| {
            if b.is_some_and(|b| b.cleared_by(started, events)) {
                *b = None;
            }
        };
        clear(&mut self.barrier);
        clear(&mut self.hard);
        for h in &mut self.held {
            clear(&mut h.behind);
        }
        if self.forced.is_some_and(|f| started >= f) {
            self.forced = None;
        }
        self.events.retain(|e| e.at >= started);
        let echo_in = match (reading.app, reading.password) {
            (Some(app), Some(Password::No)) if !no_echo(&app.exe, &reading.class) => Some(app),
            _ => None,
        };
        self.reading = Some(Latest { started, echo_in });
    }

    /// Lets through or drops what can be decided at `now`. `foreground_is_ours` is checked by the
    /// thread just before the call.
    pub fn poll(&mut self, now: Instant, foreground_is_ours: bool) -> GateStep {
        let mut step = GateStep::default();
        while let Some(front) = self.held.front() {
            let (at, time_ms, behind) = (front.stroke.at, front.stroke.time_ms, front.behind);
            if now < at + HOLD {
                break;
            }
            if self.events.iter().any(|e| at_or_after(e.time_ms, time_ms)) {
                self.held.clear();
                self.mark_dropped();
                break;
            }
            if let Some(b) = behind {
                let focus_event = self.events.iter().any(|e| at_or_after(e.time_ms, b.time_ms));
                if !focus_event && now >= b.at + BARRIER {
                    self.force_read(now, &mut step);
                }
                break;
            }
            let fresh = match &self.reading {
                // A newer WinEvent: the focus filter's read of it is coming.
                Some(r) if self.newest_event.is_some_and(|e| e >= r.started) => break,
                Some(r) => now.saturating_duration_since(r.started) < READING_MAX,
                None => false,
            };
            if !fresh {
                self.force_read(now, &mut step);
                break;
            }
            let Some(Held { stroke, .. }) = self.held.pop_front() else { break };
            match self.reading.as_ref().and_then(|r| r.echo_in.clone()) {
                Some(app) if !foreground_is_ours => {
                    let key = stroke.key.typed();
                    if std::mem::take(&mut self.dropped) {
                        step.publish.push(CoreEvent::KeyTyped {
                            at: stroke.at,
                            app: app.clone(),
                            key: TypedKey::Break,
                        });
                        if key == TypedKey::Break {
                            continue;
                        }
                    }
                    if let TypedKey::Navigation(nav) = &key
                        && self.caret_reads
                        && let Some(unit) = nav.unit()
                    {
                        step.caret = Some(CaretRead { at: stroke.at, app: app.clone(), unit });
                    }
                    step.publish.push(CoreEvent::KeyTyped { at: stroke.at, app, key });
                }
                _ => self.mark_dropped(),
            }
        }
        step
    }

    /// When [`poll`](Self::poll) next needs calling with no new input, if ever.
    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let front = self.held.front()?;
        let hold = front.stroke.at + HOLD;
        if hold > now {
            return Some(hold);
        }
        let b = front.behind?;
        let focus_event = self.events.iter().any(|e| at_or_after(e.time_ms, b.time_ms));
        let deadline = b.at + BARRIER;
        (self.forced.is_none() && !focus_event && deadline > now).then_some(deadline)
    }

    fn force_read(&mut self, now: Instant, step: &mut GateStep) {
        if self.forced.is_none() {
            self.forced = Some(now);
            step.read = true;
        }
    }
}

// ── What gets spoken ─────────────────────────────────────────────────────────────────────────

/// Which typing echo is on (ADR 0020, ZoomText's four modes). Saved as `tts_typing_echo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TypingEchoMode {
    Off,
    /// Each typed character. A placeholder default until the tester's own use is known (8.3).
    #[default]
    Characters,
    /// Each finished word (10.3).
    Words,
    /// Characters, and each finished word in place of the key that ended it (10.3).
    Both,
}

impl TypingEchoMode {
    pub const ALL: [TypingEchoMode; 4] = [Self::Off, Self::Characters, Self::Words, Self::Both];

    /// The panel's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Characters => "Characters",
            Self::Words => "Words",
            Self::Both => "Characters and words",
        }
    }

    /// The mode after this one, for the Ctrl+Alt+Shift+K cycle: Off, Characters, Words, Both, Off.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Characters,
            Self::Characters => Self::Words,
            Self::Words => Self::Both,
            Self::Both => Self::Off,
        }
    }
}

/// A caret move with no typed key received up to this long before it clears the word (ADR 0020):
/// the caret was moved by the mouse or by the app, not by typing.
pub const CARET_KEY_WINDOW: Duration = Duration::from_millis(150);
/// How many recent key times are kept for the caret rule. Far more than can be typed in
/// [`CARET_KEY_WINDOW`].
const RECENT_KEYS: usize = 16;
/// How many caret moves can wait for their check. Beyond that the word is cleared.
const CARETS_MAX: usize = 8;

/// What one typed key does, before the mode picks what is said.
#[derive(Default)]
struct Part {
    /// What Characters mode says.
    spoken: Option<String>,
    /// The word this key finished, if any.
    word: Option<String>,
}

impl Part {
    fn spoken(text: String) -> Self {
        Self { spoken: Some(text), word: None }
    }

    fn say(self, mode: TypingEchoMode) -> Option<String> {
        match mode {
            TypingEchoMode::Off => None,
            TypingEchoMode::Characters => self.spoken,
            TypingEchoMode::Words => self.word,
            TypingEchoMode::Both => self.word.or(self.spoken),
        }
    }
}

/// Turns `KeyTyped` events into `Kind::Typing` utterances, one per key, so each cuts off the last
/// (ADR 0013). The speech thread keeps one next to `FocusMemory` and passes it every event.
///
/// - Characters: a character is spoken as typed; space and punctuation by name
///   (`wording::character_name`). A capital is spoken as the letter alone.
/// - A dead key says nothing until the next key: a character it composes with is spoken composed,
///   a space gives the accent alone, anything else is spoken as both, in order, as Windows types
///   them. Another key drops it.
/// - Backspace names the character it removed from the current word, else says "backspace".
///   Delete says "delete", Enter "enter". Tab, Escape, navigation keys and breaks say nothing.
///   In Words mode Backspace and Delete say nothing (Backspace still edits the word).
/// - The word is letters and digits; an apostrophe after a letter stays in it ("don't"). Space,
///   Enter, Tab and any other character finish it: Words says the word, Both says it in place of
///   the finishing key's name. Escape, navigation keys, breaks and a focus change clear it unsaid.
/// - A `CaretMoved` clears the word unless a typed key was received up to [`CARET_KEY_WINDOW`]
///   before it. The check is made just before the first key received after the caret move: the
///   gate passes keys in order and holds each at least [`HOLD`], so by then every key that could
///   have moved the caret has arrived, and the check comes at least `HOLD` after the move.
#[derive(Default)]
pub struct TypingEcho {
    /// The word being typed. Never logged.
    word: String,
    dead: Option<char>,
    /// When the last few typed keys were received.
    recent: VecDeque<Instant>,
    /// Caret moves not yet checked, and whether a key received before them explains them.
    carets: Vec<(Instant, bool)>,
}

/// Never the word or the dead key.
impl fmt::Debug for TypingEcho {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TypingEcho")
    }
}

/// Whether a key received at `key` can have moved the caret reported at `caret`.
fn explains(key: Instant, caret: Instant) -> bool {
    key <= caret && caret.duration_since(key) <= CARET_KEY_WINDOW
}

impl TypingEcho {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets the word, any dead key and the caret checks, for when speech or echo is turned off.
    pub fn clear(&mut self) {
        self.word.clear();
        self.dead = None;
        self.recent.clear();
        self.carets.clear();
    }

    /// What `event` says. Pass every event: a focus change or a caret move can clear the word.
    pub fn utterances(
        &mut self,
        event: &CoreEvent,
        mode: TypingEchoMode,
        settings: &SpeechSettings,
    ) -> Vec<Utterance> {
        let (at, key) = match event {
            CoreEvent::KeyTyped { at, key, .. } => (*at, key),
            CoreEvent::FocusChanged { .. } => {
                self.clear();
                return Vec::new();
            }
            CoreEvent::CaretMoved { at, .. } => {
                self.caret_moved(*at);
                return Vec::new();
            }
            _ => return Vec::new(),
        };
        if !settings.enabled || mode == TypingEchoMode::Off {
            self.clear();
            return Vec::new();
        }
        self.check_carets(at);
        match self.key(key, mode) {
            Some(text) => vec![Utterance::new(Kind::Typing, text)],
            None => Vec::new(),
        }
    }

    fn caret_moved(&mut self, at: Instant) {
        if self.carets.len() >= CARETS_MAX {
            self.word.clear();
            self.carets.clear();
            return;
        }
        let explained = self.recent.iter().any(|&key| explains(key, at));
        self.carets.push((at, explained));
    }

    /// Runs the check of every caret move received before the key at `at`, then notes the key.
    fn check_carets(&mut self, at: Instant) {
        let mut clear = false;
        self.carets.retain_mut(|(caret, explained)| {
            if *caret < at {
                clear |= !*explained;
                false
            } else {
                *explained |= explains(at, *caret);
                true
            }
        });
        if clear {
            self.word.clear();
        }
        if self.recent.len() >= RECENT_KEYS {
            self.recent.pop_front();
        }
        self.recent.push_back(at);
    }

    /// Updates the word and dead key, and returns what `mode` says for `key`.
    fn key(&mut self, key: &TypedKey, mode: TypingEchoMode) -> Option<String> {
        let dead = self.dead.take();
        match key {
            TypedKey::Char(s) => match dead {
                None => self.typed(s).say(mode),
                Some(d) if s == " " => self.typed(&d.to_string()).say(mode),
                Some(d) => match compose(d, s) {
                    Some(c) => self.typed(&c.to_string()).say(mode),
                    None => {
                        let accent = self.typed(&d.to_string()).say(mode);
                        let base = self.typed(s).say(mode);
                        match (accent, base) {
                            (Some(a), Some(b)) => Some(format!("{a}, {b}")),
                            (a, b) => a.or(b),
                        }
                    }
                },
            },
            TypedKey::Dead(d) => {
                self.dead = Some(*d);
                dead.and_then(|previous| self.typed(&previous.to_string()).say(mode))
            }
            TypedKey::Backspace => {
                let removed = dead.is_none().then(|| self.word.pop()).flatten();
                let text = removed.map_or_else(|| wording::BACKSPACE.to_string(), spoken_char);
                (mode != TypingEchoMode::Words).then_some(text)
            }
            TypedKey::Delete => (mode != TypingEchoMode::Words).then(|| wording::DELETE.to_string()),
            TypedKey::Enter => {
                Part { spoken: Some(wording::ENTER.to_string()), word: self.finish() }.say(mode)
            }
            TypedKey::Tab => Part { spoken: None, word: self.finish() }.say(mode),
            TypedKey::Escape | TypedKey::Navigation(_) | TypedKey::Break => {
                self.word.clear();
                None
            }
        }
    }

    /// Ends the word and returns it, without trailing apostrophes, if it holds anything.
    fn finish(&mut self) -> Option<String> {
        let word = std::mem::take(&mut self.word);
        let word = word.trim_end_matches(is_apostrophe);
        (!word.is_empty()).then(|| word.to_string())
    }

    /// Adds typed text to the word, or ends the word, and says how it is spoken.
    fn typed(&mut self, s: &str) -> Part {
        let mut chars = s.chars();
        let single = match (chars.next(), chars.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        };
        let spoken = single.map_or_else(|| s.to_string(), spoken_char);
        let in_word = !s.is_empty() && s.chars().all(char::is_alphanumeric);
        let apostrophe_in_word = single.is_some_and(is_apostrophe)
            && self.word.chars().last().is_some_and(char::is_alphanumeric);
        if in_word || apostrophe_in_word {
            self.word.push_str(s);
            Part::spoken(spoken)
        } else {
            Part { spoken: Some(spoken), word: self.finish() }
        }
    }
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}')
}

fn spoken_char(c: char) -> String {
    wording::character_name(c).map_or_else(|| c.to_string(), str::to_string)
}

/// The character a dead key `accent` and `base` compose to, for the common accents over vowels,
/// c, n and y. The plain ASCII accents compose as US International does (`'` then c is ç); the
/// spacing accents as Unicode does (´ then c is ć).
fn compose(accent: char, base: &str) -> Option<char> {
    let mut chars = base.chars();
    let (Some(base), None) = (chars.next(), chars.next()) else { return None };
    let (from, to) = match accent {
        '\'' | '\u{B4}' if base.eq_ignore_ascii_case(&'c') => {
            return Some(match (accent, base) {
                ('\'', 'c') => 'ç',
                ('\'', _) => 'Ç',
                (_, 'c') => 'ć',
                _ => 'Ć',
            });
        }
        '\'' | '\u{B4}' => ("aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
        '`' => ("aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        '^' | '\u{2C6}' => ("aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        '~' | '\u{2DC}' => ("anoANO", "ãñõÃÑÕ"),
        '"' | '\u{A8}' => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        _ => return None,
    };
    from.chars().position(|c| c == base).and_then(|i| to.chars().nth(i))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focus::WindowInfo;
    use std::sync::LazyLock;

    static BASE: LazyLock<Instant> = LazyLock::new(Instant::now);
    /// Message time at `t(0)`.
    const BOOT: u32 = 5_000;

    fn t(ms: u64) -> Instant {
        *BASE + Duration::from_millis(ms)
    }

    fn notepad() -> AppId {
        AppId { pid: 7, exe: "notepad.exe".into() }
    }

    fn stroke_at(ms: u64, time_ms: u32, key: StrokeKey) -> KeyStroke {
        KeyStroke { at: t(ms), time_ms, key }
    }

    fn stroke(ms: u64, key: StrokeKey) -> KeyStroke {
        stroke_at(ms, BOOT + ms as u32, key)
    }

    fn ch(s: &str) -> StrokeKey {
        StrokeKey::Char(s.into())
    }

    fn reading(password: Option<Password>) -> GateReading {
        GateReading { app: Some(notepad()), class: "Notepad".into(), password }
    }

    fn text() -> GateReading {
        reading(Some(Password::No))
    }

    /// A gate with a fresh text-field reading started at `t(0)`.
    fn gate() -> TypingGate {
        let mut g = TypingGate::new();
        g.reading(t(0), text());
        g
    }

    fn keys(step: &GateStep) -> Vec<TypedKey> {
        step.publish
            .iter()
            .map(|e| match e {
                CoreEvent::KeyTyped { key, .. } => key.clone(),
                other => panic!("not a key: {other:?}"),
            })
            .collect()
    }

    fn typed(s: &str) -> TypedKey {
        TypedKey::Char(s.into())
    }

    fn down() -> NavKey {
        NavKey::new(NavKeyName::Down)
    }

    // ── The gate ──

    #[test]
    fn a_stroke_in_a_text_field_passes_after_the_hold() {
        let mut g = gate();
        g.stroke(stroke(10, ch("a")));
        assert_eq!(g.poll(t(50), false), GateStep::default());
        let step = g.poll(t(110), false);
        assert_eq!(keys(&step), [typed("a")]);
        assert!(!step.read);
        match &step.publish[0] {
            CoreEvent::KeyTyped { at, app, .. } => {
                assert_eq!(*at, t(10));
                assert_eq!(*app, notepad());
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn strokes_pass_in_order() {
        let mut g = gate();
        for (i, s) in ["c", "a", "t"].into_iter().enumerate() {
            g.stroke(stroke(10 + i as u64, ch(s)));
        }
        g.stroke(stroke(13, StrokeKey::Backspace));
        assert_eq!(keys(&g.poll(t(200), false)), [typed("c"), typed("a"), typed("t"), TypedKey::Backspace]);
    }

    #[test]
    fn a_password_field_passes_nothing() {
        let mut g = TypingGate::new();
        g.reading(t(0), reading(Some(Password::Yes)));
        g.stroke(stroke(10, ch("s")));
        g.stroke(stroke(20, StrokeKey::Backspace));
        assert!(g.poll(t(200), false).publish.is_empty());
    }

    #[test]
    fn whether_anything_was_dropped_is_a_yes_or_no_that_is_taken_once() {
        let mut g = gate();
        g.stroke(stroke(10, ch("a")));
        g.poll(t(200), false);
        assert!(!g.take_any_dropped(), "a stroke that passed is no drop");

        g.reading(t(300), reading(Some(Password::Yes)));
        g.stroke(stroke(310, ch("s")));
        g.stroke(stroke(320, ch("t")));
        g.poll(t(500), false);
        assert!(g.take_any_dropped());
        assert!(!g.take_any_dropped(), "taken");
    }

    #[test]
    fn a_field_that_cant_be_told_passes_nothing() {
        let mut g = TypingGate::new();
        g.reading(t(0), reading(Some(Password::CantTell)));
        g.stroke(stroke(10, ch("s")));
        assert!(g.poll(t(200), false).publish.is_empty());
    }

    #[test]
    fn no_control_or_no_program_passes_nothing() {
        let mut g = TypingGate::new();
        g.reading(t(0), reading(None));
        g.stroke(stroke(10, ch("s")));
        assert!(g.poll(t(200), false).publish.is_empty());

        let mut g = TypingGate::new();
        g.reading(t(0), GateReading { app: None, class: String::new(), password: Some(Password::No) });
        g.stroke(stroke(10, ch("s")));
        assert!(g.poll(t(200), false).publish.is_empty());
    }

    #[test]
    fn a_terminal_passes_nothing_by_program_or_by_class() {
        let terminal = AppId { pid: 9, exe: "WindowsTerminal.exe".into() };
        let mut g = TypingGate::new();
        g.reading(t(0), GateReading { app: Some(terminal), class: String::new(), password: Some(Password::No) });
        g.stroke(stroke(10, ch("s")));
        assert!(g.poll(t(200), false).publish.is_empty());

        let shell = AppId { pid: 9, exe: "bash.exe".into() };
        let mut g = TypingGate::new();
        g.reading(
            t(0),
            GateReading { app: Some(shell), class: "ConsoleWindowClass".into(), password: Some(Password::No) },
        );
        g.stroke(stroke(10, ch("s")));
        assert!(g.poll(t(200), false).publish.is_empty());
    }

    #[test]
    fn the_no_echo_list_ignores_case_and_an_empty_class() {
        assert!(no_echo("windowsterminal.EXE", ""));
        assert!(no_echo("MSTSC.exe", ""));
        assert!(no_echo("x.exe", "consolewindowclass"));
        assert!(!no_echo("notepad.exe", "Notepad"));
        assert!(!no_echo("notepad.exe", ""));
    }

    #[test]
    fn our_own_foreground_passes_nothing() {
        let mut g = gate();
        g.stroke(stroke(10, ch("s")));
        assert!(g.poll(t(200), true).publish.is_empty());
    }

    #[test]
    fn with_no_reading_a_read_is_forced_once_and_its_reading_decides() {
        let mut g = TypingGate::new();
        g.stroke(stroke(10, ch("a")));
        let step = g.poll(t(110), false);
        assert!(step.read);
        assert!(step.publish.is_empty());
        assert!(!g.poll(t(150), false).read, "asked once");
        g.reading(t(120), text());
        assert_eq!(keys(&g.poll(t(160), false)), [typed("a")]);
    }

    #[test]
    fn a_reading_older_than_reading_max_is_read_again() {
        let mut g = gate();
        let late = READING_MAX.as_millis() as u64 + 10;
        g.stroke(stroke(late, ch("a")));
        let step = g.poll(t(late + 100), false);
        assert!(step.read);
        assert!(step.publish.is_empty());
        // The field turned into a password field without a focus event.
        g.reading(t(late + 105), reading(Some(Password::Yes)));
        assert!(g.poll(t(late + 150), false).publish.is_empty());
    }

    #[test]
    fn a_newer_focus_event_waits_for_its_read_without_forcing_one() {
        let mut g = gate();
        g.winevent(t(5), BOOT + 5);
        g.stroke(stroke(10, ch("a")));
        let step = g.poll(t(110), false);
        assert!(!step.read);
        assert!(step.publish.is_empty());
        g.reading(t(60), text());
        assert_eq!(keys(&g.poll(t(115), false)), [typed("a")]);
    }

    #[test]
    fn tab_then_a_letter_whose_focus_event_comes_after_the_hold_is_judged_by_the_new_field() {
        let mut g = gate();
        g.stroke(stroke(10, StrokeKey::Tab));
        g.stroke(stroke(20, ch("p")));
        // The Tab itself passes; the letter waits behind the barrier.
        assert_eq!(keys(&g.poll(t(130), false)), [TypedKey::Tab]);
        // The focus event for the Tab is delivered late; its read finds a password field.
        g.winevent(t(300), BOOT + 15);
        assert!(g.poll(t(305), false).publish.is_empty());
        g.reading(t(360), reading(Some(Password::Yes)));
        assert!(g.poll(t(400), false).publish.is_empty());
        // Typing on in the password field passes nothing either.
        g.stroke(stroke(410, ch("w")));
        assert!(g.poll(t(600), false).publish.is_empty());
    }

    #[test]
    fn a_focus_event_stamped_after_a_held_stroke_drops_every_held_stroke() {
        let mut g = gate();
        g.stroke(stroke(10, ch("a")));
        g.stroke(stroke(20, ch("b")));
        // Focus moved after the keys were typed, and no read has seen where to yet.
        g.winevent(t(80), BOOT + 30);
        assert!(g.poll(t(120), false).publish.is_empty());
        // The new field is a text field, but the dropped keys are gone.
        g.reading(t(140), text());
        assert!(g.poll(t(200), false).publish.is_empty());
        g.stroke(stroke(210, ch("c")));
        assert_eq!(keys(&g.poll(t(320), false)), [TypedKey::Break, typed("c")]);
    }

    #[test]
    fn the_barrier_forces_a_read_when_no_focus_event_comes() {
        let mut g = gate();
        g.stroke(stroke(10, StrokeKey::Enter));
        g.stroke(stroke(20, ch("a")));
        assert_eq!(keys(&g.poll(t(130), false)), [TypedKey::Enter]);
        assert_eq!(g.next_deadline(t(130)), Some(t(10) + BARRIER));
        assert!(!g.poll(t(400), false).read);
        let step = g.poll(t(510), false);
        assert!(step.read);
        assert!(step.publish.is_empty());
        assert_eq!(g.next_deadline(t(510)), None);
        g.reading(t(512), text());
        assert_eq!(keys(&g.poll(t(560), false)), [typed("a")]);
    }

    #[test]
    fn the_barrier_clears_on_a_read_after_its_focus_event() {
        let mut g = gate();
        g.stroke(stroke(10, StrokeKey::Tab));
        g.stroke(stroke(20, ch("a")));
        g.winevent(t(30), BOOT + 12);
        // The event is stamped after the Tab but before the letter: the letter waits, not dropped.
        g.reading(t(90), text());
        assert_eq!(keys(&g.poll(t(130), false)), [TypedKey::Tab, typed("a")]);
    }

    #[test]
    fn a_focus_event_before_the_barrier_key_does_not_clear_it() {
        let mut g = gate();
        g.winevent(t(5), BOOT + 5);
        g.stroke(stroke(10, StrokeKey::Tab));
        g.stroke(stroke(20, ch("a")));
        g.reading(t(15), text());
        assert_eq!(keys(&g.poll(t(130), false)), [TypedKey::Tab]);
    }

    #[test]
    fn a_later_barrier_does_not_free_a_stroke_behind_an_earlier_one() {
        // B-001's repro: Down's barrier must not replace Enter's for the letter between them.
        let mut g = caret_gate();
        g.stroke(stroke(10, StrokeKey::Enter));
        g.stroke(stroke(20, ch("a")));
        g.stroke(stroke(30, nav_stroke(30, NavKeyName::Down)));
        assert_eq!(keys(&g.poll(t(140), false)), [TypedKey::Enter]);
        assert_eq!(g.next_deadline(t(140)), Some(t(10) + BARRIER));
        let step = g.poll(t(510), false);
        assert!(step.read);
        assert!(step.publish.is_empty());
        g.reading(t(512), text());
        let step = g.poll(t(520), false);
        assert_eq!(keys(&step), [typed("a"), TypedKey::Navigation(down())]);
        assert_eq!(step.caret, line_read(30));
    }

    #[test]
    fn tab_letter_tab_holds_the_letter() {
        let mut g = gate();
        g.stroke(stroke(10, StrokeKey::Tab));
        g.stroke(stroke(20, ch("a")));
        g.stroke(stroke(30, StrokeKey::Tab));
        assert_eq!(keys(&g.poll(t(140), false)), [TypedKey::Tab]);
        assert_eq!(g.next_deadline(t(140)), Some(t(10) + BARRIER));
        // The first Tab's focus event and a read of a password field: nothing more passes.
        g.winevent(t(150), BOOT + 15);
        g.reading(t(160), reading(Some(Password::Yes)));
        assert!(g.poll(t(200), false).publish.is_empty());
    }

    #[test]
    fn each_stroke_waits_only_for_the_newest_barrier_before_it() {
        let mut g = gate();
        g.stroke(stroke(10, StrokeKey::Tab));
        g.stroke(stroke(20, ch("a")));
        g.stroke(stroke(30, StrokeKey::Tab));
        g.stroke(stroke(40, ch("b")));
        // The first Tab's focus event, stamped before the letter: it clears only that barrier.
        g.winevent(t(50), BOOT + 15);
        g.reading(t(60), text());
        assert_eq!(keys(&g.poll(t(150), false)), [TypedKey::Tab, typed("a"), TypedKey::Tab]);
        assert_eq!(g.next_deadline(t(150)), Some(t(30) + BARRIER));
        // The second Tab's focus event and its read let the last letter through.
        g.winevent(t(160), BOOT + 35);
        g.reading(t(170), text());
        assert_eq!(keys(&g.poll(t(180), false)), [typed("b")]);
    }

    #[test]
    fn a_shortcut_and_another_key_pass_as_a_break() {
        let mut g = gate();
        g.stroke(stroke(10, StrokeKey::Shortcut));
        assert_eq!(keys(&g.poll(t(130), false)), [TypedKey::Break]);
        g.stroke(stroke(600, StrokeKey::Other));
        // The Shortcut's barrier is still open (no read since): a forced read first (B-001).
        let step = g.poll(t(700), false);
        assert!(step.read);
        assert!(step.publish.is_empty());
        g.reading(t(702), text());
        assert_eq!(keys(&g.poll(t(710), false)), [TypedKey::Break]);
    }

    #[test]
    fn a_run_of_dropped_strokes_gives_one_break() {
        let mut g = TypingGate::new();
        g.reading(t(0), reading(Some(Password::Yes)));
        for i in 0..5 {
            g.stroke(stroke(10 + i, ch("x")));
        }
        assert!(g.poll(t(200), false).publish.is_empty());
        g.stroke(stroke(210, StrokeKey::Tab));
        g.winevent(t(220), BOOT + 215);
        g.reading(t(230), text());
        g.stroke(stroke(240, ch("a")));
        g.stroke(stroke(250, ch("b")));
        // One Break for the five, then the Tab (its focus event was read) and the letters.
        let got = keys(&g.poll(t(400), false));
        assert_eq!(got, [TypedKey::Break, TypedKey::Tab, typed("a"), typed("b")]);
    }

    #[test]
    fn a_dropped_run_then_a_break_gives_one_break() {
        let mut g = TypingGate::new();
        g.reading(t(0), reading(Some(Password::Yes)));
        g.stroke(stroke(10, ch("x")));
        assert!(g.poll(t(200), false).publish.is_empty());
        g.reading(t(210), text());
        g.stroke(stroke(220, StrokeKey::Shortcut));
        assert_eq!(keys(&g.poll(t(400), false)), [TypedKey::Break]);
    }

    #[test]
    fn the_gate_holds_at_most_held_max_and_says_one_break_for_the_overflow() {
        let mut g = gate();
        for i in 0..=HELD_MAX as u64 {
            g.stroke(stroke(10 + i, ch("a")));
        }
        let got = keys(&g.poll(t(1000), false));
        assert_eq!(got.len(), HELD_MAX + 1);
        assert_eq!(got[0], TypedKey::Break);
        assert!(got[1..].iter().all(|k| *k == typed("a")));
    }

    #[test]
    fn reset_forgets_held_strokes_and_the_reading() {
        let mut g = gate();
        g.stroke(stroke(10, ch("a")));
        g.reset();
        let step = g.poll(t(200), false);
        assert_eq!(step, GateStep::default());
        g.stroke(stroke(210, ch("b")));
        assert!(g.poll(t(400), false).read, "no reading after a reset");
    }

    #[test]
    fn message_times_compare_across_the_wrap() {
        assert!(at_or_after(2, u32::MAX - 5));
        assert!(!at_or_after(u32::MAX - 5, 2));
        assert!(at_or_after(7, 7));

        let mut g = gate();
        g.stroke(stroke_at(10, u32::MAX - 5, ch("a")));
        g.winevent(t(50), 2);
        assert!(g.poll(t(200), false).publish.is_empty());
    }

    #[test]
    fn next_deadline_is_the_hold_then_nothing_while_waiting_for_input() {
        let mut g = TypingGate::new();
        assert_eq!(g.next_deadline(t(0)), None);
        g.stroke(stroke(10, ch("a")));
        assert_eq!(g.next_deadline(t(20)), Some(t(10) + HOLD));
        g.poll(t(110), false);
        assert_eq!(g.next_deadline(t(110)), None, "waiting for the forced read");
    }

    #[test]
    fn debug_never_shows_the_character() {
        let s = stroke(10, ch("ж"));
        assert!(!format!("{s:?}").contains('ж'));
        assert!(!format!("{:?}", StrokeKey::Dead('ж')).contains('ж'));
        assert!(!format!("{:?}", TypedKey::Char("ж".into())).contains('ж'));
        let mut g = gate();
        g.stroke(s);
        assert!(!format!("{g:?}").contains('ж'));
        let e = CoreEvent::KeyTyped { at: t(0), app: notepad(), key: TypedKey::Char("ж".into()) };
        assert!(!format!("{e:?}").contains('ж'));
        assert!(!e.describe().contains('ж'));
        assert_eq!(e.describe(), "typed char in notepad.exe");
    }

    #[test]
    fn only_text_keys_are_not_barriers() {
        for k in [ch("a"), StrokeKey::Dead('´'), StrokeKey::Backspace, StrokeKey::Delete] {
            assert!(!k.is_barrier(), "{k:?}");
        }
        for k in [
            StrokeKey::Enter,
            StrokeKey::Tab,
            StrokeKey::Escape,
            StrokeKey::Navigation(down()),
            StrokeKey::Shortcut,
            StrokeKey::Other,
        ] {
            assert!(k.is_barrier(), "{k:?}");
        }
    }

    // ── Navigation strokes and caret reads (ADR 0021) ──

    fn nav_stroke(ms: u64, key: NavKeyName) -> StrokeKey {
        let _ = ms;
        StrokeKey::Navigation(NavKey::new(key))
    }

    /// A gate with a fresh text-field reading at `t(0)` and caret reads on.
    fn caret_gate() -> TypingGate {
        let mut g = gate();
        g.set_caret_reads(true);
        g
    }

    fn line_read(ms: u64) -> Option<CaretRead> {
        Some(CaretRead { at: t(ms), app: notepad(), unit: CaretUnit::Line })
    }

    #[test]
    fn down_held_each_release_asks_a_read_without_the_barrier() {
        let mut g = caret_gate();
        g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
        let step = g.poll(t(110), false);
        assert_eq!(keys(&step), [TypedKey::Navigation(down())]);
        assert_eq!(step.caret, line_read(10));
        // Key repeat: the next Down is not held behind the first one's barrier.
        g.stroke(stroke(40, nav_stroke(40, NavKeyName::Down)));
        let step = g.poll(t(140), false);
        assert_eq!(keys(&step), [TypedKey::Navigation(down())]);
        assert_eq!(step.caret, line_read(40));
        assert!(!step.read);
        g.stroke(stroke(70, nav_stroke(70, NavKeyName::Down)));
        assert_eq!(g.next_deadline(t(140)), Some(t(70) + HOLD));
        assert_eq!(g.poll(t(170), false).caret, line_read(70));
    }

    #[test]
    fn tab_then_down_is_still_held() {
        let mut g = caret_gate();
        g.stroke(stroke(10, StrokeKey::Tab));
        g.stroke(stroke(20, nav_stroke(20, NavKeyName::Down)));
        let step = g.poll(t(130), false);
        assert_eq!(keys(&step), [TypedKey::Tab]);
        assert_eq!(step.caret, None);
        assert_eq!(g.next_deadline(t(130)), Some(t(10) + BARRIER));
        // The Tab's focus event and a read of the new field let it through.
        g.winevent(t(140), BOOT + 15);
        g.reading(t(150), text());
        let step = g.poll(t(160), false);
        assert_eq!(keys(&step), [TypedKey::Navigation(down())]);
        assert_eq!(step.caret, line_read(20));
    }

    #[test]
    fn tab_then_down_into_a_password_field_asks_no_read() {
        let mut g = caret_gate();
        g.stroke(stroke(10, StrokeKey::Tab));
        g.stroke(stroke(20, nav_stroke(20, NavKeyName::Down)));
        g.poll(t(130), false);
        g.winevent(t(140), BOOT + 15);
        g.reading(t(150), reading(Some(Password::Yes)));
        let step = g.poll(t(160), false);
        assert!(step.publish.is_empty());
        assert_eq!(step.caret, None);
    }

    #[test]
    fn a_letter_after_down_still_waits() {
        let mut g = caret_gate();
        g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
        g.stroke(stroke(20, ch("a")));
        assert_eq!(keys(&g.poll(t(130), false)), [TypedKey::Navigation(down())]);
        assert_eq!(g.next_deadline(t(130)), Some(t(10) + BARRIER));
        assert!(g.poll(t(510), false).read);
        g.reading(t(512), text());
        assert_eq!(keys(&g.poll(t(520), false)), [typed("a")]);
    }

    #[test]
    fn nav_behind_a_held_char_waits_in_order() {
        let mut g = TypingGate::new();
        g.set_caret_reads(true);
        g.stroke(stroke(10, ch("a")));
        g.stroke(stroke(20, nav_stroke(20, NavKeyName::Down)));
        // No reading yet: the letter waits for a forced read, and the Down waits behind it.
        let step = g.poll(t(130), false);
        assert!(step.read);
        assert!(step.publish.is_empty());
        assert_eq!(step.caret, None);
        g.reading(t(135), text());
        let step = g.poll(t(140), false);
        assert_eq!(keys(&step), [typed("a"), TypedKey::Navigation(down())]);
        assert_eq!(step.caret, line_read(20));
    }

    #[test]
    fn only_the_last_read_request_per_poll() {
        let mut g = caret_gate();
        g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
        g.stroke(stroke(20, nav_stroke(20, NavKeyName::Right)));
        g.stroke(stroke(30, nav_stroke(30, NavKeyName::Down)));
        let step = g.poll(t(200), false);
        assert_eq!(step.publish.len(), 3);
        assert_eq!(step.caret, line_read(30));
        // A Shift key last asks for nothing itself, and does not bring back an earlier one: the
        // caret is no longer where that read would have spoken.
        g.stroke(stroke(300, nav_stroke(300, NavKeyName::Right)));
        let shift = NavKey { key: NavKeyName::Right, ctrl: false, shift: true };
        g.stroke(stroke(310, StrokeKey::Navigation(shift)));
        let step = g.poll(t(500), false);
        assert_eq!(step.caret, Some(CaretRead { at: t(300), app: notepad(), unit: CaretUnit::Character }));
    }

    #[test]
    fn password_or_cant_tell_makes_no_request() {
        for p in [Some(Password::Yes), Some(Password::CantTell), None] {
            let mut g = TypingGate::new();
            g.set_caret_reads(true);
            g.reading(t(0), reading(p));
            g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
            let step = g.poll(t(200), false);
            assert!(step.publish.is_empty(), "{p:?}");
            assert_eq!(step.caret, None, "{p:?}");
        }
    }

    #[test]
    fn no_request_in_a_no_echo_app_or_our_own_window() {
        let terminal = AppId { pid: 9, exe: "WindowsTerminal.exe".into() };
        let mut g = TypingGate::new();
        g.set_caret_reads(true);
        g.reading(t(0), GateReading { app: Some(terminal), class: String::new(), password: Some(Password::No) });
        g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
        assert_eq!(g.poll(t(200), false).caret, None);

        let mut g = caret_gate();
        g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
        assert_eq!(g.poll(t(200), true).caret, None);
    }

    #[test]
    fn no_request_while_caret_reads_off_but_the_key_still_passes() {
        let mut g = gate();
        g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
        let step = g.poll(t(200), false);
        assert_eq!(keys(&step), [TypedKey::Navigation(down())]);
        assert_eq!(step.caret, None);
    }

    #[test]
    fn no_request_for_a_shift_key() {
        let mut g = caret_gate();
        let shift_down = NavKey { key: NavKeyName::Down, ctrl: false, shift: true };
        g.stroke(stroke(10, StrokeKey::Navigation(shift_down)));
        let step = g.poll(t(200), false);
        assert_eq!(keys(&step), [TypedKey::Navigation(shift_down)]);
        assert_eq!(step.caret, None);
    }

    #[test]
    fn reset_keeps_caret_reads_on() {
        let mut g = caret_gate();
        g.reset();
        g.reading(t(0), text());
        g.stroke(stroke(10, nav_stroke(10, NavKeyName::Down)));
        assert_eq!(g.poll(t(200), false).caret, line_read(10));
    }

    // ── The unit table (ADR 0021) ──

    fn nav(key: NavKeyName, ctrl: bool, shift: bool) -> NavKey {
        NavKey { key, ctrl, shift }
    }

    #[test]
    fn nav_unit_table_every_row() {
        use CaretUnit::*;
        use NavKeyName::*;
        let rows = [
            (Left, false, Some(Character)),
            (Right, false, Some(Character)),
            (Home, false, Some(Character)),
            (End, false, Some(Character)),
            (Up, false, Some(Line)),
            (Down, false, Some(Line)),
            (PageUp, false, Some(Line)),
            (PageDown, false, Some(Line)),
            (Left, true, Some(Word)),
            (Right, true, Some(Word)),
            (Up, true, Some(Line)),
            (Down, true, Some(Line)),
            (Home, true, Some(Line)),
            (End, true, Some(Line)),
        ];
        for (key, ctrl, unit) in rows {
            assert_eq!(nav(key, ctrl, false).unit(), unit, "{key:?} ctrl {ctrl}");
        }
    }

    #[test]
    fn shift_and_ctrl_shift_speak_nothing() {
        use NavKeyName::*;
        for key in [Left, Right, Up, Down, Home, End, PageUp, PageDown] {
            assert_eq!(nav(key, false, true).unit(), None, "Shift+{key:?}");
            assert_eq!(nav(key, true, true).unit(), None, "Ctrl+Shift+{key:?}");
        }
    }

    #[test]
    fn ctrl_page_up_down_speak_nothing() {
        assert_eq!(nav(NavKeyName::PageUp, true, false).unit(), None);
        assert_eq!(nav(NavKeyName::PageDown, true, false).unit(), None);
    }

    // ── What gets spoken ──

    fn on() -> SpeechSettings {
        SpeechSettings { enabled: true, ..SpeechSettings::default() }
    }

    fn key_event(key: TypedKey) -> CoreEvent {
        CoreEvent::KeyTyped { at: t(0), app: notepad(), key }
    }

    /// What Characters mode says for each key, one entry per key ("" for nothing).
    fn say(echo: &mut TypingEcho, keys: &[TypedKey]) -> Vec<String> {
        keys.iter()
            .map(|k| {
                let u = echo.utterances(&key_event(k.clone()), TypingEchoMode::Characters, &on());
                assert!(u.len() <= 1);
                u.first().map_or(String::new(), |u| {
                    assert_eq!(u.kind, Kind::Typing);
                    u.text.clone()
                })
            })
            .collect()
    }

    fn chars(s: &str) -> Vec<TypedKey> {
        s.chars().map(|c| typed(&c.to_string())).collect()
    }

    #[test]
    fn letters_and_digits_are_spoken_as_typed_and_capitals_as_the_letter() {
        let mut e = TypingEcho::new();
        assert_eq!(say(&mut e, &chars("aZ7é")), ["a", "Z", "7", "é"]);
    }

    #[test]
    fn space_and_punctuation_are_spoken_by_name() {
        let mut e = TypingEcho::new();
        assert_eq!(
            say(&mut e, &chars(" .,?£€@#")),
            ["space", "full stop", "comma", "question mark", "pound", "euro", "at", "hash"]
        );
    }

    #[test]
    fn more_than_one_character_is_spoken_as_typed() {
        let mut e = TypingEcho::new();
        assert_eq!(say(&mut e, &[typed("ab")]), ["ab"]);
    }

    #[test]
    fn backspace_names_the_character_removed_from_the_word() {
        let mut e = TypingEcho::new();
        let mut keys = chars("cat");
        keys.extend([TypedKey::Backspace, TypedKey::Backspace]);
        assert_eq!(say(&mut e, &keys)[3..], ["t", "a"]);
    }

    #[test]
    fn backspace_outside_a_word_says_backspace() {
        let mut e = TypingEcho::new();
        assert_eq!(say(&mut e, &[TypedKey::Backspace]), ["backspace"]);
        let mut keys = chars("a ");
        keys.push(TypedKey::Backspace);
        assert_eq!(say(&mut e, &keys)[2], "backspace");
        let mut keys = chars("a");
        keys.extend([TypedKey::Navigation(down()), TypedKey::Backspace]);
        assert_eq!(say(&mut e, &keys), ["a", "", "backspace"]);
    }

    #[test]
    fn a_focus_change_clears_the_word() {
        let mut e = TypingEcho::new();
        say(&mut e, &chars("ab"));
        let focus = CoreEvent::FocusChanged {
            at: t(0),
            app: notepad(),
            window: WindowInfo::new("Untitled"),
            window_changed: false,
            dialog_changed: false,
            control: None,
        };
        assert!(e.utterances(&focus, TypingEchoMode::Characters, &on()).is_empty());
        assert_eq!(say(&mut e, &[TypedKey::Backspace]), ["backspace"]);
    }

    #[test]
    fn delete_and_enter_say_their_names_and_other_keys_say_nothing() {
        let mut e = TypingEcho::new();
        assert_eq!(
            say(
                &mut e,
                &[
                    TypedKey::Delete,
                    TypedKey::Enter,
                    TypedKey::Tab,
                    TypedKey::Escape,
                    TypedKey::Navigation(down()),
                    TypedKey::Break,
                ]
            ),
            ["delete", "enter", "", "", "", ""]
        );
    }

    #[test]
    fn a_dead_key_composes_with_the_next_letter() {
        let mut e = TypingEcho::new();
        // UK Extended writes the spacing accent; US International may write the ASCII one.
        assert_eq!(say(&mut e, &[TypedKey::Dead('\u{B4}'), typed("e")]), ["", "é"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('\''), typed("E")]), ["", "É"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('`'), typed("a")]), ["", "à"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('^'), typed("o")]), ["", "ô"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('~'), typed("n")]), ["", "ñ"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('"'), typed("u")]), ["", "ü"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('\u{A8}'), typed("y")]), ["", "ÿ"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('\''), typed("c")]), ["", "ç"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('\u{B4}'), typed("c")]), ["", "ć"]);
    }

    #[test]
    fn a_composed_letter_is_part_of_the_word() {
        let mut e = TypingEcho::new();
        let keys = [typed("x"), TypedKey::Dead('\u{B4}'), typed("e"), TypedKey::Backspace];
        assert_eq!(say(&mut e, &keys)[3], "é");
    }

    #[test]
    fn a_dead_key_then_space_gives_the_accent() {
        let mut e = TypingEcho::new();
        assert_eq!(say(&mut e, &[TypedKey::Dead('\u{B4}'), typed(" ")]), ["", "acute"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('\''), typed(" ")]), ["", "apostrophe"]);
    }

    #[test]
    fn a_dead_key_that_does_not_compose_is_spoken_with_the_letter() {
        let mut e = TypingEcho::new();
        assert_eq!(say(&mut e, &[TypedKey::Dead('\u{B4}'), typed("x")]), ["", "acute, x"]);
        assert_eq!(say(&mut e, &[TypedKey::Dead('~'), typed("e")]), ["", "tilde, e"]);
    }

    #[test]
    fn another_key_drops_a_dead_key() {
        let mut e = TypingEcho::new();
        assert_eq!(say(&mut e, &[TypedKey::Dead('\u{B4}'), TypedKey::Backspace, typed("e")]), ["", "backspace", "e"]);
        assert_eq!(
            say(&mut e, &[TypedKey::Dead('\u{B4}'), TypedKey::Dead('`'), typed("a")]),
            ["", "acute", "à"]
        );
    }

    #[test]
    fn off_and_speech_off_say_nothing() {
        let a = key_event(typed("a"));
        let mut e = TypingEcho::new();
        assert!(e.utterances(&a, TypingEchoMode::Off, &on()).is_empty());
        assert!(e.utterances(&a, TypingEchoMode::Characters, &SpeechSettings::default()).is_empty());
        assert_eq!(e.utterances(&a, TypingEchoMode::Both, &on()), [Utterance::new(Kind::Typing, "a")]);
    }

    // ── Words (roadmap 10.3) ──

    /// What `mode` says for each event, one entry per event ("" for nothing).
    fn say_events(echo: &mut TypingEcho, mode: TypingEchoMode, events: &[CoreEvent]) -> Vec<String> {
        events
            .iter()
            .map(|ev| {
                let u = echo.utterances(ev, mode, &on());
                assert!(u.len() <= 1);
                u.first().map_or(String::new(), |u| {
                    assert_eq!(u.kind, Kind::Typing);
                    u.text.clone()
                })
            })
            .collect()
    }

    fn say_in(echo: &mut TypingEcho, mode: TypingEchoMode, keys: &[TypedKey]) -> Vec<String> {
        let events: Vec<CoreEvent> = keys.iter().map(|k| key_event(k.clone())).collect();
        say_events(echo, mode, &events)
    }

    /// Only what was said, in order.
    fn said(echo: &mut TypingEcho, mode: TypingEchoMode, keys: &[TypedKey]) -> Vec<String> {
        say_in(echo, mode, keys).into_iter().filter(|s| !s.is_empty()).collect()
    }

    fn key_at(ms: u64, key: TypedKey) -> CoreEvent {
        CoreEvent::KeyTyped { at: t(ms), app: notepad(), key }
    }

    fn caret_at(ms: u64) -> CoreEvent {
        CoreEvent::CaretMoved {
            at: t(ms),
            rect: crate::ScreenRect { left: 0, top: 0, width: 1, height: 20 },
            source: crate::CaretSource::Msaa,
            app: notepad(),
        }
    }

    use TypingEchoMode::{Both, Words};

    #[test]
    fn words_says_each_word_when_space_or_punctuation_ends_it() {
        let mut e = TypingEcho::new();
        assert_eq!(said(&mut e, Words, &chars("the cat sat. 42, ok?")), ["the", "cat", "sat", "42", "ok"]);
    }

    #[test]
    fn words_ends_a_word_on_enter_and_tab_and_says_nothing_else() {
        let mut e = TypingEcho::new();
        let mut keys = chars("one");
        keys.push(TypedKey::Enter);
        keys.extend(chars("two"));
        keys.push(TypedKey::Tab);
        keys.extend([TypedKey::Enter, TypedKey::Tab, typed(" "), typed("."), TypedKey::Delete]);
        assert_eq!(said(&mut e, Words, &keys), ["one", "two"]);
    }

    #[test]
    fn escape_navigation_and_breaks_clear_the_word_unsaid() {
        for k in [TypedKey::Escape, TypedKey::Navigation(down()), TypedKey::Break] {
            let mut e = TypingEcho::new();
            let mut keys = chars("ab");
            keys.push(k.clone());
            keys.extend(chars("c "));
            assert_eq!(said(&mut e, Words, &keys), ["c"], "{k:?}");
        }
    }

    #[test]
    fn a_focus_change_clears_the_word_unsaid() {
        let mut e = TypingEcho::new();
        say_in(&mut e, Words, &chars("ab"));
        let focus = CoreEvent::FocusChanged {
            at: t(0),
            app: notepad(),
            window: WindowInfo::new("Untitled"),
            window_changed: false,
            dialog_changed: false,
            control: None,
        };
        e.utterances(&focus, Words, &on());
        assert_eq!(said(&mut e, Words, &chars("c ")), ["c"]);
    }

    #[test]
    fn words_backspace_and_delete_say_nothing_but_backspace_edits_the_word() {
        let mut e = TypingEcho::new();
        let mut keys = chars("cart");
        keys.extend([TypedKey::Backspace, TypedKey::Backspace, TypedKey::Delete]);
        keys.extend(chars("t "));
        assert_eq!(say_in(&mut e, Words, &keys), ["", "", "", "", "", "", "", "", "cat"]);
    }

    #[test]
    fn an_apostrophe_after_a_letter_stays_in_the_word() {
        let mut e = TypingEcho::new();
        assert_eq!(
            said(&mut e, Words, &chars("don't it\u{2019}s cats' 'x ")),
            ["don't", "it\u{2019}s", "cats", "x"]
        );
        // Characters mode still names it.
        assert_eq!(say(&mut e, &chars("n't"))[1], "apostrophe");
    }

    #[test]
    fn both_says_the_word_in_place_of_the_key_that_ended_it() {
        let mut e = TypingEcho::new();
        assert_eq!(say_in(&mut e, Both, &chars("cat. ")), ["c", "a", "t", "cat", "space"]);
        let mut keys = chars("hi");
        keys.extend([TypedKey::Enter, TypedKey::Enter]);
        assert_eq!(say_in(&mut e, Both, &keys), ["h", "i", "hi", "enter"]);
        let mut keys = chars("go");
        keys.push(TypedKey::Tab);
        assert_eq!(say_in(&mut e, Both, &keys), ["g", "o", "go"]);
        assert_eq!(say_in(&mut e, Both, &[TypedKey::Backspace, TypedKey::Delete]), ["backspace", "delete"]);
    }

    #[test]
    fn a_composed_letter_is_part_of_a_spoken_word() {
        let mut e = TypingEcho::new();
        let keys = [typed("c"), typed("a"), typed("f"), TypedKey::Dead('\u{B4}'), typed("e"), typed(" ")];
        assert_eq!(said(&mut e, Words, &keys), ["caf\u{E9}"]);
        // A dead key that does not compose ends the word on the accent; Both says the word there.
        let keys = [typed("a"), TypedKey::Dead('\u{B4}'), typed("x")];
        assert_eq!(say_in(&mut e, Both, &keys), ["a", "", "a, x"]);
    }

    #[test]
    fn a_caret_move_with_no_key_before_it_clears_the_word() {
        let mut e = TypingEcho::new();
        let events = [
            key_at(0, typed("h")),
            key_at(100, typed("e")),
            key_at(200, typed("l")),
            caret_at(1000), // a click
            key_at(1500, typed("p")),
            key_at(1600, typed(" ")),
        ];
        assert_eq!(say_events(&mut e, Words, &events).concat(), "p");
    }

    #[test]
    fn a_caret_move_just_after_a_key_keeps_the_word() {
        let mut e = TypingEcho::new();
        // The caret event usually arrives before the key that caused it has passed the gate.
        let events = [
            key_at(0, typed("c")),
            caret_at(140),
            key_at(100, typed("a")),
            caret_at(250),
            key_at(200, typed("t")),
            key_at(300, typed(" ")),
        ];
        assert_eq!(say_events(&mut e, Words, &events).concat(), "cat");
        // The key can also arrive first.
        let events =
            [key_at(1000, typed("o")), caret_at(1150), key_at(1200, typed("k")), key_at(1300, typed(" "))];
        assert_eq!(say_events(&mut e, Words, &events).concat(), "ok");
    }

    #[test]
    fn a_key_more_than_the_window_before_the_caret_move_does_not_explain_it() {
        let mut e = TypingEcho::new();
        let events = [key_at(0, typed("a")), caret_at(151), key_at(300, typed("b")), key_at(400, typed(" "))];
        assert_eq!(say_events(&mut e, Words, &events).concat(), "b");
    }

    #[test]
    fn a_key_after_the_caret_move_does_not_explain_it() {
        let mut e = TypingEcho::new();
        let events = [key_at(0, typed("a")), caret_at(500), key_at(510, typed("b")), key_at(600, typed(" "))];
        assert_eq!(say_events(&mut e, Words, &events).concat(), "b");
    }

    #[test]
    fn too_many_unchecked_caret_moves_clear_the_word() {
        let mut e = TypingEcho::new();
        let mut events = vec![key_at(0, typed("a"))];
        events.extend((0..=CARETS_MAX as u64).map(|i| caret_at(10 + i)));
        events.extend([key_at(100, typed("b")), key_at(200, typed(" "))]);
        assert_eq!(say_events(&mut e, Words, &events).concat(), "b");
    }

    #[test]
    fn clear_forgets_the_caret_checks_and_the_key_times() {
        let mut e = TypingEcho::new();
        e.utterances(&key_at(0, typed("z")), Words, &on());
        e.utterances(&caret_at(3000), Words, &on());
        e.clear();
        assert!(e.carets.is_empty() && e.recent.is_empty() && e.word.is_empty());
    }

    #[test]
    fn the_mode_cycles_off_characters_words_both() {
        let mut m = TypingEchoMode::Off;
        let mut seen = Vec::new();
        for _ in 0..4 {
            m = m.next();
            seen.push(m);
        }
        assert_eq!(seen, [TypingEchoMode::Characters, Words, Both, TypingEchoMode::Off]);
    }

    #[test]
    fn speech_off_clears_the_word() {
        let mut e = TypingEcho::new();
        say(&mut e, &chars("ab"));
        e.utterances(&key_event(typed("c")), TypingEchoMode::Characters, &SpeechSettings::default());
        assert_eq!(say(&mut e, &[TypedKey::Backspace]), ["backspace"]);
    }

    #[test]
    fn other_events_say_nothing() {
        let mut e = TypingEcho::new();
        let lost = CoreEvent::CaretLost { at: t(0), app: notepad() };
        assert!(e.utterances(&lost, TypingEchoMode::Characters, &on()).is_empty());
    }

    #[test]
    fn the_mode_defaults_to_characters_and_loads_by_name() {
        assert_eq!(TypingEchoMode::default(), TypingEchoMode::Characters);
        let m: TypingEchoMode = serde_json::from_str(r#""Both""#).unwrap();
        assert_eq!(m, TypingEchoMode::Both);
        assert_eq!(TypingEchoMode::ALL.len(), 4);
    }
}

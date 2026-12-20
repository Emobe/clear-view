//! Typing echo (roadmap 10.2a, ADR 0020). Pure logic with no Windows types:
//!
//! - The platform turns each raw key down into a [`KeyStroke`] (10.2b1).
//! - The focus thread runs the strokes through the [`TypingGate`], which is how the password rule
//!   is kept, and publishes what passes as `CoreEvent::KeyTyped` (10.2b1).
//! - The speech thread turns those events into `Kind::Typing` utterances with [`TypingEcho`]
//!   (10.2b2). Word echo is 10.3.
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
    /// Arrows, Home, End, Page Up, Page Down.
    Navigation,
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

    fn typed(self) -> TypedKey {
        match self {
            Self::Char(s) => TypedKey::Char(s),
            Self::Dead(c) => TypedKey::Dead(c),
            Self::Backspace => TypedKey::Backspace,
            Self::Delete => TypedKey::Delete,
            Self::Enter => TypedKey::Enter,
            Self::Tab => TypedKey::Tab,
            Self::Escape => TypedKey::Escape,
            Self::Navigation => TypedKey::Navigation,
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
            Self::Navigation => "Navigation",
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
    Navigation,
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
            Self::Navigation => "navigation",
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
            Self::Navigation => "Navigation",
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
    /// The stroke that opened it; only later strokes wait.
    seq: u64,
    at: Instant,
    time_ms: u32,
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
/// 3. No barrier opened by an earlier stroke is open.
/// 4. The newest reading started after the newest WinEvent and is younger than [`READING_MAX`].
///    With no reading, or a stale one, a read is forced.
/// 5. That reading has a control whose password flag is `No`, in an app not on [`NO_ECHO`].
/// 6. The foreground window is not ours.
///
/// A dropped stroke is gone: it is not counted or kept. A run of dropped strokes is followed by one
/// `Break`, published just before the next stroke that passes.
#[derive(Debug, Default)]
pub struct TypingGate {
    held: VecDeque<(u64, KeyStroke)>,
    next_seq: u64,
    /// WinEvents received since the newest reading started.
    events: VecDeque<WinEvent>,
    newest_event: Option<Instant>,
    reading: Option<Latest>,
    barrier: Option<Barrier>,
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

    /// Forgets everything held and seen.
    pub fn reset(&mut self) {
        *self = Self::default();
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
        let seq = self.next_seq;
        self.next_seq += 1;
        if stroke.key.is_barrier() {
            self.barrier = Some(Barrier { seq, at: stroke.at, time_ms: stroke.time_ms });
        }
        if self.held.len() == HELD_MAX {
            self.held.pop_front();
            self.mark_dropped();
        }
        self.held.push_back((seq, stroke));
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
        if let Some(b) = self.barrier {
            // Focus moved after the barrier key and this read saw where to, or no focus event came
            // and this read was made after the barrier's time ran out.
            let moved = self.events.iter().any(|e| e.at < started && at_or_after(e.time_ms, b.time_ms));
            if moved || started >= b.at + BARRIER {
                self.barrier = None;
            }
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
        while let Some((seq, front)) = self.held.front() {
            let (seq, at, time_ms) = (*seq, front.at, front.time_ms);
            if now < at + HOLD {
                break;
            }
            if self.events.iter().any(|e| at_or_after(e.time_ms, time_ms)) {
                self.held.clear();
                self.mark_dropped();
                break;
            }
            if let Some(b) = self.barrier
                && b.seq < seq
            {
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
            let Some((_, stroke)) = self.held.pop_front() else { break };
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
                    step.publish.push(CoreEvent::KeyTyped { at: stroke.at, app, key });
                }
                _ => self.mark_dropped(),
            }
        }
        step
    }

    /// When [`poll`](Self::poll) next needs calling with no new input, if ever.
    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let (seq, front) = self.held.front()?;
        let hold = front.at + HOLD;
        if hold > now {
            return Some(hold);
        }
        let b = self.barrier.filter(|b| b.seq < *seq)?;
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
    /// Each finished word (10.3). Says nothing until then.
    Words,
    /// Characters, and each finished word (the word part is 10.3).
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

    fn characters(self) -> bool {
        matches!(self, Self::Characters | Self::Both)
    }
}

/// Turns `KeyTyped` events into `Kind::Typing` utterances, one per key, so each cuts off the last
/// (ADR 0013). The speech thread keeps one next to `FocusMemory` and passes it every event.
///
/// - A character is spoken as typed; space and punctuation by name (`wording::character_name`).
///   A capital is spoken as the letter alone.
/// - A dead key says nothing until the next key: a character it composes with is spoken composed,
///   a space gives the accent alone, anything else is spoken as both, in order, as Windows types
///   them. Another key drops it.
/// - Backspace names the character it removed from the current word, else says "backspace".
///   Delete says "delete", Enter "enter". Tab, Escape, navigation keys and breaks say nothing.
/// - The current word is cleared by anything that is not a letter or digit, and by a focus change.
///   (Clearing it when the caret moves without a key is 10.3.)
#[derive(Default)]
pub struct TypingEcho {
    /// Letters and digits typed since the last break. Never logged.
    word: String,
    dead: Option<char>,
}

/// Never the word or the dead key.
impl fmt::Debug for TypingEcho {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TypingEcho")
    }
}

impl TypingEcho {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets the current word and any dead key, for when speech or echo is turned off.
    pub fn clear(&mut self) {
        self.word.clear();
        self.dead = None;
    }

    /// What `event` says. Pass every event: a focus change clears the word.
    pub fn utterances(
        &mut self,
        event: &CoreEvent,
        mode: TypingEchoMode,
        settings: &SpeechSettings,
    ) -> Vec<Utterance> {
        let key = match event {
            CoreEvent::KeyTyped { key, .. } => key,
            CoreEvent::FocusChanged { .. } => {
                self.clear();
                return Vec::new();
            }
            _ => return Vec::new(),
        };
        if !settings.enabled || mode == TypingEchoMode::Off {
            self.clear();
            return Vec::new();
        }
        match self.key(key) {
            Some(text) if mode.characters() => vec![Utterance::new(Kind::Typing, text)],
            _ => Vec::new(),
        }
    }

    /// Updates the word and dead key, and returns what Characters mode says.
    fn key(&mut self, key: &TypedKey) -> Option<String> {
        let dead = self.dead.take();
        match key {
            TypedKey::Char(s) => Some(match dead {
                None => self.typed(s),
                Some(d) if s == " " => self.typed(&d.to_string()),
                Some(d) => match compose(d, s) {
                    Some(c) => self.typed(&c.to_string()),
                    None => {
                        let accent = self.typed(&d.to_string());
                        format!("{accent}, {}", self.typed(s))
                    }
                },
            }),
            TypedKey::Dead(d) => {
                self.dead = Some(*d);
                dead.map(|previous| self.typed(&previous.to_string()))
            }
            TypedKey::Backspace => Some(match dead.is_none().then(|| self.word.pop()).flatten() {
                Some(c) => spoken_char(c),
                None => wording::BACKSPACE.to_string(),
            }),
            TypedKey::Delete => Some(wording::DELETE.to_string()),
            TypedKey::Enter => {
                self.word.clear();
                Some(wording::ENTER.to_string())
            }
            TypedKey::Tab | TypedKey::Escape | TypedKey::Navigation | TypedKey::Break => {
                self.word.clear();
                None
            }
        }
    }

    /// Adds typed text to the word, or ends the word, and returns how it is spoken.
    fn typed(&mut self, s: &str) -> String {
        if !s.is_empty() && s.chars().all(char::is_alphanumeric) {
            self.word.push_str(s);
        } else {
            self.word.clear();
        }
        let mut chars = s.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => spoken_char(c),
            _ => s.to_string(),
        }
    }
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
    fn a_shortcut_and_another_key_pass_as_a_break() {
        let mut g = gate();
        g.stroke(stroke(10, StrokeKey::Shortcut));
        assert_eq!(keys(&g.poll(t(130), false)), [TypedKey::Break]);
        g.stroke(stroke(600, StrokeKey::Other));
        assert_eq!(keys(&g.poll(t(700), false)), [TypedKey::Break]);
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
            StrokeKey::Navigation,
            StrokeKey::Shortcut,
            StrokeKey::Other,
        ] {
            assert!(k.is_barrier(), "{k:?}");
        }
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
        keys.extend([TypedKey::Navigation, TypedKey::Backspace]);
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
                    TypedKey::Navigation,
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
    fn off_and_speech_off_say_nothing_and_words_waits_for_10_3() {
        let a = key_event(typed("a"));
        let mut e = TypingEcho::new();
        assert!(e.utterances(&a, TypingEchoMode::Off, &on()).is_empty());
        assert!(e.utterances(&a, TypingEchoMode::Words, &on()).is_empty());
        assert!(e.utterances(&a, TypingEchoMode::Characters, &SpeechSettings::default()).is_empty());
        assert_eq!(e.utterances(&a, TypingEchoMode::Both, &on()), [Utterance::new(Kind::Typing, "a")]);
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

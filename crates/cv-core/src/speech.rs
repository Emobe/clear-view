//! Speech queue and event-to-utterance rules (roadmap 8.8a, ADR 0013). Pure logic with no Windows
//! types, threads or I/O: the speech thread in cv-tts feeds it requests and does what it returns.
//!
//! - Speech has two levels. Foreground speech (anything the user did) cuts off everything.
//!   Background speech (pointer echo, continuous reading) never interrupts foreground speech.
//!   One exception (ADR 0042): focus speech does not cut off [`Kind::Launch`], it waits behind it.
//! - The queue is ours, not the engine's: the backend is given one utterance at a time, each with
//!   an id, and reports the id when it has finished. A report for any other id is ignored, so a
//!   late report for an utterance that was cut off cannot disturb the one that replaced it.
//! - A batch is a list that queues in order behind its first item, which decides what it cuts off.
//! - No resume. A cut-off utterance is gone (ADR 0013). Reading a document (ADR 0028) gives the
//!   queue one sentence at a time as a session, and the queue reports how far it got, so
//!   `reading::Session` can pause and resume.
//!
//! The numbers ([`QUEUE_MAX`], [`POINTER_EXPIRY`]) are starting values from ADR 0013.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::events::{CoreEvent, PointerUnit, ReadNote, ReadProgress, WordSpan};
use crate::focus::{Control, WindowInfo};
use crate::wording::{
    Verbosity, focus_utterances, read_command_utterances, reading_note, window_read_utterances,
};

/// The queue holds at most this many waiting utterances; the oldest are dropped first.
pub const QUEUE_MAX: usize = 32;
/// A queued [`Kind::Pointer`] utterance that has not started this long after it was queued is
/// dropped: it describes where the pointer was.
pub const POINTER_EXPIRY: Duration = Duration::from_secs(1);

/// What an utterance is for (ADR 0013). The kind decides what it cuts off and what cuts it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A command's answer: read title, repeat (9.8).
    Command,
    /// Focus, window and dialog changes (9.5, 9.6).
    Focus,
    /// Typing echo (10.x).
    Typing,
    /// Caret moves (10.4).
    Caret,
    /// The panel's "Test voice" (8.7d).
    Test,
    /// Mouse echo (11.x).
    Pointer,
    /// Continuous reading (12.x).
    Reading,
    /// What Clearview says about itself: when it starts (ADR 0042), and when it has no picture to
    /// show (ADR 0080). Focus speech waits behind it.
    Launch,
}

/// Which side of the interruption rule a [`Kind`] is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Cuts off everything.
    Foreground,
    /// Never interrupts foreground speech.
    Background,
}

impl Kind {
    pub fn level(self) -> Level {
        match self {
            Self::Command | Self::Focus | Self::Typing | Self::Caret | Self::Test | Self::Launch => {
                Level::Foreground
            }
            Self::Pointer | Self::Reading => Level::Background,
        }
    }
}

/// Text to speak and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Utterance {
    pub text: String,
    pub kind: Kind,
}

impl Utterance {
    pub fn new(kind: Kind, text: impl Into<String>) -> Self {
        Self { text: text.into(), kind }
    }
}

/// What the backend must do, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeechOp {
    /// Start speaking `text` as utterance `id`. The backend reports `id` when it has finished.
    /// `words` is true for a sentence of a document, and for a step longer than a word: its words
    /// are wanted too (ADR 0030, 0034).
    Speak { id: u32, text: String, words: bool },
    /// Stop what is speaking now. Anything not yet given to the backend is already gone.
    Stop,
}

/// Where an utterance belongs in reading a document (ADR 0028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Not part of it.
    None,
    /// "Part not read" or "End of text".
    Note,
    Sentence { session: u32, index: u32, last: bool },
    /// The unit a step key moved to (ADR 0034). `words` asks for its words.
    Step { session: u32, words: bool },
}

impl Part {
    /// The session and sentence it is reported as. A step is always sentence 0 of its own session.
    fn reported_as(self) -> Option<(u32, u32)> {
        match self {
            Self::Sentence { session, index, .. } => Some((session, index)),
            Self::Step { session, .. } => Some((session, 0)),
            Self::None | Self::Note => None,
        }
    }

    fn wants_words(self) -> bool {
        matches!(self, Self::Sentence { .. } | Self::Step { words: true, .. })
    }
}

struct Waiting {
    text: String,
    kind: Kind,
    part: Part,
    queued_at: Instant,
}

/// The utterance the backend is speaking.
#[derive(Clone, Copy)]
struct Current {
    id: u32,
    kind: Kind,
    part: Part,
    /// The length of its text in UTF-16 units.
    units: u32,
}

impl Waiting {
    fn expired(&self, now: Instant) -> bool {
        self.kind == Kind::Pointer
            && now.saturating_duration_since(self.queued_at) >= POINTER_EXPIRY
    }
}

/// The queue. Every input takes `now` so tests control time; none of them blocks or sleeps.
#[derive(Default)]
pub struct SpeechQueue {
    current: Option<Current>,
    waiting: VecDeque<Waiting>,
    next_id: u32,
    silenced_at: Option<Instant>,
    /// The open reading session (ADR 0028). It stays open between sentences, until its last one
    /// finishes or it is cut off.
    session: Option<u32>,
    /// Reports not yet taken by [`take_reading_states`](Self::take_reading_states).
    reading_states: Vec<(u32, ReadProgress)>,
}

impl SpeechQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Speak one utterance by its kind's rule.
    pub fn push(&mut self, now: Instant, utterance: Utterance) -> Vec<SpeechOp> {
        self.push_batch(now, vec![utterance])
    }

    /// Speak a list in order. The first item's kind decides what the batch cuts off, or whether
    /// the whole batch is dropped. Items with no text to speak are skipped.
    pub fn push_batch(&mut self, now: Instant, items: Vec<Utterance>) -> Vec<SpeechOp> {
        let items: Vec<Utterance> =
            items.into_iter().filter(|u| !u.text.trim().is_empty()).collect();
        let Some(first) = items.first().map(|u| u.kind) else {
            return Vec::new();
        };

        let mut ops = Vec::new();
        match first {
            Kind::Pointer => {
                // Pointer echo waits for nothing: foreground speech and reading both win.
                if self.pointer_blocked() {
                    return ops;
                }
                self.cut_off(&mut ops, |k, _| k == Kind::Pointer);
            }
            Kind::Reading => {
                self.close_session();
                self.make_way_for_reading(&mut ops, false);
            }
            Kind::Focus => {
                // Focus speech does not cut off the launch line: it waits behind it, and a newer
                // focus batch takes the place of the one waiting (ADR 0042). The reading session it
                // ends is told that focus speech did it (ADR 0049).
                self.close_session_as(ReadProgress::CutOffByFocus);
                self.cut_off(&mut ops, |kind, _| kind != Kind::Launch);
            }
            _ => {
                self.close_session();
                self.cut_off(&mut ops, |_, _| true);
            }
        }

        for u in items {
            self.enqueue(now, u.text, u.kind, Part::None);
        }
        ops.extend(self.start_next(now));
        ops
    }

    /// One sentence of a document (ADR 0028). Index 0 opens the session: it cuts off older reading
    /// and waits behind foreground speech. A later index is queued if its session is still open and
    /// dropped if not. How each sentence fares is in
    /// [`take_reading_states`](Self::take_reading_states).
    pub fn push_reading(
        &mut self,
        now: Instant,
        session: u32,
        index: u32,
        text: impl Into<String>,
        last: bool,
    ) -> Vec<SpeechOp> {
        let mut ops = Vec::new();
        if index == 0 {
            // A note queued with no session open belongs to the one that opens now ("Part not
            // read" before the first sentence), so it is kept. An older session's notes go with it.
            let keep_notes = self.session.is_none();
            self.close_session();
            self.make_way_for_reading(&mut ops, keep_notes);
            self.session = Some(session);
        } else if self.session != Some(session) {
            return ops;
        }
        self.enqueue(now, text.into(), Kind::Reading, Part::Sentence { session, index, last });
        ops.extend(self.start_next(now));
        ops
    }

    /// The unit a step key moved to (ADR 0034), as it is spoken. It answers its key, so it cuts off
    /// everything, also the step before. How it fares is in
    /// [`take_reading_states`](Self::take_reading_states), as sentence 0 of `session`: started, its
    /// words when `words` is set, then finished or cut off, once. It opens no reading session here.
    pub fn push_reading_step(
        &mut self,
        now: Instant,
        session: u32,
        text: impl Into<String>,
        words: bool,
    ) -> Vec<SpeechOp> {
        let text = text.into();
        let mut ops = Vec::new();
        if text.trim().is_empty() {
            return ops;
        }
        self.close_session();
        self.cut_off(&mut ops, |_, _| true);
        self.enqueue(now, text, Kind::Command, Part::Step { session, words });
        ops.extend(self.start_next(now));
        ops
    }

    /// What reading says about itself (ADR 0028). [`ReadNote::Skipped`] and [`ReadNote::End`] are
    /// `Kind::Reading`, and queue in order behind the sentences and notes already there instead of
    /// cutting them off. The others answer a key press: `Kind::Command`, by its rule.
    pub fn push_reading_note(&mut self, now: Instant, note: ReadNote) -> Vec<SpeechOp> {
        let text = reading_note(note);
        match note {
            ReadNote::Skipped | ReadNote::End => {
                let mut ops = Vec::new();
                self.cut_off(&mut ops, |k, _| k == Kind::Pointer);
                self.enqueue(now, text.into(), Kind::Reading, Part::Note);
                ops.extend(self.start_next(now));
                ops
            }
            ReadNote::Nothing
            | ReadNote::OwnWindow
            | ReadNote::Password
            | ReadNote::Hung
            | ReadNote::Top
            | ReadNote::StepEnd
            | ReadNote::StepSkipped => {
                self.push(now, Utterance::new(Kind::Command, text))
            }
        }
    }

    /// The reader thread ended or paused `session` itself (`CoreEvent::ReadingStop`): stops its
    /// sentences and notes. Nothing when that session is not open any more: whatever cut it off
    /// goes on speaking. Unlike [`silence`](Self::silence) it refuses no later event.
    pub fn stop_reading(&mut self, now: Instant, session: u32) -> Vec<SpeechOp> {
        let mut ops = Vec::new();
        if self.session == Some(session) {
            self.close_session();
            self.cut_off(&mut ops, |k, _| k == Kind::Reading);
            ops.extend(self.start_next(now));
        }
        ops
    }

    /// What has happened to reading since the last call, oldest first, with the session each report
    /// is about. The speech thread publishes them as `CoreEvent::ReadingState` (ADR 0028).
    pub fn take_reading_states(&mut self) -> Vec<(u32, ReadProgress)> {
        std::mem::take(&mut self.reading_states)
    }

    /// Stop speaking and clear the queue, whatever is in it. Events older than this are refused
    /// by [`accepts_event`](Self::accepts_event) from now on.
    pub fn silence(&mut self, now: Instant) -> Vec<SpeechOp> {
        self.silenced_at = Some(now);
        self.close_session();
        let mut ops = Vec::new();
        self.cut_off(&mut ops, |_, _| true);
        ops
    }

    /// The backend finished utterance `id`. Gives the next one to speak, if any. An id that is
    /// not the one speaking now (cut off, or never given out) is ignored.
    pub fn finished(&mut self, now: Instant, id: u32) -> Vec<SpeechOp> {
        match self.current {
            Some(current) if current.id == id => {
                self.current = None;
                if let Some((session, index)) = current.part.reported_as() {
                    self.reading_states.push((session, ReadProgress::Finished(index)));
                }
                if let Part::Sentence { last: true, .. } = current.part {
                    self.session = None;
                }
                self.start_next(now).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// The voice reached a word of utterance `id` (ADR 0030). Reported only for the sentence or step
    /// being spoken now, and only when its words are wanted (SAPI gives them unasked) and `span` lies
    /// inside its text. A newer word takes the place of one not yet taken: only where the voice is
    /// now matters.
    pub fn word(&mut self, id: u32, span: WordSpan) {
        let Some(Current { part, units, .. }) = self.current.filter(|c| c.id == id && c.part.wants_words())
        else {
            return;
        };
        let Some((session, index)) = part.reported_as() else { return };
        if span.len == 0 || span.start.checked_add(span.len).is_none_or(|end| end > units) {
            return;
        }
        if matches!(self.reading_states.last(), Some((s, ReadProgress::Word(i, _))) if (*s, *i) == (session, index)) {
            self.reading_states.pop();
        }
        self.reading_states.push((session, ReadProgress::Word(index, span)));
    }

    /// Drops queued pointer utterances that have waited [`POINTER_EXPIRY`]. Starting an
    /// utterance checks this too, so `tick` only keeps the queue and
    /// [`next_deadline`](Self::next_deadline) honest.
    pub fn tick(&mut self, now: Instant) {
        self.waiting.retain(|w| !w.expired(now));
    }

    /// When a queued pointer utterance next expires, for the speech thread's wait timeout.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.waiting
            .iter()
            .filter(|w| w.kind == Kind::Pointer)
            .map(|w| w.queued_at + POINTER_EXPIRY)
            .min()
    }

    /// False for a core event that happened before the last silence: a slow app's late focus
    /// event must not speak after the user silenced speech. Check it when an event is drained.
    pub fn accepts_event(&self, at: Instant) -> bool {
        self.silenced_at.is_none_or(|silenced| at >= silenced)
    }

    /// An utterance has been given to the backend and not reported finished.
    pub fn is_speaking(&self) -> bool {
        self.current.is_some()
    }

    /// How many utterances wait behind the one speaking.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// A pointer utterance pushed now would be dropped: foreground speech is speaking or queued,
    /// or reading is active (ADR 0013, 0022). The speech thread asks before `PointerEcho` records
    /// what it says, so a word dropped here is spoken on the next rest over it.
    pub fn pointer_blocked(&self) -> bool {
        self.foreground_active() || self.reading_active()
    }

    fn foreground_active(&self) -> bool {
        self.current.is_some_and(|c| c.kind.level() == Level::Foreground)
            || self.waiting.iter().any(|w| w.kind.level() == Level::Foreground)
    }

    fn reading_active(&self) -> bool {
        self.session.is_some()
            || self.current.is_some_and(|c| c.kind == Kind::Reading)
            || self.waiting.iter().any(|w| w.kind == Kind::Reading)
    }

    /// Ends the open reading session, if there is one, and reports that it was cut off. The caller
    /// removes its utterances.
    fn close_session(&mut self) {
        self.close_session_as(ReadProgress::CutOff);
    }

    /// [`close_session`](Self::close_session), reporting `how` it was cut off.
    fn close_session_as(&mut self, how: ReadProgress) {
        if let Some(session) = self.session.take() {
            self.reading_states.push((session, how));
        }
    }

    /// New reading never interrupts foreground speech: it waits its turn, and older background
    /// speech goes, except notes when `keep_notes` is set.
    fn make_way_for_reading(&mut self, ops: &mut Vec<SpeechOp>, keep_notes: bool) {
        let foreground = self.foreground_active();
        self.cut_off(ops, |kind, part| {
            let kept = foreground && kind.level() == Level::Foreground || keep_notes && part == Part::Note;
            !kept
        });
    }

    fn enqueue(&mut self, now: Instant, text: String, kind: Kind, part: Part) {
        self.waiting.push_back(Waiting { text, kind, part, queued_at: now });
        while self.waiting.len() > QUEUE_MAX {
            if let Some(dropped) = self.waiting.pop_front() {
                report_cut_off(&mut self.reading_states, dropped.part);
            }
        }
    }

    /// Removes the queued utterances `cuts` selects, and stops the one speaking if it is
    /// selected. A step among them is reported; a session's sentences are reported together, by
    /// [`close_session`](Self::close_session).
    fn cut_off(&mut self, ops: &mut Vec<SpeechOp>, cuts: impl Fn(Kind, Part) -> bool) {
        if let Some(current) = self.current.take_if(|c| cuts(c.kind, c.part)) {
            report_cut_off(&mut self.reading_states, current.part);
            ops.push(SpeechOp::Stop);
        }
        let states = &mut self.reading_states;
        self.waiting.retain(|w| {
            let cut = cuts(w.kind, w.part);
            if cut {
                report_cut_off(states, w.part);
            }
            !cut
        });
    }

    /// If nothing is speaking, takes the first waiting utterance that has not expired.
    fn start_next(&mut self, now: Instant) -> Option<SpeechOp> {
        if self.current.is_some() {
            return None;
        }
        while let Some(w) = self.waiting.pop_front() {
            if w.expired(now) {
                continue;
            }
            self.next_id = self.next_id.wrapping_add(1);
            let units = w.text.encode_utf16().count() as u32;
            self.current = Some(Current { id: self.next_id, kind: w.kind, part: w.part, units });
            if let Some((session, index)) = w.part.reported_as() {
                self.reading_states.push((session, ReadProgress::Started(index)));
            }
            return Some(SpeechOp::Speak {
                id: self.next_id,
                text: w.text,
                words: w.part.wants_words(),
            });
        }
        None
    }
}

/// Reports a step that was removed before it was spoken to its end (ADR 0034).
fn report_cut_off(states: &mut Vec<(u32, ReadProgress)>, part: Part) {
    if let Part::Step { session, .. } = part {
        states.push((session, ReadProgress::CutOff));
    }
}

/// The speech fields the rules need. Typing echo's mode is passed to `TypingEcho` on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpeechSettings {
    pub enabled: bool,
    pub verbosity: Verbosity,
    /// `tts_caret_echo`: caret moves speak (ADR 0021).
    pub caret_echo: bool,
}

/// What a core event says. A focus event speaks the window title when the window changed and
/// then its control, as one batch (9.5, 9.6a, `wording`); a dialog's text is 9.6b. The text at the
/// caret after a navigation key is one `Kind::Caret` utterance while caret echo is on (ADR 0021);
/// a caret rectangle says nothing. Events carry the text they need, so this stays pure.
pub fn utterances_for(event: &CoreEvent, settings: &SpeechSettings) -> Vec<Utterance> {
    if !settings.enabled {
        return Vec::new();
    }
    match event {
        CoreEvent::FocusChanged { window, window_changed, dialog_changed, control, .. } => {
            focus_utterances(window, *window_changed, *dialog_changed, control.as_ref(), settings.verbosity)
        }
        CoreEvent::WindowRead { app, window, nodes, outcome, .. } => {
            window_read_utterances(app.as_ref(), window, nodes, *outcome, settings.verbosity)
        }
        CoreEvent::ToolbarControl { quiet: true, .. } => Vec::new(),
        CoreEvent::ToolbarControl { title, arrived, entered, control, before, .. } => {
            let title = arrived.then_some(title.as_str());
            crate::wording::toolbar_utterances(title, entered, control, before.as_ref(), settings.verbosity)
        }
        CoreEvent::CaretMoved { .. } | CoreEvent::CaretLost { .. } => Vec::new(),
        // Typing echo keeps state (the word, a dead key), so the speech thread passes these to
        // `typing::TypingEcho` (ADR 0020).
        CoreEvent::KeyTyped { .. } => Vec::new(),
        CoreEvent::CaretText { unit, text, .. } if settings.caret_echo => {
            vec![Utterance::new(Kind::Caret, crate::wording::caret_text(*unit, text.as_str()))]
        }
        CoreEvent::CaretText { .. } => Vec::new(),
        // Mouse echo skips repeats by what was spoken, so the speech thread passes these to
        // `PointerEcho` with the queue's `pointer_blocked` (ADR 0022).
        CoreEvent::PointerText { .. } => Vec::new(),
        // Reading a document is a session in the queue, so the speech thread passes these to
        // `push_reading`, `push_reading_step`, `stop_reading` and `push_reading_note` (ADR 0028,
        // 0034). The states are for the reader thread.
        CoreEvent::ReadingText { .. }
        | CoreEvent::ReadingStep { .. }
        | CoreEvent::ReadingState { .. }
        | CoreEvent::ReadingStop { .. }
        | CoreEvent::ReadingWord { .. }
        | CoreEvent::ReadingNote { .. }
        | CoreEvent::ToolbarFocus { .. } => Vec::new(),
    }
}

/// Which mouse echo is on (ADR 0022). Saved as `tts_mouse_echo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MouseEchoMode {
    Off,
    /// The word under the pointer. A placeholder default until the tester's own use is known (8.3).
    #[default]
    Word,
    /// The line under the pointer.
    Line,
}

impl MouseEchoMode {
    pub const ALL: [MouseEchoMode; 3] = [Self::Off, Self::Word, Self::Line];

    /// The panel's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Word => "Word",
            Self::Line => "Line",
        }
    }

    /// The mode after this one, for the Ctrl+Alt+Shift+M cycle: Off, Word, Line, Off.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Word,
            Self::Word => Self::Line,
            Self::Line => Self::Off,
        }
    }

    /// The text unit the hover thread reads, `None` when off.
    pub fn unit(self) -> Option<PointerUnit> {
        match self {
            Self::Off => None,
            Self::Word => Some(PointerUnit::Word),
            Self::Line => Some(PointerUnit::Line),
        }
    }
}

/// Turns `PointerText` events into `Kind::Pointer` utterances, skipping a repeat of the last thing
/// spoken (ADR 0022). Only what the queue accepted is remembered: an event that arrives while
/// pointer speech is blocked is not, so the same thing speaks on the next rest over it.
#[derive(Debug, Clone, Default)]
pub struct PointerEcho {
    last: Option<u64>,
}

impl PointerEcho {
    pub fn new() -> Self {
        Self::default()
    }

    /// The utterance for `event`, or `None` for any other event, while `blocked`
    /// ([`SpeechQueue::pointer_blocked`]), when it says nothing, or when its key is the last one
    /// spoken.
    pub fn utterance(&mut self, event: &CoreEvent, verbosity: Verbosity, blocked: bool) -> Option<Utterance> {
        let CoreEvent::PointerText { target, key, .. } = event else {
            return None;
        };
        if blocked || self.last == Some(*key) {
            return None;
        }
        let text = crate::wording::pointer_text(target, verbosity);
        if text.trim().is_empty() {
            return None;
        }
        self.last = Some(*key);
        Some(Utterance::new(Kind::Pointer, text))
    }

    /// Forget the last key: run when the mode changes or speech is turned on.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

/// A reading command on a hotkey (roadmap 9.8, ADR 0014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadCommand {
    /// Say the title of the window that has focus.
    Title,
    /// Say the focused item again.
    Item,
}

/// The window and control of the last focus event the speech thread saw, so a reading command can
/// answer without a UI Automation or MSAA call (ADR 0013: the speech thread never asks for more).
/// What it says is what the last focus event carried, so a value that changed since is not
/// reflected. Pure: the thread feeds it events and asks it for utterances.
#[derive(Debug, Clone, Default)]
pub struct FocusMemory {
    last: Option<(WindowInfo, Option<Control>)>,
}

impl FocusMemory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remembers a focus event, also one of our own toolbar (ADR 0077). Other events change
    /// nothing. Call it for every event, also one the queue refuses as late: the focus really did
    /// move.
    pub fn observe(&mut self, event: &CoreEvent) {
        match event {
            CoreEvent::FocusChanged { window, control, .. } => self.last = Some((window.clone(), control.clone())),
            CoreEvent::ToolbarControl { title, control, .. } => {
                self.last = Some((WindowInfo::new(title), Some(control.clone())));
            }
            _ => {}
        }
    }

    /// Forgets everything, for when speech is turned off.
    pub fn clear(&mut self) {
        self.last = None;
    }

    /// What `command` says now: one `Kind::Command` utterance, which cuts off whatever is
    /// speaking. Nothing while speech is off.
    pub fn utterances(&self, command: ReadCommand, settings: &SpeechSettings) -> Vec<Utterance> {
        if !settings.enabled {
            return Vec::new();
        }
        let last = self.last.as_ref();
        read_command_utterances(command, last.map(|(w, _)| w), last.and_then(|(_, c)| c.as_ref()), settings.verbosity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{AppId, CaretSource};
    use crate::focus::{Control, FocusSource, Password, Role, WindowInfo};
    use crate::ScreenRect;

    fn t0() -> Instant {
        // One fixed base per test; offsets are added to it.
        Instant::now()
    }

    fn pointer_event(key: u64, text: &str) -> CoreEvent {
        CoreEvent::PointerText {
            at: Instant::now(),
            app: AppId { pid: 1, exe: "notepad.exe".into() },
            target: crate::events::PointerTarget::Text {
                unit: PointerUnit::Word,
                text: crate::events::HiddenText(text.into()),
            },
            key,
        }
    }

    fn echo(e: &mut PointerEcho, event: &CoreEvent, blocked: bool) -> Option<String> {
        e.utterance(event, Verbosity::Normal, blocked).map(|u| {
            assert_eq!(u.kind, Kind::Pointer);
            u.text
        })
    }

    #[test]
    fn pointer_echo_new_key_speaks() {
        let mut e = PointerEcho::new();
        assert_eq!(echo(&mut e, &pointer_event(1, "hello "), false).as_deref(), Some("hello"));
        assert_eq!(echo(&mut e, &pointer_event(2, "world"), false).as_deref(), Some("world"));
    }

    #[test]
    fn pointer_echo_repeat_is_silent() {
        let mut e = PointerEcho::new();
        assert!(echo(&mut e, &pointer_event(1, "hello"), false).is_some());
        assert_eq!(echo(&mut e, &pointer_event(1, "hello"), false), None);
        // Back to it after something else: it speaks again.
        assert!(echo(&mut e, &pointer_event(2, "world"), false).is_some());
        assert!(echo(&mut e, &pointer_event(1, "hello"), false).is_some());
    }

    #[test]
    fn pointer_echo_blocked_is_not_recorded() {
        let mut e = PointerEcho::new();
        assert_eq!(echo(&mut e, &pointer_event(1, "hello"), true), None);
        assert_eq!(echo(&mut e, &pointer_event(1, "hello"), false).as_deref(), Some("hello"));
    }

    #[test]
    fn pointer_echo_reset_speaks_again() {
        let mut e = PointerEcho::new();
        assert!(echo(&mut e, &pointer_event(1, "hello"), false).is_some());
        e.reset();
        assert!(echo(&mut e, &pointer_event(1, "hello"), false).is_some());
    }

    #[test]
    fn pointer_echo_empty_wording_is_not_recorded() {
        let mut e = PointerEcho::new();
        assert!(echo(&mut e, &pointer_event(1, "hello"), false).is_some());
        assert_eq!(echo(&mut e, &pointer_event(2, " \r\n"), false), None);
        // The blank key was not recorded, so the last spoken key is still 1.
        assert_eq!(echo(&mut e, &pointer_event(1, "hello"), false), None);
    }

    #[test]
    fn pointer_echo_ignores_other_events() {
        let mut e = PointerEcho::new();
        let lost = CoreEvent::CaretLost { at: Instant::now(), app: AppId { pid: 1, exe: "a.exe".into() } };
        assert_eq!(echo(&mut e, &lost, false), None);
        assert!(echo(&mut e, &pointer_event(1, "hello"), false).is_some());
    }

    #[test]
    fn pointer_text_event_has_no_utterance() {
        let settings = SpeechSettings { enabled: true, verbosity: Verbosity::Normal, caret_echo: true };
        assert!(utterances_for(&pointer_event(1, "hello"), &settings).is_empty());
    }

    #[test]
    fn pointer_blocked_truth_table() {
        let t = t0();
        let mut q = SpeechQueue::new();
        assert!(!q.pointer_blocked(), "idle");

        q.push(t, Utterance::new(Kind::Pointer, "word"));
        assert!(!q.pointer_blocked(), "pointer speaking");

        q.push(t, Utterance::new(Kind::Focus, "OK, button"));
        assert!(q.pointer_blocked(), "focus speaking");
        q.push(t, Utterance::new(Kind::Typing, "a"));
        assert!(q.pointer_blocked(), "typing speaking");

        q.silence(t);
        assert!(!q.pointer_blocked(), "after silence");

        q.push(t, Utterance::new(Kind::Reading, "a sentence"));
        assert!(q.pointer_blocked(), "reading speaking");
        q.silence(t);

        // Foreground queued behind a speaking batch item.
        q.push_batch(t, vec![Utterance::new(Kind::Focus, "Title"), Utterance::new(Kind::Focus, "OK")]);
        assert!(q.is_speaking() && q.waiting() == 1);
        assert!(q.pointer_blocked(), "focus queued");

        // The rule push uses: a pointer push while blocked is dropped.
        assert!(q.push(t, Utterance::new(Kind::Pointer, "word")).is_empty());
        assert_eq!(q.waiting(), 1);
    }

    #[test]
    fn mouse_echo_mode_cycles() {
        assert_eq!(MouseEchoMode::default(), MouseEchoMode::Word);
        assert_eq!(MouseEchoMode::Off.next(), MouseEchoMode::Word);
        assert_eq!(MouseEchoMode::Word.next(), MouseEchoMode::Line);
        assert_eq!(MouseEchoMode::Line.next(), MouseEchoMode::Off);
        assert_eq!(MouseEchoMode::Off.unit(), None);
        assert_eq!(MouseEchoMode::Word.unit(), Some(PointerUnit::Word));
        assert_eq!(MouseEchoMode::Line.unit(), Some(PointerUnit::Line));
        assert_eq!(MouseEchoMode::ALL.map(MouseEchoMode::label), ["Off", "Word", "Line"]);
    }

    fn ms(base: Instant, n: u64) -> Instant {
        base + Duration::from_millis(n)
    }

    fn u(kind: Kind, text: &str) -> Utterance {
        Utterance::new(kind, text)
    }

    fn speak(id: u32, text: &str) -> SpeechOp {
        SpeechOp::Speak { id, text: text.into(), words: false }
    }

    /// A sentence of a document, whose words are wanted.
    fn sentence(id: u32, text: &str) -> SpeechOp {
        SpeechOp::Speak { id, text: text.into(), words: true }
    }

    #[test]
    fn levels_follow_the_adr_table() {
        for k in [Kind::Command, Kind::Focus, Kind::Typing, Kind::Caret, Kind::Test, Kind::Launch] {
            assert_eq!(k.level(), Level::Foreground, "{k:?}");
        }
        for k in [Kind::Pointer, Kind::Reading] {
            assert_eq!(k.level(), Level::Background, "{k:?}");
        }
    }

    #[test]
    fn an_idle_queue_speaks_at_once_with_an_id() {
        let mut q = SpeechQueue::new();
        let ops = q.push(t0(), u(Kind::Focus, "OK button"));
        assert_eq!(ops, vec![speak(1, "OK button")]);
        assert!(q.is_speaking());
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn empty_text_speaks_nothing_and_cuts_nothing_off() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "one"));
        assert!(q.push(b, u(Kind::Command, "")).is_empty());
        assert!(q.push(b, u(Kind::Command, "  \n")).is_empty());
        assert!(q.push_batch(b, vec![]).is_empty());
        assert!(q.is_speaking());
    }

    #[test]
    fn foreground_cuts_off_the_speaking_one_and_everything_queued() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Focus, "one"), u(Kind::Typing, "two"), u(Kind::Typing, "three")]);
        assert_eq!(q.waiting(), 2);
        let ops = q.push(b, u(Kind::Command, "four"));
        assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "four")]);
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn every_foreground_kind_cuts_off_every_kind() {
        let b = t0();
        for first in [Kind::Command, Kind::Focus, Kind::Typing, Kind::Caret, Kind::Test, Kind::Reading]
        {
            for second in
                [Kind::Command, Kind::Focus, Kind::Typing, Kind::Caret, Kind::Test, Kind::Launch]
            {
                let mut q = SpeechQueue::new();
                q.push(b, u(first, "a"));
                let ops = q.push(b, u(second, "b"));
                assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "b")], "{first:?} then {second:?}");
            }
        }
    }

    #[test]
    fn launch_cuts_off_everything() {
        let b = t0();
        for first in
            [Kind::Command, Kind::Focus, Kind::Typing, Kind::Caret, Kind::Test, Kind::Pointer, Kind::Launch]
        {
            let mut q = SpeechQueue::new();
            q.push_batch(b, vec![u(first, "a"), u(first, "more")]);
            let ops = q.push(b, u(Kind::Launch, "line"));
            assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "line")], "{first:?}");
            assert_eq!(q.waiting(), 0, "{first:?}");
        }
        // A reading session too, reported once.
        let mut q = in_session(b);
        q.push_reading(b, 7, 1, "Two.", false);
        assert_eq!(q.push(b, u(Kind::Launch, "line")), vec![SpeechOp::Stop, speak(2, "line")]);
        assert_eq!(q.waiting(), 0);
        assert_eq!(q.take_reading_states(), vec![(7, CutOff)]);
    }

    #[test]
    fn focus_waits_behind_the_launch_line() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.push(b, u(Kind::Launch, "line")), vec![speak(1, "line")]);
        let ops = q.push_batch(b, vec![u(Kind::Focus, "title"), u(Kind::Focus, "control")]);
        assert_eq!(ops, vec![], "the line is not stopped");
        assert_eq!(q.waiting(), 2);
        assert_eq!(q.finished(b, 1), vec![speak(2, "title")]);
        assert_eq!(q.finished(b, 2), vec![speak(3, "control")]);
        assert_eq!(q.finished(b, 3), vec![]);
    }

    #[test]
    fn a_newer_focus_replaces_the_one_waiting_behind_the_launch_line() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        q.push_batch(b, vec![u(Kind::Focus, "old title"), u(Kind::Focus, "old control")]);
        assert_eq!(q.push(b, u(Kind::Focus, "new")), vec![]);
        assert_eq!(q.waiting(), 1);
        assert_eq!(q.finished(b, 1), vec![speak(2, "new")]);
        assert_eq!(q.finished(b, 2), vec![]);
    }

    #[test]
    fn typing_caret_command_test_and_silence_cut_the_launch_line() {
        let b = t0();
        for kind in [Kind::Typing, Kind::Caret, Kind::Command, Kind::Test] {
            let mut q = SpeechQueue::new();
            q.push(b, u(Kind::Launch, "line"));
            q.push(b, u(Kind::Focus, "waiting"));
            assert_eq!(q.push(b, u(kind, "x")), vec![SpeechOp::Stop, speak(2, "x")], "{kind:?}");
            assert_eq!(q.waiting(), 0, "{kind:?}");
        }
        // A step key and a note that answers a key are commands too.
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        assert_eq!(q.push_reading_step(b, 7, "word", false), vec![SpeechOp::Stop, speak(2, "word")]);
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        assert_eq!(
            q.push_reading_note(b, ReadNote::Nothing),
            vec![SpeechOp::Stop, speak(2, reading_note(ReadNote::Nothing))]
        );
        // Silence, with a focus batch waiting behind the line.
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        q.push(b, u(Kind::Focus, "waiting"));
        assert_eq!(q.silence(b), vec![SpeechOp::Stop]);
        assert!(!q.is_speaking());
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn pointer_is_dropped_while_the_launch_line_speaks() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        assert!(q.pointer_blocked());
        assert_eq!(q.push(b, u(Kind::Pointer, "link")), vec![]);
        assert_eq!(q.waiting(), 0);
        assert_eq!(q.finished(b, 1), vec![]);
        assert!(!q.pointer_blocked());
    }

    #[test]
    fn focus_cuts_everything_when_no_launch_line_is_there() {
        let b = t0();
        for first in [Kind::Command, Kind::Focus, Kind::Typing, Kind::Caret, Kind::Test, Kind::Pointer] {
            let mut q = SpeechQueue::new();
            q.push_batch(b, vec![u(first, "a"), u(first, "more")]);
            let ops = q.push(b, u(Kind::Focus, "b"));
            assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "b")], "{first:?}");
            assert_eq!(q.waiting(), 0, "{first:?}");
        }
        // A reading session is cut off and reported once.
        let mut q = in_session(b);
        q.push_reading(b, 7, 1, "Two.", false);
        assert_eq!(q.push(b, u(Kind::Focus, "b")), vec![SpeechOp::Stop, speak(2, "b")]);
        assert_eq!(q.waiting(), 0);
        assert_eq!(q.take_reading_states(), vec![(7, CutOffByFocus)]);
        // The launch line finished: focus speech is as before.
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        q.finished(b, 1);
        q.push(b, u(Kind::Typing, "a"));
        assert_eq!(q.push(b, u(Kind::Focus, "b")), vec![SpeechOp::Stop, speak(3, "b")]);
    }

    #[test]
    fn a_focus_batch_behind_the_launch_line_closes_the_reading_session() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        // A session opens behind the line, as behind any foreground speech.
        assert_eq!(q.push_reading(b, 7, 0, "One.", false), vec![]);
        assert_eq!(q.push(b, u(Kind::Focus, "OK, button")), vec![], "the line is not stopped");
        assert_eq!(q.take_reading_states(), vec![(7, CutOffByFocus)]);
        assert_eq!(q.push_reading(b, 7, 1, "Two.", false), vec![], "its session is closed");
        assert_eq!(q.finished(b, 1), vec![speak(2, "OK, button")]);
        assert_eq!(q.finished(b, 2), vec![]);
        assert!(q.take_reading_states().is_empty(), "reported once");
    }

    #[test]
    fn queued_utterances_play_in_order_as_finished_reports_arrive() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Focus, "title"), u(Kind::Focus, "text"), u(Kind::Focus, "end")]);
        assert_eq!(q.waiting(), 2);
        assert_eq!(q.finished(b, 1), vec![speak(2, "text")]);
        assert_eq!(q.finished(b, 2), vec![speak(3, "end")]);
        assert_eq!(q.finished(b, 3), vec![]);
        assert!(!q.is_speaking());
    }

    #[test]
    fn a_batch_cuts_off_what_its_first_item_says() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Typing, "x"));
        let ops = q.push_batch(b, vec![u(Kind::Focus, "dialog"), u(Kind::Focus, "text")]);
        assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "dialog")]);
        assert_eq!(q.waiting(), 1);
    }

    #[test]
    fn a_later_foreground_push_cuts_off_the_rest_of_a_batch() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Focus, "title"), u(Kind::Focus, "text")]);
        let ops = q.push(b, u(Kind::Typing, "a"));
        assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "a")]);
        assert_eq!(q.finished(b, 2), vec![]);
    }

    #[test]
    fn pointer_is_dropped_while_foreground_speaks() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "dialog"));
        assert_eq!(q.push(b, u(Kind::Pointer, "button")), vec![]);
        assert_eq!(q.waiting(), 0);
        // The foreground utterance finishes with nothing queued behind it.
        assert_eq!(q.finished(b, 1), vec![]);
    }

    #[test]
    fn pointer_is_dropped_while_foreground_is_queued() {
        let b = t0();
        let mut q = SpeechQueue::new();
        // A pointer utterance speaks, then a foreground batch cuts it off and queues behind its
        // first item: foreground is both speaking and queued here, so check each state.
        q.push(b, u(Kind::Pointer, "link"));
        q.push_batch(b, vec![u(Kind::Focus, "title"), u(Kind::Focus, "text")]);
        assert_eq!(q.push(b, u(Kind::Pointer, "button")), vec![]);
        assert_eq!(q.waiting(), 1);
        // Once "title" finishes, "text" is speaking and still foreground.
        q.finished(b, 2);
        assert_eq!(q.push(b, u(Kind::Pointer, "button")), vec![]);
    }

    #[test]
    fn pointer_replaces_pointer_and_speaks_when_idle() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.push(b, u(Kind::Pointer, "one")), vec![speak(1, "one")]);
        assert_eq!(
            q.push(ms(b, 100), u(Kind::Pointer, "two")),
            vec![SpeechOp::Stop, speak(2, "two")]
        );
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn a_pointer_batch_replaces_pointer_speech_and_queues_in_order() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Pointer, "old"));
        let ops = q.push_batch(b, vec![u(Kind::Pointer, "name"), u(Kind::Pointer, "role")]);
        assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "name")]);
        assert_eq!(q.finished(b, 2), vec![speak(3, "role")]);
    }

    #[test]
    fn a_dropped_pointer_batch_is_dropped_whole() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Command, "title"));
        assert_eq!(q.push_batch(b, vec![u(Kind::Pointer, "a"), u(Kind::Pointer, "b")]), vec![]);
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn a_waiting_pointer_utterance_expires_after_one_second() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Pointer, "name"), u(Kind::Pointer, "role")]);
        // "role" waits behind "name". Just before the limit it still speaks.
        let mut early = SpeechQueue::new();
        early.push_batch(b, vec![u(Kind::Pointer, "name"), u(Kind::Pointer, "role")]);
        assert_eq!(early.finished(ms(b, 999), 1), vec![speak(2, "role")]);
        // At the limit it is dropped instead.
        assert_eq!(q.finished(ms(b, 1000), 1), vec![]);
        assert!(!q.is_speaking());
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn expiry_applies_to_pointer_only() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Focus, "title"), u(Kind::Focus, "text")]);
        assert_eq!(q.finished(ms(b, 60_000), 1), vec![speak(2, "text")]);
    }

    #[test]
    fn tick_prunes_expired_pointer_utterances_and_next_deadline_names_them() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.next_deadline(), None);
        q.push_batch(b, vec![u(Kind::Pointer, "name"), u(Kind::Pointer, "role")]);
        assert_eq!(q.next_deadline(), Some(ms(b, 1000)));
        q.tick(ms(b, 999));
        assert_eq!(q.waiting(), 1);
        q.tick(ms(b, 1000));
        assert_eq!(q.waiting(), 0);
        assert_eq!(q.next_deadline(), None);
        assert!(q.is_speaking());
    }

    #[test]
    fn foreground_never_expires_and_has_no_deadline() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Focus, "a"), u(Kind::Focus, "b")]);
        assert_eq!(q.next_deadline(), None);
        q.tick(ms(b, 10_000));
        assert_eq!(q.waiting(), 1);
    }

    #[test]
    fn reading_speaks_when_idle_and_a_new_reading_replaces_it() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.push(b, u(Kind::Reading, "page one")), vec![speak(1, "page one")]);
        assert_eq!(
            q.push(b, u(Kind::Reading, "page two")),
            vec![SpeechOp::Stop, speak(2, "page two")]
        );
    }

    #[test]
    fn reading_cuts_off_pointer_speech() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Pointer, "link"));
        assert_eq!(
            q.push(b, u(Kind::Reading, "text")),
            vec![SpeechOp::Stop, speak(2, "text")]
        );
    }

    #[test]
    fn pointer_never_interrupts_reading() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Reading, "one"), u(Kind::Reading, "two")]);
        assert_eq!(q.push(b, u(Kind::Pointer, "link")), vec![]);
        assert_eq!(q.finished(b, 1), vec![speak(2, "two")]);
    }

    #[test]
    fn reading_waits_behind_foreground_and_a_later_foreground_drops_it() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Command, "reading from caret"));
        assert_eq!(q.push(b, u(Kind::Reading, "text")), vec![]);
        assert_eq!(q.waiting(), 1);
        // Foreground finishes: reading starts.
        assert_eq!(q.finished(b, 1), vec![speak(2, "text")]);

        // Reading queued behind foreground is dropped by the next foreground push.
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Command, "a"));
        q.push(b, u(Kind::Reading, "text"));
        assert_eq!(q.push(b, u(Kind::Typing, "b")), vec![SpeechOp::Stop, speak(2, "b")]);
        assert_eq!(q.finished(b, 2), vec![]);
    }

    #[test]
    fn a_new_reading_behind_foreground_replaces_the_waiting_one() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Command, "a"));
        q.push(b, u(Kind::Reading, "old"));
        q.push(b, u(Kind::Reading, "new"));
        assert_eq!(q.waiting(), 1);
        assert_eq!(q.finished(b, 1), vec![speak(2, "new")]);
    }

    // --- Reading a document (ADR 0028) ---

    use ReadProgress::{CutOff, CutOffByFocus, Finished, Started, Word};

    /// A queue in session 7 with sentence 0 speaking as utterance 1; its report is taken.
    fn in_session(b: Instant) -> SpeechQueue {
        let mut q = SpeechQueue::new();
        assert_eq!(q.push_reading(b, 7, 0, "One.", false), vec![sentence(1, "One.")]);
        assert_eq!(q.take_reading_states(), vec![(7, Started(0))]);
        q
    }

    fn span(start: u32, len: u32) -> WordSpan {
        WordSpan { start, len }
    }

    #[test]
    fn a_word_of_the_sentence_being_spoken_is_reported() {
        let b = t0();
        let mut q = in_session(b);
        q.word(1, span(0, 3));
        assert_eq!(q.take_reading_states(), vec![(7, Word(0, span(0, 3)))]);
        q.push_reading(b, 7, 1, "Two.", true);
        q.word(1, span(0, 3));
        q.finished(b, 1);
        q.word(2, span(0, 3));
        // Each in its place between the other reports.
        assert_eq!(
            q.take_reading_states(),
            vec![(7, Word(0, span(0, 3))), (7, Finished(0)), (7, Started(1)), (7, Word(1, span(0, 3)))]
        );
    }

    #[test]
    fn only_the_newest_word_is_kept() {
        let mut q = in_session(t0());
        q.word(1, span(0, 1));
        q.word(1, span(1, 1));
        q.word(1, span(2, 2));
        assert_eq!(q.take_reading_states(), vec![(7, Word(0, span(2, 2)))]);
    }

    #[test]
    fn a_word_outside_the_text_is_dropped() {
        let mut q = SpeechQueue::new();
        // 7 UTF-16 units: "é" is one, the emoji two.
        q.push_reading(t0(), 7, 0, "né 😀 a", true);
        q.take_reading_states();
        for bad in [span(6, 2), span(7, 1), span(0, 0), span(u32::MAX, 2)] {
            q.word(1, bad);
            assert!(q.take_reading_states().is_empty(), "{bad:?}");
        }
        q.word(1, span(6, 1));
        assert_eq!(q.take_reading_states(), vec![(7, Word(0, span(6, 1)))]);
    }

    #[test]
    fn a_word_of_a_cut_off_or_other_utterance_is_ignored() {
        let b = t0();
        let mut q = in_session(b);
        q.word(9, span(0, 3));
        assert!(q.take_reading_states().is_empty(), "never given out");
        q.push(b, u(Kind::Command, "Title"));
        q.word(1, span(0, 3));
        q.word(2, span(0, 3));
        assert_eq!(q.take_reading_states(), vec![(7, CutOff)], "cut off, and not a sentence");
    }

    #[test]
    fn only_reading_sentences_ask_for_words() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.push_reading(b, 7, 0, "One.", false), vec![sentence(1, "One.")]);
        q.push_reading_note(b, ReadNote::End);
        assert_eq!(q.finished(b, 1), vec![speak(2, "End of text")]);
        for kind in
            [Kind::Command, Kind::Focus, Kind::Typing, Kind::Caret, Kind::Test, Kind::Pointer, Kind::Launch]
        {
            let ops = SpeechQueue::new().push(b, u(kind, "Hello"));
            assert_eq!(ops, vec![speak(1, "Hello")], "{kind:?}");
        }
    }

    #[test]
    fn reading_appends_to_its_open_session() {
        let b = t0();
        let mut q = in_session(b);
        assert_eq!(q.push_reading(b, 7, 1, "Two.", false), vec![]);
        assert_eq!(q.finished(b, 1), vec![sentence(2, "Two.")]);
        assert_eq!(q.take_reading_states(), vec![(7, Finished(0)), (7, Started(1))]);
        // A sentence that comes after the last one finished starts at once.
        assert_eq!(q.finished(b, 2), vec![]);
        assert_eq!(q.push_reading(b, 7, 2, "Three.", true), vec![sentence(3, "Three.")]);
        assert_eq!(q.take_reading_states(), vec![(7, Finished(1)), (7, Started(2))]);
        assert!(q.take_reading_states().is_empty(), "taken once");
    }

    #[test]
    fn a_session_opens_behind_foreground_speech() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "Document"));
        assert_eq!(q.push_reading(b, 7, 0, "One.", false), vec![]);
        assert!(q.take_reading_states().is_empty(), "not started yet");
        assert_eq!(q.finished(b, 1), vec![sentence(2, "One.")]);
        assert_eq!(q.take_reading_states(), vec![(7, Started(0))]);
    }

    #[test]
    fn a_session_cut_off_while_it_waits_is_reported() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "Document"));
        q.push_reading(b, 7, 0, "One.", false);
        assert_eq!(q.push(b, u(Kind::Typing, "a")), vec![SpeechOp::Stop, speak(2, "a")]);
        assert_eq!(q.take_reading_states(), vec![(7, CutOff)]);
        assert_eq!(q.finished(b, 2), vec![]);
    }

    #[test]
    fn a_late_index_after_a_cut_is_dropped() {
        let b = t0();
        let mut q = in_session(b);
        q.push(b, u(Kind::Focus, "OK, button"));
        assert_eq!(q.push_reading(b, 7, 1, "Two.", false), vec![]);
        assert_eq!(q.waiting(), 0);
        assert_eq!(q.finished(b, 2), vec![]);
        // Nor does another session's sentence join an open one.
        let mut q = in_session(b);
        assert_eq!(q.push_reading(b, 6, 1, "Old.", false), vec![]);
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn the_gap_between_sentences_blocks_the_pointer() {
        let b = t0();
        let mut q = in_session(b);
        q.finished(b, 1);
        assert!(!q.is_speaking());
        assert!(q.pointer_blocked());
        assert!(q.push(b, u(Kind::Pointer, "link")).is_empty());
        assert_eq!(q.push_reading(b, 7, 1, "Two.", false), vec![sentence(2, "Two.")]);
    }

    #[test]
    fn the_last_sentence_closes_the_session() {
        let b = t0();
        let mut q = in_session(b);
        q.push_reading(b, 7, 1, "Two.", true);
        q.finished(b, 1);
        assert!(q.pointer_blocked());
        q.finished(b, 2);
        assert!(!q.pointer_blocked());
        assert_eq!(q.take_reading_states(), vec![(7, Finished(0)), (7, Started(1)), (7, Finished(1))]);
        // It ended by itself, so nothing is cut off later.
        q.silence(b);
        q.push(b, u(Kind::Focus, "OK"));
        assert!(q.take_reading_states().is_empty());
    }

    #[test]
    fn cut_off_comes_once() {
        let b = t0();
        for kind in [Kind::Command, Kind::Focus, Kind::Typing, Kind::Caret, Kind::Test, Kind::Launch] {
            let mut q = in_session(b);
            q.push_reading(b, 7, 1, "Two.", false);
            assert_eq!(q.push(b, u(kind, "x")), vec![SpeechOp::Stop, speak(2, "x")], "{kind:?}");
            q.silence(b);
            q.push(b, u(kind, "y"));
            // The cut sentence's own late report adds nothing.
            q.finished(b, 1);
            let how = if kind == Kind::Focus { CutOffByFocus } else { CutOff };
            assert_eq!(q.take_reading_states(), vec![(7, how)], "{kind:?}");
        }
        // Text with nothing to say cuts nothing off.
        let mut q = in_session(b);
        q.push(b, u(Kind::Focus, " "));
        assert!(q.take_reading_states().is_empty());
    }

    // --- What cut the session off (ADR 0049) ---

    #[test]
    fn a_focus_batch_reports_cut_off_by_focus() {
        let b = t0();
        // While a sentence speaks.
        let mut q = in_session(b);
        q.push_batch(b, vec![u(Kind::Focus, "Title"), u(Kind::Focus, "Document")]);
        assert_eq!(q.take_reading_states(), vec![(7, CutOffByFocus)]);
        // Between two sentences.
        let mut q = in_session(b);
        q.finished(b, 1);
        q.push(b, u(Kind::Focus, "Document"));
        assert_eq!(q.take_reading_states(), vec![(7, Finished(0)), (7, CutOffByFocus)]);
        // The resumed session waits behind the announcement.
        assert_eq!(q.push_reading(b, 8, 0, "One.", false), vec![]);
        assert_eq!(q.finished(b, 2), vec![sentence(3, "One.")]);
    }

    #[test]
    fn other_kinds_report_cut_off() {
        let b = t0();
        for kind in [Kind::Command, Kind::Typing, Kind::Caret, Kind::Test, Kind::Launch] {
            let mut q = in_session(b);
            q.push(b, u(kind, "x"));
            assert_eq!(q.take_reading_states(), vec![(7, CutOff)], "{kind:?}");
        }
        let mut q = in_session(b);
        q.push_reading_step(b, 8, "Step.", false);
        assert_eq!(q.take_reading_states(), vec![(7, CutOff), (8, Started(0))], "a step");
        let mut q = in_session(b);
        q.stop_reading(b, 7);
        assert_eq!(q.take_reading_states(), vec![(7, CutOff)], "the reader stopped it");
        let mut q = in_session(b);
        q.silence(b);
        assert_eq!(q.take_reading_states(), vec![(7, CutOff)], "silence");
        let mut q = in_session(b);
        q.push_reading(b, 8, 0, "New.", false);
        assert_eq!(q.take_reading_states(), vec![(7, CutOff), (8, Started(0))], "a new session");
        // Focus speech after one of them finds no session to report.
        q.silence(b);
        q.take_reading_states();
        q.push(b, u(Kind::Focus, "Document"));
        assert!(q.take_reading_states().is_empty());
    }

    #[test]
    fn a_step_cut_by_focus_reports_cut_off() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_reading_step(b, 8, "Step.", false);
        q.take_reading_states();
        q.push(b, u(Kind::Focus, "OK, button"));
        assert_eq!(q.take_reading_states(), vec![(8, CutOff)]);
    }

    #[test]
    fn a_focus_batch_behind_the_launch_line_reports_cut_off_by_focus() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Launch, "line"));
        q.push_reading(b, 7, 0, "One.", false);
        assert_eq!(q.push(b, u(Kind::Focus, "Document")), vec![], "the line is not stopped");
        assert_eq!(q.take_reading_states(), vec![(7, CutOffByFocus)]);
        // The resumed session waits behind the line and the announcement.
        assert_eq!(q.push_reading(b, 8, 0, "One.", false), vec![]);
        assert_eq!(q.finished(b, 1), vec![speak(2, "Document")]);
        assert_eq!(q.finished(b, 2), vec![sentence(3, "One.")]);
    }

    #[test]
    fn silence_in_the_gap_cuts_off() {
        let b = t0();
        let mut q = in_session(b);
        q.finished(b, 1);
        assert_eq!(q.silence(b), vec![], "nothing was speaking");
        assert_eq!(q.take_reading_states(), vec![(7, Finished(0)), (7, CutOff)]);
        assert!(!q.pointer_blocked());
    }

    #[test]
    fn a_new_session_cuts_off_the_old_one() {
        let b = t0();
        let mut q = in_session(b);
        q.push_reading(b, 7, 1, "Two.", false);
        q.push_reading_note(b, ReadNote::Skipped);
        assert_eq!(q.push_reading(b, 8, 0, "New.", false), vec![SpeechOp::Stop, sentence(2, "New.")]);
        assert_eq!(q.waiting(), 0, "the old session's note goes with it");
        assert_eq!(q.take_reading_states(), vec![(7, CutOff), (8, Started(0))]);
    }

    #[test]
    fn stop_reading_cuts_only_its_session() {
        let b = Instant::now();
        let mut q = SpeechQueue::new();
        q.push_reading(b, 7, 0, "One.", false);
        q.push_reading(b, 7, 1, "Two.", false);
        assert_eq!(q.stop_reading(b, 6), vec![], "an older session");
        assert!(q.is_speaking());
        assert_eq!(q.stop_reading(b, 7), vec![SpeechOp::Stop]);
        assert_eq!(q.waiting(), 0);
        assert!(!q.pointer_blocked(), "mouse echo speaks again");
        assert_eq!(q.push_reading(b, 7, 2, "Three.", false), vec![], "a late sentence");
        // No silence: a press made before the stop is not refused.
        assert!(q.accepts_event(b));
        assert_eq!(q.push_reading(b, 8, 0, "New.", false), vec![sentence(2, "New.")]);
    }

    #[test]
    fn stop_reading_keeps_foreground_speech() {
        let b = Instant::now();
        let mut q = SpeechQueue::new();
        q.push_reading(b, 7, 0, "One.", false);
        q.push(b, u(Kind::Focus, "Save, button"));
        assert_eq!(q.stop_reading(b, 7), vec![], "the announcement goes on");
        assert!(q.is_speaking());

        // A session still waiting behind foreground speech goes without touching it.
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "Save, button"));
        q.push_reading(b, 7, 0, "One.", false);
        assert_eq!(q.stop_reading(b, 7), vec![]);
        assert!(q.is_speaking());
        assert_eq!(q.waiting(), 0);
    }

    #[test]
    fn stop_reading_reports_one_cut_off() {
        let b = Instant::now();
        let mut q = SpeechQueue::new();
        q.push_reading(b, 7, 0, "One.", false);
        q.take_reading_states();
        q.stop_reading(b, 7);
        q.stop_reading(b, 7);
        q.silence(b);
        assert_eq!(q.take_reading_states(), vec![(7, ReadProgress::CutOff)]);
    }

    #[test]
    fn a_note_does_not_cut_off_reading() {
        let b = t0();
        let mut q = in_session(b);
        assert_eq!(q.push_reading_note(b, ReadNote::Skipped), vec![]);
        q.push_reading(b, 7, 1, "Two.", true);
        assert_eq!(q.finished(b, 1), vec![speak(2, "Part not read")]);
        assert_eq!(q.finished(b, 2), vec![sentence(3, "Two.")]);
        // A note after the last sentence, then the end: both are spoken.
        q.push_reading_note(b, ReadNote::Skipped);
        assert_eq!(q.finished(b, 3), vec![speak(4, "Part not read")]);
        assert_eq!(q.push_reading_note(b, ReadNote::End), vec![]);
        assert_eq!(q.finished(b, 4), vec![speak(5, "End of text")]);
        assert_eq!(
            q.take_reading_states(),
            vec![(7, Finished(0)), (7, Started(1)), (7, Finished(1))],
            "notes are not reported"
        );
    }

    #[test]
    fn a_note_before_the_first_sentence_is_kept() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.push_reading_note(b, ReadNote::Skipped), vec![speak(1, "Part not read")]);
        assert_eq!(q.push_reading(b, 7, 0, "One.", false), vec![]);
        assert_eq!(q.finished(b, 1), vec![sentence(2, "One.")]);
        // The same behind foreground speech.
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "Document"));
        q.push_reading_note(b, ReadNote::Skipped);
        q.push_reading(b, 7, 0, "One.", false);
        assert_eq!(q.finished(b, 1), vec![speak(2, "Part not read")]);
        assert_eq!(q.finished(b, 2), vec![sentence(3, "One.")]);
    }

    #[test]
    fn a_note_that_answers_the_key_is_a_command() {
        let b = t0();
        for note in [ReadNote::Nothing, ReadNote::OwnWindow, ReadNote::Password, ReadNote::Hung] {
            let mut q = in_session(b);
            assert_eq!(q.push_reading_note(b, note), vec![SpeechOp::Stop, speak(2, reading_note(note))]);
            assert_eq!(q.take_reading_states(), vec![(7, CutOff)], "{note:?}");
        }
    }

    #[test]
    fn a_note_cuts_off_pointer_speech_and_waits_behind_foreground() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Pointer, "link"));
        assert_eq!(q.push_reading_note(b, ReadNote::End), vec![SpeechOp::Stop, speak(2, "End of text")]);
        assert_eq!(q.push(b, u(Kind::Typing, "a")), vec![SpeechOp::Stop, speak(3, "a")]);
        assert_eq!(q.push_reading_note(b, ReadNote::End), vec![]);
        assert_eq!(q.finished(b, 3), vec![speak(4, "End of text")]);
    }

    #[test]
    fn step_notes_cut_off_speech() {
        let b = t0();
        for (note, words) in [
            (ReadNote::Top, "Top of text"),
            (ReadNote::StepEnd, "End of text"),
            (ReadNote::StepSkipped, "Part not read"),
        ] {
            let mut q = in_session(b);
            assert_eq!(q.push_reading_note(b, note), vec![SpeechOp::Stop, speak(2, words)]);
            assert_eq!(q.take_reading_states(), vec![(7, CutOff)], "{note:?}");
            // The step before is cut off too.
            assert_eq!(q.push_reading_note(b, note), vec![SpeechOp::Stop, speak(3, words)]);
        }
    }

    // --- Steps (ADR 0034) ---

    /// What a step of session 8 asks for, spoken as utterance `id`.
    fn stepped(id: u32, text: &str, words: bool) -> SpeechOp {
        SpeechOp::Speak { id, text: text.into(), words }
    }

    #[test]
    fn reading_step_gives_no_utterance() {
        let settings = SpeechSettings { enabled: true, verbosity: Verbosity::Normal, caret_echo: true };
        for unit in crate::reading::ReadUnit::ALL {
            let step = CoreEvent::ReadingStep {
                at: Instant::now(),
                app: AppId { pid: 1, exe: "notepad.exe".into() },
                session: 1,
                unit,
                text: crate::events::HiddenText("One.\r".into()),
            };
            assert!(utterances_for(&step, &settings).is_empty(), "{unit:?}");
        }
    }

    #[test]
    fn step_reports_started_words_and_finished() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.push_reading_step(b, 8, "One two.", true), vec![stepped(1, "One two.", true)]);
        assert_eq!(q.take_reading_states(), vec![(8, Started(0))]);
        q.word(1, span(0, 3));
        assert_eq!(q.take_reading_states(), vec![(8, Word(0, span(0, 3)))]);
        q.word(1, span(0, 3));
        q.word(1, span(4, 4));
        q.word(1, span(4, 5));
        assert_eq!(q.finished(b, 1), vec![]);
        assert_eq!(q.take_reading_states(), vec![(8, Word(0, span(4, 4))), (8, Finished(0))]);
        q.silence(b);
        assert!(q.take_reading_states().is_empty(), "it was finished");

        assert_eq!(q.push_reading_step(b, 9, " \r\n", true), vec![], "blank");
        assert!(q.take_reading_states().is_empty());
    }

    #[test]
    fn step_cut_off_is_reported_once() {
        let b = t0();
        let speaking = || {
            let mut q = SpeechQueue::new();
            q.push_reading_step(b, 8, "One.", true);
            q.take_reading_states();
            q
        };
        let mut q = speaking();
        assert_eq!(q.silence(b), vec![SpeechOp::Stop]);
        q.silence(b);
        q.finished(b, 1);
        assert_eq!(q.take_reading_states(), vec![(8, CutOff)], "silence");

        let mut q = speaking();
        q.push_reading_step(b, 9, "Two.", true);
        q.word(1, span(0, 3));
        assert_eq!(q.take_reading_states(), vec![(8, CutOff), (9, Started(0))], "a newer step");

        let mut q = speaking();
        q.push(b, u(Kind::Focus, "OK, button"));
        assert_eq!(q.take_reading_states(), vec![(8, CutOff)], "focus speech");

        let mut q = speaking();
        q.push_reading_note(b, ReadNote::StepEnd);
        assert_eq!(q.take_reading_states(), vec![(8, CutOff)], "a note");
    }

    #[test]
    fn step_still_cuts_off_everything() {
        let b = t0();
        // It ends the reading session, and the next step cuts it off.
        let mut q = in_session(b);
        q.push_reading(b, 7, 1, "Two.", true);
        assert_eq!(q.push_reading_step(b, 8, "Step.", true), vec![SpeechOp::Stop, stepped(2, "Step.", true)]);
        assert_eq!(q.waiting(), 0);
        assert_eq!(q.take_reading_states(), vec![(7, CutOff), (8, Started(0))]);
        assert!(q.pointer_blocked(), "foreground speech, as before");
        assert_eq!(q.push_reading_step(b, 9, "Next.", true), vec![SpeechOp::Stop, stepped(3, "Next.", true)]);
        q.finished(b, 3);
        assert!(!q.pointer_blocked(), "it leaves no session open");

        // Reading that starts behind a step waits for it and leaves it alone.
        q.push_reading_step(b, 10, "Last.", true);
        q.take_reading_states();
        assert_eq!(q.push_reading(b, 11, 0, "One.", false), vec![]);
        assert_eq!(q.stop_reading(b, 11), vec![]);
        assert_eq!(q.take_reading_states(), vec![(11, CutOff)]);
        assert!(q.is_speaking());
    }

    #[test]
    fn a_word_step_asks_for_no_words() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert_eq!(q.push_reading_step(b, 8, "full stop", false), vec![stepped(1, "full stop", false)]);
        // SAPI gives them unasked; these are no places in the document.
        q.word(1, span(0, 4));
        q.finished(b, 1);
        assert_eq!(q.take_reading_states(), vec![(8, Started(0)), (8, Finished(0))]);
    }

    #[test]
    fn reading_events_have_no_utterance() {
        let at = Instant::now();
        let settings = SpeechSettings { enabled: true, verbosity: Verbosity::Normal, caret_echo: true };
        for event in [
            CoreEvent::ReadingText {
                at,
                app: AppId { pid: 1, exe: "notepad.exe".into() },
                session: 1,
                index: 0,
                text: crate::events::HiddenText("One.".into()),
                last: true,
            },
            CoreEvent::ReadingState { at, session: 1, state: CutOff },
            CoreEvent::ReadingNote { at, note: ReadNote::End },
        ] {
            assert!(utterances_for(&event, &settings).is_empty(), "{event:?}");
        }
    }

    #[test]
    fn reading_word_says_nothing() {
        let settings = SpeechSettings { enabled: true, verbosity: Verbosity::Normal, caret_echo: true };
        let rect = crate::ScreenRect { left: 5, top: 10, width: 40, height: 20 };
        for rect in [Some(rect), None] {
            let event = CoreEvent::ReadingWord { at: Instant::now(), session: 1, rect };
            assert!(utterances_for(&event, &settings).is_empty(), "{event:?}");
        }
    }

    #[test]
    fn silence_stops_the_speaking_one_and_clears_the_queue() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Focus, "a"), u(Kind::Focus, "b")]);
        assert_eq!(q.silence(ms(b, 10)), vec![SpeechOp::Stop]);
        assert!(!q.is_speaking());
        assert_eq!(q.waiting(), 0);
        // The cut-off utterance's report arrives late and does nothing.
        assert_eq!(q.finished(ms(b, 20), 1), vec![]);
    }

    #[test]
    fn silence_with_nothing_speaking_sends_no_stop() {
        let mut q = SpeechQueue::new();
        assert_eq!(q.silence(t0()), vec![]);
    }

    #[test]
    fn speech_works_again_after_silence() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "a"));
        q.silence(ms(b, 1));
        assert_eq!(q.push(ms(b, 2), u(Kind::Focus, "b")), vec![speak(2, "b")]);
    }

    #[test]
    fn events_before_the_last_silence_are_refused() {
        let b = t0();
        let mut q = SpeechQueue::new();
        assert!(q.accepts_event(b), "nothing silenced yet");
        q.silence(ms(b, 100));
        assert!(!q.accepts_event(ms(b, 99)));
        assert!(q.accepts_event(ms(b, 100)), "an event at the same instant is not late");
        assert!(q.accepts_event(ms(b, 101)));
        // A later silence moves the line.
        q.silence(ms(b, 500));
        assert!(!q.accepts_event(ms(b, 499)));
        assert!(q.accepts_event(ms(b, 500)));
    }

    #[test]
    fn a_stale_or_unknown_finished_id_changes_nothing() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "a"));
        q.push(b, u(Kind::Focus, "b")); // cuts "a" off; "b" is id 2
        assert_eq!(q.finished(b, 1), vec![], "the cut-off utterance");
        assert_eq!(q.finished(b, 99), vec![], "an id never given out");
        assert!(q.is_speaking());
        assert_eq!(q.finished(b, 2), vec![]);
        assert!(!q.is_speaking());
        assert_eq!(q.finished(b, 2), vec![], "reported twice");
    }

    #[test]
    fn a_stale_report_does_not_start_the_next_utterance_early() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push_batch(b, vec![u(Kind::Focus, "a"), u(Kind::Focus, "b")]);
        q.push_batch(b, vec![u(Kind::Focus, "c"), u(Kind::Focus, "d")]); // "c" is id 2
        assert_eq!(q.finished(b, 1), vec![]);
        assert_eq!(q.waiting(), 1, "d still waits behind c");
        assert_eq!(q.finished(b, 2), vec![speak(3, "d")]);
    }

    #[test]
    fn the_queue_keeps_at_most_32_and_drops_the_oldest() {
        let b = t0();
        let mut q = SpeechQueue::new();
        let batch: Vec<_> = (0..40).map(|i| u(Kind::Reading, &format!("s{i}"))).collect();
        let ops = q.push_batch(b, batch);
        assert_eq!(q.waiting(), QUEUE_MAX - 1, "one is speaking, 31 wait");
        // The oldest eight were dropped before anything started: s8 speaks first.
        assert_eq!(ops, vec![speak(1, "s8")]);
        assert_eq!(q.finished(b, 1), vec![speak(2, "s9")]);
    }

    #[test]
    fn ids_wrap_around() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.next_id = u32::MAX;
        assert_eq!(q.push(b, u(Kind::Focus, "a")), vec![speak(0, "a")]);
        assert_eq!(q.push(b, u(Kind::Focus, "b")), vec![SpeechOp::Stop, speak(1, "b")]);
    }

    fn caret_text(unit: crate::typing::CaretUnit, text: &str) -> CoreEvent {
        CoreEvent::CaretText {
            at: t0(),
            app: AppId { pid: 1, exe: "notepad.exe".into() },
            unit,
            text: crate::events::HiddenText(text.into()),
        }
    }

    #[test]
    fn caret_text_speaks_as_kind_caret() {
        use crate::typing::CaretUnit;
        let settings = SpeechSettings { enabled: true, caret_echo: true, ..SpeechSettings::default() };
        assert_eq!(
            utterances_for(&caret_text(CaretUnit::Line, "The cat sat.\r"), &settings),
            [Utterance::new(Kind::Caret, "The cat sat.")]
        );
        assert_eq!(
            utterances_for(&caret_text(CaretUnit::Character, " "), &settings),
            [Utterance::new(Kind::Caret, "space")]
        );
        assert_eq!(
            utterances_for(&caret_text(CaretUnit::Word, "hello "), &settings),
            [Utterance::new(Kind::Caret, "hello")]
        );
        assert_eq!(Kind::Caret.level(), Level::Foreground);
    }

    #[test]
    fn caret_text_silent_when_caret_echo_off_or_speech_off() {
        use crate::typing::CaretUnit;
        let e = caret_text(CaretUnit::Line, "a line");
        let echo_off = SpeechSettings { enabled: true, caret_echo: false, ..SpeechSettings::default() };
        assert!(utterances_for(&e, &echo_off).is_empty());
        let speech_off = SpeechSettings { enabled: false, caret_echo: true, ..SpeechSettings::default() };
        assert!(utterances_for(&e, &speech_off).is_empty());
    }

    #[test]
    fn caret_rectangles_and_typed_keys_say_nothing() {
        let at = t0();
        let app = AppId { pid: 1, exe: "notepad.exe".into() };
        let rect = ScreenRect { left: 1, top: 2, width: 3, height: 4 };
        let settings = SpeechSettings { enabled: true, caret_echo: true, ..SpeechSettings::default() };
        for event in [
            CoreEvent::CaretMoved { at, rect, source: CaretSource::Msaa, app: app.clone() },
            CoreEvent::CaretLost { at, app: app.clone() },
            // Typed keys go to `TypingEcho`, not here.
            CoreEvent::KeyTyped { at, app, key: crate::typing::TypedKey::Char("a".into()) },
        ] {
            assert!(utterances_for(&event, &settings).is_empty());
            assert!(utterances_for(&event, &SpeechSettings::default()).is_empty());
        }
    }

    fn event_in(title: &str, window_changed: bool, control: Option<Control>) -> CoreEvent {
        CoreEvent::FocusChanged {
            at: t0(),
            app: AppId { pid: 1, exe: "notepad.exe".into() },
            window: WindowInfo::new(title),
            window_changed,
            dialog_changed: false,
            control,
        }
    }

    /// A focus event inside the same window.
    fn focus_event(control: Option<Control>) -> CoreEvent {
        event_in("Untitled - Notepad", false, control)
    }

    fn on(verbosity: Verbosity) -> SpeechSettings {
        SpeechSettings { enabled: true, verbosity, caret_echo: false }
    }

    fn save_button() -> Control {
        let mut c = Control::new("Save", Role::Button, FocusSource::Both);
        c.states.password = Password::No;
        c
    }

    #[test]
    fn a_focus_event_speaks_its_control_as_a_focus_utterance() {
        let items = utterances_for(&focus_event(Some(save_button())), &on(Verbosity::Normal));
        assert_eq!(items, vec![u(Kind::Focus, "Save, button")]);
    }

    #[test]
    fn a_dialog_change_speaks_the_dialog_name_then_the_control() {
        let mut event = focus_event(Some(save_button()));
        if let CoreEvent::FocusChanged { window, dialog_changed, .. } = &mut event {
            window.dialog_name = "General".into();
            *dialog_changed = true;
        }
        let items = utterances_for(&event, &on(Verbosity::Normal));
        assert_eq!(items, vec![u(Kind::Focus, "General"), u(Kind::Focus, "Save, button")]);
        assert!(utterances_for(&event, &SpeechSettings::default()).is_empty());
    }

    #[test]
    fn the_verbosity_setting_reaches_the_wording() {
        let items = utterances_for(&focus_event(Some(save_button())), &on(Verbosity::Brief));
        assert_eq!(items, vec![u(Kind::Focus, "Save")]);
    }

    #[test]
    fn a_focus_event_with_nothing_to_say_or_speech_off_speaks_nothing() {
        assert!(utterances_for(&focus_event(None), &on(Verbosity::Normal)).is_empty());
        let pane = Control::new("", Role::Pane, FocusSource::Msaa);
        assert!(utterances_for(&focus_event(Some(pane)), &on(Verbosity::Full)).is_empty());
        let off = SpeechSettings::default();
        assert!(utterances_for(&focus_event(Some(save_button())), &off).is_empty());
        let changed = event_in("Untitled - Notepad", true, Some(save_button()));
        assert!(utterances_for(&changed, &off).is_empty());
    }

    #[test]
    fn a_new_window_speaks_its_title_then_its_control() {
        let event = event_in("Untitled - Notepad", true, Some(save_button()));
        let items = utterances_for(&event, &on(Verbosity::Brief));
        assert_eq!(items, vec![u(Kind::Focus, "Untitled - Notepad"), u(Kind::Focus, "Save")]);
    }

    #[test]
    fn a_new_window_with_no_control_speaks_its_title() {
        let event = event_in("Task Manager", true, None);
        assert_eq!(utterances_for(&event, &on(Verbosity::Normal)), vec![u(Kind::Focus, "Task Manager")]);
    }

    #[test]
    fn the_title_is_not_spoken_again_inside_the_same_window() {
        let event = event_in("Untitled - Notepad", false, Some(save_button()));
        assert_eq!(utterances_for(&event, &on(Verbosity::Normal)), vec![u(Kind::Focus, "Save, button")]);
    }

    #[test]
    fn the_control_does_not_cut_off_the_title_in_the_queue() {
        let b = t0();
        let mut q = SpeechQueue::new();
        // Something is speaking, then a window change arrives as one batch.
        q.push(b, u(Kind::Focus, "old"));
        let event = event_in("Untitled - Notepad", true, Some(save_button()));
        let ops = q.push_batch(b, utterances_for(&event, &on(Verbosity::Normal)));
        assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "Untitled - Notepad")]);
        assert_eq!(q.waiting(), 1, "the control waits behind the title");
        assert_eq!(q.finished(b, 2), vec![speak(3, "Save, button")]);
    }

    // --- Reading commands (roadmap 9.8a) ---

    fn remembering(event: &CoreEvent) -> FocusMemory {
        let mut m = FocusMemory::new();
        m.observe(event);
        m
    }

    #[test]
    fn a_read_title_command_says_the_remembered_title_as_a_command() {
        let m = remembering(&event_in("Untitled - Notepad", true, Some(save_button())));
        assert_eq!(
            m.utterances(ReadCommand::Title, &on(Verbosity::Normal)),
            vec![u(Kind::Command, "Untitled - Notepad")]
        );
    }

    #[test]
    fn a_repeat_command_says_the_remembered_control_at_the_current_detail() {
        let m = remembering(&focus_event(Some(save_button())));
        assert_eq!(m.utterances(ReadCommand::Item, &on(Verbosity::Normal)), vec![u(Kind::Command, "Save, button")]);
        assert_eq!(m.utterances(ReadCommand::Item, &on(Verbosity::Brief)), vec![u(Kind::Command, "Save")]);
    }

    #[test]
    fn the_newest_focus_event_wins_and_caret_events_change_nothing() {
        let mut m = remembering(&event_in("First", true, Some(save_button())));
        m.observe(&event_in("Second", true, None));
        let caret = CoreEvent::CaretLost { at: t0(), app: AppId { pid: 1, exe: "x.exe".into() } };
        m.observe(&caret);
        assert_eq!(m.utterances(ReadCommand::Title, &on(Verbosity::Normal)), vec![u(Kind::Command, "Second")]);
    }

    #[test]
    fn a_command_with_speech_off_speaks_nothing() {
        let m = remembering(&focus_event(Some(save_button())));
        let off = SpeechSettings::default();
        assert!(m.utterances(ReadCommand::Title, &off).is_empty());
        assert!(m.utterances(ReadCommand::Item, &off).is_empty());
    }

    /// ADR 0077: it is spoken like another program's control, and the reading keys answer for it.
    #[test]
    fn the_toolbars_control_is_said_and_remembered() {
        let event = |quiet| CoreEvent::ToolbarControl {
            at: t0(),
            title: "Clearview".into(),
            quiet,
            arrived: true,
            entered: Vec::new(),
            control: Control::new("Magnifier", Role::Button, FocusSource::Toolbar),
            before: None,
        };
        let on = on(Verbosity::Normal);
        assert_eq!(utterances_for(&event(false), &on), vec![u(Kind::Focus, "Clearview"), u(Kind::Focus, "Magnifier, button")]);
        assert!(utterances_for(&event(false), &SpeechSettings { enabled: false, ..on }).is_empty());
        assert!(utterances_for(&event(true), &on).is_empty());
        let m = remembering(&event(true));
        assert_eq!(m.utterances(ReadCommand::Title, &on), vec![u(Kind::Command, "Clearview")]);
        assert_eq!(m.utterances(ReadCommand::Item, &on), vec![u(Kind::Command, "Magnifier, button")]);
    }

    #[test]
    fn clear_forgets_the_window() {
        let mut m = remembering(&focus_event(Some(save_button())));
        m.clear();
        assert_eq!(m.utterances(ReadCommand::Title, &on(Verbosity::Normal)), vec![u(Kind::Command, "No window")]);
    }

    #[test]
    fn a_command_cuts_off_what_is_speaking() {
        let b = t0();
        let mut q = SpeechQueue::new();
        q.push(b, u(Kind::Focus, "old"));
        let m = remembering(&focus_event(Some(save_button())));
        let ops = q.push_batch(b, m.utterances(ReadCommand::Item, &on(Verbosity::Normal)));
        assert_eq!(ops, vec![SpeechOp::Stop, speak(2, "Save, button")]);
    }
}

//! The reader thread's rules that need no Windows call (ADR 0028): the limits, what may be read,
//! how a chunk is made and cut, which word is looked up and how the app is scrolled to it (ADR 0030,
//! 0032), when a browser page is waited for (ADR 0035), when reading goes on by itself after a
//! focus announcement (ADR 0049), and the `[read]` log lines. The range guard's own rules are in
//! range_guard/rules.rs (ADR 0031).

use std::time::{Duration, Instant};

/// The longest chunk, in UTF-16 units.
pub(super) use cv_core::reading::READ_CHUNK_MAX;
use cv_core::{ReadProgress, ReadUnit, ScreenRect, WordSpan};
use cv_core::reading::{ChunkEnd, READ_BLANK_MAX, ReadStep, clean, is_blank, sentence_start, sentences};

use windows::Win32::UI::Accessibility::{UIA_CONTROLTYPE_ID, UIA_E_ELEMENTNOTAVAILABLE, UIA_PaneControlTypeId};

use super::ReaderCommand;
use crate::hover::read::Failed;

/// The most control-view parents looked at: from the focused element up to the document, and from
/// a range's enclosing element up to the document. Wikipedia needed 11, more than ADR 0024's 8.
pub(super) const READ_WALK: usize = 32;
/// A paragraph over the cap is read this many lines at a time.
pub(super) const CHUNK_LINES: i32 = 8;
/// The longest paragraph a sentence step looks for sentences in, in UTF-16 units. In a longer one
/// the step moves by a line.
pub(super) const STEP_PARAGRAPH_MAX: usize = 20_000;

/// Where reading can start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartAt {
    Caret,
    Pointer,
    /// The visible part of a scrolled page, or the top of one that is not scrolled (ADR 0036).
    Page,
    Visible,
    Document,
}

/// The first of these that gives a point is used. `Page` is before `Visible`, which takes over 100 ms on
/// a long web page and gives nothing there.
pub(super) const START_ORDER: [StartAt; 5] =
    [StartAt::Caret, StartAt::Pointer, StartAt::Page, StartAt::Visible, StartAt::Document];

/// May the document be read at all? Only when the focused element and every element up to and
/// with the document say `IsPassword` false. "Can't tell" counts as a password field.
pub(super) fn path_allowed(passwords: &[Option<bool>]) -> bool {
    !passwords.is_empty() && passwords.iter().all(|p| *p == Some(false))
}

/// From the end of one try to find a browser's page to the next (ADR 0035).
pub(super) const READ_RETRY_EVERY: Duration = Duration::from_millis(100);
/// No try starts later than this after the key press.
pub(super) const READ_RETRY_FOR: Duration = Duration::from_millis(2000);

/// The top-level window class of Chromium browsers, and of other programs built on Chromium.
const BROWSER_CLASS: &str = "Chrome_WidgetWin_1";

pub(super) fn is_browser(class: &str) -> bool {
    class == BROWSER_CLASS
}

/// What the walk up from the focused element ended at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WalkEnd {
    /// No Edit or Document with a Text pattern.
    NoText,
    Edit,
    Document { empty: bool },
}

/// What comparing a document range's start with its end gave (ADR 0050).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Compared {
    Order(i32),
    /// The call failed with `UIA_E_ELEMENTNOTAVAILABLE`, which is what a blank web page answers.
    NotAvailable,
    /// The call failed in another way, without timing out.
    Failed,
}

impl Compared {
    /// From the code of a failure that was not a timeout.
    pub(super) fn failed(code: i32) -> Self {
        if code == UIA_E_ELEMENTNOTAVAILABLE as i32 { Self::NotAvailable } else { Self::Failed }
    }
}

/// Whether a browser's document has nothing in it (ADR 0035, 0050): its range's ends are the same
/// place, or the range can't be compared because the page is blank. Any other failure is "not
/// empty", so the document is tried and its own failure is said.
pub(super) fn document_empty(compared: Compared) -> bool {
    matches!(compared, Compared::Order(0) | Compared::NotAvailable)
}

/// Why a browser's page can't be read yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotReady {
    /// The focus is on a Pane and there is no page.
    Pane,
    EmptyDocument,
}

/// Whether to wait for the page (ADR 0035). `passwords` is `IsPassword` from the focused element up
/// to where the walk ended. One that may be a password field is never waited for.
pub(super) fn not_ready(
    class: &str,
    focused_kind: Option<UIA_CONTROLTYPE_ID>,
    passwords: &[Option<bool>],
    end: WalkEnd,
) -> Option<NotReady> {
    if !is_browser(class) {
        return None;
    }
    match end {
        WalkEnd::NoText => (focused_kind == Some(UIA_PaneControlTypeId) && passwords.first() == Some(&Some(false)))
            .then_some(NotReady::Pane),
        WalkEnd::Document { empty: true } => path_allowed(passwords).then_some(NotReady::EmptyDocument),
        WalkEnd::Document { empty: false } | WalkEnd::Edit => None,
    }
}

/// What to do now while waiting for a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WaitStep {
    Try,
    Sleep(Duration),
    GiveUp,
}

/// `pressed` is when the key was pressed, `next` when the next try is due.
pub(super) fn wait_step(now: Instant, pressed: Instant, next: Instant) -> WaitStep {
    let limit = pressed + READ_RETRY_FOR;
    if now >= limit {
        WaitStep::GiveUp
    } else if now >= next {
        WaitStep::Try
    } else {
        WaitStep::Sleep(next.min(limit) - now)
    }
}

/// Whether what a try found may be used (ADR 0035 "What ends it", B-022). `waited` is the window the
/// wait is for, `front` the foreground window read after the search, 0 for none. The search starts
/// from the focused element of the whole system and takes tens of milliseconds, so an answer found
/// while another window came to the front may be about that window, or about a browser that had
/// already lost the focus. Such an answer is dropped, whatever it is.
pub(super) fn answer_stands(waited: isize, front: isize) -> bool {
    waited == front
}

/// What ended a wait before it had an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cancel {
    Silence,
    /// The read key or a step key, which starts again by itself.
    Key,
    /// Another window is in front, or none.
    Window,
    SpeechOff,
}

/// Something to log about a wait. `took` is from the key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WaitLog {
    Began(NotReady),
    Ready { tries: u32, took: Duration },
    GaveUp { tries: u32, took: Duration },
    Cancelled(Cancel),
}

/// The `[read]` line for it. It takes no name or text, so it can never print one.
pub(super) fn wait_line(what: WaitLog) -> String {
    match what {
        WaitLog::Began(NotReady::Pane) => "[read] not ready (pane)".into(),
        WaitLog::Began(NotReady::EmptyDocument) => "[read] not ready (empty document)".into(),
        WaitLog::Ready { tries, took } => format!("[read] ready after {tries} tries, {} ms", took.as_millis()),
        WaitLog::GaveUp { tries, took } => format!("[read] gave up after {tries} tries, {} ms", took.as_millis()),
        WaitLog::Cancelled(why) => {
            let why = match why {
                Cancel::Silence => "silence",
                Cancel::Key => "key",
                Cancel::Window => "window",
                Cancel::SpeechOff => "speech off",
            };
            format!("[read] wait cancelled: {why}")
        }
    }
}

/// Why reading did not go on by itself after focus speech cut it off (ADR 0049).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotResumed {
    /// A key or another window had paused it before the report came.
    Paused,
    /// More than [`READ_RETRY_FOR`] after the key.
    Late,
    /// Another window is in front, or none.
    Window,
    SpeechOff,
    /// It has gone on by itself once since the key already.
    Second,
    /// The focus leads to no document that may be read.
    NoDocument,
    /// The window, the document or the caret is not as it was, or the place was not found.
    Changed,
}

/// May reading go on by itself after focus speech cut it off (ADR 0049)? Only for an announcement
/// that came just after the key, with nothing the user did in between. `was_reading`: the session
/// was reading until this report, so no key and no other window paused it; `since_key`: since the
/// press that started or resumed it; `already`: it has gone on this way since that press.
pub(super) fn resumes_after_focus(
    was_reading: bool,
    since_key: Duration,
    same_window: bool,
    speech_on: bool,
    already: bool,
) -> Result<(), NotResumed> {
    if !was_reading {
        Err(NotResumed::Paused)
    } else if since_key > READ_RETRY_FOR {
        Err(NotResumed::Late)
    } else if !same_window {
        Err(NotResumed::Window)
    } else if !speech_on {
        Err(NotResumed::SpeechOff)
    } else if already {
        Err(NotResumed::Second)
    } else {
        Ok(())
    }
}

/// The `[read]` line for what happened after focus speech cut reading off. `since_key` is from the
/// key press. It takes no name or text, so it can never print one.
pub(super) fn resume_line(outcome: Result<(), NotResumed>, since_key: Duration) -> String {
    let why = match outcome {
        Ok(()) => {
            return format!("[read] resumed after a focus announcement, {} ms after the key", since_key.as_millis());
        }
        Err(NotResumed::Paused) => "paused",
        Err(NotResumed::Late) => "late",
        Err(NotResumed::Window) => "window",
        Err(NotResumed::SpeechOff) => "speech off",
        Err(NotResumed::Second) => "second time",
        Err(NotResumed::NoDocument) => "no document",
        Err(NotResumed::Changed) => "changed",
    };
    format!("[read] not resumed after a focus announcement: {why}")
}

/// How a chunk is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Take {
    /// To the end of the paragraph.
    Paragraph,
    /// `CHUNK_LINES` lines of it.
    Lines,
    /// Those lines, cut by [`chunk_cut`].
    Cut,
}

/// From the length of the rest of the paragraph and, once they were read, of its next lines.
pub(super) fn take(paragraph: usize, lines: Option<usize>) -> Take {
    match lines {
        _ if paragraph <= READ_CHUNK_MAX => Take::Paragraph,
        Some(lines) if lines > READ_CHUNK_MAX => Take::Cut,
        _ => Take::Lines,
    }
}

/// How far a chunk goes in a refused paragraph, which is read line by line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LineBy {
    /// To the end of the line holding the position.
    There,
    /// To the end of the line after that.
    Next,
    /// To the end of the paragraph.
    Rest,
}

impl LineBy {
    /// As the log names the chunk.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::There => "line",
            Self::Next => "next line",
            Self::Rest => "rest",
        }
    }
}

/// The first of these lines that goes on from the position. `find` gives `None` for one that does
/// not: at the end of a password field a browser gives the line that was just refused again
/// (B-017). One that can't be found is passed over too; only a timeout ends the search.
pub(super) fn next_line<R>(
    mut find: impl FnMut(LineBy) -> Result<Option<R>, Failed>,
) -> Result<(LineBy, R), Failed> {
    for by in [LineBy::There, LineBy::Next, LineBy::Rest] {
        match find(by) {
            Ok(Some(line)) => return Ok((by, line)),
            Ok(None) | Err(Failed { hung: false }) => {}
            Err(hung) => return Err(hung),
        }
    }
    Err(Failed { hung: false })
}

/// Where a chunk stopped.
pub(super) fn chunk_end(at_document_end: bool, at_paragraph_end: bool) -> ChunkEnd {
    if at_document_end {
        ChunkEnd::Document
    } else if at_paragraph_end {
        ChunkEnd::Paragraph
    } else {
        ChunkEnd::Inside
    }
}

pub(super) fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// At most the first `units` UTF-16 units of `text`, never half a character.
pub(super) fn utf16_head(text: &str, units: usize) -> &str {
    let mut at = 0;
    for (byte, c) in text.char_indices() {
        at += c.len_utf16();
        if at > units {
            return &text[..byte];
        }
    }
    text
}

/// The part kept of a text over the cap: up to the last sentence end inside the cap, else up to
/// and with the last space, else the cap.
pub(super) fn chunk_cut(text: &str) -> &str {
    let head = utf16_head(text, READ_CHUNK_MAX);
    if let Some(end) = sentences(&clean(text)).iter().map(|s| s.end).rfind(|&end| end <= READ_CHUNK_MAX) {
        return utf16_head(text, end);
    }
    match head.char_indices().rfind(|(_, c)| c.is_whitespace()) {
        Some((i, c)) => &head[..i + c.len_utf8()],
        None => head,
    }
}

/// The part of `text` between two UTF-16 offsets.
pub(super) fn utf16_part(text: &str, from: usize, to: usize) -> &str {
    let head = utf16_head(text, to);
    &head[utf16_head(head, from).len()..]
}

/// Whether a sentence step can look for sentences in a paragraph this long.
pub(super) fn steps_by_sentence(paragraph: usize) -> bool {
    paragraph <= STEP_PARAGRAPH_MAX
}

/// What the thread does for the commands that were waiting when it woke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Order {
    Silence,
    Toggle(Instant),
    /// These step keys together, and when the last was pressed.
    Steps(Vec<ReadStep>, Instant),
}

/// Puts the waiting commands in order. Step keys are taken together, also across the silence that
/// each chord's own Ctrl sends between them (ADR 0029); the read key ends such a run.
pub(super) fn orders(commands: impl IntoIterator<Item = (ReaderCommand, Instant)>) -> Vec<Order> {
    let mut orders = Vec::new();
    // While set, the last run of steps can still grow; its index in `orders`.
    let mut run: Option<usize> = None;
    for (command, at) in commands {
        match command {
            ReaderCommand::Silence => orders.push(Order::Silence),
            ReaderCommand::Toggle => {
                run = None;
                orders.push(Order::Toggle(at));
            }
            ReaderCommand::Step(step) => {
                if let Some(i) = run
                    && let Some(Order::Steps(steps, last)) = orders.get_mut(i)
                {
                    steps.push(step);
                    *last = at;
                    // Only silences came since, and a step forgets those.
                    orders.truncate(i + 1);
                } else {
                    run = Some(orders.len());
                    orders.push(Order::Steps(vec![step], at));
                }
            }
        }
    }
    orders
}

/// Where step keys ended up.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Walked<U> {
    /// At this unit: say it, or that it may not be read.
    Unit(U),
    /// At the text's end (`forward`) or top. `reached` is the last unit on the way there; `None`
    /// when there was none, so the place stays.
    Edge { forward: bool, reached: Option<U> },
    /// In a long run of blank units, at this one.
    Blank(U),
}

/// Whether a step passes over a unit in silence: a blank one, and by Word also one inside a password
/// field (ADR 0053). A filled field is a word and an empty one may be none, so saying "Part not
/// read" for it would tell them apart. `text` is `None` for a refused unit.
pub(super) fn passed_over(by: ReadUnit, text: Option<&str>, in_password: bool) -> bool {
    match text {
        Some(text) => is_blank(text),
        None => by == ReadUnit::Word && in_password,
    }
}

/// Moves `moves` units on from `there`, the unit holding the position. Blank units use up no move,
/// at most [`READ_BLANK_MAX`] in a row. `next` gives the unit after (`true`) or before one, `None`
/// at the edge.
///
/// With `opening`, or no move to make, `there` counts as reached: with nothing else to do it is the
/// one to say. When it is blank, the first unit after it that is not takes its place.
pub(super) fn walk<U: Clone, E>(
    there: U,
    moves: i32,
    opening: bool,
    blank: impl Fn(&U) -> bool,
    mut next: impl FnMut(&U, bool) -> Result<Option<U>, E>,
) -> Result<Walked<U>, E> {
    let mut at = there;
    let mut reached = None;
    let mut legs = Vec::new();
    if opening || moves == 0 {
        if blank(&at) {
            legs.push(1);
        } else {
            reached = Some(at.clone());
        }
    }
    legs.push(moves);
    for leg in legs {
        let forward = leg > 0;
        for _ in 0..leg.unsigned_abs() {
            let mut blanks = 0;
            loop {
                let Some(unit) = next(&at, forward)? else {
                    return Ok(Walked::Edge { forward, reached });
                };
                at = unit;
                if !blank(&at) {
                    break;
                }
                blanks += 1;
                if blanks >= READ_BLANK_MAX {
                    return Ok(Walked::Blank(at));
                }
            }
            reached = Some(at.clone());
        }
    }
    Ok(Walked::Unit(reached.unwrap_or(at)))
}

/// What a step came to, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepSaid {
    /// This many characters.
    Text(usize),
    Refused,
    Top,
    End,
    Blank,
}

/// The `[read]` line for step keys. It takes no text, so it can never print one.
pub(super) fn step_line(unit: ReadUnit, moves: i32, opening: bool, said: StepSaid, took: Duration) -> String {
    let what = match said {
        StepSaid::Text(characters) => format!("{characters} characters"),
        StepSaid::Refused => "REFUSED".to_string(),
        StepSaid::Top => "top".to_string(),
        StepSaid::End => "end".to_string(),
        StepSaid::Blank => "only blank".to_string(),
    };
    format!(
        "[read] step by {}: {moves:+}{}, {what}, {:.1} ms",
        unit.label().to_lowercase(),
        if opening { " from a new start" } else { "" },
        took.as_secs_f64() * 1000.0
    )
}

/// The word to look up next (ADR 0030): the newest the voice reached. One it has left before it was
/// looked up is passed over.
#[derive(Debug, Default)]
pub(super) struct Voice {
    waiting: Option<Heard>,
    /// A step went to speech, and it is not known to have ended (ADR 0034).
    step: bool,
}

/// A word of a sentence of the session being read. A step is sentence 0 of its session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Heard {
    /// The sentence.
    pub(super) index: u32,
    /// `None`: its first word. The sentence has only started.
    pub(super) span: Option<WordSpan>,
}

impl Voice {
    /// Takes in a report. One about another session than `current` changes nothing.
    pub(super) fn heard(&mut self, current: u32, session: u32, state: ReadProgress) {
        if session != current {
            return;
        }
        match state {
            ReadProgress::Started(index) => self.waiting = Some(Heard { index, span: None }),
            ReadProgress::Word(index, span) => self.waiting = Some(Heard { index, span: Some(span) }),
            ReadProgress::Finished(index) => {
                self.waiting = self.waiting.filter(|w| w.index > index);
                self.step = false;
            }
            ReadProgress::CutOff | ReadProgress::CutOffByFocus => {
                self.waiting = None;
                self.step = false;
            }
        }
    }

    /// A step goes to speech. A word still waiting is one of what was spoken before it, under the
    /// same number, so it is dropped.
    pub(super) fn begin_step(&mut self) {
        *self = Self { waiting: None, step: true };
    }

    /// A key ends the step, before speech says so. False when there was none.
    pub(super) fn end_step(&mut self) -> bool {
        let ended = self.step;
        if ended {
            *self = Self::default();
        }
        ended
    }

    /// Whether a step is being spoken: its words are looked up although the session is paused.
    pub(super) fn is_step(&self) -> bool {
        self.step
    }

    pub(super) fn take(&mut self) -> Option<Heard> {
        self.waiting.take()
    }
}

/// A rectangle narrower or lower than this, in pixels, shows nothing of a word. Brave gives a first
/// word of a wrapped line one of 1 pixel at the end of the line above; Notepad and Brave give a
/// line cut off by the window's edge what is left of it, from 1 pixel up.
const SHOWN_WIDTH_MIN: u32 = 2;
const SHOWN_HEIGHT_MIN: u32 = 6;

/// The first of a word's rectangles that shows some of it.
pub(super) fn shown_rect(rects: &[ScreenRect]) -> Option<ScreenRect> {
    rects.iter().copied().find(|r| r.width >= SHOWN_WIDTH_MIN && r.height >= SHOWN_HEIGHT_MIN)
}

/// A call for rectangles that failed without a timeout gave none: the word is out of view, and the app
/// is scrolled to it. Notepad fails with E_UNEXPECTED for a word just below the window's bottom edge
/// in a paragraph that is partly visible, where it gives an empty list for others (2026-12-22).
pub(super) fn rects_or_none(rects: Result<Vec<ScreenRect>, Failed>) -> Result<Vec<ScreenRect>, Failed> {
    match rects {
        Err(Failed { hung: false }) => Ok(Vec::new()),
        rects => rects,
    }
}

/// How the app is scrolled to a word (ADR 0032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScrollBy {
    /// The element around the word.
    Element,
    /// The word's own range.
    Range,
}

/// `encloses_only_part`: the element around the word is known not to be the whole document.
/// `has_item`: it has the ScrollItem pattern.
pub(super) fn scroll_by(encloses_only_part: bool, has_item: bool) -> ScrollBy {
    if encloses_only_part && has_item { ScrollBy::Element } else { ScrollBy::Range }
}

/// Only to a word with no rectangle, and once for each sentence.
pub(super) fn may_scroll(has_rect: bool, scrolled: bool) -> bool {
    !has_rect && !scrolled
}

/// Which sentence of a step's `text` the scroll for the word at `at` counts for, as the offset it
/// starts at: a long paragraph can scroll once for each of its sentences (ADR 0034).
pub(super) fn scrolls_for(text: &str, at: u32) -> usize {
    sentence_start(text, at as usize)
}

/// How a call went, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Went {
    Ok,
    Failed,
    TimedOut,
}

impl Went {
    pub(super) fn failed(hung: bool) -> Self {
        if hung { Self::TimedOut } else { Self::Failed }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::TimedOut => "timed out",
        }
    }
}

/// The `[read]` line for a scroll. `rect` is the word's after it. It takes no text, so it can never
/// print one.
pub(super) fn scroll_line(
    session: u32,
    index: u32,
    by: ScrollBy,
    went: Went,
    rect: Option<ScreenRect>,
    took: Duration,
) -> String {
    let by = match by {
        ScrollBy::Element => "element",
        ScrollBy::Range => "range",
    };
    format!(
        "[read] session {session} sentence {index} scroll by {by}: {}, {}, {:.1} ms",
        went.name(),
        rect.map_or("no rectangle yet".to_string(), |r| r.to_string()),
        took.as_secs_f64() * 1000.0
    )
}

/// How a word was looked for, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WordBy {
    Characters,
    FindText,
    /// The whole unit of a Word step.
    Unit,
    /// Not in the rest of the sentence.
    Missing,
    /// The range guard refused it.
    Refused,
    /// The sentence itself was not found, so none of its words are looked up.
    NoSentence,
    /// A call failed or timed out.
    Call(Went),
}

/// The `[read]` line for one word: its place in the sentence and on the screen, as numbers. It takes
/// no text, so it can never print one.
pub(super) fn word_line(
    session: u32,
    index: u32,
    span: WordSpan,
    by: WordBy,
    rect: Option<ScreenRect>,
    took: Duration,
) -> String {
    let by = match by {
        WordBy::Characters => "by characters",
        WordBy::FindText => "by find",
        WordBy::Unit => "whole unit",
        WordBy::Missing => "not found",
        WordBy::Refused => "REFUSED",
        WordBy::NoSentence => "sentence not found",
        WordBy::Call(went) => went.name(),
    };
    format!(
        "[read] session {session} sentence {index} word {}+{}: {by}, {}, {:.1} ms",
        span.start,
        span.len,
        rect.map_or("no rectangle".to_string(), |r| r.to_string()),
        took.as_secs_f64() * 1000.0
    )
}

/// What a range's guard saw: counts for the log, and what a step passes over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Seen {
    pub(super) steps: usize,
    /// Password fields compared with it.
    pub(super) fields: usize,
    /// It lies inside a password field. Not logged.
    pub(super) in_password: bool,
}

/// The `[read]` line for one chunk. `units` is `None` when the guard refused it: then not even a
/// length is known. It takes no text, so it can never print one.
pub(super) fn chunk_line(session: u32, how: &str, units: Option<usize>, seen: Seen, took: Duration) -> String {
    let what = units.map_or("REFUSED".to_string(), |n| format!("allowed, {n} units"));
    format!(
        "[read] session {session} chunk by {how}: {what}, {} steps, {} fields, {:.1} ms",
        seen.steps,
        seen.fields,
        took.as_secs_f64() * 1000.0
    )
}

/// The `[read]` line for one sentence handed to speech.
pub(super) fn sentence_line(session: u32, index: u32, characters: usize, last: bool) -> String {
    format!("[read] session {session} sentence {index}: {characters} characters{}", if last { ", last" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_comes_after_the_pointer_and_before_visible() {
        use StartAt::{Caret, Document, Page, Pointer, Visible};
        assert_eq!(START_ORDER, [Caret, Pointer, Page, Visible, Document]);
    }

    #[test]
    fn path_refuses_password_and_unknown() {
        assert!(path_allowed(&[Some(false)]));
        assert!(path_allowed(&[Some(false), Some(false)]));
        for bad in [Some(true), None] {
            assert!(!path_allowed(&[bad, Some(false)]), "the focused element: {bad:?}");
            assert!(!path_allowed(&[Some(false), bad]), "the document: {bad:?}");
        }
        assert!(!path_allowed(&[]), "nothing known");
    }

    #[test]
    fn chunk_over_cap_goes_to_lines_then_cut() {
        assert_eq!(take(2000, None), Take::Paragraph);
        assert_eq!(take(2001, None), Take::Lines);
        assert_eq!(take(2001, Some(2000)), Take::Lines);
        assert_eq!(take(2001, Some(2001)), Take::Cut);
        assert_eq!(chunk_end(true, true), ChunkEnd::Document);
        assert_eq!(chunk_end(false, true), ChunkEnd::Paragraph);
        assert_eq!(chunk_end(false, false), ChunkEnd::Inside);
    }

    /// What `next_line` picks when the three candidates give these, and how many it asked for.
    fn picked(lines: [Result<Option<i32>, Failed>; 3]) -> (Result<(LineBy, i32), Failed>, usize) {
        let mut asked = Vec::new();
        let mut lines = lines.into_iter();
        let picked = next_line(|by| {
            asked.push(by);
            lines.next().expect("asked for three at most")
        });
        assert_eq!(asked, [LineBy::There, LineBy::Next, LineBy::Rest][..asked.len()]);
        (picked, asked.len())
    }

    const FAILED: Result<Option<i32>, Failed> = Err(Failed { hung: false });
    const TIMED_OUT: Result<Option<i32>, Failed> = Err(Failed { hung: true });

    #[test]
    fn the_line_there_is_used_when_it_advances() {
        assert!(matches!(picked([Ok(Some(1)), Ok(Some(2)), Ok(Some(3))]), (Ok((LineBy::There, 1)), 1)));
    }

    #[test]
    fn a_line_that_does_not_advance_gives_the_next_one() {
        assert!(matches!(picked([Ok(None), Ok(Some(2)), Ok(Some(3))]), (Ok((LineBy::Next, 2)), 2)));
    }

    #[test]
    fn the_rest_of_the_paragraph_comes_last() {
        assert!(matches!(picked([Ok(None), Ok(None), Ok(Some(3))]), (Ok((LineBy::Rest, 3)), 3)));
        assert!(matches!(picked([Ok(None), Ok(None), Ok(None)]), (Err(Failed { hung: false }), 3)));
    }

    #[test]
    fn a_line_that_cannot_be_found_is_passed_over() {
        assert!(matches!(picked([FAILED, Ok(Some(2)), Ok(Some(3))]), (Ok((LineBy::Next, 2)), 2)));
        assert!(matches!(picked([FAILED, FAILED, Ok(Some(3))]), (Ok((LineBy::Rest, 3)), 3)));
        assert!(matches!(picked([FAILED, FAILED, FAILED]), (Err(Failed { hung: false }), 3)));
    }

    #[test]
    fn a_timeout_ends_the_search() {
        assert!(matches!(picked([TIMED_OUT, Ok(Some(2)), Ok(Some(3))]), (Err(Failed { hung: true }), 1)));
        assert!(matches!(picked([Ok(None), TIMED_OUT, Ok(Some(3))]), (Err(Failed { hung: true }), 2)));
    }

    #[test]
    fn cut_at_last_sentence_end_else_space() {
        // 20 units a sentence with its space: 100 of them fill the cap.
        let text = "A sentence of words. ".repeat(120);
        let cut = chunk_cut(&text);
        assert!(cut.ends_with("words."), "{:?}", &cut[cut.len() - 10..]);
        assert!(utf16_len(cut) <= READ_CHUNK_MAX && utf16_len(cut) > READ_CHUNK_MAX - 21);

        // No sentence end anywhere: between two words.
        let text = "word ".repeat(500);
        let cut = chunk_cut(&text);
        assert!(utf16_len(cut) <= READ_CHUNK_MAX);
        assert!(text[cut.len()..].starts_with([' ', 'w']) && cut.trim_end().ends_with("word"));

        // Nothing but spaces.
        assert_eq!(utf16_len(chunk_cut(&" ".repeat(2001))), READ_CHUNK_MAX);
    }

    #[test]
    fn cut_never_splits_a_surrogate_pair() {
        let text = "😀".repeat(1500);
        let cut = chunk_cut(&text);
        assert!(!cut.is_empty() && utf16_len(cut) <= READ_CHUNK_MAX && utf16_len(cut).is_multiple_of(2));
        assert_eq!(utf16_head("a😀b", 2), "a");
        assert_eq!(utf16_head("a😀b", 3), "a😀");
        assert_eq!(utf16_head("ab", 9), "ab");
    }

    #[test]
    fn log_line_has_no_text() {
        let seen = Seen { steps: 2, fields: 1, in_password: true };
        assert_eq!(
            chunk_line(3, "paragraph", Some(120), seen, Duration::from_micros(2500)),
            "[read] session 3 chunk by paragraph: allowed, 120 units, 2 steps, 1 fields, 2.5 ms"
        );
        let refused = chunk_line(3, "line", None, seen, Duration::ZERO);
        assert!(refused.contains("REFUSED") && !refused.contains("units"), "{refused}");
        assert_eq!(sentence_line(3, 4, 82, true), "[read] session 3 sentence 4: 82 characters, last");
    }

    // ── Waiting for a browser page (ADR 0035) ──

    use windows::Win32::UI::Accessibility::{
        UIA_ButtonControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    };

    const PANE: Option<UIA_CONTROLTYPE_ID> = Some(UIA_PaneControlTypeId);
    const DOCUMENT: Option<UIA_CONTROLTYPE_ID> = Some(UIA_DocumentControlTypeId);
    const PLAIN: &[Option<bool>] = &[Some(false), Some(false)];
    const EMPTY: WalkEnd = WalkEnd::Document { empty: true };

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_pane_in_a_browser_is_not_ready() {
        assert_eq!(not_ready(BROWSER_CLASS, PANE, PLAIN, WalkEnd::NoText), Some(NotReady::Pane));
        // The page is there: the Pane on the way to it does not matter.
        assert_eq!(not_ready(BROWSER_CLASS, PANE, PLAIN, WalkEnd::Document { empty: false }), None);
    }

    // --- A blank page (ADR 0050) ---

    /// `UIA_E_ELEMENTNOTAVAILABLE`, as the browsers gave it (docs/prototypes/reading.md).
    const NOT_AVAILABLE: i32 = 0x8004_0201_u32 as i32;

    #[test]
    fn a_document_that_compares_0_is_empty() {
        assert!(document_empty(Compared::Order(0)));
    }

    #[test]
    fn a_document_that_is_not_available_is_empty() {
        assert_eq!(Compared::failed(NOT_AVAILABLE), Compared::NotAvailable);
        assert!(document_empty(Compared::failed(NOT_AVAILABLE)));
    }

    #[test]
    fn a_document_whose_compare_fails_otherwise_is_not_empty() {
        // E_FAIL, E_UNEXPECTED, UIA_E_ELEMENTNOTENABLED, E_INVALIDARG.
        for code in [0x8000_4005_u32, 0x8000_ffff, 0x8004_0200, 0x8007_0057] {
            assert_eq!(Compared::failed(code as i32), Compared::Failed, "{code:#x}");
            assert!(!document_empty(Compared::failed(code as i32)), "{code:#x}");
        }
    }

    #[test]
    fn a_document_with_text_is_not_empty() {
        for order in [-1, 1, -42] {
            assert!(!document_empty(Compared::Order(order)), "{order}");
        }
    }

    #[test]
    fn a_pane_elsewhere_is_nothing() {
        for class in ["CabinetWClass", "MozillaWindowClass", "Chrome_WidgetWin_0", ""] {
            assert_eq!(not_ready(class, PANE, PLAIN, WalkEnd::NoText), None, "{class}");
            assert_eq!(not_ready(class, DOCUMENT, PLAIN, EMPTY), None, "{class}");
        }
    }

    // --- After a focus announcement (ADR 0049) ---

    #[test]
    fn resumes_within_2_s_of_the_key() {
        for since in [ms(0), ms(25), READ_RETRY_FOR] {
            assert_eq!(resumes_after_focus(true, since, true, true, false), Ok(()), "{since:?}");
        }
    }

    #[test]
    fn a_session_already_paused_is_not_resumed() {
        assert_eq!(resumes_after_focus(false, ms(25), true, true, false), Err(NotResumed::Paused));
        // It comes first: a key the user pressed decides, whatever else holds.
        assert_eq!(resumes_after_focus(false, ms(3000), false, false, true), Err(NotResumed::Paused));
    }

    #[test]
    fn late_is_not_resumed() {
        let late = READ_RETRY_FOR + ms(1);
        assert_eq!(resumes_after_focus(true, late, true, true, false), Err(NotResumed::Late));
        assert_eq!(resumes_after_focus(true, ms(3000), false, false, true), Err(NotResumed::Late));
    }

    #[test]
    fn another_window_is_not_resumed() {
        assert_eq!(resumes_after_focus(true, ms(25), false, true, false), Err(NotResumed::Window));
        assert_eq!(resumes_after_focus(true, ms(25), false, false, true), Err(NotResumed::Window));
    }

    #[test]
    fn speech_off_is_not_resumed() {
        assert_eq!(resumes_after_focus(true, ms(25), true, false, false), Err(NotResumed::SpeechOff));
        assert_eq!(resumes_after_focus(true, ms(25), true, false, true), Err(NotResumed::SpeechOff));
    }

    #[test]
    fn a_second_time_is_not_resumed() {
        assert_eq!(resumes_after_focus(true, ms(25), true, true, true), Err(NotResumed::Second));
    }

    #[test]
    fn resume_lines_have_only_numbers_and_reasons() {
        for (outcome, line) in [
            (Ok(()), "[read] resumed after a focus announcement, 420 ms after the key"),
            (Err(NotResumed::Paused), "[read] not resumed after a focus announcement: paused"),
            (Err(NotResumed::Late), "[read] not resumed after a focus announcement: late"),
            (Err(NotResumed::Window), "[read] not resumed after a focus announcement: window"),
            (Err(NotResumed::SpeechOff), "[read] not resumed after a focus announcement: speech off"),
            (Err(NotResumed::Second), "[read] not resumed after a focus announcement: second time"),
            (Err(NotResumed::NoDocument), "[read] not resumed after a focus announcement: no document"),
            (Err(NotResumed::Changed), "[read] not resumed after a focus announcement: changed"),
        ] {
            assert_eq!(resume_line(outcome, ms(420)), line);
        }
    }

    #[test]
    fn a_button_in_a_browser_is_nothing() {
        for kind in [Some(UIA_ButtonControlTypeId), DOCUMENT, None] {
            assert_eq!(not_ready(BROWSER_CLASS, kind, PLAIN, WalkEnd::NoText), None, "{kind:?}");
        }
    }

    #[test]
    fn a_pane_that_may_be_a_password_field_does_not_wait() {
        for passwords in [&[Some(true), Some(false)][..], &[None, Some(false)], &[]] {
            assert_eq!(not_ready(BROWSER_CLASS, PANE, passwords, WalkEnd::NoText), None, "{passwords:?}");
        }
    }

    #[test]
    fn a_password_path_wins_over_not_ready() {
        for passwords in [&[Some(true), Some(false)][..], &[Some(false), None], &[Some(false), Some(true)], &[]] {
            assert_eq!(not_ready(BROWSER_CLASS, DOCUMENT, passwords, EMPTY), None, "{passwords:?}");
        }
    }

    #[test]
    fn an_empty_document_waits_and_an_empty_edit_does_not() {
        assert_eq!(not_ready(BROWSER_CLASS, DOCUMENT, PLAIN, EMPTY), Some(NotReady::EmptyDocument));
        // Whatever inside the page has the focus.
        assert_eq!(
            not_ready(BROWSER_CLASS, Some(UIA_ButtonControlTypeId), PLAIN, EMPTY),
            Some(NotReady::EmptyDocument)
        );
        assert_eq!(not_ready(BROWSER_CLASS, Some(UIA_EditControlTypeId), PLAIN, WalkEnd::Edit), None);
    }

    #[test]
    fn waits_100_ms_between_tries() {
        let pressed = Instant::now();
        let ended = pressed + ms(40);
        let next = ended + READ_RETRY_EVERY;
        assert_eq!(wait_step(ended, pressed, next), WaitStep::Sleep(ms(100)));
        assert_eq!(wait_step(next, pressed, next), WaitStep::Try);
    }

    #[test]
    fn an_early_wake_does_not_try() {
        let pressed = Instant::now();
        let next = pressed + ms(140);
        assert_eq!(wait_step(pressed + ms(139), pressed, next), WaitStep::Sleep(ms(1)));
    }

    #[test]
    fn gives_up_2_s_after_the_press() {
        let pressed = Instant::now();
        assert_eq!(wait_step(pressed + ms(1999), pressed, pressed + ms(1990)), WaitStep::Try);
        // Also with a try due.
        assert_eq!(wait_step(pressed + ms(2000), pressed, pressed + ms(1990)), WaitStep::GiveUp);
        assert_eq!(wait_step(pressed + ms(9000), pressed, pressed + ms(9100)), WaitStep::GiveUp);
    }

    #[test]
    fn the_last_sleep_ends_at_the_2_s_mark() {
        let pressed = Instant::now();
        assert_eq!(wait_step(pressed + ms(1950), pressed, pressed + ms(2050)), WaitStep::Sleep(ms(50)));
    }

    #[test]
    fn an_answer_found_while_another_window_came_forward_is_dropped() {
        assert!(!answer_stands(0x1234, 0x5678));
        // No foreground window at all, as while activation changes.
        assert!(!answer_stands(0x1234, 0));
    }

    #[test]
    fn an_answer_in_the_same_window_is_used() {
        assert!(answer_stands(0x1234, 0x1234));
    }

    #[test]
    fn wait_lines_have_only_numbers_and_reasons() {
        for (what, line) in [
            (WaitLog::Began(NotReady::Pane), "[read] not ready (pane)"),
            (WaitLog::Began(NotReady::EmptyDocument), "[read] not ready (empty document)"),
            (WaitLog::Ready { tries: 4, took: ms(420) }, "[read] ready after 4 tries, 420 ms"),
            (WaitLog::GaveUp { tries: 17, took: ms(2003) }, "[read] gave up after 17 tries, 2003 ms"),
            (WaitLog::Cancelled(Cancel::Silence), "[read] wait cancelled: silence"),
            (WaitLog::Cancelled(Cancel::Key), "[read] wait cancelled: key"),
            (WaitLog::Cancelled(Cancel::Window), "[read] wait cancelled: window"),
            (WaitLog::Cancelled(Cancel::SpeechOff), "[read] wait cancelled: speech off"),
        ] {
            assert_eq!(wait_line(what), line);
        }
    }

    // ── Steps (ADR 0029) ──

    use ReadStep::{Next, Previous};

    /// Walks over `units` from index `at`. `""` is blank and `"?"` is refused.
    fn walked(units: &[&'static str], at: usize, moves: i32, opening: bool) -> Walked<(usize, &'static str)> {
        let unit = |i: usize| units.get(i).map(|&u| (i, u));
        let next = |u: &(usize, &'static str), forward: bool| {
            Ok::<_, ()>(if forward { unit(u.0 + 1) } else { u.0.checked_sub(1).and_then(unit) })
        };
        walk(unit(at).unwrap(), moves, opening, |u| u.1.is_empty(), next).unwrap()
    }

    #[test]
    fn steps_move_one_unit_each() {
        let units = ["a", "b", "c", "d"];
        assert_eq!(walked(&units, 0, 1, false), Walked::Unit((1, "b")));
        assert_eq!(walked(&units, 0, 3, false), Walked::Unit((3, "d")));
        assert_eq!(walked(&units, 3, -2, false), Walked::Unit((1, "b")));
        assert_eq!(walked(&units, 2, 0, false), Walked::Unit((2, "c")), "there and back");
    }

    #[test]
    fn blank_units_use_up_no_step() {
        let units = ["a", "", "", "b", "", "c"];
        assert_eq!(walked(&units, 0, 1, false), Walked::Unit((3, "b")));
        assert_eq!(walked(&units, 0, 2, false), Walked::Unit((5, "c")));
        assert_eq!(walked(&units, 5, -2, false), Walked::Unit((0, "a")));
    }

    /// A unit in a password field: refused, with no text.
    const FIELD: (Option<&str>, bool) = (None, true);

    /// What the first `presses` steps say, one press at a time, from the first unit on (or, with
    /// `back`, from the last one back).
    fn steps_said(by: ReadUnit, units: &[(Option<&str>, bool)], presses: usize, back: bool) -> Vec<String> {
        let next = |i: &usize, forward: bool| {
            let i = if forward { Some(i + 1) } else { i.checked_sub(1) };
            Ok::<_, ()>(i.filter(|i| *i < units.len()))
        };
        let over = |i: &usize| passed_over(by, units[*i].0, units[*i].1);
        let (mut at, moves) = if back { (units.len() - 1, -1) } else { (0, 1) };
        let mut said = Vec::new();
        for _ in 0..presses {
            said.push(match walk(at, moves, false, over, next).unwrap() {
                Walked::Unit(i) => {
                    at = i;
                    units[i].0.unwrap_or("Part not read").to_string()
                }
                Walked::Edge { .. } => "edge".to_string(),
                Walked::Blank(_) => "blank".to_string(),
            });
        }
        said
    }

    #[test]
    fn stepping_by_word_does_not_tell_a_filled_password_field_from_an_empty_one() {
        // B-016, from Chromium's source: a filled field is one word, which is refused. An empty one
        // with an `aria-label` has no word at all, so the browser never stops there.
        let (before, after) = ((Some("Before "), false), (Some("after"), false));
        for back in [false, true] {
            let said = |units: &[_]| steps_said(ReadUnit::Word, units, 2, back);
            let empty = said(&[before, after]);
            assert_eq!(said(&[before, FIELD, after]), empty, "back: {back}");
            assert_eq!(said(&[before, FIELD, FIELD, after]), empty, "back: {back}");
        }
        // At the end of the page.
        let said = |units: &[_]| steps_said(ReadUnit::Word, units, 1, false);
        assert_eq!(said(&[before, FIELD]), said(&[before]));
    }

    #[test]
    fn other_refused_units_still_stop_a_step() {
        let word = Some("a");
        for by in ReadUnit::ALL {
            let refused = steps_said(by, &[(word, false), (None, false), (word, false)], 1, false);
            assert_eq!(refused, ["Part not read"], "can't tell, by {by:?}");
            assert!(passed_over(by, Some(" \n"), false), "blank, by {by:?}");
            assert!(!passed_over(by, word, false), "{by:?}");
            assert_eq!(passed_over(by, None, true), by == ReadUnit::Word, "{by:?}");
        }
    }

    #[test]
    fn the_blank_limit_keeps_the_new_place() {
        let mut units = vec!["a"];
        units.extend(vec![""; 250]);
        units.push("b");
        assert_eq!(walked(&units, 0, 1, false), Walked::Blank((200, "")));
        assert_eq!(walked(&units, 200, 1, false), Walked::Unit((251, "b")), "the next press goes on");
        // 199 blank ones are passed over.
        assert_eq!(walked(&units, 52, 1, false), Walked::Unit((251, "b")));
        assert_eq!(walked(&units, 51, 1, false), Walked::Unit((251, "b")));
        assert_eq!(walked(&units, 50, 1, false), Walked::Blank((250, "")));
    }

    #[test]
    fn an_edge_keeps_the_last_unit_reached() {
        let units = ["", "a", "b", "", ""];
        let edge = |forward, reached| Walked::Edge { forward, reached };
        assert_eq!(walked(&units, 2, 1, false), edge(true, None), "the place stays");
        assert_eq!(walked(&units, 1, -1, false), edge(false, None));
        assert_eq!(walked(&units, 1, 3, false), edge(true, Some((2, "b"))));
        assert_eq!(walked(&units, 2, -5, false), edge(false, Some((1, "a"))));
    }

    #[test]
    fn a_refused_unit_counts_and_is_the_place() {
        let units = ["a", "?", "b"];
        assert_eq!(walked(&units, 0, 1, false), Walked::Unit((1, "?")));
        assert_eq!(walked(&units, 1, 1, false), Walked::Unit((2, "b")), "the next step goes past it");
        assert_eq!(walked(&units, 0, 2, false), Walked::Unit((2, "b")));
    }

    #[test]
    fn opening_speaks_the_unit_there() {
        let units = ["a", "b", "", "c"];
        assert_eq!(walked(&units, 1, 0, true), Walked::Unit((1, "b")));
        assert_eq!(walked(&units, 0, 1, true), Walked::Unit((1, "b")));
        // A blank start point: the first unit with text after it.
        assert_eq!(walked(&units, 2, 0, true), Walked::Unit((3, "c")));
        assert_eq!(walked(&units, 2, -1, true), Walked::Unit((1, "b")));
        // The unit there was reached, also when the next press meets the edge.
        assert_eq!(walked(&units, 0, -1, true), Walked::Edge { forward: false, reached: Some((0, "a")) });
        assert_eq!(walked(&["", ""], 0, 0, true), Walked::Edge { forward: true, reached: None });
    }

    #[test]
    fn a_failed_call_ends_the_walk() {
        assert_eq!(walk(1, 2, false, |_| false, |_, _| Err::<Option<i32>, _>("failed")), Err("failed"));
    }

    #[test]
    fn a_long_paragraph_steps_by_line() {
        assert!(steps_by_sentence(20_000));
        assert!(!steps_by_sentence(20_001));
    }

    #[test]
    fn utf16_part_is_between_the_offsets() {
        assert_eq!(utf16_part("a😀 bc", 4, 6), "bc");
        assert_eq!(utf16_part("a😀 bc", 0, 3), "a😀");
        assert_eq!(utf16_part("abc", 1, 9), "bc");
    }

    #[test]
    fn waiting_steps_gather_across_silences() {
        use ReaderCommand::{Silence, Step};
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        // Each chord with its own Ctrl.
        let keys = [(Silence, at(0)), (Step(Next), at(1)), (Silence, at(2)), (Step(Next), at(3)), (Step(Previous), at(4))];
        assert_eq!(orders(keys), [Order::Silence, Order::Steps(vec![Next, Next, Previous], at(4))]);
        // A silence after the last step stays after it.
        let keys = [(Step(Next), at(1)), (Silence, at(2))];
        assert_eq!(orders(keys), [Order::Steps(vec![Next], at(1)), Order::Silence]);
        assert_eq!(orders([]), []);
    }

    #[test]
    fn the_read_key_runs_after_waiting_steps() {
        use ReaderCommand::{Silence, Step, Toggle};
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let keys = [(Step(Next), at(1)), (Silence, at(2)), (Toggle, at(3)), (Silence, at(4)), (Step(Next), at(5))];
        assert_eq!(
            orders(keys),
            [
                Order::Steps(vec![Next], at(1)),
                Order::Silence,
                Order::Toggle(at(3)),
                Order::Silence,
                Order::Steps(vec![Next], at(5)),
            ]
        );
    }

    #[test]
    fn step_log_line_has_no_text() {
        let line = |said| step_line(ReadUnit::Sentence, 2, false, said, Duration::from_micros(3400));
        assert_eq!(line(StepSaid::Text(41)), "[read] step by sentence: +2, 41 characters, 3.4 ms");
        assert_eq!(line(StepSaid::End), "[read] step by sentence: +2, end, 3.4 ms");
        assert!(!line(StepSaid::Refused).contains("characters"), "not even a length");
        assert_eq!(
            step_line(ReadUnit::Word, 0, true, StepSaid::Blank, Duration::ZERO),
            "[read] step by word: +0 from a new start, only blank, 0.0 ms"
        );
    }

    const RECT: ScreenRect = ScreenRect { left: 5, top: 10, width: 40, height: 20 };

    fn at(start: u32, len: u32) -> WordSpan {
        WordSpan { start, len }
    }

    #[test]
    fn only_the_newest_word_is_looked_up() {
        let mut voice = Voice::default();
        assert_eq!(voice.take(), None);
        voice.heard(3, 3, ReadProgress::Started(0));
        assert_eq!(voice.take(), Some(Heard { index: 0, span: None }), "the first word");
        voice.heard(3, 3, ReadProgress::Word(0, at(0, 3)));
        voice.heard(3, 3, ReadProgress::Word(0, at(4, 5)));
        assert_eq!(voice.take(), Some(Heard { index: 0, span: Some(at(4, 5)) }));
        assert_eq!(voice.take(), None, "once");
        // The end of one sentence and the start of the next come together.
        voice.heard(3, 3, ReadProgress::Word(0, at(10, 2)));
        voice.heard(3, 3, ReadProgress::Finished(0));
        assert_eq!(voice.take(), None);
        voice.heard(3, 3, ReadProgress::Started(1));
        voice.heard(3, 3, ReadProgress::Finished(0));
        assert_eq!(voice.take(), Some(Heard { index: 1, span: None }));
    }

    #[test]
    fn a_word_of_another_sentence_or_session_is_ignored() {
        let mut voice = Voice::default();
        voice.heard(3, 2, ReadProgress::Started(0));
        voice.heard(3, 2, ReadProgress::Word(0, at(0, 3)));
        assert_eq!(voice.take(), None);
        voice.heard(3, 3, ReadProgress::Started(1));
        voice.heard(3, 2, ReadProgress::CutOff);
        assert_eq!(voice.take(), Some(Heard { index: 1, span: None }));
        voice.heard(3, 3, ReadProgress::Started(1));
        voice.heard(3, 3, ReadProgress::CutOff);
        assert_eq!(voice.take(), None);
    }

    #[test]
    fn the_voice_takes_cut_off_by_focus_as_cut_off() {
        let mut voice = Voice::default();
        voice.heard(3, 3, ReadProgress::Started(1));
        voice.heard(3, 3, ReadProgress::CutOffByFocus);
        assert_eq!(voice.take(), None);
        // One about another session changes nothing.
        voice.heard(3, 3, ReadProgress::Started(1));
        voice.heard(3, 2, ReadProgress::CutOffByFocus);
        assert_eq!(voice.take(), Some(Heard { index: 1, span: None }));
    }

    #[test]
    fn a_step_ends_when_spoken_or_cut_off() {
        for last in [ReadProgress::Finished(0), ReadProgress::CutOff] {
            let mut voice = Voice::default();
            assert!(!voice.is_step());
            voice.begin_step();
            voice.heard(3, 3, ReadProgress::Started(0));
            voice.heard(3, 3, ReadProgress::Word(0, at(4, 3)));
            assert!(voice.is_step());
            assert_eq!(voice.take(), Some(Heard { index: 0, span: Some(at(4, 3)) }));
            voice.heard(3, 3, ReadProgress::Word(0, at(8, 3)));
            voice.heard(3, 3, last);
            assert!(!voice.is_step(), "{last:?}");
            assert_eq!(voice.take(), None, "{last:?}");
            assert!(!voice.end_step(), "it ended already");
        }
    }

    #[test]
    fn reports_for_another_session_are_ignored() {
        let mut voice = Voice::default();
        voice.begin_step();
        // The step before, cut off by this one.
        for state in [ReadProgress::Word(0, at(0, 3)), ReadProgress::Finished(0), ReadProgress::CutOff] {
            voice.heard(4, 3, state);
            assert!(voice.is_step(), "{state:?}");
            assert_eq!(voice.take(), None, "{state:?}");
        }
    }

    #[test]
    fn a_new_step_drops_the_waiting_word() {
        let mut voice = Voice::default();
        voice.heard(3, 3, ReadProgress::Word(0, at(4, 5)));
        voice.begin_step();
        assert_eq!(voice.take(), None, "of the reading before");
        voice.heard(4, 4, ReadProgress::Word(0, at(4, 5)));
        assert!(voice.end_step());
        assert_eq!(voice.take(), None, "a key ended it");
        // Reading has no step to end, and keeps its word.
        voice.heard(5, 5, ReadProgress::Started(0));
        assert!(!voice.end_step());
        assert_eq!(voice.take(), Some(Heard { index: 0, span: None }));
    }

    #[test]
    fn step_scroll_limit_is_per_sentence() {
        let text = " One two. Three four. Five.";
        let mut scrolled = None;
        let mut scroll = |at| {
            let sentence = scrolls_for(text, at);
            let may = may_scroll(false, scrolled == Some(sentence));
            scrolled = Some(sentence);
            may
        };
        assert!(scroll(1));
        assert!(!scroll(5), "the same sentence");
        assert!(scroll(10));
        assert!(!scroll(16));
        assert!(scroll(22));
    }

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    #[test]
    fn a_wrapped_word_is_on_its_own_line_and_not_at_the_end_of_the_one_above() {
        // "enlarged" on Wikipedia in Brave, 2026-12-22.
        let rects = [rect(1222, 887, 1, 18), rect(572, 913, 62, 18)];
        assert_eq!(shown_rect(&rects), Some(rects[1]));
        // A word split over two lines is at its first part.
        let rects = [rect(767, 991, 47, 18), rect(572, 1017, 20, 18)];
        assert_eq!(shown_rect(&rects), Some(rects[0]));
        // A narrow letter in small text is still a word.
        assert_eq!(shown_rect(&[rect(10, 10, 2, 9)]), Some(rect(10, 10, 2, 9)));
    }

    #[test]
    fn a_line_cut_off_by_the_window_edge_is_out_of_view() {
        // The last line in Notepad and in Brave, 2026-12-22.
        assert_eq!(shown_rect(&[rect(122, 1261, 72, 1)]), None);
        assert_eq!(shown_rect(&[rect(600, 1183, 40, 3)]), None);
        assert_eq!(shown_rect(&[]), None);
    }

    #[test]
    fn rectangles_that_fail_are_out_of_view_unless_the_app_hangs() {
        let failed = |hung| rects_or_none(Err(Failed { hung }));
        let hidden = failed(false).ok().expect("not a failure of the lookup");
        assert_eq!(shown_rect(&hidden), None);
        assert!(may_scroll(false, false), "so it is scrolled to");
        assert!(matches!(failed(true), Err(Failed { hung: true })), "a timeout still ends following");
        assert!(rects_or_none(Ok(vec![RECT])).is_ok_and(|rects| rects == [RECT]));
    }

    #[test]
    fn element_is_scrolled_when_it_is_not_the_document() {
        assert_eq!(scroll_by(true, true), ScrollBy::Element);
    }

    #[test]
    fn document_or_no_item_pattern_scrolls_the_range() {
        assert_eq!(scroll_by(false, true), ScrollBy::Range);
        assert_eq!(scroll_by(true, false), ScrollBy::Range);
        assert_eq!(scroll_by(false, false), ScrollBy::Range);
    }

    #[test]
    fn one_scroll_per_sentence() {
        assert!(may_scroll(false, false));
        assert!(!may_scroll(false, true));
    }

    #[test]
    fn no_scroll_with_a_rectangle() {
        assert!(!may_scroll(true, false));
        assert!(!may_scroll(true, true));
    }

    #[test]
    fn scroll_line_has_no_text() {
        let took = Duration::from_micros(4100);
        assert_eq!(
            scroll_line(3, 7, ScrollBy::Element, Went::Ok, None, took),
            "[read] session 3 sentence 7 scroll by element: ok, no rectangle yet, 4.1 ms"
        );
        assert_eq!(
            scroll_line(3, 7, ScrollBy::Range, Went::Ok, Some(RECT), took),
            "[read] session 3 sentence 7 scroll by range: ok, (5, 10) 40x20, 4.1 ms"
        );
        for (hung, name) in [(false, "failed"), (true, "timed out")] {
            assert!(scroll_line(3, 7, ScrollBy::Range, Went::failed(hung), None, took).contains(name));
        }
    }

    #[test]
    fn word_line_has_no_text() {
        let took = Duration::from_micros(3200);
        assert_eq!(
            word_line(3, 7, at(12, 5), WordBy::Characters, Some(RECT), took),
            "[read] session 3 sentence 7 word 12+5: by characters, (5, 10) 40x20, 3.2 ms"
        );
        assert_eq!(
            word_line(3, 0, at(0, 5), WordBy::Unit, Some(RECT), took),
            "[read] session 3 sentence 0 word 0+5: whole unit, (5, 10) 40x20, 3.2 ms"
        );
        assert_eq!(
            word_line(3, 7, at(12, 5), WordBy::Refused, None, took),
            "[read] session 3 sentence 7 word 12+5: REFUSED, no rectangle, 3.2 ms"
        );
        assert_eq!(
            word_line(3, 7, at(0, 5), WordBy::Call(Went::TimedOut), None, took),
            "[read] session 3 sentence 7 word 0+5: timed out, no rectangle, 3.2 ms"
        );
    }
}

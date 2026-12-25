//! Reading a document aloud (ADR 0028): clean text, sentences, and the reading session. Pure logic
//! with no Windows types, threads or I/O. The reader thread (roadmap 12.2c) reads chunks of text
//! from the app, gives them to [`Session`] and does what it returns.
//!
//! - Offsets are UTF-16 units, as UI Automation counts them. [`clean`] changes no length, so an
//!   offset in clean text is the same offset in the app's text.
//! - A chunk may stop anywhere. The sentence it leaves unfinished is held and joined to the next
//!   chunk, so a sentence is never spoken in two parts because of where a chunk stopped.
//! - One sentence is handed out at a time, the next when speech has started the last. Never on a
//!   timer.
//! - A pause keeps the place of the sentence that was speaking.
//!
//! Nothing here has a `Debug` that shows text.

use std::collections::VecDeque;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::events::{HiddenText, ReadNote, ReadProgress, WordSpan};

/// The longest sentence handed out, in UTF-16 units; a longer one is cut at a space.
pub const READ_SENTENCE_MAX: usize = 400;
/// The longest text read from the app at once, and the longest step spoken, in UTF-16 units.
pub const READ_CHUNK_MAX: usize = 2000;
/// This many blank chunks in a row end the session.
pub const READ_BLANK_MAX: u32 = 200;

/// What the step keys move by (ADR 0029). Saved as `tts_read_unit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReadUnit {
    Word,
    Line,
    /// A placeholder default until the tester's own use is known (8.3).
    #[default]
    Sentence,
    Paragraph,
}

impl ReadUnit {
    pub const ALL: [ReadUnit; 4] = [Self::Word, Self::Line, Self::Sentence, Self::Paragraph];

    /// The panel's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Word => "Word",
            Self::Line => "Line",
            Self::Sentence => "Sentence",
            Self::Paragraph => "Paragraph",
        }
    }

    /// The unit after this one, for the Ctrl+Alt+Shift+U cycle: Word, Line, Sentence, Paragraph,
    /// Word.
    pub fn next(self) -> Self {
        match self {
            Self::Word => Self::Line,
            Self::Line => Self::Sentence,
            Self::Sentence => Self::Paragraph,
            Self::Paragraph => Self::Word,
        }
    }
}

/// Words whose full stop does not end a sentence, as written.
const ABBREVIATIONS: [&str; 11] = ["Mr", "Mrs", "Ms", "Dr", "Prof", "St", "vs", "etc", "e.g", "i.e", "No"];

/// Control characters and objects (U+FFFC) become spaces, one for one, so the UTF-16 length and
/// every offset stay the same.
pub fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_control() || c == '\u{FFFC}' { ' ' } else { c }).collect()
}

/// Whether `text` has nothing to say once it is [`clean`]. A step passes over such a unit.
pub fn is_blank(text: &str) -> bool {
    clean(text).trim().is_empty()
}

/// The sentences of `text` as UTF-16 ranges, in order, without the space around them. Blank text
/// has none.
///
/// A sentence ends at `.`, `!`, `?` or `…` plus any closing quotes or brackets, followed by white
/// space or the end; also at `。！？` with nothing after. A full stop does not end one after a
/// single capital letter or one of the abbreviations. One longer than [`READ_SENTENCE_MAX`] is cut
/// at the last space.
pub fn sentences(text: &str) -> Vec<Range<usize>> {
    scan(&Chars::new(text), true).0
}

/// Where the sentence holding `at` starts; both are UTF-16 offsets in `text`. A point touching the
/// end of a sentence is in it, unless the next starts right there. A point in the space between
/// two sentences is in the next. After the last sentence it is `at` itself: nothing is left.
pub fn sentence_start(text: &str, at: usize) -> usize {
    let found = sentences(text);
    sentence_holding(&found, at).map_or(at, |i| found[i].start)
}

/// The first word of `text`: everything up to the first white space after it. `None` for blank
/// text. The view goes there when a sentence starts, before the voice reports any word (ADR 0030).
pub fn first_word(text: &str) -> Option<WordSpan> {
    let word = text.split_whitespace().next()?;
    let before: String = text.chars().take_while(|c| c.is_whitespace()).collect();
    Some(WordSpan { start: utf16_len(&before) as u32, len: utf16_len(word) as u32 })
}

/// How far into a step's `text` its spoken text starts, in UTF-16 units: `wording::step_text` leaves
/// out the white space in front (ADR 0034).
pub fn step_lead(text: &str) -> usize {
    let text = clean(text);
    utf16_len(&text) - utf16_len(text.trim_start())
}

/// One press of a step key (ADR 0029).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStep {
    Next,
    Previous,
}

/// How many units the waiting `steps` move by together, forward if positive: they are done as one,
/// and only the unit they end at is spoken. With `opening` there was no session, so the first press
/// opens one and speaks the unit at the start point without moving.
pub fn waiting_moves(steps: &[ReadStep], opening: bool) -> i32 {
    let by = |step: &ReadStep| match step {
        ReadStep::Next => 1,
        ReadStep::Previous => -1,
    };
    steps.iter().skip(usize::from(opening)).map(by).sum()
}

/// Where [`sentence_step`] starts from in a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepFrom {
    /// The sentence holding this UTF-16 offset.
    At(usize),
    /// Before the first sentence: the steps come from the paragraph before.
    Before,
    /// After the last sentence: the steps come from the paragraph after.
    After,
}

/// Where a sentence step ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SentenceStep {
    /// This sentence of the paragraph, as a UTF-16 range.
    Sentence(Range<usize>),
    /// Outside the paragraph, with this many steps left: positive goes on in the next one from
    /// [`StepFrom::Before`], negative in the one before from [`StepFrom::After`]. 0 only when no
    /// step was asked for and the paragraph is blank.
    Beyond(i32),
}

/// Moves by `steps` sentences in the paragraph `text` (ADR 0029). A blank paragraph uses up no
/// step. Which sentence holds an offset is as for [`sentence_start`]; after the last sentence, the
/// next one is in the next paragraph and the one before is the last.
pub fn sentence_step(text: &str, from: StepFrom, steps: i32) -> SentenceStep {
    let found = sentences(text);
    let count = found.len() as i32;
    let start = match from {
        StepFrom::Before => -1,
        StepFrom::After => count,
        StepFrom::At(at) => match sentence_holding(&found, at) {
            Some(i) => i as i32,
            None if steps < 0 => count,
            None => count - 1,
        },
    };
    let target = start.saturating_add(steps);
    if let Some(sentence) = usize::try_from(target).ok().and_then(|i| found.get(i)) {
        SentenceStep::Sentence(sentence.clone())
    } else if steps > 0 {
        SentenceStep::Beyond(target - count + 1)
    } else if steps < 0 {
        SentenceStep::Beyond(target)
    } else {
        SentenceStep::Beyond(0)
    }
}

/// The index of the sentence holding `at`. `None` after the last one.
fn sentence_holding(found: &[Range<usize>], at: usize) -> Option<usize> {
    (0..found.len()).find(|&i| {
        let s = &found[i];
        at < s.end || at == s.end && found.get(i + 1).is_none_or(|next| next.start != at)
    })
}

/// The characters of a text with their UTF-16 offsets.
struct Chars {
    /// Offset and character.
    list: Vec<(usize, char)>,
    /// The text's length in UTF-16 units.
    len: usize,
}

impl Chars {
    fn new(text: &str) -> Self {
        let mut len = 0;
        let list = text
            .chars()
            .map(|c| {
                let at = len;
                len += c.len_utf16();
                (at, c)
            })
            .collect();
        Self { list, len }
    }

    fn count(&self) -> usize {
        self.list.len()
    }

    fn char(&self, i: usize) -> char {
        self.list[i].1
    }

    /// The offset of character `i`; the length for the one past the end.
    fn offset(&self, i: usize) -> usize {
        self.list.get(i).map_or(self.len, |&(at, _)| at)
    }

    /// The first character from `i` on that is not white space.
    fn skip_space(&self, mut i: usize) -> usize {
        while i < self.count() && self.char(i).is_whitespace() {
            i += 1;
        }
        i
    }

    /// The offsets of `start..end` without trailing white space.
    fn trimmed(&self, start: usize, mut end: usize) -> Range<usize> {
        while end > start && self.char(end - 1).is_whitespace() {
            end -= 1;
        }
        self.offset(start)..self.offset(end)
    }
}

/// Finds the sentences. With `complete` false the text goes on after its end, so a sentence whose
/// end can't be told yet is not given: the second value is the offset it starts at.
fn scan(text: &Chars, complete: bool) -> (Vec<Range<usize>>, Option<usize>) {
    let mut found = Vec::new();
    let mut start = text.skip_space(0);
    while start < text.count() {
        let end = sentence_end(text, start, complete);
        let stop = end.unwrap_or(text.count());
        while text.trimmed(start, stop).len() > READ_SENTENCE_MAX {
            let cut = cut_point(text, start);
            found.push(text.trimmed(start, cut));
            start = text.skip_space(cut);
        }
        if end.is_none() {
            return (found, (start < text.count()).then(|| text.offset(start)));
        }
        if start < stop {
            found.push(text.trimmed(start, stop));
        }
        start = text.skip_space(stop);
    }
    (found, None)
}

/// The character after the sentence that starts at `start`, or `None` when that can't be told yet.
fn sentence_end(text: &Chars, start: usize, complete: bool) -> Option<usize> {
    let n = text.count();
    for i in start..n {
        let c = text.char(i);
        let wide = is_wide_mark(c);
        if !wide && !matches!(c, '.' | '!' | '?' | '…') {
            continue;
        }
        let mut after = i + 1;
        while after < n && (is_closing(text.char(after)) || wide && is_wide_mark(text.char(after))) {
            after += 1;
        }
        if after == n {
            // More marks, closing quotes or the rest of "3.5" may follow.
            return complete.then_some(n);
        }
        if wide || text.char(after).is_whitespace() && !(c == '.' && is_abbreviated(text, start, i)) {
            return Some(after);
        }
    }
    complete.then_some(n)
}

/// Where to cut a sentence that is too long: at the last white space inside the limit, else at the
/// limit. Always between two characters, so a surrogate pair is never split.
fn cut_point(text: &Chars, start: usize) -> usize {
    let limit = text.offset(start) + READ_SENTENCE_MAX;
    let inside = (start + 1..=text.count()).take_while(|&i| text.offset(i) <= limit);
    let last = inside.last().unwrap_or(start + 1);
    (start + 1..=last).rev().find(|&i| i < text.count() && text.char(i).is_whitespace()).unwrap_or(last)
}

/// Whether the full stop at `dot` belongs to a single capital letter or an abbreviation.
fn is_abbreviated(text: &Chars, start: usize, dot: usize) -> bool {
    let mut from = dot;
    while from > start && (text.char(from - 1).is_alphanumeric() || text.char(from - 1) == '.') {
        from -= 1;
    }
    let word: String = (from..dot).map(|i| text.char(i)).collect();
    let word = word.trim_start_matches('.');
    let letter = word.rsplit('.').next().unwrap_or("");
    let mut chars = letter.chars();
    let single_capital = chars.next().is_some_and(char::is_uppercase) && chars.next().is_none();
    single_capital || ABBREVIATIONS.contains(&word)
}

/// End marks that need no space after them.
fn is_wide_mark(c: char) -> bool {
    matches!(c, '。' | '！' | '？')
}

fn is_closing(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '’' | '”' | '»' | '›' | ')' | ']' | '}' | '」' | '』' | '）' | '】' | '》' | '〉'
    )
}

/// A point in the text the session was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// What [`Session::chunk`] returned for the chunk. Never used twice, also across sessions.
    pub chunk: u32,
    /// UTF-16 units from the chunk's start.
    pub offset: usize,
}

/// Where a chunk stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkEnd {
    /// Inside a paragraph: its last sentence may go on in the next chunk.
    Inside,
    /// At the end of a paragraph.
    Paragraph,
    /// At the end of the document.
    Document,
}

/// One sentence to publish as `CoreEvent::ReadingText`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    pub session: u32,
    pub index: u32,
    pub text: HiddenText,
    /// No sentence follows this one.
    pub last: bool,
    /// Where it starts.
    pub place: Place,
}

/// What the reader thread does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Publish this sentence.
    Say(Sentence),
    /// Publish this note.
    Note(ReadNote),
    /// Read the next chunk and pass it to [`Session::chunk`], or report [`Session::skipped`].
    NeedChunk,
    /// Nothing until a command or a report arrives.
    Wait,
}

/// What a press of the read key (`Action::ReadToggle`) asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Find a start point and call [`Session::open`].
    Start,
    /// Reading is paused now: stop the voice.
    Pause,
    /// The silence just before this press already paused reading. Do nothing.
    Stay,
    /// Check that the document is as it was, then call [`Session::resume`] and read from here. After
    /// a step that is where its unit starts ([`Session::stepped`]): read from the start of the
    /// sentence holding it.
    Resume(Place),
}

/// What must be as it was at the pause for reading to resume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unchanged {
    /// The same foreground window.
    pub window: bool,
    /// The same document element.
    pub element: bool,
    /// The app's caret is where it was, or there was none and still is none.
    pub caret: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Idle,
    Reading,
    Paused,
}

/// Text ready to hand out, in document order.
enum Ready {
    Sentence { text: String, place: Place },
    Skipped,
}

/// Text of a paragraph whose last sentence is not finished yet.
#[derive(Default)]
struct Held {
    text: String,
    /// Where each chunk's text begins: its UTF-16 offset in `text`, and its place.
    parts: Vec<(usize, Place)>,
}

impl Held {
    fn push(&mut self, text: &str, place: Place) {
        self.parts.push((utf16_len(&self.text), place));
        self.text.push_str(text);
    }

    fn place(&self, offset: usize) -> Option<Place> {
        let (from, place) = self.parts.iter().rfind(|(from, _)| *from <= offset)?;
        Some(Place { chunk: place.chunk, offset: place.offset + offset - from })
    }

    /// Takes the finished sentences out; with `complete`, everything.
    fn take(&mut self, complete: bool) -> Vec<(String, Place)> {
        let (found, rest) = scan(&Chars::new(&self.text), complete);
        let taken = found
            .into_iter()
            .filter_map(|range| {
                let place = self.place(range.start)?;
                Some((utf16_slice(&self.text, range).to_string(), place))
            })
            .collect();
        match rest {
            Some(from) => {
                let first = self.place(from);
                let later = self.parts.iter().filter(|(at, _)| *at > from).map(|&(at, place)| (at - from, place));
                self.parts = first.map(|place| (0, place)).into_iter().chain(later).collect();
                self.text = utf16_slice(&self.text, from..usize::MAX).to_string();
            }
            None => *self = Self::default(),
        }
        taken
    }
}

/// One document being read: what to say next, and where to go on after a pause.
///
/// The thread calls [`press`](Self::press) and [`silence`](Self::silence) for the keys,
/// [`progress`](Self::progress) for each `ReadingState`, and then [`step`](Self::step) until it
/// answers [`Step::Wait`]. Keys go first, before reports that arrived with them.
#[derive(Default)]
pub struct Session {
    mode: Mode,
    /// The current or last session's number.
    id: u32,
    next_chunk: u32,
    /// The last silence interrupted reading, and no press has answered it yet.
    interrupted: bool,
    held: Held,
    ready: VecDeque<Ready>,
    /// The last thing read was a part that was skipped: more of it says nothing new.
    skipping: bool,
    blank: u32,
    /// Set when no more text comes: the note that ends the session.
    ended: Option<ReadNote>,
    /// Places of the sentences handed out and not finished.
    out: VecDeque<(u32, Place)>,
    next_index: u32,
    started: Option<u32>,
    finished: Option<u32>,
    /// The unit the last step spoke. While set, the session has no text of its own.
    stepped: Option<Place>,
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn is_reading(&self) -> bool {
        self.mode == Mode::Reading
    }

    /// The read key.
    ///
    /// Its own Ctrl silences speech before it arrives, so a press after a silence that interrupted
    /// reading means pause, and it is paused already. No timer is involved.
    pub fn press(&mut self) -> Press {
        let interrupted = std::mem::take(&mut self.interrupted);
        match self.mode {
            Mode::Idle => Press::Start,
            Mode::Reading => {
                self.mode = Mode::Paused;
                Press::Pause
            }
            Mode::Paused if interrupted => Press::Stay,
            Mode::Paused => self.place().map_or(Press::Start, Press::Resume),
        }
    }

    /// Speech was silenced. It pauses reading at once: a silence that comes before the queue has
    /// opened the session gives no [`ReadProgress::CutOff`].
    pub fn silence(&mut self) {
        self.interrupted = self.mode == Mode::Reading;
        self.pause();
    }

    /// A step key (ADR 0029). Pauses reading, and forgets the silence its own Ctrl made, so the read
    /// key goes on from here instead of being taken as a pause.
    ///
    /// Returns the place to step from: the sentence that was speaking, or the unit the last step
    /// spoke. `None` when there is no place: find a start point and speak the unit there without
    /// moving. The caller does the same when the document is not as it was ([`Unchanged`]).
    pub fn step_key(&mut self) -> Option<Place> {
        self.interrupted = false;
        self.pause();
        if self.mode == Mode::Paused { self.place() } else { None }
    }

    /// A step ended at a unit, spoken or refused. It opens a new session, which is paused there, so
    /// a late report about the old one changes nothing. Returns the session's number and the place
    /// that [`step_key`](Self::step_key) and [`press`](Self::press) give from now on: the caller
    /// keeps the unit's start under its chunk number.
    pub fn stepped(&mut self) -> (u32, Place) {
        self.open();
        self.mode = Mode::Paused;
        let place = Place { chunk: self.next_chunk, offset: 0 };
        self.next_chunk = self.next_chunk.wrapping_add(1);
        self.stepped = Some(place);
        (self.id, place)
    }

    /// Stops handing out sentences and keeps the place, for example when another window came to
    /// the front.
    pub fn pause(&mut self) {
        if self.mode == Mode::Reading {
            self.mode = Mode::Paused;
        }
    }

    /// Ends the session for good: speech was turned off, or the document is gone.
    pub fn stop(&mut self) {
        self.mode = Mode::Idle;
        self.interrupted = false;
        self.clear();
    }

    /// Ends the session for good because the document can't be read any further. Returns
    /// [`ReadNote::Skipped`] when a skipped part was not said yet, for the caller to say.
    pub fn fail(&mut self) -> Option<ReadNote> {
        let skipped = self.ready.iter().any(|r| matches!(r, Ready::Skipped));
        self.stop();
        skipped.then_some(ReadNote::Skipped)
    }

    /// Opens a new session, whose first chunk starts at the start point. Returns its number.
    pub fn open(&mut self) -> u32 {
        self.stop();
        self.mode = Mode::Reading;
        self.id = self.id.wrapping_add(1);
        self.id
    }

    /// Answers [`Press::Resume`]. When everything is as it was, opens a new session, whose first
    /// chunk starts at the place given. Otherwise `None`: start afresh, as for [`Press::Start`].
    pub fn resume(&mut self, unchanged: Unchanged) -> Option<u32> {
        if unchanged.window && unchanged.element && unchanged.caret {
            Some(self.open())
        } else {
            self.stop();
            None
        }
    }

    /// The next chunk's text as the app gave it. Returns the chunk's number for [`Place`].
    pub fn chunk(&mut self, text: &str, end: ChunkEnd) -> u32 {
        let number = self.next_chunk;
        self.next_chunk = self.next_chunk.wrapping_add(1);
        if self.mode == Mode::Idle || self.ended.is_some() {
            return number;
        }
        let text = clean(text);
        if is_blank(&text) {
            self.blank += 1;
        } else {
            self.blank = 0;
            self.skipping = false;
        }
        self.held.push(&text, Place { chunk: number, offset: 0 });
        if end == ChunkEnd::Document {
            self.ended = Some(ReadNote::End);
        } else if self.blank >= READ_BLANK_MAX {
            self.ended = Some(ReadNote::Nothing);
        }
        self.take_held(end != ChunkEnd::Inside || self.ended.is_some());
        number
    }

    /// The next chunk will not follow on from the last one, so nothing is joined across the gap.
    pub fn gap(&mut self) {
        self.take_held(true);
    }

    /// A part was not read because it may hold a password. Said once for a run of such parts.
    pub fn skipped(&mut self) {
        self.gap();
        self.blank = 0;
        if !std::mem::replace(&mut self.skipping, true) {
            self.ready.push_back(Ready::Skipped);
        }
    }

    /// The document ended without a last chunk: its last part was skipped, or nothing was left at
    /// the start point.
    pub fn end(&mut self) {
        self.gap();
        self.ended.get_or_insert(ReadNote::End);
    }

    /// A `CoreEvent::ReadingState`. One about another session is ignored. A late one still counts
    /// after a pause: it says which sentence was speaking.
    pub fn progress(&mut self, session: u32, state: ReadProgress) {
        if session != self.id || self.mode == Mode::Idle {
            return;
        }
        match state {
            ReadProgress::Started(index) => self.started = Some(index),
            ReadProgress::Finished(index) => {
                self.finished = Some(index);
                self.out.retain(|(i, _)| *i > index);
                if self.mode == Mode::Paused && self.all_said() {
                    // It was paused as its last sentence ended: there is nothing to resume.
                    self.stop();
                }
            }
            // Where the voice is inside a sentence changes nothing here (ADR 0030).
            ReadProgress::Word(..) => {}
            ReadProgress::CutOff | ReadProgress::CutOffByFocus => self.pause(),
        }
    }

    /// Where the read key would resume a paused session, without pressing it: nothing changes, and
    /// a silence that interrupted reading is still remembered. `None` when it is not paused.
    pub fn paused_place(&self) -> Option<Place> {
        if self.mode == Mode::Paused { self.place() } else { None }
    }

    /// What to do now. Call it again after doing it, until it answers [`Step::Wait`].
    pub fn step(&mut self) -> Step {
        if self.mode != Mode::Reading || self.last_out().is_some_and(|last| self.started < Some(last)) {
            return Step::Wait;
        }
        match self.ready.front() {
            Some(Ready::Skipped) => {
                self.ready.pop_front();
                Step::Note(ReadNote::Skipped)
            }
            Some(Ready::Sentence { .. }) => {
                // Handed out only once it is known whether another follows.
                let more = self.ready.iter().skip(1).any(|r| matches!(r, Ready::Sentence { .. }));
                if !more && self.ended.is_none() {
                    return Step::NeedChunk;
                }
                let Some(Ready::Sentence { text, place }) = self.ready.pop_front() else {
                    return Step::Wait;
                };
                let index = self.next_index;
                self.next_index += 1;
                self.out.push_back((index, place));
                Step::Say(Sentence { session: self.id, index, text: HiddenText(text), last: !more, place })
            }
            None => match self.ended {
                None => Step::NeedChunk,
                Some(note) if self.all_said() => {
                    self.stop();
                    Step::Note(note)
                }
                Some(_) => Step::Wait,
            },
        }
    }

    /// The last sentence handed out.
    fn last_out(&self) -> Option<u32> {
        self.next_index.checked_sub(1)
    }

    /// No text is left and every sentence handed out has finished.
    fn all_said(&self) -> bool {
        self.ended.is_some()
            && !self.ready.iter().any(|r| matches!(r, Ready::Sentence { .. }))
            && self.finished == self.last_out()
    }

    /// Where reading goes on: the sentence speaking, or the next one between two sentences, or the
    /// unit of the last step.
    fn place(&self) -> Option<Place> {
        let handed_out = self.out.iter().map(|&(_, place)| place);
        let ready = self.ready.iter().filter_map(|r| match r {
            Ready::Sentence { place, .. } => Some(*place),
            Ready::Skipped => None,
        });
        // `out` holds only unfinished sentences, so its first is the one speaking.
        self.stepped.or_else(|| handed_out.chain(ready).next()).or_else(|| self.held.place(0))
    }

    fn take_held(&mut self, complete: bool) {
        let taken = self.held.take(complete);
        self.ready.extend(taken.into_iter().map(|(text, place)| Ready::Sentence { text, place }));
    }

    /// Forgets the text and the counts. Session and chunk numbers go on.
    fn clear(&mut self) {
        *self = Self {
            mode: self.mode,
            id: self.id,
            next_chunk: self.next_chunk,
            interrupted: self.interrupted,
            ..Self::default()
        };
    }
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The part of `text` between two UTF-16 offsets that lie between characters.
fn utf16_slice(text: &str, range: Range<usize>) -> &str {
    let mut at = 0;
    let (mut from, mut to) = (text.len(), text.len());
    for (byte, c) in text.char_indices() {
        if at >= range.start {
            from = from.min(byte);
        }
        if at >= range.end {
            to = byte;
            break;
        }
        at += c.len_utf16();
    }
    &text[from..to]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<&str> {
        sentences(text).into_iter().map(|r| utf16_slice(text, r)).collect()
    }

    // ── Sentences ──

    #[test]
    fn sentence_ends_at_marks_and_closing_quotes() {
        assert_eq!(split("One. Two! Three? Four… Five"), ["One.", "Two!", "Three?", "Four…", "Five"]);
        assert_eq!(split("He said \"go.\" Then (he left.) So."), ["He said \"go.\"", "Then (he left.)", "So."]);
        assert_eq!(split("“Yes.” ‘No!’ Really?! Wait... what"), ["“Yes.”", "‘No!’", "Really?!", "Wait...", "what"]);
        // White space around a sentence is not part of it.
        assert_eq!(sentences("  One.  Two.  "), [2..6, 8..12]);
        assert!(sentences("").is_empty());
        assert!(sentences(" \t ").is_empty());
    }

    #[test]
    fn abbreviations_and_initials_do_not_end_a_sentence() {
        for text in [
            "Ask Dr. Smith.",
            "Mr. and Mrs. Jones met Ms. Lee.",
            "Prof. Hill of St. Ives.",
            "Cats vs. dogs.",
            "Tea, milk etc. are here.",
            "Fruit, e.g. apples, i.e. food.",
            "See No. 5.",
            "By J. R. Hartley.",
            "The U.S. team.",
            "(Dr. Smith)",
        ] {
            assert_eq!(split(text), [text]);
        }
        // Whole words, as written.
        assert_eq!(split("He said no. She left."), ["He said no.", "She left."]);
        assert_eq!(split("The best. The rest."), ["The best.", "The rest."]);
        assert_eq!(split("Use HTML. Then stop."), ["Use HTML.", "Then stop."]);
        // Only a full stop belongs to an abbreviation.
        assert_eq!(split("Who, Dr? Me."), ["Who, Dr?", "Me."]);
    }

    #[test]
    fn a_decimal_point_does_not_end_a_sentence() {
        assert_eq!(split("It is 3.5 metres. Go to example.com now."), ["It is 3.5 metres.", "Go to example.com now."]);
    }

    #[test]
    fn text_without_an_end_mark_is_one_sentence() {
        assert_eq!(split("A heading"), ["A heading"]);
        assert_eq!(split("One. A tail "), ["One.", "A tail"]);
    }

    #[test]
    fn cjk_marks_end_without_a_space() {
        assert_eq!(split("一。二！三？四"), ["一。", "二！", "三？", "四"]);
        assert_eq!(split("「はい。」と言った。"), ["「はい。」", "と言った。"]);
        assert_eq!(split("本当！？そう。"), ["本当！？", "そう。"]);
    }

    #[test]
    fn an_over_long_sentence_is_cut_at_a_space() {
        let word = "abcdefghi ";
        let text = word.repeat(95) + "end.";
        let found = sentences(&text);
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|r| r.len() <= READ_SENTENCE_MAX), "{found:?}");
        assert_eq!(found[0], 0..399, "the space at 399 is the last inside the limit");
        assert_eq!(found[1].start, 400);
        // With no space the limit is the cut, and nothing is lost.
        let found = sentences(&"x".repeat(1000));
        assert_eq!(found, [0..400, 400..800, 800..1000]);
        // Exactly the limit is not cut, also with space after it.
        assert_eq!(sentences(&"x".repeat(400)), vec![Range { start: 0, end: 400 }]);
        assert_eq!(sentences(&("x".repeat(400) + "   ")), vec![Range { start: 0, end: 400 }]);
    }

    #[test]
    fn a_cut_never_splits_a_surrogate_pair() {
        // One unit, then pairs: the limit falls inside a pair.
        let text = "x".to_string() + &"💣".repeat(300);
        let found = sentences(&text);
        assert_eq!(found, [0..399, 399..601]);
        assert_eq!(split(&text).concat(), text);
    }

    #[test]
    fn sentence_start_finds_the_sentence_at_a_point() {
        let text = "One. Two.  Three";
        for (at, start) in [(0, 0), (2, 0), (4, 0), (5, 5), (7, 5), (9, 5), (10, 11), (12, 11), (16, 11)] {
            assert_eq!(sentence_start(text, at), start, "at {at}");
        }
        assert_eq!(sentence_start("One.  ", 5), 5, "after the last sentence");
        assert_eq!(sentence_start("", 0), 0);
        assert_eq!(sentence_start("一。二。", 2), 2, "the next one starts right there");
        assert_eq!(sentence_start("💣 a. b", 6), 6, "offsets are UTF-16 units");
    }

    #[test]
    fn clean_keeps_the_utf16_length() {
        let raw = "a\r\n\tb\u{FFFC}é💣\u{B}\u{7F}\u{85}\0c";
        let text = clean(raw);
        assert_eq!(text, "a   b é💣    c");
        assert_eq!(utf16_len(&text), utf16_len(raw));
        assert_eq!(utf16_len(raw), raw.encode_utf16().count());
    }

    // ── Steps ──

    #[test]
    fn read_unit_cycles() {
        assert_eq!(ReadUnit::default(), ReadUnit::Sentence);
        assert_eq!(ReadUnit::ALL.map(ReadUnit::label), ["Word", "Line", "Sentence", "Paragraph"]);
        for (i, unit) in ReadUnit::ALL.into_iter().enumerate() {
            assert_eq!(unit.next(), ReadUnit::ALL[(i + 1) % 4]);
        }
    }

    #[test]
    fn waiting_steps_add_up() {
        use ReadStep::{Next, Previous};
        assert_eq!(waiting_moves(&[Next], false), 1);
        assert_eq!(waiting_moves(&[Previous], false), -1);
        assert_eq!(waiting_moves(&[Next, Next, Next], false), 3);
        assert_eq!(waiting_moves(&[Previous, Previous, Next], false), -1);
        assert_eq!(waiting_moves(&[Next, Previous], false), 0);
        assert_eq!(waiting_moves(&[], false), 0);
    }

    #[test]
    fn the_step_that_opens_does_not_move() {
        use ReadStep::{Next, Previous};
        assert_eq!(waiting_moves(&[Next], true), 0);
        assert_eq!(waiting_moves(&[Previous], true), 0);
        assert_eq!(waiting_moves(&[Previous, Next, Next], true), 2);
        assert_eq!(waiting_moves(&[], true), 0);
    }

    /// The sentence a step ends at, or the steps left.
    fn stepped_to(text: &str, from: StepFrom, steps: i32) -> Result<&str, i32> {
        match sentence_step(text, from, steps) {
            SentenceStep::Sentence(range) => Ok(utf16_slice(text, range)),
            SentenceStep::Beyond(left) => Err(left),
        }
    }

    #[test]
    fn sentence_step_inside_a_paragraph() {
        let text = "💣 one. Two.  Three.";
        let at = StepFrom::At;
        assert_eq!(stepped_to(text, at(0), 1), Ok("Two."));
        assert_eq!(stepped_to(text, at(0), 2), Ok("Three."));
        assert_eq!(stepped_to(text, at(0), 0), Ok("💣 one."), "no move: the one holding the position");
        assert_eq!(stepped_to(text, at(14), -1), Ok("Two."));
        assert_eq!(stepped_to(text, at(14), -2), Ok("💣 one."));
        // From inside a sentence, as after a word step.
        assert_eq!(stepped_to(text, at(10), 1), Ok("Three."));
        assert_eq!(stepped_to(text, at(10), -1), Ok("💣 one."));
        assert_eq!(stepped_to(text, at(10), 0), Ok("Two."));
    }

    #[test]
    fn sentence_step_past_both_edges() {
        let text = "One. Two. ";
        let at = StepFrom::At;
        assert_eq!(stepped_to(text, at(5), 1), Err(1));
        assert_eq!(stepped_to(text, at(0), 4), Err(3));
        assert_eq!(stepped_to(text, at(0), -1), Err(-1));
        assert_eq!(stepped_to(text, at(5), -3), Err(-2));
        // In the space after the last sentence.
        assert_eq!(stepped_to(text, at(10), 1), Err(1));
        assert_eq!(stepped_to(text, at(10), -1), Ok("Two."));
        assert_eq!(stepped_to(text, at(10), 0), Ok("Two."));
    }

    #[test]
    fn sentence_step_enters_a_neighbour() {
        let text = "One. Two. Three.";
        assert_eq!(stepped_to(text, StepFrom::Before, 1), Ok("One."));
        assert_eq!(stepped_to(text, StepFrom::Before, 3), Ok("Three."));
        assert_eq!(stepped_to(text, StepFrom::Before, 5), Err(2));
        assert_eq!(stepped_to(text, StepFrom::After, -1), Ok("Three."));
        assert_eq!(stepped_to(text, StepFrom::After, -3), Ok("One."));
        assert_eq!(stepped_to(text, StepFrom::After, -5), Err(-2));
    }

    #[test]
    fn sentence_step_over_a_blank_paragraph() {
        for text in ["", "\r", "  \r\n"] {
            assert_eq!(stepped_to(text, StepFrom::Before, 2), Err(2), "{text:?}");
            assert_eq!(stepped_to(text, StepFrom::After, -2), Err(-2), "{text:?}");
            assert_eq!(stepped_to(text, StepFrom::At(0), 1), Err(1), "{text:?}");
            assert_eq!(stepped_to(text, StepFrom::At(0), -1), Err(-1), "{text:?}");
            assert_eq!(stepped_to(text, StepFrom::At(0), 0), Err(0), "{text:?}");
        }
    }

    #[test]
    fn blank_units_are_told() {
        for text in ["", " ", "\r\n", "\u{FFFC}", "\t\u{A0}\0"] {
            assert!(is_blank(text), "{text:?}");
        }
        assert!(!is_blank(" . "));
    }

    // ── Session ──

    fn opened() -> Session {
        let mut s = Session::new();
        assert_eq!(s.press(), Press::Start);
        assert_eq!(s.open(), 1);
        s
    }

    /// A session reading `text`, a whole document of one chunk.
    fn reading(text: &str) -> Session {
        let mut s = opened();
        assert_eq!(s.step(), Step::NeedChunk);
        s.chunk(text, ChunkEnd::Document);
        s
    }

    fn say(s: &mut Session) -> Sentence {
        match s.step() {
            Step::Say(sentence) => sentence,
            other => panic!("expected a sentence, got {other:?}"),
        }
    }

    /// Takes the next sentence and says it started; checks the text and `last`.
    fn speak(s: &mut Session, text: &str, last: bool) -> Sentence {
        let sentence = say(s);
        assert_eq!((sentence.text.as_str(), sentence.last), (text, last));
        s.progress(sentence.session, ReadProgress::Started(sentence.index));
        sentence
    }

    fn finish(s: &mut Session, index: u32) {
        s.progress(s.id(), ReadProgress::Finished(index));
    }

    const SAME: Unchanged = Unchanged { window: true, element: true, caret: true };

    #[test]
    fn a_sentence_across_two_chunks_is_joined() {
        let mut s = opened();
        let first = s.chunk("One. She says ", ChunkEnd::Inside);
        assert_eq!(s.step(), Step::NeedChunk, "it is not known whether another follows One.");
        let second = s.chunk("hello to Dr.", ChunkEnd::Inside);
        // The full stop at the end of a chunk does not end the sentence yet.
        assert_eq!(s.step(), Step::NeedChunk);
        let third = s.chunk(" Smith. Bye.", ChunkEnd::Paragraph);
        assert_eq!(speak(&mut s, "One.", false).place, Place { chunk: first, offset: 0 });
        let joined = speak(&mut s, "She says hello to Dr. Smith.", false);
        assert_eq!(joined.place, Place { chunk: first, offset: 5 });
        assert_eq!(s.step(), Step::NeedChunk);
        s.chunk("", ChunkEnd::Document);
        assert_eq!(speak(&mut s, "Bye.", true).place, Place { chunk: third, offset: 8 });
        assert!(first < second && second < third);
    }

    #[test]
    fn a_held_sentence_keeps_the_place_of_each_chunk() {
        let mut s = opened();
        let first = s.chunk("One", ChunkEnd::Inside);
        let second = s.chunk(" two. Three", ChunkEnd::Inside);
        let third = s.chunk(" four. Five", ChunkEnd::Document);
        assert_eq!(speak(&mut s, "One two.", false).place, Place { chunk: first, offset: 0 });
        assert_eq!(speak(&mut s, "Three four.", false).place, Place { chunk: second, offset: 6 });
        assert_eq!(speak(&mut s, "Five", true).place, Place { chunk: third, offset: 7 });
    }

    #[test]
    fn a_decimal_point_at_the_end_of_a_chunk_is_joined() {
        let mut s = opened();
        s.chunk("It is 3.", ChunkEnd::Inside);
        s.chunk("5 metres.", ChunkEnd::Document);
        speak(&mut s, "It is 3.5 metres.", true);
    }

    #[test]
    fn a_long_held_sentence_is_cut_where_whole_text_would_be() {
        let text = "abcdefghi ".repeat(130) + "end.";
        let whole: Vec<String> = split(&text).into_iter().map(str::to_string).collect();
        let mut s = opened();
        let (a, rest) = text.split_at(333);
        let (b, c) = rest.split_at(500);
        s.chunk(a, ChunkEnd::Inside);
        s.chunk(b, ChunkEnd::Inside);
        s.chunk(c, ChunkEnd::Document);
        let mut got = Vec::new();
        while let Step::Say(sentence) = s.step() {
            s.progress(sentence.session, ReadProgress::Started(sentence.index));
            got.push(sentence.text.0);
        }
        assert_eq!(got, whole);
    }

    #[test]
    fn a_skipped_part_ends_the_held_sentence() {
        let mut s = opened();
        s.chunk("One. Before the", ChunkEnd::Inside);
        s.skipped();
        s.skipped();
        s.chunk("After it.", ChunkEnd::Document);
        speak(&mut s, "One.", false);
        speak(&mut s, "Before the", false);
        assert_eq!(s.step(), Step::Note(ReadNote::Skipped), "once for the run");
        speak(&mut s, "After it.", true);
        assert_eq!(s.step(), Step::Wait);
        finish(&mut s, 2);
        assert_eq!(s.step(), Step::Note(ReadNote::End));
    }

    #[test]
    fn a_skipped_last_part_still_gives_last() {
        let mut s = opened();
        s.chunk("One.", ChunkEnd::Paragraph);
        s.skipped();
        assert_eq!(s.step(), Step::NeedChunk);
        s.end();
        speak(&mut s, "One.", true);
        assert_eq!(s.step(), Step::Note(ReadNote::Skipped));
        assert_eq!(s.step(), Step::Wait);
        finish(&mut s, 0);
        assert_eq!(s.step(), Step::Note(ReadNote::End));
        assert_eq!(s.step(), Step::Wait);
    }

    #[test]
    fn a_failure_gives_the_waiting_skipped_note() {
        let mut s = opened();
        s.chunk("One. Before the field.", ChunkEnd::Paragraph);
        speak(&mut s, "One.", false);
        s.skipped();
        assert_eq!(s.step(), Step::NeedChunk, "the note waits behind a sentence");
        assert_eq!(s.fail(), Some(ReadNote::Skipped));
    }

    #[test]
    fn a_failure_with_nothing_skipped_is_silent() {
        let mut s = opened();
        s.chunk("One.", ChunkEnd::Paragraph);
        assert_eq!(s.fail(), None);

        // Said already: not said again.
        let mut s = Session::new();
        s.open();
        s.skipped();
        assert_eq!(s.step(), Step::Note(ReadNote::Skipped));
        assert_eq!(s.fail(), None);
    }

    #[test]
    fn a_failure_ends_the_session() {
        let mut s = opened();
        s.chunk("One. Two.", ChunkEnd::Paragraph);
        s.skipped();
        s.fail();
        assert!(!s.is_reading());
        assert_eq!(s.step(), Step::Wait);
        assert_eq!(s.press(), Press::Start);
        s.open();
        assert_eq!(s.step(), Step::NeedChunk, "nothing is left of the old one");
    }

    #[test]
    fn a_gap_ends_the_held_sentence() {
        let mut s = opened();
        s.chunk("One two", ChunkEnd::Inside);
        s.gap();
        s.chunk("three.", ChunkEnd::Document);
        speak(&mut s, "One two", false);
        speak(&mut s, "three.", true);
    }

    #[test]
    fn the_next_sentence_waits_for_started() {
        let mut s = reading("One. Two. Three.");
        let one = say(&mut s);
        assert_eq!((one.session, one.index), (1, 0));
        assert_eq!(s.step(), Step::Wait);
        s.progress(1, ReadProgress::Started(0));
        let two = say(&mut s);
        assert_eq!((two.index, two.last), (1, false));
        // One ahead, no more, also when the first finishes.
        assert_eq!(s.step(), Step::Wait);
        finish(&mut s, 0);
        assert_eq!(s.step(), Step::Wait);
        s.progress(1, ReadProgress::Started(1));
        assert!(say(&mut s).last);
        s.progress(1, ReadProgress::Started(2));
        assert_eq!(s.step(), Step::Wait, "the end is said when the last sentence has finished");
        finish(&mut s, 2);
        assert_eq!(s.step(), Step::Note(ReadNote::End));
        assert!(!s.is_reading());
        assert_eq!(s.press(), Press::Start);
    }

    #[test]
    fn trailing_blank_chunks_still_give_last() {
        let mut s = opened();
        s.chunk("One.", ChunkEnd::Paragraph);
        assert_eq!(s.step(), Step::NeedChunk);
        s.chunk("\r", ChunkEnd::Paragraph);
        assert_eq!(s.step(), Step::NeedChunk);
        s.chunk("", ChunkEnd::Document);
        speak(&mut s, "One.", true);
    }

    #[test]
    fn a_document_with_nothing_left_says_the_end() {
        let mut s = reading(" \r");
        assert_eq!(s.step(), Step::Note(ReadNote::End));
        assert!(!s.is_reading());
        let mut s = opened();
        s.end();
        assert_eq!(s.step(), Step::Note(ReadNote::End));
    }

    #[test]
    fn two_hundred_blank_chunks_end_with_nothing() {
        let mut s = opened();
        for _ in 0..READ_BLANK_MAX - 1 {
            s.chunk(" ", ChunkEnd::Paragraph);
        }
        assert_eq!(s.step(), Step::NeedChunk);
        s.chunk("", ChunkEnd::Paragraph);
        assert_eq!(s.step(), Step::Note(ReadNote::Nothing));
        assert!(!s.is_reading());

        // Text in between starts the count again.
        let mut s = opened();
        for _ in 0..READ_BLANK_MAX - 1 {
            s.chunk("", ChunkEnd::Paragraph);
        }
        s.chunk("One.", ChunkEnd::Paragraph);
        s.chunk("", ChunkEnd::Paragraph);
        assert_eq!(s.step(), Step::NeedChunk);
    }

    #[test]
    fn the_r_table() {
        // No session: start.
        let mut s = Session::new();
        assert_eq!(s.press(), Press::Start);
        // Reading, and no silence was seen (the modifiers stayed down): pause.
        let mut s = reading("One. Two.");
        speak(&mut s, "One.", false);
        assert_eq!(s.press(), Press::Pause);
        assert!(!s.is_reading());
        assert_eq!(s.step(), Step::Wait);
        // Paused: resume.
        assert_eq!(s.press(), Press::Resume(Place { chunk: 0, offset: 0 }));
        assert_eq!(s.resume(SAME), Some(2));
        assert!(s.is_reading());
        // Stopped for good: start.
        s.stop();
        assert_eq!(s.press(), Press::Start);
    }

    #[test]
    fn ctrl_then_r_pauses_and_the_next_r_resumes() {
        let mut s = reading("One. Two. Three.");
        speak(&mut s, "One.", false);
        speak(&mut s, "Two.", false);
        finish(&mut s, 0);
        // The chord's own Ctrl, then R.
        s.silence();
        assert_eq!(s.press(), Press::Stay);
        s.progress(1, ReadProgress::CutOff);
        assert_eq!(s.step(), Step::Wait);
        // The chord again: its Ctrl interrupts nothing.
        s.silence();
        assert_eq!(s.press(), Press::Resume(Place { chunk: 0, offset: 5 }));

        // Ctrl alone pauses too, and the next chord resumes.
        assert_eq!(s.resume(SAME), Some(2));
        s.chunk("Two. Three.", ChunkEnd::Document);
        speak(&mut s, "Two.", false);
        s.silence();
        s.silence();
        assert!(matches!(s.press(), Press::Resume(_)));
    }

    #[test]
    fn foreground_speech_pauses_and_r_resumes() {
        let mut s = reading("One. Two.");
        speak(&mut s, "One.", false);
        s.progress(1, ReadProgress::CutOff);
        assert!(!s.is_reading());
        assert_eq!(s.press(), Press::Resume(Place { chunk: 0, offset: 0 }));
    }

    #[test]
    fn cut_off_by_focus_pauses_at_the_same_place() {
        let mut s = reading("One. Two. Three.");
        speak(&mut s, "One.", false);
        speak(&mut s, "Two.", false);
        finish(&mut s, 0);
        s.progress(1, ReadProgress::CutOffByFocus);
        assert!(!s.is_reading());
        assert_eq!(s.step(), Step::Wait);
        assert_eq!(s.press(), Press::Resume(Place { chunk: 0, offset: 5 }));
    }

    #[test]
    fn paused_place_is_what_a_press_would_resume_and_keeps_interrupted() {
        let mut s = reading("One. Two. Three.");
        speak(&mut s, "One.", false);
        assert_eq!(s.paused_place(), None, "it is reading");
        s.progress(1, ReadProgress::CutOffByFocus);
        let place = Place { chunk: 0, offset: 0 };
        assert_eq!(s.paused_place(), Some(place));
        assert_eq!(s.paused_place(), Some(place), "asking changes nothing");
        assert_eq!(s.press(), Press::Resume(place));

        // A silence that interrupted reading is still answered by the chord's R as a pause.
        let mut s = reading("One. Two.");
        speak(&mut s, "One.", false);
        s.silence();
        assert_eq!(s.paused_place(), Some(place));
        assert_eq!(s.press(), Press::Stay);

        assert_eq!(Session::new().paused_place(), None, "no session");
    }

    #[test]
    fn a_silence_before_any_text_pauses_and_the_next_r_starts() {
        let mut s = opened();
        s.silence();
        assert_eq!(s.press(), Press::Stay);
        assert_eq!(s.press(), Press::Start, "there is no place to resume at");
    }

    #[test]
    fn resume_needs_the_same_window_element_and_caret() {
        let paused = || {
            let mut s = reading("One. Two.");
            speak(&mut s, "One.", false);
            s.pause();
            assert!(matches!(s.press(), Press::Resume(_)));
            s
        };
        assert_eq!(paused().resume(SAME), Some(2));
        for changed in [
            Unchanged { window: false, ..SAME },
            Unchanged { element: false, ..SAME },
            Unchanged { caret: false, ..SAME },
        ] {
            let mut s = paused();
            assert_eq!(s.resume(changed), None, "{changed:?}");
            assert_eq!(s.press(), Press::Start);
        }
    }

    #[test]
    fn a_pause_between_sentences_keeps_the_next() {
        let mut s = reading("One. Two. Three.");
        speak(&mut s, "One.", false);
        let two = say(&mut s);
        finish(&mut s, 0);
        s.pause();
        assert_eq!(s.press(), Press::Resume(two.place));
        // The same when the next one was not handed out yet.
        let mut s = reading("One. Two. Three.");
        speak(&mut s, "One.", false);
        finish(&mut s, 0);
        s.pause();
        assert_eq!(s.press(), Press::Resume(Place { chunk: 0, offset: 5 }));
    }

    #[test]
    fn a_late_report_after_a_pause_moves_the_place() {
        let mut s = reading("One. Two.");
        speak(&mut s, "One.", false);
        say(&mut s);
        s.silence();
        // Published before the silence, read after it: Two was speaking.
        finish(&mut s, 0);
        s.progress(1, ReadProgress::Started(1));
        assert_eq!(s.press(), Press::Stay);
        assert_eq!(s.press(), Press::Resume(Place { chunk: 0, offset: 5 }));
        // The last one had finished: nothing to resume.
        finish(&mut s, 1);
        assert_eq!(s.press(), Press::Start);
    }

    #[test]
    fn states_of_an_old_session_are_ignored() {
        let mut s = reading("One. Two.");
        speak(&mut s, "One.", false);
        s.pause();
        assert!(matches!(s.press(), Press::Resume(_)));
        assert_eq!(s.resume(SAME), Some(2));
        let chunk = s.chunk("One. Two.", ChunkEnd::Document);
        assert_eq!(chunk, 1, "chunk numbers go on");
        s.progress(1, ReadProgress::CutOff);
        assert!(s.is_reading());
        assert_eq!(say(&mut s).session, 2);
        s.progress(1, ReadProgress::Started(0));
        assert_eq!(s.step(), Step::Wait);
    }

    #[test]
    fn a_step_pauses_and_clears_the_silence() {
        // Nothing open: there is no place, and the press after it still starts.
        let mut s = Session::new();
        s.silence();
        assert_eq!(s.step_key(), None);
        assert_eq!(s.press(), Press::Start);
        // Reading, with the chord's own Ctrl or without it (the modifiers stayed down).
        for ctrl in [true, false] {
            let mut s = reading("One. Two. Three.");
            speak(&mut s, "One.", false);
            speak(&mut s, "Two.", false);
            finish(&mut s, 0);
            if ctrl {
                s.silence();
            }
            assert_eq!(s.step_key(), Some(Place { chunk: 0, offset: 5 }), "Ctrl {ctrl}");
            assert!(!s.is_reading());
            assert_eq!(s.step(), Step::Wait);
            // The step failed, say: R goes on at the same place and is not taken as a pause.
            assert_eq!(s.press(), Press::Resume(Place { chunk: 0, offset: 5 }));
        }
        // Reading, but no text yet: no place.
        let mut s = opened();
        assert_eq!(s.step_key(), None);
    }

    #[test]
    fn read_key_after_a_step_resumes_there() {
        let mut s = reading("One. Two.");
        speak(&mut s, "One.", false);
        s.silence();
        s.step_key();
        let (session, first) = s.stepped();
        assert_eq!((session, first), (2, Place { chunk: 1, offset: 0 }));
        assert!(!s.is_reading());
        assert_eq!(s.step(), Step::Wait);
        // The next step goes on from there.
        s.silence();
        assert_eq!(s.step_key(), Some(first));
        let (session, second) = s.stepped();
        assert_eq!((session, second), (3, Place { chunk: 2, offset: 0 }));
        // R, with its own Ctrl.
        s.silence();
        assert_eq!(s.press(), Press::Resume(second));
        assert_eq!(s.resume(SAME), Some(4));
        let chunk = s.chunk("Two.", ChunkEnd::Document);
        assert_eq!(chunk, 3, "chunk numbers go on");
        assert_eq!(speak(&mut s, "Two.", true).place, Place { chunk, offset: 0 });
        s.pause();
        assert_eq!(s.press(), Press::Resume(Place { chunk, offset: 0 }), "the step's place is gone");
        // The same when the step opened the session.
        let mut s = Session::new();
        assert_eq!(s.step_key(), None);
        let (_, place) = s.stepped();
        assert_eq!(s.press(), Press::Resume(place));
        // Speech off ends it.
        s.stop();
        assert_eq!(s.step_key(), None);
    }

    #[test]
    fn a_word_does_not_change_the_session() {
        let word = ReadProgress::Word(0, WordSpan { start: 0, len: 3 });
        let (mut with, mut without) = (reading("One. Two."), reading("One. Two."));
        for s in [&mut with, &mut without] {
            s.end();
            speak(s, "One.", false);
        }
        with.progress(1, word);
        for s in [&mut with, &mut without] {
            finish(s, 0);
            speak(s, "Two.", true);
        }
        // Late, after its sentence.
        with.progress(1, word);
        assert_eq!(with.step(), without.step());
        assert_eq!(with.step_key(), without.step_key());
    }

    #[test]
    fn late_reports_after_a_step_are_ignored() {
        let mut s = reading("One.");
        speak(&mut s, "One.", true);
        s.step_key();
        let (_, place) = s.stepped();
        finish(&mut s, 0);
        for state in [ReadProgress::Finished(0), ReadProgress::Started(0), ReadProgress::CutOff] {
            s.progress(1, state);
        }
        assert_eq!(s.step_key(), Some(place));
    }

    #[test]
    fn step_reports_do_not_change_a_stepped_session() {
        let word = ReadProgress::Word(0, WordSpan { start: 0, len: 3 });
        for last in [ReadProgress::Finished(0), ReadProgress::CutOff] {
            let mut s = Session::new();
            s.step_key();
            let (session, place) = s.stepped();
            for state in [ReadProgress::Started(0), word, last] {
                s.progress(session, state);
                assert!(!s.is_reading());
                assert_eq!(s.step(), Step::Wait, "{state:?}");
            }
            assert_eq!(s.press(), Press::Resume(place), "{last:?}");
            // Reading then starts at its first sentence.
            assert_eq!(s.resume(SAME), Some(session + 1));
            s.chunk("One. Two.", ChunkEnd::Document);
            speak(&mut s, "One.", false);
        }
    }

    #[test]
    fn step_lead_matches_step_text() {
        let texts = ["One two", " One two.\r\n", "\t\u{a0}caf\u{e9} au lait ", " \u{1F600} b", "\u{FFFC}One", "\r\n  x y"];
        for text in texts {
            let spoken = crate::wording::step_text(ReadUnit::Line, text);
            let clean = clean(text);
            let lead = step_lead(text);
            assert_eq!(utf16_slice(&clean, lead..lead + utf16_len(&spoken)), spoken, "{text:?}");
        }
        assert_eq!(step_lead("\t\u{a0}caf\u{e9}"), 2);
        assert_eq!(step_lead("One"), 0);
    }

    #[test]
    fn a_sentence_shows_no_text_in_debug() {
        let mut s = reading("Secret.");
        let step = s.step();
        assert!(matches!(step, Step::Say(_)));
        assert!(!format!("{step:?}").contains("Secret"), "{step:?}");
    }

    #[test]
    fn first_word_skips_space() {
        assert_eq!(first_word("  One two"), Some(WordSpan { start: 2, len: 3 }));
        assert_eq!(first_word("One, two"), Some(WordSpan { start: 0, len: 4 }), "with its comma");
        assert_eq!(first_word("One"), Some(WordSpan { start: 0, len: 3 }));
        assert_eq!(first_word(" \t "), None);
        assert_eq!(first_word(""), None);
    }

    #[test]
    fn first_word_counts_utf16_units() {
        assert_eq!(first_word("\u{a0}caf\u{e9}\u{1F600} b"), Some(WordSpan { start: 1, len: 6 }));
    }
}

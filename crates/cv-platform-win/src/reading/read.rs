//! The reader thread's UI Automation calls (ADR 0028): the document that has focus, where reading
//! starts, and the text a chunk at a time. The rules are in map.rs; what is said and when is
//! cv-core's `reading::Session`.
//!
//! `Reader::guarded_text_to` is the only place that calls `GetText`, and only after the range guard
//! (ADR 0031) allowed the range. Nothing here moves the app's caret or selection.

use std::{ffi::c_void, time::Instant};

use cv_core::{ReadUnit, ScreenPoint, ScreenRect, WordSpan};
use cv_core::reading::{ChunkEnd, SentenceStep, StepFrom, clean, sentence_start, sentence_step};
use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        System::Variant::VT_R8,
        UI::{
            Accessibility::{
                IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
                IUIAutomationScrollItemPattern, IUIAutomationTextPattern, IUIAutomationTextPattern2,
                IUIAutomationTextRange, IUIAutomationTextRange3, IUIAutomationTreeWalker, TextPatternRangeEndpoint,
                TextPatternRangeEndpoint_End as END, TextPatternRangeEndpoint_Start as START, TextUnit,
                TextUnit_Character, TextUnit_Line, TextUnit_Paragraph, TextUnit_Word,
                UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
                UIA_EditControlTypeId, UIA_FrameworkIdPropertyId, UIA_IsPasswordPropertyId, UIA_ProcessIdPropertyId,
                UIA_RuntimeIdPropertyId, UIA_ScrollItemPatternId, UIA_ScrollVerticalScrollPercentPropertyId,
                UIA_TextPattern2Id, UIA_TextPatternId,
            },
            WindowsAndMessaging::{GetPhysicalCursorPos, GetWindowRect},
        },
    },
    core::{BOOL, BSTR, Interface, Result},
};

use super::log;
use super::map::{
    self, CHUNK_LINES, Compared, LineBy, NotReady, READ_CHUNK_MAX, READ_WALK, START_ORDER, STEP_PARAGRAPH_MAX, Seen, StartAt,
    ScrollBy, Take, WalkEnd, Walked, WordBy, scroll_by, utf16_head, utf16_len, utf16_part,
};
use super::page::{self, OnScreen, PAGE_START_MAX, PageEnd, Scrolled};
use crate::{
    caret::UIA_TIMEOUT_MS,
    focus::map::is_hung,
    hover::read::{
        Failed, bounding_rects, cached_password, cached_rect, point_crashes, runtime_id, screen_rect, timed, timed_opt,
    },
    range_guard::{TextElement, Tools, guard, rules::range_allowed},
};

type Range = IUIAutomationTextRange;
type Outcome<T> = std::result::Result<T, Failed>;

/// A failure that is not a timeout means "there is none".
fn soft<T>(result: Outcome<Option<T>>) -> Outcome<Option<T>> {
    match result {
        Err(Failed { hung: false }) => Ok(None),
        other => other,
    }
}

/// The UI Automation object, the one cache request every element read uses, the control-view
/// walker, and the range guard's `IsPassword == true` condition.
pub(super) struct Reader {
    uia: IUIAutomation,
    request: IUIAutomationCacheRequest,
    walker: IUIAutomationTreeWalker,
    password_condition: IUIAutomationCondition,
}

/// The Edit or Document that is read.
pub(super) struct Holder {
    element: IUIAutomationElement,
    pattern: IUIAutomationTextPattern,
    id: Option<Vec<i32>>,
    document: Range,
    pub(super) pid: u32,
}

impl Holder {
    /// The same element, by runtime id. One that can't be read is never the same.
    pub(super) fn same(&self, other: &Holder) -> bool {
        self.id.is_some() && self.id == other.id
    }
}

/// What has the focus.
pub(super) enum Found {
    Holder(Holder),
    /// No Edit or Document with a Text pattern.
    Nothing,
    /// A password field is on the way, or one that can't be told from it.
    Password,
    /// A browser whose page is not there yet (ADR 0035).
    NotReady(NotReady),
}

/// One chunk of the document.
pub(super) struct Chunk {
    /// How it was made, for the log.
    pub(super) how: &'static str,
    /// `None` when the guard refused it.
    pub(super) text: Option<String>,
    pub(super) end: ChunkEnd,
    /// Where the next one starts.
    pub(super) next: Range,
    /// The next one does not follow on from the end of `text`.
    pub(super) gap: bool,
    pub(super) seen: Seen,
}

/// One unit a step came to (ADR 0029). No `Debug`: it holds text.
#[derive(Clone)]
pub(super) struct Unit {
    range: Range,
    /// `None` when the guard refused it.
    pub(super) text: Option<String>,
    /// It lies inside a password field (ADR 0053).
    in_password: bool,
}

impl Unit {
    /// A whole paragraph, which a step by sentence came to. Only a step by Word asks whether a unit
    /// is inside a password field.
    fn paragraph(range: Range, text: Option<String>) -> Self {
        Self { range, text, in_password: false }
    }

    /// Its start, as an empty range.
    pub(super) fn start(&self) -> Outcome<Range> {
        collapsed(&self.range, START)
    }

    /// The unit as something to find its words in (ADR 0034). `start` is its [`start`](Self::start).
    pub(super) fn trace(&self, start: &Range) -> Trace {
        Trace { sentence: self.range.clone(), after: start.clone(), scrolled: None }
    }
}

/// A sentence or the unit of a step being spoken, as a place in the document, to find its words in (ADR 0030).
pub(super) struct Trace {
    /// From its start, one Character for each UTF-16 unit. The end is wrong where the app counts
    /// otherwise, so a word is checked before it is used.
    sentence: Range,
    /// The end of the last word found, as an empty range.
    after: Range,
    /// The sentence the app was scrolled for last (ADR 0032), as the offset it starts at. Always 0
    /// while reading; the unit of a step can hold several (ADR 0034).
    pub(super) scrolled: Option<usize>,
}

impl Trace {
    /// All of it.
    pub(super) fn whole(&self) -> Range {
        self.sentence.clone()
    }
}

/// Where reading is in the document.
pub(super) struct Position {
    pub(super) at: Range,
    /// While set, `at` is in a refused paragraph, which is read line by line up to its end.
    lines_until: Option<Range>,
}

impl Position {
    pub(super) fn new(at: Range) -> Self {
        Self { at, lines_until: None }
    }
}

impl Reader {
    pub(super) fn new(uia: IUIAutomation) -> Result<Self> {
        let request = unsafe { uia.CreateCacheRequest() }?;
        for property in [
            UIA_ControlTypePropertyId,
            UIA_ProcessIdPropertyId,
            UIA_IsPasswordPropertyId,
            UIA_RuntimeIdPropertyId,
            UIA_BoundingRectanglePropertyId,
            // For `point_crashes` (ADR 0054).
            UIA_FrameworkIdPropertyId,
        ] {
            unsafe { request.AddProperty(property) }?;
        }
        for pattern in [UIA_TextPatternId, UIA_TextPattern2Id] {
            unsafe { request.AddPattern(pattern) }?;
        }
        let walker = unsafe { uia.ControlViewWalker() }?;
        let password_condition = unsafe { uia.CreatePropertyCondition(UIA_IsPasswordPropertyId, &true.into()) }?;
        Ok(Self { uia, request, walker, password_condition })
    }

    fn parent(&self, element: &IUIAutomationElement) -> Outcome<Option<IUIAutomationElement>> {
        timed_opt(|| unsafe { self.walker.GetParentElementBuildCache(element, &self.request) })
    }

    /// The focused element, else the nearest of its control-view parents, that is an Edit or a
    /// Document with a Text pattern. `class` is the foreground window's.
    pub(super) fn find(&self, class: &str) -> Outcome<Found> {
        let focused = timed_opt(|| unsafe { self.uia.GetFocusedElementBuildCache(&self.request) })?;
        let Some(mut current) = focused else { return Ok(Found::Nothing) };
        let focused_kind = unsafe { current.CachedControlType() }.ok();
        let mut passwords = Vec::new();
        for step in 0..=READ_WALK {
            passwords.push(cached_password(&current));
            let kind = unsafe { current.CachedControlType() }.ok();
            let pattern = unsafe { current.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
            if (kind == Some(UIA_EditControlTypeId) || kind == Some(UIA_DocumentControlTypeId))
                && let Ok(pattern) = pattern
            {
                // Before the pattern is asked for anything.
                if !map::path_allowed(&passwords) {
                    return Ok(Found::Password);
                }
                let document = timed(|| unsafe { pattern.DocumentRange() })?;
                let end = if kind == Some(UIA_EditControlTypeId) {
                    WalkEnd::Edit
                } else {
                    WalkEnd::Document { empty: map::is_browser(class) && is_empty(&document)? }
                };
                if let Some(why) = map::not_ready(class, focused_kind, &passwords, end) {
                    return Ok(Found::NotReady(why));
                }
                let id = runtime_id(&current);
                // Every place is compared with a copy: a browser's end after an empty password field at
                // the end of the page is past the last place reading gets to until it is copied (B-016).
                let document = timed(|| unsafe { document.Clone() })?;
                let pid = unsafe { current.CachedProcessId() }.map_or(0, |pid| pid as u32);
                return Ok(Found::Holder(Holder { element: current, pattern, id, document, pid }));
            }
            if step == READ_WALK {
                break;
            }
            let Some(parent) = self.parent(&current)? else { break };
            current = parent;
        }
        // A password field with no text to read at all still says what it is.
        if passwords.first() == Some(&Some(true)) {
            return Ok(Found::Password);
        }
        let not_ready = map::not_ready(class, focused_kind, &passwords, WalkEnd::NoText);
        Ok(not_ready.map_or(Found::Nothing, Found::NotReady))
    }

    /// Where reading starts: the beginning of the sentence at the first start point there is. `window`
    /// is the foreground window.
    pub(super) fn start(&self, holder: &Holder, window: isize) -> Outcome<(StartAt, Range)> {
        for from in START_ORDER {
            let point = match from {
                StartAt::Caret => caret(holder)?,
                StartAt::Pointer => soft(at_pointer(holder))?,
                StartAt::Page => soft(page_start(holder, window))?,
                StartAt::Visible => soft(first_visible(holder))?,
                StartAt::Document => Some(collapsed(&holder.document, START)?),
            };
            if let Some(point) = point {
                return Ok((from, self.sentence_at(holder, &point)?));
            }
        }
        // `START_ORDER` ends with the document, which always gives a point.
        Err(Failed { hung: false })
    }

    /// The beginning of the sentence holding `point`. The text around it is read from the start of
    /// its paragraph, or from 8 lines back in a long one. The point itself when that text may not
    /// be read, and the start of its line when Characters and the text do not match.
    pub(super) fn sentence_at(&self, holder: &Holder, point: &Range) -> Outcome<Range> {
        let paragraph = expanded(point, TextUnit_Paragraph)?;
        if order(&paragraph, START, point, START)? > 0 {
            return collapsed(point, START);
        }
        let mut from = collapsed(&paragraph, START)?;
        let mut before = self.text_between(holder, &from, point)?;
        if before.as_deref().is_some_and(|t| utf16_len(t) > READ_CHUNK_MAX) {
            let back = collapsed(point, START)?;
            timed(|| unsafe { back.MoveEndpointByUnit(START, TextUnit_Line, -CHUNK_LINES) })?;
            if order(&back, START, &paragraph, START)? > 0 {
                from = collapsed(&back, START)?;
            }
            before = self.text_between(holder, &from, point)?;
        }
        let Some(before) = before else { return collapsed(point, START) };
        let at = utf16_len(&before);
        if at > READ_CHUNK_MAX {
            return line_start(point);
        }
        let Some(around) = self.text_between(holder, &from, &collapsed(&paragraph, END)?)? else {
            return collapsed(point, START);
        };
        let sentence = sentence_start(&clean(&around), at);
        if sentence == at {
            return collapsed(point, START);
        }
        match self.forward(holder, &from, utf16_head(&around, sentence))? {
            Some(start) => Ok(start),
            None => line_start(point),
        }
    }

    fn text_between(&self, holder: &Holder, from: &Range, to: &Range) -> Outcome<Option<String>> {
        let range = collapsed(from, START)?;
        set_end(&range, to, START)?;
        Ok(self.guarded_text(holder, &range)?.0)
    }

    /// The place right after `text`, which starts at `from`: moved there by Characters, one for
    /// each UTF-16 unit, and checked. `None` when the app's text there is not `text`.
    pub(super) fn forward(&self, holder: &Holder, from: &Range, text: &str) -> Outcome<Option<Range>> {
        let range = collapsed(from, START)?;
        if text.is_empty() {
            return Ok(Some(range));
        }
        let units = utf16_len(text) as i32;
        timed(|| unsafe { range.MoveEndpointByUnit(END, TextUnit_Character, units) })?;
        if self.guarded_text(holder, &range)?.0.as_deref() != Some(text) {
            return Ok(None);
        }
        Ok(Some(collapsed(&range, END)?))
    }

    /// The next chunk, or `None` at the document's end. The caller moves `position.at` on to
    /// `next`; a failure that is not a timeout is also what a place that does not advance gives.
    pub(super) fn chunk(&self, holder: &Holder, position: &mut Position) -> Outcome<Option<Chunk>> {
        if order(&position.at, START, &holder.document, END)? >= 0 {
            return Ok(None);
        }
        let chunk = self.make_chunk(holder, position)?;
        if order(&chunk.next, START, &position.at, START)? <= 0 {
            log(|| format!("[read] the chunk by {} did not advance", chunk.how));
            return Err(Failed { hung: false });
        }
        Ok(Some(chunk))
    }

    fn make_chunk(&self, holder: &Holder, position: &mut Position) -> Outcome<Chunk> {
        let at = position.at.clone();
        if let Some(until) = &position.lines_until
            && order(&at, START, until, END)? >= 0
        {
            position.lines_until = None;
        }
        if position.lines_until.is_none() {
            let paragraph = to_end_of(&at, &expanded(&at, TextUnit_Paragraph)?)?;
            if let Some(chunk) = self.paragraph_chunk(holder, &at, &paragraph)? {
                return Ok(chunk);
            }
            // Refused: the position stays, and the paragraph is read line by line.
            position.lines_until = Some(paragraph);
        }
        let until = position.lines_until.as_ref().ok_or(Failed { hung: false })?;
        let (by, line) = map::next_line(|by| line_from(&at, until, by))?;
        let (text, seen) = self.guarded_text(holder, &line)?;
        let (text, gap) = match text {
            // A line this long is cut; what is left of it is not read.
            Some(text) if utf16_len(&text) > READ_CHUNK_MAX => (Some(map::chunk_cut(&text).to_string()), true),
            text => (text, false),
        };
        Self::made(by.name(), text, holder, &line, until, gap, seen)
    }

    /// A chunk of a paragraph's rest; `None` when the guard refused it.
    fn paragraph_chunk(&self, holder: &Holder, at: &Range, paragraph: &Range) -> Outcome<Option<Chunk>> {
        let (Some(text), seen) = self.guarded_text(holder, paragraph)? else { return Ok(None) };
        let units = utf16_len(&text);
        if map::take(units, None) == Take::Paragraph {
            return Self::made("paragraph", Some(text), holder, paragraph, paragraph, false, seen).map(Some);
        }

        let lines = collapsed(at, START)?;
        timed(|| unsafe { lines.MoveEndpointByUnit(END, TextUnit_Line, CHUNK_LINES) })?;
        clamp_end(&lines, paragraph)?;
        let (Some(text), seen) = self.guarded_text(holder, &lines)? else { return Ok(None) };
        if map::take(units, Some(utf16_len(&text))) == Take::Lines {
            return Self::made("lines", Some(text), holder, &lines, paragraph, false, seen).map(Some);
        }

        let kept = map::chunk_cut(&text);
        if let Some(next) = self.forward(holder, at, kept)? {
            let text = Some(kept.to_string());
            return Ok(Some(Chunk { how: "cut", text, end: ChunkEnd::Inside, next, gap: false, seen }));
        }
        // Characters and the text do not match: one line instead, and on from the next.
        let line = to_end_of(at, &expanded(at, TextUnit_Line)?)?;
        clamp_end(&line, paragraph)?;
        let (Some(text), seen) = self.guarded_text(holder, &line)? else { return Ok(None) };
        let gap = utf16_len(&text) > READ_CHUNK_MAX;
        let text = if gap { map::chunk_cut(&text).to_string() } else { text };
        Self::made("line", Some(text), holder, &line, paragraph, gap, seen).map(Some)
    }

    /// The chunk that `range` covers, in a paragraph that ends where `paragraph` does.
    fn made(
        how: &'static str,
        text: Option<String>,
        holder: &Holder,
        range: &Range,
        paragraph: &Range,
        gap: bool,
        seen: Seen,
    ) -> Outcome<Chunk> {
        let end = map::chunk_end(
            order(range, END, &holder.document, END)? >= 0,
            order(range, END, paragraph, END)? >= 0,
        );
        Ok(Chunk { how, text, end, next: collapsed(range, END)?, gap, seen })
    }

    /// The step keys (ADR 0029): `moves` units on from the one holding `at`, over blank ones and, by
    /// Word, password fields (ADR 0053).
    pub(super) fn step(
        &self,
        holder: &Holder,
        at: &Range,
        unit: ReadUnit,
        moves: i32,
        opening: bool,
    ) -> Outcome<Walked<Unit>> {
        let over = |u: &Unit| map::passed_over(unit, u.text.as_deref(), u.in_password);
        match text_unit(unit) {
            Some(unit) => {
                let there = self.unit(holder, expanded(at, unit)?)?;
                map::walk(there, moves, opening, over, |u, forward| self.neighbour(holder, &u.range, unit, forward))
            }
            None => {
                let there = self.sentence_there(holder, at)?;
                map::walk(there, moves, opening, over, |u, forward| self.next_sentence(holder, &u.range, forward))
            }
        }
    }

    fn unit(&self, holder: &Holder, range: Range) -> Outcome<Unit> {
        let (text, seen) = self.guarded_text(holder, &range)?;
        Ok(Unit { range, text, in_password: seen.in_password })
    }

    fn neighbour(&self, holder: &Holder, range: &Range, unit: TextUnit, forward: bool) -> Outcome<Option<Unit>> {
        moved(range, unit, forward)?.map(|range| self.unit(holder, range)).transpose()
    }

    /// The text of a whole paragraph, for its sentences.
    fn paragraph_text(&self, holder: &Holder, paragraph: &Range) -> Outcome<Option<String>> {
        Ok(self.guarded_text_to(holder, paragraph, STEP_PARAGRAPH_MAX)?.0)
    }

    /// How far `at` is into `paragraph`, in UTF-16 units. `None` when the text up to it may not be
    /// read.
    fn offset_in(&self, holder: &Holder, paragraph: &Range, at: &Range) -> Outcome<Option<usize>> {
        if order(paragraph, START, at, START)? >= 0 {
            return Ok(Some(0));
        }
        let before = collapsed(paragraph, START)?;
        set_end(&before, at, START)?;
        Ok(self.paragraph_text(holder, &before)?.map(|text| utf16_len(&text)))
    }

    /// The sentence holding `at`: its paragraph when that is blank or refused, its line when
    /// sentences can't be looked for or found.
    fn sentence_there(&self, holder: &Holder, at: &Range) -> Outcome<Unit> {
        let paragraph = expanded(at, TextUnit_Paragraph)?;
        let Some(text) = self.paragraph_text(holder, &paragraph)? else {
            return Ok(Unit::paragraph(paragraph, None));
        };
        if map::steps_by_sentence(utf16_len(&text)) {
            let Some(offset) = self.offset_in(holder, &paragraph, at)? else {
                return Ok(Unit::paragraph(paragraph, None));
            };
            match sentence_step(&clean(&text), StepFrom::At(offset), 0) {
                SentenceStep::Sentence(found) => {
                    if let Some(unit) = self.locate(holder, &paragraph, &text, found)? {
                        return Ok(unit);
                    }
                }
                SentenceStep::Beyond(_) => return Ok(Unit::paragraph(paragraph, Some(text))),
            }
        }
        self.unit(holder, expanded(at, TextUnit_Line)?)
    }

    /// The sentence after or before the one that starts at `range`. A blank paragraph on the way is
    /// given as a unit of its own, and so is a refused one.
    fn next_sentence(&self, holder: &Holder, range: &Range, forward: bool) -> Outcome<Option<Unit>> {
        let paragraph = expanded(range, TextUnit_Paragraph)?;
        let offset = self.offset_in(holder, &paragraph, range)?;
        if let (Some(offset), Some(text)) = (offset, self.paragraph_text(holder, &paragraph)?) {
            let step = if forward { 1 } else { -1 };
            let found = if map::steps_by_sentence(utf16_len(&text)) {
                sentence_step(&clean(&text), StepFrom::At(offset), step)
            } else {
                return self.neighbour(holder, range, TextUnit_Line, forward);
            };
            if let SentenceStep::Sentence(found) = found {
                return match self.locate(holder, &paragraph, &text, found)? {
                    Some(unit) => Ok(Some(unit)),
                    None => self.neighbour(holder, range, TextUnit_Line, forward),
                };
            }
        }

        let Some(beside) = moved(&paragraph, TextUnit_Paragraph, forward)? else { return Ok(None) };
        let Some(text) = self.paragraph_text(holder, &beside)? else {
            return Ok(Some(Unit::paragraph(beside, None)));
        };
        if map::steps_by_sentence(utf16_len(&text)) {
            let (from, step) = if forward { (StepFrom::Before, 1) } else { (StepFrom::After, -1) };
            match sentence_step(&clean(&text), from, step) {
                SentenceStep::Sentence(found) => {
                    if let Some(unit) = self.locate(holder, &beside, &text, found)? {
                        return Ok(Some(unit));
                    }
                }
                SentenceStep::Beyond(_) => return Ok(Some(Unit::paragraph(beside, Some(text)))),
            }
        }
        // Its line nearest to this paragraph.
        if forward {
            self.unit(holder, expanded(&beside, TextUnit_Line)?).map(Some)
        } else {
            self.neighbour(holder, &collapsed(&paragraph, START)?, TextUnit_Line, false)
        }
    }

    /// The range of the sentence at `found` in `paragraph`, whose text is `text`: moved there by
    /// Characters, and checked. `None` when the app's text there is not the sentence.
    fn locate(
        &self,
        holder: &Holder,
        paragraph: &Range,
        text: &str,
        found: std::ops::Range<usize>,
    ) -> Outcome<Option<Unit>> {
        let range = collapsed(paragraph, START)?;
        timed(|| unsafe { range.MoveEndpointByUnit(END, TextUnit_Character, found.end as i32) })?;
        if found.start > 0 {
            timed(|| unsafe { range.MoveEndpointByUnit(START, TextUnit_Character, found.start as i32) })?;
        }
        let unit = self.unit(holder, range)?;
        let same = unit.text.as_deref().is_none_or(|t| t == map::utf16_part(text, found.start, found.end));
        Ok(same.then_some(unit))
    }

    /// Finds a sentence again that starts right after `before` in the chunk at `chunk`: by
    /// Characters, else by its text in the rest of the paragraph. `None` when neither gives it.
    pub(super) fn trace(&self, holder: &Holder, chunk: &Range, before: &str, sentence: &str) -> Outcome<Option<Trace>> {
        let start = match self.forward(holder, chunk, before)? {
            Some(start) => start,
            None => {
                let rest = to_end_of(chunk, &expanded(chunk, TextUnit_Paragraph)?)?;
                let Some(found) = find_text(&rest, sentence)? else { return Ok(None) };
                collapsed(&found, START)?
            }
        };
        let range = collapsed(&start, START)?;
        timed(|| unsafe { range.MoveEndpointByUnit(END, TextUnit_Character, utf16_len(sentence) as i32) })?;
        Ok(Some(Trace { sentence: range, after: start, scrolled: None }))
    }

    /// The range of the word at `span` of `sentence`, whose place is `trace`: by Characters, else by
    /// its text after the last word found. `None` when neither gives it, or it may not be read.
    pub(super) fn word(
        &self,
        holder: &Holder,
        trace: &mut Trace,
        sentence: &str,
        span: WordSpan,
    ) -> Outcome<(WordBy, Option<Range>)> {
        let (from, to) = (span.start as usize, span.start as usize + span.len as usize);
        let expected = utf16_part(sentence, from, to);
        let range = collapsed(&trace.sentence, START)?;
        timed(|| unsafe { range.MoveEndpointByUnit(END, TextUnit_Character, to as i32) })?;
        if from > 0 {
            timed(|| unsafe { range.MoveEndpointByUnit(START, TextUnit_Character, from as i32) })?;
        }
        let Some(text) = self.guarded_text(holder, &range)?.0 else { return Ok((WordBy::Refused, None)) };
        // The sentence was cleaned before it was spoken.
        let (by, found) = if clean(&text) == expected {
            (WordBy::Characters, range)
        } else {
            let rest = timed(|| unsafe { trace.sentence.Clone() })?;
            timed(|| unsafe { rest.MoveEndpointByRange(START, &trace.after, START) })?;
            match find_text(&rest, expected)? {
                Some(found) => (WordBy::FindText, found),
                None => return Ok((WordBy::Missing, None)),
            }
        };
        trace.after = collapsed(&found, END)?;
        Ok((by, Some(found)))
    }

    /// Asks the app to bring `word` into view (ADR 0032): the element around it, where there is one
    /// smaller than the document, else the word's own range. Says which was asked, also when it
    /// failed. The app may do it later, or not at all.
    pub(super) fn scroll_to(&self, holder: &Holder, word: &Range) -> (ScrollBy, Outcome<()>) {
        match self.item_around(holder, word) {
            Ok(Some(item)) => match timed(|| unsafe { item.ScrollIntoView() }) {
                Err(Failed { hung: false }) => {}
                done => return (ScrollBy::Element, done),
            },
            Ok(None) | Err(Failed { hung: false }) => {}
            Err(hung) => return (ScrollBy::Element, Err(hung)),
        }
        (ScrollBy::Range, timed(|| unsafe { word.ScrollIntoView(true) }))
    }

    /// The element around `word` as something to scroll to; `None` when the word's range is to be
    /// scrolled to instead.
    fn item_around(&self, holder: &Holder, word: &Range) -> Outcome<Option<IUIAutomationScrollItemPattern>> {
        let Ok(word) = word.cast::<IUIAutomationTextRange3>() else { return Ok(None) };
        let around = timed_opt(|| unsafe { word.GetEnclosingElementBuildCache(&self.request) })?;
        let Some(around) = around else { return Ok(None) };
        // Known only when both have an id.
        let part = runtime_id(&around).is_some_and(|id| holder.id.as_ref().is_some_and(|document| *document != id));
        if !part {
            return Ok(None);
        }
        let item = soft(timed_opt(|| unsafe {
            around.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
        }))?;
        Ok(match scroll_by(part, item.is_some()) {
            ScrollBy::Element => item,
            ScrollBy::Range => None,
        })
    }

    /// The range's text, at most one unit more than `READ_CHUNK_MAX`, so that more can be told.
    /// `None` when the guard refuses it.
    fn guarded_text(&self, holder: &Holder, range: &Range) -> Outcome<(Option<String>, Seen)> {
        self.guarded_text_to(holder, range, READ_CHUNK_MAX)
    }

    /// The same with another limit. The only call of `GetText` on this thread.
    fn guarded_text_to(&self, holder: &Holder, range: &Range, max: usize) -> Outcome<(Option<String>, Seen)> {
        let tools = Tools {
            walker: &self.walker,
            request: &self.request,
            password_condition: &self.password_condition,
            walk: READ_WALK,
        };
        let text_element = TextElement { pattern: &holder.pattern, id: holder.id.as_deref(), path: &[] };
        let facts = guard(&tools, &text_element, range)?.facts;
        let seen = Seen { steps: facts.steps(), fields: facts.fields.len(), in_password: facts.inside_password() };
        if !range_allowed(&facts) {
            return Ok((None, seen));
        }
        let text = timed(|| unsafe { range.GetText(max as i32 + 1) })?;
        Ok((Some(text.to_string()), seen))
    }
}

/// The UI Automation unit a step moves by; a sentence is none.
fn text_unit(unit: ReadUnit) -> Option<TextUnit> {
    match unit {
        ReadUnit::Word => Some(TextUnit_Word),
        ReadUnit::Line => Some(TextUnit_Line),
        ReadUnit::Paragraph => Some(TextUnit_Paragraph),
        ReadUnit::Sentence => None,
    }
}

/// Where a word is on the screen: the first rectangle that shows some of it. `None` when it is out
/// of view.
///
/// Brave gives none for a range that starts where a link or bold text does, however often it is
/// asked, but does for the Word unit there. No text is read for this.
pub(super) fn word_rect(word: &Range) -> Outcome<Option<ScreenRect>> {
    if let Some(rect) = map::shown_rect(&rects(word)?) {
        return Ok(Some(rect));
    }
    let unit = expanded(word, TextUnit_Word)?;
    Ok(map::shown_rect(&rects(&unit)?))
}

fn rects(range: &Range) -> Outcome<Vec<ScreenRect>> {
    map::rects_or_none(timed(|| bounding_rects(range)))
}

/// The first place `text` is found in `range`, compared exactly. It gives a range and no text.
fn find_text(range: &Range, text: &str) -> Outcome<Option<Range>> {
    let text = BSTR::from(text);
    timed_opt(|| unsafe { range.FindText(&text, false, false) })
}

/// The whole unit after or before the one at the start of `range`. `None` at the document's edge,
/// and when the app says it moved but did not.
fn moved(range: &Range, unit: TextUnit, forward: bool) -> Outcome<Option<Range>> {
    // Whole first: `Move` takes an empty range only to the next boundary.
    let from = expanded(range, unit)?;
    let to = timed(|| unsafe { from.Clone() })?;
    if timed(|| unsafe { to.Move(unit, if forward { 1 } else { -1 }) })? == 0 {
        return Ok(None);
    }
    timed(|| unsafe { to.ExpandToEnclosingUnit(unit) })?;
    let ahead = order(&to, START, &from, START)?;
    Ok(if forward { ahead > 0 } else { ahead < 0 }.then_some(to))
}

/// The app's caret as an empty range: `GetCaretRange`, else the start of the first selection.
/// `None` when there is none, as on a web page.
pub(super) fn caret(holder: &Holder) -> Outcome<Option<Range>> {
    let pattern =
        unsafe { holder.element.GetCachedPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) };
    if let Ok(pattern) = pattern {
        let mut active = BOOL(0);
        if let Some(range) = soft(timed_opt(|| unsafe { pattern.GetCaretRange(&mut active) }))? {
            return collapsed(&range, START).map(Some);
        }
    }
    soft(first_selection(holder))
}

fn first_selection(holder: &Holder) -> Outcome<Option<Range>> {
    let Some(ranges) = timed_opt(|| unsafe { holder.pattern.GetSelection() })? else { return Ok(None) };
    if timed(|| unsafe { ranges.Length() })? <= 0 {
        return Ok(None);
    }
    let first = timed(|| unsafe { ranges.GetElement(0) })?;
    collapsed(&first, START).map(Some)
}

/// The text nearest the pointer, only while the pointer is inside the document's rectangle. `None` in
/// a .NET text box, where asking for it crashes the program (ADR 0054).
fn at_pointer(holder: &Holder) -> Outcome<Option<Range>> {
    if point_crashes(&holder.element) {
        return Ok(None);
    }
    let mut pt = POINT::default();
    if unsafe { GetPhysicalCursorPos(&mut pt) }.is_err() {
        return Ok(None);
    }
    let inside = unsafe { holder.element.CachedBoundingRectangle() }
        .is_ok_and(|r| (r.left..r.right).contains(&pt.x) && (r.top..r.bottom).contains(&pt.y));
    if !inside {
        return Ok(None);
    }
    match timed_opt(|| unsafe { holder.pattern.RangeFromPoint(pt) })? {
        Some(range) => collapsed(&range, START).map(Some),
        None => Ok(None),
    }
}

/// Text in the visible part of a scrolled page, or the top of a page that is not scrolled (ADR 0036).
/// `None` when the document does not say how far it is scrolled, or no point gives a place. Only
/// places and rectangles are asked for, no text.
fn page_start(holder: &Holder, window: isize) -> Outcome<Option<Range>> {
    if unsafe { holder.element.CachedControlType() }.ok() != Some(UIA_DocumentControlTypeId) {
        return Ok(None);
    }
    let began = Instant::now();
    let percent = soft(scroll_percent(holder))?;
    let (end, place) = match page::scrolled(percent) {
        Scrolled::Unknown => (PageEnd::None, None),
        Scrolled::Top => (PageEnd::Top, Some(collapsed(&holder.document, START)?)),
        Scrolled::Yes => match page_box(holder, window) {
            Some(shown) => page::search(
                &page::page_points(shown),
                || began.elapsed() < PAGE_START_MAX,
                |point| soft(at_page_point(holder, point, shown)),
            )?,
            None => (PageEnd::None, None),
        },
    };
    log(|| page::page_line(percent, end, began.elapsed()));
    Ok(place)
}

/// How far down the document is scrolled. `None` when it does not say: the default is not taken, because
/// it is 0, the same as at the top.
fn scroll_percent(holder: &Holder) -> Outcome<Option<f64>> {
    let value = timed(|| unsafe {
        holder.element.GetCurrentPropertyValueEx(UIA_ScrollVerticalScrollPercentPropertyId, true)
    })?;
    Ok((value.vt() == VT_R8).then(|| unsafe { value.Anonymous.Anonymous.Anonymous.dblVal }))
}

/// The part of the document on the screen.
fn page_box(holder: &Holder, window: isize) -> Option<ScreenRect> {
    let hwnd = HWND(window as *mut c_void);
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor) }.ok().ok()?;
    page::visible_box(cached_rect(&holder.element)?, screen_rect(rect)?, screen_rect(monitor.rcMonitor)?)
}

/// The text nearest `point`, and whether its line is in `shown`. `None` when it is not in the document,
/// as in another frame.
fn at_page_point(holder: &Holder, point: ScreenPoint, shown: ScreenRect) -> Outcome<Option<(Range, OnScreen)>> {
    let pt = POINT { x: point.x, y: point.y };
    let Some(range) = timed_opt(|| unsafe { holder.pattern.RangeFromPoint(pt) })? else { return Ok(None) };
    let at = collapsed(&range, START)?;
    if order(&at, START, &holder.document, START)? < 0 || order(&at, START, &holder.document, END)? > 0 {
        return Ok(None);
    }
    let line = expanded(&at, TextUnit_Line)?;
    let rects = timed(|| bounding_rects(&line))?;
    Ok(Some((at, page::on_screen(&rects, shown))))
}

/// The start of the first visible range. An empty one means that no text is visible.
fn first_visible(holder: &Holder) -> Outcome<Option<Range>> {
    let Some(ranges) = timed_opt(|| unsafe { holder.pattern.GetVisibleRanges() })? else { return Ok(None) };
    if timed(|| unsafe { ranges.Length() })? <= 0 {
        return Ok(None);
    }
    let first = timed(|| unsafe { ranges.GetElement(0) })?;
    if order(&first, START, &first, END)? == 0 {
        return Ok(None);
    }
    collapsed(&first, START).map(Some)
}

/// Whether two empty ranges are at the same place. `false` when that can't be told.
pub(super) fn same_place(a: &Range, b: &Range) -> bool {
    matches!(order(a, START, b, START), Ok(0))
}

/// Whether nothing is in a browser document's `range` (ADR 0035, 0050). A blank page's range can't
/// be compared, which counts as empty; `false` when the call fails in any other way but a timeout.
fn is_empty(range: &Range) -> Outcome<bool> {
    let started = Instant::now();
    let compared = match unsafe { range.CompareEndpoints(START, range, END) } {
        Ok(order) => Compared::Order(order),
        Err(e) if is_hung(e.code().0, started.elapsed().as_millis() as u64, UIA_TIMEOUT_MS) => {
            return Err(Failed { hung: true });
        }
        Err(e) => Compared::failed(e.code().0),
    };
    Ok(map::document_empty(compared))
}

/// An empty copy at one end of `range`.
fn collapsed(range: &Range, at: TextPatternRangeEndpoint) -> Outcome<Range> {
    let copy = timed(|| unsafe { range.Clone() })?;
    let other = if at == START { END } else { START };
    timed(|| unsafe { copy.MoveEndpointByRange(other, &copy, at) })?;
    Ok(copy)
}

/// The whole unit at the start of `at`.
fn expanded(at: &Range, unit: TextUnit) -> Outcome<Range> {
    let range = collapsed(at, START)?;
    timed(|| unsafe { range.ExpandToEnclosingUnit(unit) })?;
    Ok(range)
}

fn line_start(point: &Range) -> Outcome<Range> {
    collapsed(&expanded(point, TextUnit_Line)?, START)
}

/// From `at` to the end of a line, at most to the end of `until`. `None` when that is not past `at`.
///
/// Told by a copy of the end, which is where the next chunk starts: in a browser the end of an empty
/// password field's next line is past `at` until the range is copied, and at `at` after (B-016).
fn line_from(at: &Range, until: &Range, by: LineBy) -> Outcome<Option<Range>> {
    let line = match by {
        LineBy::There => to_end_of(at, &expanded(at, TextUnit_Line)?)?,
        LineBy::Next => {
            let line = collapsed(at, START)?;
            timed(|| unsafe { line.MoveEndpointByUnit(END, TextUnit_Line, 1) })?;
            line
        }
        LineBy::Rest => to_end_of(at, until)?,
    };
    clamp_end(&line, until)?;
    let next = collapsed(&line, END)?;
    Ok((order(&next, START, at, START)? > 0).then_some(line))
}

/// From the start of `at` to the end of `unit`.
fn to_end_of(at: &Range, unit: &Range) -> Outcome<Range> {
    let range = collapsed(at, START)?;
    set_end(&range, unit, END)?;
    Ok(range)
}

fn set_end(range: &Range, to: &Range, at: TextPatternRangeEndpoint) -> Outcome<()> {
    timed(|| unsafe { range.MoveEndpointByRange(END, to, at) })
}

/// Pulls the end back to the end of `until` when it is past it.
fn clamp_end(range: &Range, until: &Range) -> Outcome<()> {
    if order(range, END, until, END)? > 0 {
        set_end(range, until, END)?;
    }
    Ok(())
}

/// Below 0 when `a`'s endpoint is earlier in the text than `b`'s, 0 when the same.
fn order(a: &Range, a_end: TextPatternRangeEndpoint, b: &Range, b_end: TextPatternRangeEndpoint) -> Outcome<i32> {
    timed(|| unsafe { a.CompareEndpoints(a_end, b, b_end) })
}

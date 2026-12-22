//! The reader thread's rules that need no Windows call (ADR 0028): the limits, what may be read,
//! how a chunk is made and cut, and the `[read]` log lines. The guard's own rule is the hover
//! thread's `range_allowed` (ADR 0024); only the limits differ here.

use std::time::{Duration, Instant};

/// The longest chunk, in UTF-16 units.
pub(super) use cv_core::reading::READ_CHUNK_MAX;
use cv_core::ReadUnit;
use cv_core::reading::{ChunkEnd, READ_BLANK_MAX, ReadStep, clean, sentences};

use super::ReaderCommand;
use crate::hover::map::{RangeFacts, range_allowed};

/// The most control-view parents looked at: from the focused element up to the document, and from
/// a range's enclosing element up to the document. Wikipedia needed 11, more than ADR 0024's 8.
pub(super) const READ_WALK: usize = 32;
/// The most children of a range the guard looks at; more refuses it.
pub(super) const READ_CHILDREN_MAX: usize = 64;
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
    Visible,
    Document,
}

/// The first of these that gives a point is used.
pub(super) const START_ORDER: [StartAt; 4] =
    [StartAt::Caret, StartAt::Pointer, StartAt::Visible, StartAt::Document];

/// May the document be read at all? Only when the focused element and every element up to and
/// with the document say `IsPassword` false. "Can't tell" counts as a password field.
pub(super) fn path_allowed(passwords: &[Option<bool>]) -> bool {
    !passwords.is_empty() && passwords.iter().all(|p| *p == Some(false))
}

/// May a range's text be read? ADR 0024's rule within this thread's limits.
pub(super) fn guard_allowed(facts: &RangeFacts) -> bool {
    facts.chain.len() <= READ_WALK && facts.children.len() <= READ_CHILDREN_MAX && range_allowed(facts)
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

/// What a chunk's guard saw, as counts for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Seen {
    pub(super) steps: usize,
    pub(super) children: usize,
}

/// The `[read]` line for one chunk. `units` is `None` when the guard refused it: then not even a
/// length is known. It takes no text, so it can never print one.
pub(super) fn chunk_line(session: u32, how: &str, units: Option<usize>, seen: Seen, took: Duration) -> String {
    let what = units.map_or("REFUSED".to_string(), |n| format!("allowed, {n} units"));
    format!(
        "[read] session {session} chunk by {how}: {what}, {} steps, {} children, {:.1} ms",
        seen.steps,
        seen.children,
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

    fn facts(chain: usize, children: usize) -> RangeFacts {
        RangeFacts {
            chain: vec![Some(false); chain],
            reached: true,
            children: vec![Some(false); children],
            ..RangeFacts::default()
        }
    }

    #[test]
    fn start_order_is_caret_pointer_visible_document() {
        assert_eq!(START_ORDER, [StartAt::Caret, StartAt::Pointer, StartAt::Visible, StartAt::Document]);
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
    fn guard_allows_32_steps_and_64_children() {
        assert!(guard_allowed(&facts(0, 0)), "Notepad");
        assert!(guard_allowed(&facts(11, 3)), "Wikipedia");
        assert!(guard_allowed(&facts(32, 64)));
    }

    #[test]
    fn guard_refuses_past_the_limits() {
        assert!(!guard_allowed(&facts(33, 0)));
        assert!(!guard_allowed(&facts(0, 65)));
        assert!(!guard_allowed(&RangeFacts::default()), "nothing known");
        assert!(!guard_allowed(&RangeFacts { reached: false, ..facts(1, 0) }));
        assert!(!guard_allowed(&RangeFacts { too_many: true, ..facts(1, 0) }));
        assert!(!guard_allowed(&RangeFacts { found_inside: true, ..facts(1, 1) }));
        for bad in [Some(true), None] {
            assert!(!guard_allowed(&RangeFacts { chain: vec![Some(false), bad], ..facts(0, 0) }), "{bad:?}");
            assert!(!guard_allowed(&RangeFacts { children: vec![bad], ..facts(0, 0) }), "{bad:?}");
        }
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
        let seen = Seen { steps: 2, children: 1 };
        assert_eq!(
            chunk_line(3, "paragraph", Some(120), seen, Duration::from_micros(2500)),
            "[read] session 3 chunk by paragraph: allowed, 120 units, 2 steps, 1 children, 2.5 ms"
        );
        let refused = chunk_line(3, "line", None, seen, Duration::ZERO);
        assert!(refused.contains("REFUSED") && !refused.contains("units"), "{refused}");
        assert_eq!(sentence_line(3, 4, 82, true), "[read] session 3 sentence 4: 82 characters, last");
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
}

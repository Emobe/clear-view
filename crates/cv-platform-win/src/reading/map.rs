//! The reader thread's rules that need no Windows call (ADR 0028): the limits, what may be read,
//! how a chunk is made and cut, and the `[read]` log lines. The guard's own rule is the hover
//! thread's `range_allowed` (ADR 0024); only the limits differ here.

use std::time::Duration;

/// The longest chunk, in UTF-16 units.
pub(super) use cv_core::reading::READ_CHUNK_MAX;
use cv_core::reading::{ChunkEnd, clean, sentences};

use crate::hover::map::{RangeFacts, range_allowed};

/// The most control-view parents looked at: from the focused element up to the document, and from
/// a range's enclosing element up to the document. Wikipedia needed 11, more than ADR 0024's 8.
pub(super) const READ_WALK: usize = 32;
/// The most children of a range the guard looks at; more refuses it.
pub(super) const READ_CHILDREN_MAX: usize = 64;
/// A paragraph over the cap is read this many lines at a time.
pub(super) const CHUNK_LINES: i32 = 8;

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
}

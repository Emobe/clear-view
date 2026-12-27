//! The range guard's rules (ADR 0031, 0037): no Windows calls, so all of it is unit-tested. Shared with
//! the `hover_probe` and `read_probe` examples by `#[path]`, so the probes decide as the app does.

/// The most password fields under the enclosing element that are compared; more is refused.
pub(crate) const RANGE_FIELDS_MAX: usize = 16;

/// `IsPassword` of a range's enclosing element and its control-view parents up to, not including,
/// the Text element, innermost first, and whether the walk reached the Text element.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Chain {
    pub(crate) passwords: Vec<Option<bool>>,
    pub(crate) reached: bool,
}

impl Chain {
    /// Every element up to the Text element says `IsPassword` false. "Can't tell" does not.
    pub(crate) fn clean(&self) -> bool {
        self.reached && self.passwords.iter().all(|p| *p == Some(false))
    }

    /// An element on it says that it is a password field. "Can't tell" does not.
    fn in_password(&self) -> bool {
        self.passwords.contains(&Some(true))
    }
}

/// What the range guard found about a range (ADR 0031, 0037).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RangeFacts {
    /// The range's last character, or the whole range when there is no `body`.
    pub(crate) last: Chain,
    /// The range without its last character; `None` when that leaves nothing.
    pub(crate) body: Option<Chain>,
    /// For each password field compared, whether it overlaps the range. The first that does ends
    /// the list.
    pub(crate) fields: Vec<bool>,
    /// There were more than [`RANGE_FIELDS_MAX`] fields.
    pub(crate) too_many: bool,
    /// The search for fields was made and gave an answer: under the body's enclosing element, or
    /// under the last character's when there is no `body` (ADR 0037).
    pub(crate) searched: bool,
}

impl RangeFacts {
    /// The longer of the two walks, for the logs.
    pub(crate) fn steps(&self) -> usize {
        self.last.passwords.len().max(self.body.as_ref().map_or(0, |b| b.passwords.len()))
    }

    /// The range is known to lie inside a password field: every part of it has one around it (ADR
    /// 0053). False when that can't be told, and when a field covers only some of the range. Only a
    /// range that [`range_allowed`] refuses can be.
    pub(crate) fn inside_password(&self) -> bool {
        self.last.in_password() && self.body.as_ref().is_none_or(Chain::in_password)
    }
}

/// May the range's text be read? Only when no element around either part of it may be a password
/// field, and the search under the enclosing element was made and found none that overlaps the
/// range. The same for a range of one character, whose two ends can lie on either side of a field.
/// "Can't tell" counts as a password, so the default (nothing known) refuses.
pub(crate) fn range_allowed(facts: &RangeFacts) -> bool {
    facts.last.clean()
        && facts.body.as_ref().is_none_or(Chain::clean)
        && facts.searched
        && !facts.too_many
        && !facts.fields.contains(&true)
}

/// Whether a field overlaps the range, from three `CompareEndpoints` answers (negative: earlier in
/// the text): `a` the field's start to the range's end, `b` the field's end to the range's start,
/// `c` the field's start to the range's start. A field that only touches the range at either end
/// does not overlap; an empty one at its start or inside it does.
pub(crate) fn overlaps(a: i32, b: i32, c: i32) -> bool {
    a < 0 && (b > 0 || c >= 0)
}

/// Where a chain walk joins a path already walked to the Text element: the index of the path
/// element whose runtime id is `id`. That element and the rest of the path finish the chain
/// (ADR 0024 step 2). An unreadable id on the path never matches.
pub(crate) fn chain_join<'a>(path: impl IntoIterator<Item = Option<&'a [i32]>>, id: &[i32]) -> Option<usize> {
    path.into_iter().position(|p| p == Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO: Option<bool> = Some(false);

    fn chain(passwords: &[Option<bool>]) -> Chain {
        Chain { passwords: passwords.to_vec(), reached: true }
    }

    /// A range with a body that was searched, and these overlap answers.
    fn facts(last: &[Option<bool>], body: &[Option<bool>], fields: &[bool]) -> RangeFacts {
        RangeFacts {
            last: chain(last),
            body: Some(chain(body)),
            fields: fields.to_vec(),
            too_many: false,
            searched: true,
        }
    }

    #[test]
    fn default_refuses() {
        assert!(!range_allowed(&RangeFacts::default()));
    }

    /// A range of one character, searched, with these overlap answers.
    fn one_character(last: &[Option<bool>], fields: &[bool]) -> RangeFacts {
        RangeFacts { body: None, ..facts(last, &[], fields) }
    }

    #[test]
    fn clean_last_alone_allows() {
        assert!(range_allowed(&one_character(&[NO, NO], &[])));
    }

    #[test]
    fn one_character_not_searched_refuses() {
        assert!(!range_allowed(&RangeFacts { searched: false, ..one_character(&[NO], &[]) }));
    }

    #[test]
    fn one_character_with_overlap_refuses() {
        // B-014: from the start of a one-character password field to the start of the text after
        // it. The elements around both are clean; only the search sees the field.
        assert!(!range_allowed(&one_character(&[], &[true])));
        assert!(!range_allowed(&one_character(&[NO], &[false, true])));
    }

    #[test]
    fn one_character_beside_a_field_allows() {
        assert!(range_allowed(&one_character(&[NO], &[false])));
    }

    #[test]
    fn one_character_too_many_fields_refuses() {
        assert!(!range_allowed(&RangeFacts { too_many: true, ..one_character(&[NO], &[]) }));
    }

    #[test]
    fn password_or_unknown_in_either_chain_refuses() {
        for bad in [Some(true), None] {
            assert!(!range_allowed(&one_character(&[NO, bad], &[])), "{bad:?}");
            assert!(!range_allowed(&facts(&[bad], &[NO], &[])), "last: {bad:?}");
            assert!(!range_allowed(&facts(&[NO], &[NO, bad], &[])), "body: {bad:?}");
        }
    }

    #[test]
    fn b013_field_and_line_break_refuses() {
        // The line break's enclosing element is the page; the bullets' is the field.
        assert!(!range_allowed(&RangeFacts { searched: false, ..facts(&[], &[Some(true)], &[]) }));
    }

    #[test]
    fn chain_not_reached_refuses() {
        let lost = Chain { passwords: vec![NO], reached: false };
        assert!(!range_allowed(&RangeFacts { last: lost.clone(), ..facts(&[], &[NO], &[]) }));
        assert!(!range_allowed(&RangeFacts { body: Some(lost), ..facts(&[NO], &[], &[]) }));
    }

    #[test]
    fn body_not_searched_refuses() {
        assert!(!range_allowed(&RangeFacts { searched: false, ..facts(&[NO], &[NO], &[]) }));
    }

    #[test]
    fn too_many_fields_refuses() {
        assert!(!range_allowed(&RangeFacts { too_many: true, ..facts(&[NO], &[NO], &[]) }));
        assert_eq!(RANGE_FIELDS_MAX, 16);
    }

    #[test]
    fn one_overlap_refuses() {
        assert!(!range_allowed(&facts(&[NO], &[NO], &[false, true])));
    }

    #[test]
    fn fields_that_do_not_overlap_allow() {
        assert!(range_allowed(&facts(&[NO], &[NO, NO], &[false, false])));
    }

    #[test]
    fn notepad_shape_allows() {
        // Both parts enclose in the Document itself, which holds no fields.
        assert!(range_allowed(&facts(&[], &[], &[])));
    }

    #[test]
    fn inside_password_needs_a_field_around_every_part() {
        const YES: Option<bool> = Some(true);
        for inside in [one_character(&[YES], &[]), one_character(&[NO, YES], &[]), facts(&[YES], &[NO, YES], &[])] {
            assert!(inside.inside_password(), "{inside:?}");
            assert!(!range_allowed(&inside), "{inside:?}");
        }
        // Text before or after a field, with some of the field.
        assert!(!facts(&[NO], &[YES], &[]).inside_password());
        assert!(!facts(&[YES], &[NO], &[true]).inside_password());
        assert!(!facts(&[NO], &[NO], &[true]).inside_password());
        // Refused because it can't be told.
        assert!(!facts(&[None], &[None], &[]).inside_password());
        assert!(!RangeFacts { too_many: true, ..facts(&[NO], &[NO], &[]) }.inside_password());
        assert!(!RangeFacts::default().inside_password());
    }

    #[test]
    fn steps_is_the_longer_chain() {
        assert_eq!(facts(&[NO], &[NO, NO, NO], &[]).steps(), 3);
        assert_eq!(RangeFacts { last: chain(&[NO, NO]), ..RangeFacts::default() }.steps(), 2);
    }

    /// `overlaps` for a field and a range given as places in a text.
    fn over(field: (i32, i32), range: (i32, i32)) -> bool {
        overlaps(field.0 - range.1, field.1 - range.0, field.0 - range.0)
    }

    #[test]
    fn field_before_or_after() {
        assert!(!over((0, 5), (10, 20)));
        assert!(!over((25, 30), (10, 20)));
    }

    #[test]
    fn field_touching_either_end() {
        assert!(!over((5, 10), (10, 20)));
        assert!(!over((20, 25), (10, 20)));
    }

    #[test]
    fn field_inside_or_around() {
        assert!(over((12, 15), (10, 20)));
        assert!(over((5, 25), (10, 20)));
        assert!(over((10, 20), (10, 20)));
    }

    #[test]
    fn field_crossing_either_end() {
        assert!(over((5, 11), (10, 20)));
        assert!(over((19, 25), (10, 20)));
    }

    #[test]
    fn empty_field_at_start_inside_and_end() {
        assert!(over((10, 10), (10, 20)));
        assert!(over((15, 15), (10, 20)));
        assert!(!over((20, 20), (10, 20)));
    }

    #[test]
    fn chain_join_gives_path_tail() {
        let path = [Some(vec![1, 10]), None, Some(vec![1, 12])];
        let ids = || path.iter().map(|p| p.as_deref());
        assert_eq!(chain_join(ids(), &[1, 10]), Some(0));
        assert_eq!(chain_join(ids(), &[1, 12]), Some(2));
        assert_eq!(chain_join(ids(), &[1, 11]), None);
        assert_eq!(chain_join([], &[1]), None);
    }
}

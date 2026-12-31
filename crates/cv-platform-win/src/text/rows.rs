//! From one text element to its runs (ADR 0064 step 4 and 5, 0067): the row it stands on, or line by
//! line, split where its look changes. Pure rules over [`Text`], which read.rs answers through UI
//! Automation and the tests make up.
//!
//! A range's text is asked for last, and only when it lies in the area and not under the caret.

use cv_core::{
    ScreenRect,
    screen_text::{Look, NoRun, TextRun},
    text_walk::{LEAF_LINES_MAX, joined, line_text, without_slivers},
};

use crate::hover::read::Failed;

pub(super) type Outcome<T> = std::result::Result<T, Failed>;

/// This many lines in a row with no new place end the walk through an element.
const NOTHING_NEW_MAX: usize = 10;

/// What a text is split by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
    Line,
    Format,
    Word,
}

/// A piece of text in another program.
pub(super) trait Text: Clone {
    /// One for each row it stands on.
    fn rects(&self) -> Outcome<Vec<ScreenRect>>;
    /// The first `unit` of it, or the one after `after`; never past its own end. `None` at the end.
    fn next(&self, after: Option<&Self>, unit: Unit) -> Outcome<Option<Self>>;
    /// `None` when it has more than one look.
    fn look(&self) -> Outcome<Option<Look>>;
    fn text(&self) -> Outcome<String>;
}

/// Why a text gives no run, though it has a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Left {
    No(NoRun),
    /// The caret stands in it. Its text was not asked for.
    Caret,
}

/// A text with a place. The page's words are in the run only, whose `Debug` does not print them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    pub rect: ScreenRect,
    pub run: std::result::Result<TextRun, Left>,
}

/// What the text elements read so far gave.
#[derive(Debug, Default)]
pub(super) struct Rows {
    pub pieces: Vec<Piece>,
    /// Text elements read line by line.
    pub in_lines: usize,
    /// Rows with more than one look.
    pub split: usize,
    /// A limit ended an element before its last line.
    pub cut: bool,
}

/// What is wanted of an element.
pub(super) struct Wanted<'a> {
    pub area: &'a ScreenRect,
    pub caret: Option<ScreenRect>,
    /// Asked before each line: whether the read has to end.
    pub late: &'a dyn Fn() -> bool,
}

impl Rows {
    /// Adds the runs of `text`, a whole text element whose rectangles are `rects`.
    pub fn read<T: Text>(&mut self, text: &T, rects: &[ScreenRect], wanted: &Wanted) -> Outcome<()> {
        if joined(rects).is_some() {
            return self.row(text, rects, false, wanted);
        }
        self.in_lines += 1;
        for (line, rects) in self.lines(text, wanted)? {
            let (rects, sliver) = without_slivers(&rects);
            if rects.iter().any(|r| r.intersects(wanted.area)) {
                if (wanted.late)() {
                    self.cut = true;
                    return Ok(());
                }
                self.row(&line, &rects, sliver, wanted)?;
            }
        }
        Ok(())
    }

    /// The lines that have a place, with their rectangles.
    fn lines<T: Text>(&mut self, text: &T, wanted: &Wanted) -> Outcome<Vec<(T, Vec<ScreenRect>)>> {
        let mut lines: Vec<(T, Vec<ScreenRect>)> = Vec::new();
        let mut nothing_new = 0;
        let mut after = None;
        for _ in 0..LEAF_LINES_MAX {
            if (wanted.late)() {
                break;
            }
            let Some(line) = text.next(after.as_ref(), Unit::Line)? else { return Ok(lines) };
            let rects = line.rects()?;
            // Nowhere, or a place it has been before, although the ends say that it is further on:
            // some elements of a page send the walk round for ever (docs/prototypes/redrawn-text.md).
            if rects.is_empty() || lines.iter().any(|(_, r)| *r == rects) {
                nothing_new += 1;
                if nothing_new >= NOTHING_NEW_MAX {
                    return Ok(lines);
                }
            } else {
                nothing_new = 0;
                lines.push((line.clone(), rects));
            }
            after = Some(line);
        }
        self.cut = true;
        Ok(lines)
    }

    /// The runs of one row: all of it, or its parts by Format, then by Word.
    fn row<T: Text>(&mut self, row: &T, place: &[ScreenRect], sliver: bool, wanted: &Wanted) -> Outcome<()> {
        if self.run(row, place, sliver, wanted)? {
            return Ok(());
        }
        self.split += 1;
        for format in parts(row, Unit::Format)? {
            let (place, sliver) = without_slivers(&format.rects()?);
            if place.is_empty() || self.run(&format, &place, sliver, wanted)? {
                continue;
            }
            for word in parts(&format, Unit::Word)? {
                let (place, sliver) = without_slivers(&word.rects()?);
                // One that still has two looks or two places keeps the picture.
                if !place.is_empty() {
                    self.run(&word, &place, sliver, wanted)?;
                }
            }
        }
        Ok(())
    }

    /// Reads `text` as one run; false when it has to be split.
    fn run<T: Text>(&mut self, text: &T, place: &[ScreenRect], sliver: bool, wanted: &Wanted) -> Outcome<bool> {
        let Some(rect) = joined(place) else { return Ok(false) };
        if !rect.intersects(wanted.area) {
            return Ok(true);
        }
        if wanted.caret.is_some_and(|c| c.intersects(&rect)) {
            self.pieces.push(Piece { rect, run: Err(Left::Caret) });
            return Ok(true);
        }
        let Some(look) = text.look()? else { return Ok(false) };
        let words = text.text()?;
        match TextRun::new(line_text(&words, sliver), rect, &look) {
            // Nothing to see there: it says nothing about the place.
            Err(NoRun::Blank) => {}
            run => self.pieces.push(Piece { rect, run: run.map_err(Left::No) }),
        }
        Ok(true)
    }
}

fn parts<T: Text>(text: &T, unit: Unit) -> Outcome<Vec<T>> {
    let mut parts: Vec<T> = Vec::new();
    while parts.len() < LEAF_LINES_MAX {
        let Some(part) = text.next(parts.last(), unit)? else { break };
        parts.push(part);
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::*;

    /// A made-up text: letters with a place and a look each. What it is asked for is written down.
    #[derive(Clone)]
    struct Made {
        letters: Vec<Letter>,
        asked: Rc<RefCell<Vec<String>>>,
    }

    #[derive(Clone, Copy, PartialEq)]
    struct Letter {
        letter: char,
        /// The row and the column it stands in.
        at: (i32, i32),
        bold: bool,
    }

    const HIGH: i32 = 20;
    const WIDE: i32 = 10;

    /// `rows` one under the other; what stands between stars is bold.
    fn made(rows: &[&str]) -> Made {
        let mut letters = Vec::new();
        let mut bold = false;
        for (y, row) in rows.iter().enumerate() {
            let mut x = 0;
            for letter in row.chars() {
                if letter == '*' {
                    bold = !bold;
                    continue;
                }
                letters.push(Letter { letter, at: (y as i32, x), bold });
                x += 1;
            }
        }
        Made { letters, asked: Rc::default() }
    }

    impl Text for Made {
        fn rects(&self) -> Outcome<Vec<ScreenRect>> {
            let rows = self.letters.chunk_by(|a, b| a.at.0 == b.at.0);
            Ok(rows
                .map(|r| ScreenRect {
                    left: r[0].at.1 * WIDE,
                    top: r[0].at.0 * HIGH,
                    width: r.len() as u32 * WIDE as u32,
                    height: HIGH as u32,
                })
                .collect())
        }

        fn next(&self, after: Option<&Self>, unit: Unit) -> Outcome<Option<Self>> {
            let from = after.map_or(0, |a| {
                let last = a.letters.last().unwrap();
                self.letters.iter().position(|l| l.at == last.at).unwrap() + 1
            });
            let same = |a: &Letter, b: &Letter| match unit {
                Unit::Line => a.at.0 == b.at.0,
                Unit::Format => a.bold == b.bold,
                Unit::Word => a.letter != ' ' || b.letter == ' ',
            };
            let part = self.letters[from..].chunk_by(same).next();
            Ok(part.map(|p| Made { letters: p.to_vec(), asked: self.asked.clone() }))
        }

        fn look(&self) -> Outcome<Option<Look>> {
            let bold = self.letters[0].bold;
            Ok(self.letters.iter().all(|l| l.bold == bold).then(|| Look {
                font: Some("Made".into()),
                points: Some(12.0),
                weight: Some(if bold { 700 } else { 400 }),
                colour: Some([0; 3]),
                ..Look::default()
            }))
        }

        fn text(&self) -> Outcome<String> {
            let text: String = self.letters.iter().map(|l| l.letter).collect();
            self.asked.borrow_mut().push(text.clone());
            Ok(text)
        }
    }

    const EVERYWHERE: ScreenRect = ScreenRect { left: 0, top: 0, width: 1000, height: 1000 };

    fn read(text: &Made, area: ScreenRect, caret: Option<ScreenRect>) -> (Rows, Vec<(String, u16)>) {
        let mut rows = Rows::default();
        let done = rows.read(text, &text.rects().ok().unwrap(), &Wanted { area: &area, caret, late: &|| false });
        assert!(done.is_ok());
        let runs = rows.pieces.iter().filter_map(|p| p.run.as_ref().ok()).map(|r| (r.text.clone(), r.weight)).collect();
        (rows, runs)
    }

    fn run(text: &str, weight: u16) -> (String, u16) {
        (text.into(), weight)
    }

    #[test]
    fn one_row_is_one_run_and_several_are_read_line_by_line() {
        let (rows, runs) = read(&made(&["one row"]), EVERYWHERE, None);
        assert_eq!((runs, rows.in_lines), (vec![run("one row", 400)], 0));
        let (rows, runs) = read(&made(&["the first", "the second"]), EVERYWHERE, None);
        assert_eq!((runs, rows.in_lines), (vec![run("the first", 400), run("the second", 400)], 1));
        assert_eq!(rows.pieces[1].rect, ScreenRect { left: 0, top: 20, width: 100, height: 20 });
    }

    #[test]
    fn a_row_with_two_looks_is_split_where_the_look_changes() {
        let (rows, runs) = read(&made(&["plain *bold* end"]), EVERYWHERE, None);
        assert_eq!(runs, [run("plain ", 400), run("bold", 700), run(" end", 400)]);
        assert_eq!((rows.split, rows.pieces[1].rect.left), (1, 60));
    }

    #[test]
    fn text_is_asked_for_only_in_the_area() {
        let text = made(&["above", "inside", "below"]);
        let (_, runs) = read(&text, ScreenRect { left: 0, top: 25, width: 10, height: 5 }, None);
        assert_eq!((runs, text.asked.borrow().clone()), (vec![run("inside", 400)], vec!["inside".to_string()]));
        // One row, outside on its side.
        let text = made(&["one row"]);
        assert!(read(&text, ScreenRect { left: 70, ..EVERYWHERE }, None).1.is_empty() && text.asked.borrow().is_empty());
    }

    #[test]
    fn the_carets_row_is_not_asked_for_but_counts_as_found() {
        let text = made(&["typed here", "and there"]);
        let caret = ScreenRect { left: 40, top: 22, width: 1, height: 16 };
        let (rows, runs) = read(&text, EVERYWHERE, Some(caret));
        assert_eq!(runs, [run("typed here", 400)]);
        assert_eq!(text.asked.borrow().len(), 1);
        assert!(matches!(rows.pieces[1].run, Err(Left::Caret)));
    }

    #[test]
    fn text_with_no_run_is_a_piece_and_blank_text_is_not() {
        let (rows, _) = read(&made(&["    "]), EVERYWHERE, None);
        assert!(rows.pieces.is_empty());
        let (rows, _) = read(&made(&["\u{E001}"]), EVERYWHERE, None);
        assert!(matches!(rows.pieces[..], [Piece { run: Err(Left::No(NoRun::Icon)), .. }]));
    }

    #[test]
    fn a_text_that_goes_round_is_left_after_ten_lines() {
        /// Gives its first line for ever.
        #[derive(Clone)]
        struct Round(Made);
        impl Text for Round {
            fn rects(&self) -> Outcome<Vec<ScreenRect>> {
                self.0.rects()
            }
            fn next(&self, _: Option<&Self>, unit: Unit) -> Outcome<Option<Self>> {
                Ok(self.0.next(None, unit)?.map(Round))
            }
            fn look(&self) -> Outcome<Option<Look>> {
                self.0.look()
            }
            fn text(&self) -> Outcome<String> {
                self.0.text()
            }
        }
        let text = Round(made(&["first", "second"]));
        let mut rows = Rows::default();
        let wanted = Wanted { area: &EVERYWHERE, caret: None, late: &|| false };
        assert!(rows.read(&text, &text.rects().ok().unwrap(), &wanted).is_ok());
        assert_eq!((rows.pieces.len(), rows.cut), (1, false));
    }

    #[test]
    fn a_limit_ends_an_element_and_says_so() {
        let left = std::cell::Cell::new(3);
        let late = || {
            left.set(left.get() - 1);
            left.get() < 0
        };
        let text = made(&["first", "second", "third", "fourth"]);
        let mut rows = Rows::default();
        let wanted = Wanted { area: &EVERYWHERE, caret: None, late: &late };
        assert!(rows.read(&text, &text.rects().ok().unwrap(), &wanted).is_ok());
        assert!(rows.cut && text.asked.borrow().is_empty());
    }

    #[test]
    fn a_piece_prints_no_text() {
        let (rows, _) = read(&made(&["a private line"]), EVERYWHERE, None);
        let text = format!("{:?}", rows.pieces);
        assert!(text.contains("14 characters") && !text.contains("private"), "{text}");
    }
}

//! The text of another program through UI Automation, and the only place where the text thread fetches
//! any (ADR 0061, 0064, 0066, Invariant 9).
//!
//! What keeps password fields out is the type: a [`Range`] is made only by [`Candidate::allow`], from a
//! text element that cv-core's `text_walk::find` came to, so everything from the element that holds
//! the page's text down to it said `IsPassword` false ("can't tell" is dropped there), and only when
//! `text_walk::accepts` says that the text lies in that element, or in the one it is the only child
//! of. The parts of a `Range` never go past its ends.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use cv_core::{
    ScreenRect,
    screen_text::{Look, ODD_STYLE},
    text_walk::{Leaf, accepts},
};
use windows::{
    Win32::{
        System::{
            Com::SAFEARRAY,
            Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_EMPTY, VT_I4, VT_R8, VT_UNKNOWN},
        },
        UI::Accessibility::{
            IUIAutomationCacheRequest, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange,
            IUIAutomationTextRange3, TextPatternRangeEndpoint_End as END, TextPatternRangeEndpoint_Start as START,
            TextUnit, TextUnit_Format, TextUnit_Line, TextUnit_Word, UIA_FontNameAttributeId, UIA_FontSizeAttributeId,
            UIA_FontWeightAttributeId, UIA_ForegroundColorAttributeId, UIA_IsItalicAttributeId,
            UIA_OverlineStyleAttributeId, UIA_StrikethroughStyleAttributeId, UIA_TEXTATTRIBUTE_ID,
            UIA_UnderlineStyleAttributeId,
        },
    },
    core::{IUnknown, Interface},
};

use super::rows::{Outcome, Text, Unit};
use crate::hover::read::{Failed, bounding_rects, runtime_id, timed};

/// The longest text asked for: far more than fits on a row.
const TEXT_MAX: i32 = 2000;
/// What is asked of a text besides its words (ADR 0061, 0068).
const ATTRIBUTES: [UIA_TEXTATTRIBUTE_ID; 8] = [
    UIA_FontNameAttributeId,
    UIA_FontSizeAttributeId,
    UIA_FontWeightAttributeId,
    UIA_IsItalicAttributeId,
    UIA_ForegroundColorAttributeId,
    UIA_UnderlineStyleAttributeId,
    UIA_StrikethroughStyleAttributeId,
    UIA_OverlineStyleAttributeId,
];

/// What the calls of one read took.
#[derive(Debug, Clone, Copy, Default)]
pub struct Times {
    pub find: Duration,
    pub points: Duration,
    pub walk: Duration,
    pub rects: Duration,
    pub enclosing: Duration,
    pub attributes: Duration,
    pub text: Duration,
}

/// What every range needs.
pub(super) struct Tools {
    pub request: IUIAutomationCacheRequest,
    /// The object that stands for "mixed". "Not supported" is another one.
    pub mixed: IUnknown,
    pub times: Cell<Times>,
}

impl Tools {
    /// Runs `f` and adds what it took to the part of the times that `slot` picks.
    pub fn clock<T>(&self, slot: fn(&mut Times) -> &mut Duration, f: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let value = f();
        let mut times = self.times.get();
        *slot(&mut times) += started.elapsed();
        self.times.set(times);
        value
    }
}

/// The text of a text element, of which only the place may be asked.
pub(super) struct Candidate<'a> {
    range: IUIAutomationTextRange,
    leaf: &'a Leaf<IUIAutomationElement>,
    tools: &'a Tools,
}

impl<'a> Candidate<'a> {
    /// `pattern` is that of the element that holds the page's text.
    pub fn new(
        pattern: &IUIAutomationTextPattern,
        leaf: &'a Leaf<IUIAutomationElement>,
        tools: &'a Tools,
    ) -> Outcome<Self> {
        let range = tools.clock(|t| &mut t.rects, || timed(|| unsafe { pattern.RangeFromChild(&leaf.node) }))?;
        Ok(Self { range, leaf, tools })
    }

    pub fn rects(&self) -> Outcome<Vec<ScreenRect>> {
        rects(&self.range, self.tools)
    }

    /// The text to read, or `None` when it is not known to lie in elements that the walk has checked.
    pub fn allow(self) -> Outcome<Option<Range<'a>>> {
        let Self { range, leaf, tools } = self;
        let enclosing = tools.clock(
            |t| &mut t.enclosing,
            || match range.cast::<IUIAutomationTextRange3>() {
                Ok(range) => timed(|| unsafe { range.GetEnclosingElementBuildCache(&tools.request) }).map(|e| runtime_id(&e)),
                Err(_) => Ok(None),
            },
        )?;
        Ok(accepts(leaf, enclosing.as_ref()).then_some(Range { range, tools }))
    }
}

/// Text that may be fetched, and parts of it.
#[derive(Clone)]
pub(super) struct Range<'a> {
    range: IUIAutomationTextRange,
    tools: &'a Tools,
}

impl Text for Range<'_> {
    fn rects(&self) -> Outcome<Vec<ScreenRect>> {
        rects(&self.range, self.tools)
    }

    fn next(&self, after: Option<&Self>, unit: Unit) -> Outcome<Option<Self>> {
        let unit = match unit {
            Unit::Line => TextUnit_Line,
            Unit::Format => TextUnit_Format,
            Unit::Word => TextUnit_Word,
        };
        let next = || {
            let after = match after {
                Some(after) => after.range.clone(),
                None => {
                    let start = timed(|| unsafe { self.range.Clone() })?;
                    timed(|| unsafe { start.MoveEndpointByRange(END, &self.range, START) })?;
                    start
                }
            };
            next(&after, &self.range, unit)
        };
        let part = self.tools.clock(|t| &mut t.rects, next)?;
        Ok(part.map(|range| Self { range, tools: self.tools }))
    }

    fn look(&self) -> Outcome<Option<Look>> {
        self.tools.clock(|t| &mut t.attributes, || {
            let values: Vec<VARIANT> = match self.range.cast::<IUIAutomationTextRange3>() {
                Ok(range) => elements(timed(|| unsafe { range.GetAttributeValues(&ATTRIBUTES) })?),
                Err(_) => {
                    let one = |id: &UIA_TEXTATTRIBUTE_ID| timed(|| unsafe { self.range.GetAttributeValue(*id) });
                    ATTRIBUTES.iter().map(one).collect::<Outcome<_>>()?
                }
            };
            Ok(look_of(&values, &self.tools.mixed))
        })
    }

    /// The one place that fetches a page's text. Guarded by how `self` came to be: everything from
    /// the holder down to the text element said `IsPassword` false (`text_walk::holder` and `find`),
    /// and the range lies in it (`text_walk::accepts`, in [`Candidate::allow`]; [`next`] keeps parts
    /// inside). Never log what it gives.
    fn text(&self) -> Outcome<String> {
        let text = || timed(|| unsafe { self.range.GetText(TEXT_MAX) }).map(|t| t.to_string());
        self.tools.clock(|t| &mut t.text, text)
    }
}

/// The next `unit` after `after`, inside `whole`. Its start is where `after` ends, so nothing between
/// two units is lost; `None` at the end.
fn next(
    after: &IUIAutomationTextRange,
    whole: &IUIAutomationTextRange,
    unit: TextUnit,
) -> Outcome<Option<IUIAutomationTextRange>> {
    let part = timed(|| unsafe { after.Clone() })?;
    timed(|| unsafe { part.MoveEndpointByRange(START, after, END) })?;
    if timed(|| unsafe { part.CompareEndpoints(START, whole, END) })? >= 0
        || timed(|| unsafe { part.MoveEndpointByUnit(END, unit, 1) })? == 0
    {
        return Ok(None);
    }
    let end_inside = |part: &IUIAutomationTextRange| -> Outcome<()> {
        if timed(|| unsafe { part.CompareEndpoints(END, whole, END) })? > 0 {
            timed(|| unsafe { part.MoveEndpointByRange(END, whole, END) })?;
        }
        Ok(())
    };
    end_inside(&part)?;
    if timed(|| unsafe { part.CompareEndpoints(END, after, END) })? > 0 {
        return Ok(Some(part));
    }
    // At some places a browser gives the unit it has just given, again and again. `Move` may get past
    // it; if not, the rest of `whole` is left as it is.
    let part = timed(|| unsafe { after.Clone() })?;
    if timed(|| unsafe { part.Move(unit, 1) })? > 0
        && timed(|| unsafe { part.CompareEndpoints(END, after, END) })? > 0
        && timed(|| unsafe { part.CompareEndpoints(START, whole, END) })? < 0
    {
        // `Move` gives a whole unit, which may reach out of `whole` on either side.
        end_inside(&part)?;
        if timed(|| unsafe { part.CompareEndpoints(START, after, END) })? < 0 {
            timed(|| unsafe { part.MoveEndpointByRange(START, after, END) })?;
        }
        return Ok(Some(part));
    }
    Ok(None)
}

/// None when the call failed: then the text has no place. A timeout ends the read.
fn rects(range: &IUIAutomationTextRange, tools: &Tools) -> Outcome<Vec<ScreenRect>> {
    match tools.clock(|t| &mut t.rects, || timed(|| bounding_rects(range))) {
        Ok(rects) => Ok(rects.into_iter().filter(|r| r.width > 0 && r.height > 0).collect()),
        Err(Failed { hung: true }) => Err(Failed { hung: true }),
        Err(_) => Ok(Vec::new()),
    }
}

/// The variants of a one-dimensional array, which is freed. Those it could read when one can't be.
fn elements(array: *mut SAFEARRAY) -> Vec<VARIANT> {
    if array.is_null() {
        return Vec::new();
    }
    let mut values = Vec::new();
    if let (Ok(low), Ok(high)) = unsafe { (SafeArrayGetLBound(array, 1), SafeArrayGetUBound(array, 1)) } {
        for i in low..=high {
            let mut value = VARIANT::default();
            // SAFETY: `GetAttributeValues` gives an array of variants; this is a copy of one, which its
            // `Drop` clears.
            if unsafe { SafeArrayGetElement(array, &i, (&raw mut value).cast()) }.is_err() {
                break;
            }
            values.push(value);
        }
    }
    let _ = unsafe { SafeArrayDestroy(array) };
    values
}

/// One attribute's value.
enum Value {
    /// Not supported, or empty.
    Unsaid,
    /// Of a type none of them has.
    Odd,
    Mixed,
    Text(String),
    Double(f64),
    Int(i32),
    Bool(bool),
}

/// The look that [`ATTRIBUTES`]' `values` say, in their order; `None` when one of them is mixed. A
/// value that is missing counts as not said.
#[allow(non_upper_case_globals)] // The `windows` crate's names, as patterns.
fn look_of(values: &[VARIANT], mixed: &IUnknown) -> Option<Look> {
    let mut look = Look::default();
    for (id, value) in ATTRIBUTES.iter().zip(values) {
        let value = value_of(value, mixed);
        match value {
            Value::Mixed => return None,
            Value::Unsaid => continue,
            _ => {}
        }
        let style = if let Value::Int(style) = value { style } else { ODD_STYLE };
        match (*id, value) {
            (UIA_UnderlineStyleAttributeId, _) => look.underline = Some(style),
            (UIA_StrikethroughStyleAttributeId, _) => look.strikethrough = Some(style),
            (UIA_OverlineStyleAttributeId, _) => look.overline = Some(style),
            (UIA_FontNameAttributeId, Value::Text(v)) => look.font = Some(v),
            (UIA_FontSizeAttributeId, Value::Double(v)) => look.points = Some(v),
            (UIA_FontWeightAttributeId, Value::Int(v)) => look.weight = Some(v),
            (UIA_IsItalicAttributeId, Value::Bool(v)) => look.italic = Some(v),
            // A COLORREF: red in the lowest byte.
            (UIA_ForegroundColorAttributeId, Value::Int(v)) => {
                let [r, g, b, _] = v.to_le_bytes();
                look.colour = Some([r, g, b]);
            }
            _ => {}
        }
    }
    Some(look)
}

fn value_of(variant: &VARIANT, mixed: &IUnknown) -> Value {
    // SAFETY: the union field reads are the ones `vt` says are set.
    unsafe {
        let inner = &*variant.Anonymous.Anonymous;
        match inner.vt {
            VT_BSTR => Value::Text(inner.Anonymous.bstrVal.to_string()),
            VT_R8 => Value::Double(inner.Anonymous.dblVal),
            VT_I4 => Value::Int(inner.Anonymous.lVal),
            VT_BOOL => Value::Bool(inner.Anonymous.boolVal.as_bool()),
            VT_UNKNOWN if inner.Anonymous.punkVal.as_ref() == Some(mixed) => Value::Mixed,
            VT_UNKNOWN | VT_EMPTY => Value::Unsaid,
            _ => Value::Odd,
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::{
        Win32::System::Com::{IAgileObject, IAgileObject_Impl},
        core::{BSTR, ComObject, implement},
    };

    use super::*;

    /// Stands in for one of UI Automation's reserved objects.
    #[implement(IAgileObject)]
    struct Reserved;

    impl IAgileObject_Impl for Reserved_Impl {}

    fn reserved() -> IUnknown {
        ComObject::new(Reserved).to_interface::<IAgileObject>().into()
    }

    fn values() -> [VARIANT; 8] {
        [
            BSTR::from("Segoe UI").into(),
            12.0.into(),
            700.into(),
            true.into(),
            0x0003_0201.into(),
            1.into(),
            0.into(),
            0.into(),
        ]
    }

    #[test]
    fn values_make_a_look() {
        let expected = Look {
            font: Some("Segoe UI".into()),
            points: Some(12.0),
            weight: Some(700),
            italic: Some(true),
            colour: Some([1, 2, 3]),
            underline: Some(1),
            strikethrough: Some(0),
            overline: Some(0),
        };
        assert!(look_of(&values(), &reserved()) == Some(expected));
    }

    #[test]
    fn a_mixed_value_gives_no_look_and_one_not_supported_is_left_out() {
        let (mixed, not_supported) = (reserved(), reserved());
        for i in 0..8 {
            let mut values = values();
            values[i] = mixed.clone().into();
            assert!(look_of(&values, &mixed).is_none(), "{i}");
        }
        for nothing in [VARIANT::default(), not_supported.into()] {
            let mut values = values();
            values[7] = nothing.clone();
            values[1] = nothing;
            let look = look_of(&values, &mixed).unwrap();
            assert!((look.overline, look.points, look.underline) == (None, None, Some(1)));
        }
    }

    #[test]
    fn a_value_of_an_odd_type_is_an_odd_style_or_nothing() {
        let mut values = values();
        (values[0], values[4], values[6]) = (3.into(), true.into(), BSTR::from("x").into());
        let look = look_of(&values, &reserved()).unwrap();
        assert!((look.font, look.colour, look.strikethrough) == (None, None, Some(ODD_STYLE)));
    }
}

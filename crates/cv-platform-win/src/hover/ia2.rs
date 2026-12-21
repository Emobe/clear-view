//! The IAccessible2 text read (ADR 0025, 0027): the word or line under the pointer in a LibreOffice
//! window, where UI Automation finds no Text element. On the hover thread only; the rules are in
//! map.rs and the interface in ia2_iface.rs.
//!
//! Order (ADR 0027): `IsHungAppWindow` on the root, `AccessibleObjectFromPoint`, `IAccessibleText`
//! through `QueryService`, the MSAA chain (states up to the document), the chain check,
//! `offsetAtPoint` and the character's extents, then `textAtOffset`. Nothing is asked of the text
//! before the chain check allows it, so a menu or the status bar (no document in the chain) is
//! spoken as an element. Words need LibreOffice 25.2 or newer. MSAA has no timeout, so a LibreOffice hung mid-call stalls mouse echo until it
//! answers; nothing is retried and no root is marked hung.

use std::ffi::c_void;

use cv_core::{PointerUnit, ScreenPoint, ScreenRect, wording};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Variant::{VARIANT, VT_I4, VariantClear},
        UI::{
            Accessibility::{AccessibleObjectFromPoint, IAccessible, ROLE_SYSTEM_DOCUMENT},
            WindowsAndMessaging::{CHILDID_SELF, IsHungAppWindow},
        },
    },
    core::Interface,
};

use super::{
    ia2_iface::{IAccessibleText, accessible_text},
    map::{self, HOVER_WALK, Ia2Facts, Ia2Miss},
};

/// The word or line IAccessible2 gave, and its key.
pub(super) struct Ia2Text {
    pub(super) text: String,
    pub(super) key: u64,
}

/// The word or line at `p` in the window whose root is `root` (ADR 0025 steps 1 to 8, in ADR
/// 0027's order).
pub(super) fn text_at(root: isize, p: ScreenPoint, unit: PointerUnit) -> Result<Ia2Text, Ia2Miss> {
    // Step 1: an already hung window is not asked.
    if unsafe { IsHungAppWindow(HWND(root as *mut c_void)) }.as_bool() {
        return Err(Ia2Miss::Hung);
    }

    // Step 2: the object under the point, itself: an empty child (LibreOffice 25.2 and later)
    // or `CHILDID_SELF`, not a child id or a child object (ADR 0027).
    let mut acc: Option<IAccessible> = None;
    let mut child = VARIANT::default();
    let got = unsafe { AccessibleObjectFromPoint(POINT { x: p.x, y: p.y }, &mut acc, &mut child) };
    let (vt, value) = variant_parts(&child);
    // Microsoft: the caller clears the child variant (it may hold a child object).
    let _ = unsafe { VariantClear(&mut child) };
    got.map_err(|_| Ia2Miss::NoIa2)?;
    let acc = acc.ok_or(Ia2Miss::NoIa2)?;
    if !map::ia2_child_is_self(vt, value) {
        return Err(Ia2Miss::NoIa2);
    }

    // Step 3: its IAccessibleText.
    let text = accessible_text(&acc).ok_or(Ia2Miss::NoIa2)?;

    // Step 4: the chain, and its check before anything is asked of the text (ADR 0027): not in
    // a document, or a state on the way that is unreadable or PROTECTED, and nothing below runs.
    let facts = chain(&acc);
    map::ia2_chain_check(&facts)?;

    // Step 5: the character under the point. Its extents must contain the point.
    let offset = text.offset_at_point(p.x, p.y).map_err(|_| Ia2Miss::NoIa2)?;
    if offset < 0 {
        return Err(Ia2Miss::NoChar);
    }
    let under = extents(&text, offset)?;
    if map::hit(&[under], p).is_none() {
        return Err(Ia2Miss::NoChar);
    }

    // Step 7: the word or line.
    let Some((start, _end, found)) =
        text.text_at_offset(offset, map::ia2_boundary(unit)).map_err(|_| Ia2Miss::NoIa2)?
    else {
        return Err(Ia2Miss::BlankText);
    };
    if found.is_empty() {
        return Err(Ia2Miss::BlankText);
    }
    if map::ia2_refuses_text(&found) {
        return Err(Ia2Miss::Refused);
    }
    let found = map::cut_to_cap(&found, unit);
    if wording::pointer_text_is_blank(&found) {
        return Err(Ia2Miss::BlankText);
    }

    // Step 8: the key, from the root and where the unit starts.
    let at = extents(&text, start)?;
    let key = map::text_key(Some(&[root as i32]), at, &found);
    Ok(Ia2Text { text: found, key })
}

/// The object under the point, then `accParent` up to `HOVER_WALK` steps, until the first with
/// role document (included). An unreadable state is `None`; an unreadable role or parent ends
/// the walk unreached.
fn chain(acc: &IAccessible) -> Ia2Facts {
    let me = VARIANT::from(CHILDID_SELF as i32);
    let mut facts = Ia2Facts::default();
    let mut current = acc.clone();
    for step in 0..=HOVER_WALK {
        let state = unsafe { current.get_accState(&me) }.ok().and_then(|v| variant_i4(&v)).map(|s| s as u32);
        facts.states.push(state);
        let Some(role) = unsafe { current.get_accRole(&me) }.ok().and_then(|v| variant_i4(&v)) else {
            break;
        };
        if role as u32 == ROLE_SYSTEM_DOCUMENT {
            facts.reached = true;
            break;
        }
        if step == HOVER_WALK {
            break;
        }
        let Some(parent) = unsafe { current.accParent() }.ok().and_then(|d| d.cast::<IAccessible>().ok()) else {
            break;
        };
        current = parent;
    }
    facts
}

/// The character's extents in screen pixels. A COM error is `NoIa2`.
fn extents(text: &IAccessibleText, offset: i32) -> Result<ScreenRect, Ia2Miss> {
    let (left, top, width, height) = text.character_extents(offset).map_err(|_| Ia2Miss::NoIa2)?;
    Ok(ScreenRect { left, top, width: width.max(0) as u32, height: height.max(0) as u32 })
}

/// The variant's type and, for `VT_I4`, its value (0 otherwise), for `map::ia2_child_is_self`.
fn variant_parts(v: &VARIANT) -> (u16, i32) {
    // SAFETY: `vt` is always set; `lVal` is read only when `vt` says it is.
    unsafe {
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt.0, if inner.vt == VT_I4 { inner.Anonymous.lVal } else { 0 })
    }
}

fn variant_i4(v: &VARIANT) -> Option<i32> {
    // SAFETY: the union field read is the one `vt` says is set.
    unsafe {
        let inner = &*v.Anonymous.Anonymous;
        if inner.vt == VT_I4 { Some(inner.Anonymous.lVal) } else { None }
    }
}

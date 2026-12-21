//! The IAccessible2 text read (ADR 0025): the word or line under the pointer in a LibreOffice
//! window, where UI Automation finds no Text element. On the hover thread only; the rules are in
//! map.rs and the interface in ia2_iface.rs.
//!
//! Order: `IsHungAppWindow` on the root, `AccessibleObjectFromPoint`, `IAccessibleText` through
//! `QueryService`, the MSAA chain (states up to the document), `offsetAtPoint` and the character's
//! extents, the chain check, then `textAtOffset`. No text is fetched before the chain check
//! allows it. MSAA has no timeout, so a LibreOffice hung mid-call stalls mouse echo until it
//! answers; nothing is retried and no root is marked hung.

use std::ffi::c_void;

use cv_core::{PointerUnit, ScreenPoint, ScreenRect, wording};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Variant::{VARIANT, VT_I4},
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

/// The word or line at `p` in the window whose root is `root` (ADR 0025 steps 1 to 8).
pub(super) fn text_at(root: isize, p: ScreenPoint, unit: PointerUnit) -> Result<Ia2Text, Ia2Miss> {
    // Step 1: an already hung window is not asked.
    if unsafe { IsHungAppWindow(HWND(root as *mut c_void)) }.as_bool() {
        return Err(Ia2Miss::Hung);
    }

    // Step 2: the object under the point, itself (not a child id).
    let mut acc: Option<IAccessible> = None;
    let mut child = VARIANT::default();
    unsafe { AccessibleObjectFromPoint(POINT { x: p.x, y: p.y }, &mut acc, &mut child) }
        .map_err(|_| Ia2Miss::NoIa2)?;
    let acc = acc.ok_or(Ia2Miss::NoIa2)?;
    if variant_i4(&child) != Some(CHILDID_SELF as i32) {
        return Err(Ia2Miss::NoIa2);
    }

    // Step 3: its IAccessibleText.
    let text = accessible_text(&acc).ok_or(Ia2Miss::NoIa2)?;

    // Step 4: the chain.
    let facts = chain(&acc);

    // Step 5: the character under the point. Its extents must contain the point.
    let offset = text.offset_at_point(p.x, p.y).map_err(|_| Ia2Miss::NoIa2)?;
    if offset < 0 {
        return Err(Ia2Miss::NoChar);
    }
    let under = extents(&text, offset)?;
    if map::hit(&[under], p).is_none() {
        return Err(Ia2Miss::NoChar);
    }

    // Step 6: nothing below runs unless the chain allows it.
    if !map::ia2_allowed(&facts) {
        return Err(Ia2Miss::Refused);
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

fn variant_i4(v: &VARIANT) -> Option<i32> {
    // SAFETY: the union field read is the one `vt` says is set.
    unsafe {
        let inner = &*v.Anonymous.Anonymous;
        if inner.vt == VT_I4 { Some(inner.Anonymous.lVal) } else { None }
    }
}

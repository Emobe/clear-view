//! IAccessible2's `IAccessibleText`, hand-written (ADR 0025): the windows crate does not carry
//! IAccessible2. The vtable is in the order of AccessibleText.idl
//! (<https://github.com/LinuxA11y/IAccessible2/blob/master/api/AccessibleText.idl>), every slot
//! declared; only `offsetAtPoint`, `characterExtents` and `textAtOffset` are called. Windows 11
//! ships and registers the proxy (`ia2comproxy.dll`), so the calls work across processes.
//!
//! Declared by hand rather than with `#[windows::core::interface]`, whose expansion names the
//! `windows_core` crate directly; cv-platform-win depends only on `windows`.
//!
//! Shared with `examples/hover_probe.rs` by `#[path]`, so the probe and the hover thread call the
//! same declaration.

#![allow(non_snake_case, non_camel_case_types)]

use std::ffi::c_void;

use windows::{
    Win32::{System::Com::IServiceProvider, UI::Accessibility::IAccessible},
    core::{BSTR, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, Result},
};

/// `IID_IAccessible2`, the service and interface asked of `IServiceProvider` (only an IID here).
pub const IID_IACCESSIBLE2: GUID = GUID::from_u128(0xE89F726E_C4F4_4C19_BB19_B647D7FA8478);

/// `IA2TextBoundaryType` (IDL order from 0: CHAR, WORD, SENTENCE, PARAGRAPH, LINE, ALL).
pub const IA2_TEXT_BOUNDARY_WORD: i32 = 1;
pub const IA2_TEXT_BOUNDARY_LINE: i32 = 4;
/// `IA2CoordinateType` (IA2CommonTypes.idl: SCREEN_RELATIVE, PARENT_RELATIVE).
pub const IA2_COORDTYPE_SCREEN_RELATIVE: i32 = 0;

#[repr(transparent)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IAccessibleText(IUnknown);

// SAFETY: `IAccessibleText` is a COM interface pointer (one `IUnknown`), and its vtable is
// `IAccessibleText_Vtbl`, laid out as the IDL declares it.
unsafe impl Interface for IAccessibleText {
    type Vtable = IAccessibleText_Vtbl;
    const IID: GUID = GUID::from_u128(0x24FD2FFB_3AAD_4A08_8335_A3AD89C0FB4B);
}

type This = *mut c_void;

/// In AccessibleText.idl order. `long` is `i32`; the enums are `i32`.
#[repr(C)]
pub struct IAccessibleText_Vtbl {
    pub base__: IUnknown_Vtbl,
    pub addSelection: unsafe extern "system" fn(This, i32, i32) -> HRESULT,
    pub get_attributes: unsafe extern "system" fn(This, i32, *mut i32, *mut i32, *mut BSTR) -> HRESULT,
    pub get_caretOffset: unsafe extern "system" fn(This, *mut i32) -> HRESULT,
    pub get_characterExtents:
        unsafe extern "system" fn(This, i32, i32, *mut i32, *mut i32, *mut i32, *mut i32) -> HRESULT,
    pub get_nSelections: unsafe extern "system" fn(This, *mut i32) -> HRESULT,
    pub get_offsetAtPoint: unsafe extern "system" fn(This, i32, i32, i32, *mut i32) -> HRESULT,
    pub get_selection: unsafe extern "system" fn(This, i32, *mut i32, *mut i32) -> HRESULT,
    pub get_text: unsafe extern "system" fn(This, i32, i32, *mut BSTR) -> HRESULT,
    pub get_textBeforeOffset: unsafe extern "system" fn(This, i32, i32, *mut i32, *mut i32, *mut BSTR) -> HRESULT,
    pub get_textAfterOffset: unsafe extern "system" fn(This, i32, i32, *mut i32, *mut i32, *mut BSTR) -> HRESULT,
    pub get_textAtOffset: unsafe extern "system" fn(This, i32, i32, *mut i32, *mut i32, *mut BSTR) -> HRESULT,
    pub removeSelection: unsafe extern "system" fn(This, i32) -> HRESULT,
    pub setCaretOffset: unsafe extern "system" fn(This, i32) -> HRESULT,
    pub setSelection: unsafe extern "system" fn(This, i32, i32, i32) -> HRESULT,
    pub get_nCharacters: unsafe extern "system" fn(This, *mut i32) -> HRESULT,
    pub scrollSubstringTo: unsafe extern "system" fn(This, i32, i32, i32) -> HRESULT,
    pub scrollSubstringToPoint: unsafe extern "system" fn(This, i32, i32, i32, i32, i32) -> HRESULT,
    /// `IA2TextSegment *`, never called.
    pub get_newText: unsafe extern "system" fn(This, *mut c_void) -> HRESULT,
    /// `IA2TextSegment *`, never called.
    pub get_oldText: unsafe extern "system" fn(This, *mut c_void) -> HRESULT,
}

impl IAccessibleText {
    /// `offsetAtPoint` in screen coordinates; -1 when there is no character under the point.
    pub fn offset_at_point(&self, x: i32, y: i32) -> Result<i32> {
        let mut offset = -1;
        // SAFETY: a live interface pointer and a valid out pointer.
        unsafe {
            (self.vtable().get_offsetAtPoint)(self.as_raw(), x, y, IA2_COORDTYPE_SCREEN_RELATIVE, &mut offset).ok()?
        };
        Ok(offset)
    }

    /// `characterExtents` in screen coordinates: x, y, width, height.
    pub fn character_extents(&self, offset: i32) -> Result<(i32, i32, i32, i32)> {
        let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
        // SAFETY: a live interface pointer and valid out pointers.
        unsafe {
            (self.vtable().get_characterExtents)(
                self.as_raw(),
                offset,
                IA2_COORDTYPE_SCREEN_RELATIVE,
                &mut x,
                &mut y,
                &mut width,
                &mut height,
            )
            .ok()?
        };
        Ok((x, y, width, height))
    }

    /// `textAtOffset`: start, end and text. `None` for S_FALSE (nothing there).
    pub fn text_at_offset(&self, offset: i32, boundary: i32) -> Result<Option<(i32, i32, String)>> {
        let (mut start, mut end) = (0, 0);
        // Owned: freed on drop, null when nothing was returned.
        let mut text = BSTR::default();
        // SAFETY: a live interface pointer and valid out pointers; the callee allocates `text`.
        let hr = unsafe {
            (self.vtable().get_textAtOffset)(self.as_raw(), offset, boundary, &mut start, &mut end, &mut text)
        };
        hr.ok()?;
        if hr.0 == 1 {
            return Ok(None);
        }
        Ok(Some((start, end, text.to_string())))
    }
}

/// `IAccessibleText` of an MSAA object: `QueryService(IID_IAccessible, IID_IAccessible2)` on its
/// `IServiceProvider`, then `QueryInterface`. `None` when any of it fails.
pub fn accessible_text(acc: &IAccessible) -> Option<IAccessibleText> {
    let provider: IServiceProvider = acc.cast().ok()?;
    let mut raw: *mut c_void = std::ptr::null_mut();
    // SAFETY: a live interface pointer, valid GUID pointers and a valid out pointer.
    unsafe {
        (provider.vtable().QueryService)(provider.as_raw(), &IAccessible::IID, &IID_IACCESSIBLE2, &mut raw).ok().ok()?
    };
    if raw.is_null() {
        return None;
    }
    // SAFETY: a successful QueryService gives an owned, AddRef'd pointer.
    let ia2 = unsafe { IUnknown::from_raw(raw) };
    ia2.cast().ok()
}

# 0026: Mouse echo speaks the value of an Edit with no Text pattern

Status: Accepted; superseded in part by 0054
Date: 2026-12-21
Item: B-005 (docs/BUGS.md)
Supersedes: in part 0022 (read step 5: "Element mode never reads a value") and 0023 ("Element mode still never reads a value")

## Context

B-005 (minor): in File Explorer's Details view, every rest on a file's name says "Name, edit". `hover_probe` showed the element under the name as Edit "Name", class `UIProperty` (DirectUI), whose Value is the file name. Elsewhere on the row the ListItem (named by the file name) is spoken correctly. Whether the Date modified, Type and Size cells behave the same was not recorded.

Code (crates/cv-platform-win/src/hover/read.rs on fix/B-004, which carries ADR 0024 and 0025): `read_uia` runs `find_holder`; with no Text element (and no LibreOffice IA2 text) it speaks the element under the point by name and role through `wording::pointer_text`. The cache request holds Name, ControlType, ProcessId, IsPassword, RuntimeId, BoundingRectangle and the Text pattern, not the value. The focus thread already speaks values after `cv_core::focus::value_allowed` (ADR 0015), cut at `VALUE_MAX` (256) by `focus::map::cut_value`.

Facts (checked 2026-12-21):
- Microsoft's DataItem page gives a Details-view row as DataItem "Accounts Receivable.doc" with children Edit "Name" (Value "Accounts Receivable.doc"), Edit "Date modified" (Value "8/25/2006 3:29 PM") and Edit "Size" (Value "11.0 KB"), and says Explorer puts focus "to the Edit control within the data item subtree" ([DataItem control type](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-supportdataitemcontroltype)). The example is old; the probe shows Windows 11 still names the cell by its column.
- An Edit "can be used as a read-only text field ... Such an edit control behaves as a field object that has a specific name and value" ([Edit control type](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-supporteditcontroltype)).
- [`IUIAutomationElement::GetCurrentPropertyValue`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationelement-getcurrentpropertyvalue) with `UIA_ValueValuePropertyId` is one cross-process call. windows 0.62.2 has both.
- **Unverified**: what that call gives for an element without the Value pattern (the reserved "not supported" value or an empty string; both fall to the element below); the other columns' shape on Windows 11; whether `UIProperty` cells say `ValueIsReadOnly` true; any app with a writable single-line Edit that has no Text pattern.

## Options

1. **Value of any Edit with no Text element.** When `find_holder` found no Text element and the element under the point is an Edit whose cached `IsPassword` is `false`, fetch its value (one call) and speak it as the text. Covers every Explorer column and any other value-only field. Risk: a field that holds a secret but says `IsPassword` false is spoken; focus speech takes the same risk today.
2. **Option 1 for class `UIProperty` only.** Adds ClassName to the cache. Narrowest; other value-only cells keep saying "<column>, edit". A class list to grow by hand, as `IA2_CLASSES`.
3. **Speak the parent ListItem or DataItem.** No value read, 0022 stays whole; the parent is already on `find_holder`'s path, so no call. But every column says the file name, never the date or size under the pointer.
4. **Leave it.** "Name, edit" stays; the row still says the file name.

All keep Invariants 7 and 9 (1 and 2 fetch the value only after the password check).

## Decision

Recommendation: **option 1.** In `read_uia`, after the IA2 step and before the element fallback, when `holder` is `None`:

1. `map::value_echo_allowed(role, point_password) -> bool`: `role == Role::Edit && point_password == Some(false)`. False: the element as today.
2. `GetCurrentPropertyValue(UIA_ValueValuePropertyId)` on the element under the point, through `timed` (a timeout marks the root hung; any other error is outcome `error`, as 0022).
3. `map::bstr_value(&VARIANT) -> Option<String>`: `VT_BSTR` gives the string, anything else `None`; the caller then calls `VariantClear` (as `runtime_id` does, B-002).
4. `None`, or blank by `wording::pointer_text_is_blank`: the element as today, with `NoText::NoValue` for the B-006a log ("no value").
5. Otherwise cut at `VALUE_MAX` characters (`focus::map::cut_value` made `pub(crate)`) and publish `PointerTarget::Text { unit, text }` with the mode's unit: the whole value in Word and Line (a cell is one unit). Key: `map::text_key(runtime_id(element), cached rect or a zero rect, &value)`.

cv-core is unchanged. `Outcome::Text { via_ia2: bool }` becomes `Outcome::Text { via: Via }` with `Via::{Uia, Ia2, Value}`; the log suffix is none, `, via ia2` or `, via value`.

`hover_probe`'s element line gains `value echo yes` or `value echo no (<role>, IsPassword <x>)`; it already prints the value only after `value_allowed`.

**Tests** (map.rs): `value_echo_allowed` true only for Edit with `Some(false)`; false for `Some(true)`, `None`, and for Text, Document, ListItem and Pane with `Some(false)`. `bstr_value`: a BSTR gives it, `VT_EMPTY` and `VT_I4` give `None`. Log lines for `via value` and `no value`.

**Stop condition**, the fix's first step: `hover_probe` over Explorer Details on the Name, Date modified, Type and Size cells. If the element under the name is not an Edit, says `IsPassword` other than `no`, or has a Text element within the walk, stop and raise this ADR again.

The code builds on fix/B-004 (`Outcome::Text`, `NoText::Ia2`): cut the branch after PR #138 merges, or merge fix/B-004 in.

## Consequences
- Easier: Explorer's Details cells say what is in them; a value-only field elsewhere says its value, as focus speech does.
- Harder: one more call per rest over such an Edit. Resting on the name then elsewhere on the row says the file name twice (text key, then element key).
- CLAUDE.md's hover thread line and Invariant 9's check should name `map::value_echo_allowed` when this lands.
- Revisit with option 2 if the tester hears a value that should not have been spoken.

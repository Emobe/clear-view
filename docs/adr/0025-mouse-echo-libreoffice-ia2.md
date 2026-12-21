# 0025: Mouse echo reads LibreOffice text through IAccessible2

Status: Accepted
Date: 2026-12-21
Item: B-004 (docs/BUGS.md)
Supersedes: in part 0022 (its read order: UI Automation is the only text source, step 3 then step 5)

## Context

B-004 (major): in LibreOffice Writer every rest gives `[hover] element`, the window name once, then nothing. `hover_probe` showed UIA's element as a bare Window "SALFRAME" with no Text pattern. Writer is the owner's stand-in for Word. LibreOffice had no caret source either (4.2; postponed by the owner, "we do libreoffice way later", 2026-10-11); this ADR is only about mouse echo.

Code (fix/B-003 and fix/B-006a, merged in integration/bugs, not yet in master): `read_uia` in crates/cv-platform-win/src/hover/read.rs runs `find_holder`; with no Text element it speaks the element under the point (`NoText::NoPattern`). The hover thread may call MSAA (Invariant 7 covers only the render thread). The focus thread already makes MSAA calls with no timeout (ADR 0015); `hover::shutdown` waits `SHUTDOWN_WAIT` (1 s), then leaves the thread to end with the process.

Facts (checked 2026-12-21):
- LibreOffice on Windows implements IAccessible2, not UIA; UIA sees it only through Windows' MSAA-to-UIA proxy ([LibreOffice accessibility list, 2026](https://listarchives.libreoffice.org/global/accessibility/msg01299.html), [FOSDEM 2025 slides](https://archive.fosdem.org/2025/events/attachments/fosdem-2025-6144-libreoffice-accessibility-on-linux-windows-and-macos/slides/237833/2025-02-0_olHMg5Z.pdf)). Installed here: LibreOffice 7.6.0.3 with `UAccCOM.dll` and `winaccessibility.dll`.
- From an `IAccessible`, IA2 interfaces come through `IServiceProvider::QueryService(IID_IAccessible, IID_IAccessible2)`, then `QueryInterface` between IA2 interfaces ([IA2 general info](https://accessibility.linuxfoundation.org/a11yspecs/ia2/docs/html/_general_info.html)).
- [`IAccessibleText`](https://accessibility.linuxfoundation.org/a11yspecs/ia2/docs/html/interface_i_accessible_text.html): `offsetAtPoint(x, y, coordType)` gives "-1 if the point is invalid or there is no character under the point"; `textAtOffset(offset, boundary)` gives start, end and text, S_FALSE with 0, 0, NULL when there is nothing (all whitespace); WORD runs to the start of the next word, LINE "from start of one line to the start of another"; `characterExtents(offset, coordType)`. Enums start at 0, so `IA2_TEXT_BOUNDARY_WORD` 1, `_LINE` 4, `IA2_COORDTYPE_SCREEN_RELATIVE` 0 (order from the docs; numbers inferred).
- Cross-process IA2 calls need a registered proxy/stub. On this Windows 11 (26100) machine `C:\Windows\System32\ia2comproxy.dll` (file version 10.0.26100.1, a Windows file) is registered as the proxy for `IAccessible2` {E89F726E-C4F4-4c19-BB19-B647D7FA8478} and `IAccessibleText` {24FD2FFB-3AAD-4a08-8335-A3AD89C0FB4B} (registry read here). So no proxy needs shipping or registering.
- windows 0.62.2 has `AccessibleObjectFromPoint`, `IServiceProvider` and `IsHungAppWindow` (features already on) and `windows::core::interface` for hand-written COM interfaces; IA2 is not in the crate.
- **Unverified**: that LibreOffice's IA2 answers `AccessibleObjectFromPoint` with the paragraph under the point; the MSAA role of Writer's document object; whether its screen coordinates are physical pixels on a scaled monitor; the cost per rest; that every Windows 11 build ships `ia2comproxy.dll`.

## Options

1. **IA2 text for LibreOffice windows only.** When UIA finds no Text element and the root window's class is in `IA2_CLASSES` = `["SALFRAME"]`, read the word or line through `IAccessibleText`. About 8 to 15 MSAA calls per rest there, none elsewhere. One hand-written interface. Firefox or Thunderbird later: one class each, with that app's own Verify.
2. **IA2 for any window where UIA finds no Text element.** Also covers Firefox and Thunderbird (unmeasured). Costs `AccessibleObjectFromPoint` and a failing `QueryService` on every element rest (taskbar, desktop, Explorer); MSAA has no timeout, so any app hung there stalls mouse echo; password behaviour of unknown IA2 apps untested.
3. **MSAA only** (`accName`/`accValue` of the object at the point). No hand-written interface, but no word or line unit: a whole paragraph or nothing. Doesn't fix B-004.
4. **Defer** to a later IA2 item (caret, focus, typing and mouse echo in LibreOffice together), as the owner did for caret in 4.8. No cost now; Writer stays silent under the pointer.

All keep Invariants 1, 7 and 9 (option 2 widens 9's risk to untested apps).

## Decision

Recommendation: **option 1.** In `read_uia`, when `find_holder` gives `None` and `map::ia2_class(root_class)` is true, call `ia2::text_at` (new hover/ia2.rs) before the element fallback.

1. `IsHungAppWindow(root)`: skip IA2 (miss `Hung`). The root class comes from `GetClassNameW` in `root_at`.
2. `AccessibleObjectFromPoint(p)`. Child id not `CHILDID_SELF`, or no object: miss `NoIa2`.
3. `IServiceProvider` → `QueryService(IID_IAccessible, IID_IAccessible2)` → cast to `IAccessibleText`. Fails: miss `NoIa2`.
4. **Chain**: the object, then `accParent` up to `HOVER_WALK` steps, `accState(CHILDID_SELF)` and `accRole` of each, until the first with role `ROLE_SYSTEM_DOCUMENT` (included; `reached`). `Ia2Facts { states: Vec<Option<u32>>, reached: bool }`.
5. `offsetAtPoint(p, SCREEN)`; -1: miss `NoChar`. `characterExtents(offset, SCREEN)` must contain `p` (`map::hit`), else `NoChar`.
6. `map::ia2_allowed(&facts)`: reached, and every state `Some(s)` with `s & STATE_SYSTEM_PROTECTED == 0`. Otherwise miss `Refused`. Nothing below runs.
7. `textAtOffset(offset, WORD or LINE)`. S_FALSE or empty: miss `BlankText`. Text with U+FFFC (an embedded object, maybe a form field): miss `Refused`. Cut to `map::text_cap(unit)` characters; blank after `wording::pointer_text_is_blank`: `BlankText`.
8. Key: `map::text_key(Some(&[root as i32]), extents of the unit's start offset, &text)`.

Results: text → `Outcome::Text`, logged with ` via ia2`. `NoChar` → `Outcome::Nothing(Why::Blank { rects: 0 })` (blank space, as UIA). `Hung`, `NoIa2`, `Refused`, `BlankText` → the UIA element as today, `NoText::Ia2(miss)` in the B-006a log (`ia2 <miss>`). Any COM error other than these: miss `NoIa2`; no retry, no hung mark (MSAA reports no timeout).

`IAccessibleText` is declared with `#[windows::core::interface("24FD2FFB-3AAD-4a08-8335-A3AD89C0FB4B")]` in the vtable order of [AccessibleText.idl](https://github.com/LinuxA11y/IAccessible2/blob/master/api/AccessibleText.idl), copied from the IDL; only `offsetAtPoint`, `characterExtents` and `textAtOffset` are called. `IAccessible2` is only an IID constant. Out `BSTR`s are owned `BSTR` (freed on drop).

`hover_probe` gains an `ia2` line per rest over an `IA2_CLASSES` root: QueryService ok, chain roles, states and reached, offset, extents hit, allowed, word and line text only when allowed, ms.

**Tests** (map.rs): `ia2_class` ("SALFRAME" yes, "Notepad" no); `ia2_allowed` (all clear and reached allows; a `None` state, a PROTECTED state, not reached each refuse; empty chain not reached refuses); `ia2_boundary(unit)` gives 1 and 4; U+FFFC refuses; log line with ` via ia2` and `ia2 refused`.

**Stop condition**, the fix's first step: run `hover_probe` over Writer text. If QueryService fails, offsets are -1 over text, or the chain never reaches a document, stop and raise this ADR again.

## Consequences
- Easier: Writer words and lines speak; the same interface can later serve caret and focus in LibreOffice (each its own ADR).
- Harder: a hand-written COM interface; an MSAA call into a LibreOffice that hangs mid-call stalls mouse echo (only) until it answers; `IsHungAppWindow` catches only an already-hung window.
- The code needs ADR 0024's `text_at` and B-006a's `NoText`: cut the branch after PR #133 and #137 merge, or merge them in.
- CLAUDE.md's hover thread line and Invariant 9's check should name `map::ia2_allowed` when this lands.
- Revisit Firefox and Thunderbird (`MozillaWindowClass`) if the tester's email app is Thunderbird.

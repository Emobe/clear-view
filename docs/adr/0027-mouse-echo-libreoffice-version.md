# 0027: Mouse echo reads LibreOffice words from version 25.2 on

Status: Accepted
Date: 2026-12-21
Item: B-004 (docs/BUGS.md)
Supersedes: in part 0025 (step 2: only `CHILDID_SELF` counts as the object itself; the order of its steps 5 and 6; `NoChar` meaning blank space outside a document)

## Context

ADR 0025's stop condition failed on this machine's LibreOffice 7.6.0.3 (Claude's run, 2026-12-21, integration/bugs' NEXT.md). The code for 0025 is on fix/B-004. Three findings:

1. `QueryService` fails: LibreOffice had not loaded its accessibility bridge. With `SAL_FORCE_IACCESSIBLE2=1` it loads, and `QueryService` and the chain pass.
2. With the bridge on, `offsetAtPoint` with screen coordinates gives -1 over text; relative to the object's `accLocation` it gives the right character, word and line.
3. With the bridge on, menus give `none, blank (0 rects)`: they have an `IAccessibleText`, the offset is -1, and read.rs takes every `NoChar` as blank space.

Causes of 1 and 2, read in LibreOffice's source (2026-12-21, release tags 7.6.0.3, 24.2.0.3, 24.8.0.3, 25.2.0.3):

| Version | Bridge starts when a program asks | `offsetAtPoint` takes screen coordinates |
|---|---|---|
| 7.6 | no: needs `SPI_GETSCREENREADER` or `SAL_FORCE_IACCESSIBLE2` | no: ignores the coordinate type |
| 24.2, 24.8 | no, the same | yes |
| 25.2 and later | yes, on `WM_GETOBJECT` | yes |

- Coordinates: [tdf#156679, d1d07992](https://github.com/LibreOffice/core/commit/d1d07992a89ba503f1d457a8f79926063f4d3f9c); NVDA got -1 the same way. Bridge: [tdf#160982, bfbaeb81](https://github.com/LibreOffice/core/commit/bfbaeb8192447265bdd78d1be4990947d135eb6e), which names `AccessibleObjectFromPoint`, our call, as a trigger.
- 7.6 ended on 2024-06-12 and 24.8 on 2025-06-12; only 26.8 is still supported ([endoflife.date](https://endoflife.date/libreoffice), a third-party list).
- `SPI_SETSCREENREADER` tells every program that a screen reader is running, and programs "should provide textual information" then ([SystemParametersInfoW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfow)). Narrator doesn't set it ([screen reader parameter](https://learn.microsoft.com/en-us/windows/win32/winauto/screen-reader-parameter)).
- **Measured on 26.8.3.1** (Claude's run, 2026-12-21, fresh profile, no variable, `SPI_GETSCREENREADER` 0, 100% scale):
  - The bridge was not loaded, and was after the first rest.
  - `hover_probe` still stopped at 0025 step 2 on all 13 points: `AccessibleObjectFromPoint` gives the child as `VT_EMPTY`, not `VT_I4` 0. Since [39302875](https://github.com/LibreOffice/core/commit/39302875c27d) (2023-08-09) LibreOffice's `accHitTest` leaves `VT_EMPTY` when nothing smaller is under the point.
  - The object itself is right. A throwaway script that ignored the child read the correct word and line at 5 of 5 text points (offset not -1, extents hit), with a document in the chain and no PROTECTED state. Past a line's end the extents missed the point; the blank page has no `IAccessibleText`.
  - The File menu and the status bar have an `IAccessibleText` and give text, but no document in their chain. Bold and the font box have none.
- **Unverified**: a password box; 25.2 to 26.2 themselves (source only); a scaled monitor; whether the tester uses LibreOffice, and which version.

## Options

1. **Need 25.2 or newer; accept the empty child; fix the menus.** Keep 0025's read, take `VT_EMPTY` as the object itself, move the chain check before the character, and say so in TESTER.md. A few lines. Older versions keep today's behaviour (the window name). Backs out by reverting one commit.
2. **Option 1, plus older versions by setting the screen reader flag** while mouse echo is on, and object-relative coordinates for 7.6. Covers every version, though it is untested that the flag starts 7.6's bridge. The flag changes how other programs behave, can clash with a real screen reader's use of it, and stays set if we are killed: **breaks PRODUCT principle 2** ("never leave the machine broken").
3. **Option 1, plus `SAL_FORCE_IACCESSIBLE2=1` set by hand** by users of older versions, and object-relative coordinates for 7.6. Nothing system-wide from us, but a manual setup step and a second coordinate path to keep and test, all for unsupported versions.
4. **Drop B-004**: take 0025's code out and rebase B-005 without it. Writer stays silent under the pointer.

Options 1, 3 and 4 keep the Invariants and the scope doc. Option 2 keeps the Invariants.

## Decision

Recommendation: **option 1.** The bridge and coordinate faults are fixed in every version LibreOffice still supports, and there the read works once the empty child is accepted.

1. map.rs: new `Ia2Miss::NotDocument`, described as `ia2 not document`, and `ia2_chain_check(&Ia2Facts) -> Result<(), Ia2Miss>`: not `reached` gives `NotDocument`; `reached` but not `ia2_allowed` gives `Refused`; otherwise `Ok`. `ia2_allowed` is unchanged.
2. map.rs: `ia2_child_is_self(vt: u16, value: i32) -> bool`: true for `VT_EMPTY`, and for `VT_I4` with `CHILDID_SELF`; anything else false, miss `NoIa2` as in 0025. hover/ia2.rs uses it in step 2 (0025) in place of its `variant_i4` comparison. `chain` still passes an explicit `VT_I4` `CHILDID_SELF`.
3. hover/ia2.rs `text_at`: call `ia2_chain_check` straight after the chain (0025 step 4), before `offsetAtPoint`, and remove the later `ia2_allowed` check. Order: hung, object, `IAccessibleText`, chain, chain check, offset, extents, `textAtOffset`.
4. read.rs is unchanged: `NotDocument` and `Refused` fall through to the element, and `NoChar`, now only possible inside a document, stays blank space.
5. No version check, no `SPI_SETSCREENREADER`, no second coordinate path. Without the bridge the miss is `NoIa2` and the element is spoken, as today. On a 7.6 or 24.x whose bridge something else started: 24.x should work (source only); 7.6 says nothing over document text (offset -1).
6. `hover_probe`'s `ia2` line uses the same child rule and order: it prints `not document` or `refused` and stops before the offset.
7. TESTER.md: "Mouse echo reads words in LibreOffice from version 25.2 on. Older versions only say the window's name."

**Tests** (map.rs): `ia2_child_is_self` true for `VT_EMPTY` and `VT_I4` 0; false for `VT_I4` 3 and `VT_DISPATCH`. `ia2_chain_check` gives `NotDocument` for clear states not reached, for a PROTECTED state not reached and for an empty chain; `Refused` for reached with a PROTECTED or `None` state; `Ok` for reached and clear. Log line `[hover] element (word) in soffice.bin at 5,6, ia2 not document, 8 ms`. The existing `ia2_allowed` tests stay.

**Stop condition**, checked with the changed probe before the app is run, on LibreOffice 25.2 or newer with neither the variable nor the flag set: `hover_probe` over Writer text gives `QueryService ok`, `reached yes`, an offset that is not -1 with `hit yes`, `allowed`, and the right word and line. If not, stop and raise this ADR again. Then by hand: menus and toolbar buttons are spoken as elements, blank space past a line's end says nothing, and a password box never gives `via ia2`.

## Consequences
- Easier: one read path, nothing system-wide, and PR #139 (B-005), stacked on this branch, can follow once this passes.
- Harder: a user on an older LibreOffice hears no words in Writer and has to update.
- Asking LibreOffice 25.2 or newer for its accessibility objects starts its bridge, which may slow it a little; not measured.
- Revisit with option 3 if the tester has to stay on an older version.

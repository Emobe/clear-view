# Bugs

Recorded with /flow:bug, or by /flow:step when found outside the item being built. Fixed with /flow:step and the bug id, recorded as fixed by /flow:approve. Ids are never reused.

## Open

### B-001 A later barrier key frees strokes held by an earlier barrier

Found: 2026-12-21, during 10.4b
Severity: major
Area: cv-core `typing::TypingGate` (ADR 0020 rule 3)

`TypingGate::stroke` replaces the open barrier with each new barrier key. Strokes between the two keys then wait only for the newer barrier, which they come before, so they are not held at all. Rule 3 says no stroke passes while a barrier opened by an earlier stroke is open. A character typed just after Enter or Tab can pass before that key's focus event has been read. Rule 2 (drop on a later-stamped WinEvent) still catches a focus event that arrives within `HOLD`, so only a late focus event leaks.

Repro (unit test): reading of a text field at 0 ms; strokes Enter at 10 ms, "a" at 20 ms, Down at 30 ms, no WinEvent; `poll` at 140 ms publishes Enter and "a". Expected: Enter only, "a" held until Enter's focus event is read or `BARRIER` has passed and a forced read answered. The same happens with Tab, "a", Tab. By hand: type Tab then a letter then an arrow quickly in a form whose next field is slow to report focus.

## Fixed

None yet.

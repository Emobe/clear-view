# 0023: What mouse echo says over a password field

Status: Accepted
Date: 2026-12-21
Item: 11.4b
Supersedes: in part 0022 (its "role only" for a password field, and the read order's first two steps)

## Context

ADR 0022 step 5 says a password field, or one that can't be told, "always comes here (role only), and its text is never read", and that an element with an empty name says nothing. Roadmap 11.4b's Verify list says "a password field says only its role".

The cv-core half (11.4a, merged as PR #131) cannot say that. `PointerTarget::Element { name, role }` has no password mark, and `wording::pointer_text` gives `""` for an empty name. So the only way the hover thread could keep a password field's name out is to send an empty name, and that is silence, not "role only".

At 11.4b's plan review (2026-12-21) the owner chose differently from 0022. A field's name is its label ("Password", "PIN"), not what is typed in it, and a PIN field's label says what the field is. A focused password field already says its name: `describe_control` gives "Password, password edit" (wording.rs `role_word`, test `a_password_control_after_a_title_is_still_never_read`). Dialog text is the one place that says the role alone, because a dialog node's name can be its text (wording.rs: "a password node, or one where the source can't tell: its role only, never its name").

The same review found a second gap. 0022 step 2 checks for our own process only after `ElementFromPointBuildCache` returns. Over the settings panel that call sends `WM_GETOBJECT` to our main thread, which the focus thread avoids for this reason (focus/map.rs `Plan::Own`: at exit the main thread waits for the thread making the call).

## Options

**P. What a password field says** (UIA `IsPassword` true, or unreadable).
1. **Role only**: "password edit", never the name. What 0022 says. Needs a password mark on `Element`.
2. **Name and marked role**: "PIN, password edit", as focus speech says it. Needs the same mark.
3. **Name and plain role, no mark**: "PIN, edit". Nothing says it is a password field.
4. **Silent**: send an empty name. No cv-core change, but nothing at all over a login field.

**O. Where our own windows are caught.**
1. **After the UIA call** (0022 as written): the element's process id.
2. **Before any UIA call as well**: the process id of the root window under the point (`WindowFromPhysicalPoint`, `GA_ROOT`, `GetWindowThreadProcessId`), then 0022's element check stays as a second check.

## Decision

**P2 and O2.**

### Password fields (P2)
- `PointerTarget::Element` gains `password: bool`: `IsPassword` was not read as `false` on the element under the point ("can't tell" counts as true, as everywhere).
- `wording::pointer_text` for an Element: the name and role through `describe_control` on a `Control` whose `states.password` is `Password::Yes` when `password` is set, with no other states, no value and no position. A password Edit says "<name>, password edit"; with an empty name it says "password edit".
- An empty name still says nothing for every other element (0022, unchanged), including one marked password whose role is not Edit.
- The text of a password field is never read: 0022 step 4 (`value_allowed` on both elements before `RangeFromPoint`) is unchanged, and Element mode still never reads a value.
- `Debug` and `describe` stay as in 0022 (role only); `Debug` also shows `password`.
- The `key` of an Element is a hash of its RuntimeId, role and name, as for any element.

### Our own windows (O2)
Steps 1 and 2 of 0022's read become:
1. The root window under the point. No root, or a root in our own process (overlay, pan window, settings panel): nothing, and no UIA call (outcome `own`). A root marked hung: nothing.
2. One `ElementFromPointBuildCache`. An element in our own process: nothing (as 0022).

Everything else in 0022 stands.

### Tests
- cv-core `wording`: a password Edit says its name and "password edit" at every verbosity; an unnamed password Edit says "password edit"; an unnamed non-Edit element marked password says nothing; a named element not marked password is unchanged.
- cv-core `events`: `Debug` and `describe` of a password Element show neither the name nor text.
- cv-platform-win `hover/map.rs`: the read plan gives `own` for a root in our process before any read, `hung` for a hung root, `read` otherwise; the password mark is true for `IsPassword` true or unreadable.

### Roadmap
11.4b's Verify line becomes "a password field says its name and "password edit", never what is typed".

## Consequences
- Easier: a login page's fields say what they are ("PIN, password edit"), the same words focus speech uses for the same field.
- Harder: one more field on a cv-core type built in 11.4a, changed inside 11.4b.
- A provider that puts typed text in a password field's Name would have it spoken. No such provider is known; focus speech already takes the same risk.
- No UIA call ever goes to clear-view's own windows from the hover thread.

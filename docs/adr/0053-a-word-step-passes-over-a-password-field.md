# 0053: A step by word passes over a password field without a word

Status: Accepted (approved with the fix for B-016, 2026-12-26)
Date: 2026-12-26
Item: B-016 (docs/BUGS.md)
Supersedes: in part 0029 ("A refused unit says "Part not read" and becomes the position, so the next step goes past it", for a word that lies inside a password field)

## Context

The owner's rule (2026-12-22): a password field's name and role may be spoken, nothing of its value, its length included, nor whether it is filled.

A step by word says "Part not read" for a refused word and passes over blank ones in silence. So what is heard at a password field depends on whether the browser counts the field as a word.

**Chromium** (`main`, read 2026-12-26; not seen in a run, and the source of the installed Brave and Edge was not read):
- A run of bullets is one word (`GetWordBoundariesForText` in [ax_object.cc](https://github.com/chromium/chromium/blob/main/third_party/blink/renderer/modules/accessibility/ax_object.cc) joins punctuation).
- An empty field stands for one object character and is one word too, unless its name comes from an attribute, as with `aria-label`: then `GetWordStartOffsets` in [ax_position.cc](https://github.com/chromium/chromium/blob/main/ui/accessibility/ax_position.cc) gives no word start, and a move by word goes past the field.

So at a field with an `aria-label`, a filled one says "Part not read" and an empty one says nothing. The code follows ADR 0029, which is silent on this.

Reading (R) refuses an empty field like a filled one (B-017's run, 2026-12-24, Brave and Edge). Line, sentence and paragraph boundaries do not come from the field's words, so those steps should not differ (from the source; not measured).

## Options

1. **Pass over a word inside a password field in silence.** A few lines, no more UI Automation calls. Filled and empty sound the same whatever the browser counts as a word. A step by word no longer tells that a field is there.
2. **Look for a skipped field between two words** and say "Part not read" there too. Keeps the message. Needs a search for each gap between words, which can cover most of a page, and a rule for two fields in a row in each direction. Rests on more browser behaviour.
3. **Leave it.** Breaks the owner's rule.

## Decision

Option 1.

- A unit is **inside a password field** when every part of its range the guard looked at (its last character, and the rest when there is one) has an element around it that says `IsPassword` true. `RangeFacts::inside_password` in `range_guard/rules.rs`.
- When stepping by **Word**, such a unit is passed over as a blank one is: nothing is said, it uses up no move, and it counts toward the 200 in a row. `map::passed_over`.
- A word refused for any other reason (can't tell, too many fields, a field that overlaps only part of it) still says "Part not read" and becomes the position.
- Line, sentence and paragraph steps, and reading, still say "Part not read" for every refused part.
- What may be read does not change: the range guard decides, and `GetText` is not called for a refused word.

## Consequences
- Easier: the speech no longer rests on how a browser splits a password field into words.
- Harder: a user who steps by word is not told that a field was passed. Its visible label is still read, and the other units still say "Part not read".
- Rests on a filled field being passed whole. If a run shows a word that reaches from a field into the text after it, or lines or sentences that differ between a filled and an empty field, this has to be raised again.

# Next

State: ready
Item: 10.4 Decide with you what moving the caret speaks (arrows, Home, End, Ctrl+arrows: character, word or line). Implement it.
Branch: none
ADR: 0021
Last approved: 10.3, step/10.3-word-echo, 2026-12-21
Stacking: off
Integration branch: none

## Verify

Nothing waiting. Hand tests still owed for 9.6c2, 9.6c3, 9.7, 9.8a and 9.8b2 are in docs/STATUS.md "Needs your run".

## Notes

- ADR 0021 "What moving the caret speaks" is Proposed on step/10.4-caret-speech-adr (PR #125, docs only). PR #125 is stacked on the merged PR #124 (step/10.3-word-echo) and needs retargeting at master. 10.4 is built only after you accept ADR 0021; it splits 10.4 into 10.4a (probe), 10.4b (cv-core) and 10.4c (cv-platform-win and app) and supersedes parts of ADR 0020.
- 10.3 was merged into master as PR #124 on 2026-12-21 (STATUS Done, Works and Finding 43).
- What 10.3 leaves for 10.4 (from step/10.3-word-echo's NEXT.md): navigation keys arrive as `TypedKey::Navigation` (no direction or unit) and only clear the word; the caret thread publishes `CaretMoved` rectangles, not text, and nothing reads the text at the caret today (Notepad's text area has no Value or Text pattern, 9.2). Open, yours to raise: in Both, the next letter can cut the word off (`Kind::Typing` cuts everything, ADR 0013). Known open: elevated windows (Finding 41), AltGr silences (Finding 42), numpad with Num Lock on unreported.
- Items on hold by your decisions (skipped by /flow:next): 1.8, 3.6, 4.9, 5.5c, 5.6, 6.3 to 6.8, 7.3, 8.3, 9.10, 9.11; 4.2a skipped. The old NEXT.md is in docs/HISTORY.md.

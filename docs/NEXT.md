# Next

State: ready
Item: 9.10 (you) Run the app list with program echo on. Failures become sub-items of 9.10.
Branch: none
ADR: none
Last approved: 10.2b2 on master (2026-12-20, "approve"); 10.3 approved 2026-12-20 on the unmerged step/10.3-word-echo (PR #124)
Stacking: off
Integration branch: none

## Verify

Nothing waiting on this branch. Hand tests still owed for 9.6c2, 9.6c3, 9.7, 9.8a and 9.8b2 are in docs/STATUS.md "Needs your run".

## Notes

- Written by /flow:audit on 2026-12-20, on master. The old NEXT.md (an 82 KB log) is unchanged in docs/HISTORY.md. "Stacking: off" is carried over (your instruction, 2026-10-11). The old file had no "Last approved" field; the value above is the newest approval in STATUS Done.
- Why 9.10: it is the first roadmap item that is neither done nor on the "looks built, confirm" list, skipping the items you put on hold (1.8, 3.6, 4.9, 5.5c, 5.6, 6.3 to 6.8, 7.3, 8.3) and 4.2a, which you skipped (all recorded in docs/HISTORY.md). 9.10 and 9.11 have no record that they are held or done; the old NEXT.md said "Then 9.10 and 9.11 are yours" on 2026-11-03, and work moved on to 10.1 that day.
- If 9.10 and 9.11 are held too, the next item is 10.4 "What moving the caret speaks", which is blocked on ADR 0021 (Proposed, docs/adr/0021-caret-movement-speech.md on step/10.4-caret-speech-adr, PR #125). That branch is cut from step/10.3-word-echo, so merge PR #124 (10.3) first, then accept or reject ADR 0021.
- Depends on you: confirm or reject the "looks built, confirm" list in docs/STATUS.md "Needs your run" (10.3, the ADR-first items 8.4, 8.5, 8.6, 9.3, 9.6c, 9.8b, 10.1, and the parent items whose sub-items are all Done) with /flow:approve. None of them is recorded as done.
- The flow setup commits on master (9ae3238, e502b03, 2686490, and this audit) are local and not pushed.

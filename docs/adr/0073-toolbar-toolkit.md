# 0073: The toolbar stays on egui, with AccessKit on

Status: Accepted (auto: /flow:yolo, 2026-12-31)
Date: 2026-12-31
Item: 15.2 (Phase 15, M8)
Supersedes: none; extends 0004

## Context

- PRODUCT.md "Toolbar (M8 to M10)" asks for big split buttons, full keyboard use, and a name, role and state on every control for screen readers.
- The panel is one eframe 0.36.2 window (egui, drawn with glow). eframe is built without default features, so its `accesskit` feature is off and the whole panel is one control to Windows (Finding 26).
- The prototype (docs/prototypes/toolbar.md) switched it on: names, roles, on/off, selected and values all reach UI Automation, and Toggle, Invoke and SetValue work. accesskit_windows 0.32.1 has no ExpandCollapse pattern.
- ADR 0015: a thread of ours that asks our own window anything can hang at exit, because the main thread answers and is waiting for that thread.

## Options

1. **egui 0.36 with `accesskit`.** One feature flag. The panel's code, the repaint rule and the write-back rule stay. Costs: buttons, icons and the focus ring are drawn by us, and the arrow can't report expanded or collapsed.
2. **windows-reactor (WinUI 3 from Rust).** Native controls. A preview, needs the Windows App Runtime on the tester's PC, and Windows only, against ADR 0004.
3. **Slint.** A full rewrite in its own language, and a licence to choose.
4. **iced 0.14.** A full rewrite, and no screen reader support was found in a release.

Options 2 to 4 come from the planning on 2026-12-31 and were not tried.

## Decision

Option 1 (your decision, 2026-12-31).

- The workspace's eframe gets the `accesskit` feature. eframe and egui stay at 0.36.
- The arrow's name says its state: "Colour settings, open" or "Colour settings, closed".
- The caret, focus, hover, reader and text threads go on skipping our own process. What they would have read, the toolbar publishes itself (0076, 0077).
- `egui_kittest` 0.36 is a dev-dependency of app: tests of every control's name, role and state, and pictures drawn off screen. Nothing of it is in the exe.
- app still has no `windows` dependency (ADR 0004). It passes the window's raw handle to cv-platform-win, which makes the Windows calls.

## Consequences

- Other programs' UI Automation calls are now answered on the main thread. They can't hang the magnifier, which draws on its own thread.
- When egui moves to an accesskit_windows with ExpandCollapse (0.35.3 has it), the state can leave the arrow's name.
- The exe grows by AccessKit.

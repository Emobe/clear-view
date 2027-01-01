# 0077: Clearview speaks its own toolbar

Status: Accepted (auto: /flow:yolo, 2027-01-01)
Date: 2027-01-01
Item: 18.1 (Phase 18, M10)
Supersedes: in 0015, the sentence "Panel events are dropped, not spoken". The rest of 0015 stays, also "never our own process" for the focus thread

## Context

- With speech on, every program's controls are spoken when the keyboard reaches them, except Clearview's own. 0015 dropped those because the old panel was one unnamed control, and because a UI Automation or MSAA call into our window can hang the exit.
- The toolbar now gives every control a name, a role and a state, in egui's AccessKit tree (0073). That tree is what Narrator reads.
- egui builds the tree in every pass once `Context::enable_accesskit` was called, and hands it to plugins in `Plugin::output_hook`, before it goes to Windows. Nothing is asked of a window for that.
- The speech thread handles commands such as "Test voice" before the events of the same pass, and focus speech cuts off everything (0013).

## Options

1. **Read the tree we make ourselves, on the main thread, and publish an event of its own.** One source for Narrator and for our speech, so a wrong name is wrong in both and is fixed once.
2. **Each control says itself when it gets the focus.** A second list of names, roles and states beside the tree, in every widget.
3. **Publish `FocusChanged`.** It promises never to come from our process, it ends a typed word, and the view would follow it by `follow_focus`, next to `ToolbarFocus` (0076).
4. **Let the focus thread read our window.** The hang at exit.

## Decision

Option 1.

**The event.** `CoreEvent::ToolbarControl { at, title, quiet, arrived, entered, control, before }`, plain data.

- `control`: a `focus::Control` made from the tree's focused node. Its value is the node's description when it has one (the line under a big button: "Inverted"), else On or Off for a button that is pressed or not, else its value or number.
- `entered`: names of the groups around it that the last control was not in, the outermost first: "Speech", then "Voice". Without them the choice "Off" says nothing.
- `quiet`: remembered for "say again" and not said.
- `arrived`: the toolbar came to the front, or the return hotkey was pressed.
- `before`: the same control as it was last said, when only its name, state or value changed.

**When.** Only while speech is on and the toolbar is in front.

- It came to the front, by any way: title, groups, control.
- The focus went to another control, by keyboard, mouse or screen reader: groups it entered, control.
- The control with the focus changed: only what changed ("On", "3x", "checked"). Only when a key or the mouse did it. What a hotkey changed is not said here, also when it moved the focus: to another choice in the group, or off a control it greyed. The echo and reading step hotkeys say themselves what they did, and that must not be cut off. The magnifier and zoom hotkeys are as silent here as in every other program.
- Once it has stood for 60 ms: opening a settings area changes the arrow's name first and moves the focus after, and a held arrow key would start the voice 30 times a second. While a key repeats faster than that, the number is said when it rests; at a slower repeat each one is said and cut off by the next.
- Not when the toolbar itself asked speech for something (Test voice, Stop): the name of the button would cut off the test, or break the silence.

What is not said for a hotkey or a request is still published, with `quiet`.

**What is said** is decided in cv-core's `wording`, with the same rules and the same detail setting as for other programs. All of it is `Kind::Focus`, so it waits behind the line said at the start (0042).

**The reading keys.** "Say the title" and "Say again" answer for the toolbar while it is in front: `FocusMemory` remembers this event too. "Read the window" still says that there is nothing to read.

**Minus, plus and 1x** get the zoom as their description, so a press says the new zoom.

**AccessKit** is switched on by us while speech is on, and never off: a screen reader may be using it.

## Consequences

- With speech off nothing is published and the tree is not asked for, so the toolbar and the magnifier behave as before. Once speech has been on, the tree is made with every frame until the program ends; it adds no frames.
- A number typed in a box is said as it grows, whatever typing echo is set to. No field on the toolbar holds a secret. A new one that does must say so to the tree, and its value is then left out.
- Text that is not a control, such as the note under "Redraw text", is not said. Every hotkey is, in the list.
- The mouse pointer resting on the toolbar still says nothing: mouse echo asks Windows what is there.
- With Narrator and speech both on, both speak, as in every other program.
- A few more frames are drawn after each change while speech is on.

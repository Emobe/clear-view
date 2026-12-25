# 0035: The first read press in a new browser window

Status: Accepted; superseded in part by 0050
Date: 2026-12-22
Item: 12.6
Supersedes: in part 0028 (the Element rule "Anything else is `Nothing`", for a browser page that is not ready yet). 0029's start of a step session follows it. Everything else there stands.

## Context

In 12.2a, 11 of 12 first presses in a new Brave or Edge window found a focused Pane (`BraveContentsContainerView`, `View`) and no Document. The next press, 0.6 to 3 s later, worked every time (docs/prototypes/reading.md, point 2). ADR 0028 says "Nothing to read here" there. How soon it would have worked was not measured.

**Why** (Chromium `main`, read 2026-12-22; Brave's and Edge's own source was not read)
- Accessibility is [off by default and enabled on demand](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/docs/accessibility/overview.md). Native UI Automation is [on by default from Chrome 138](https://developer.chrome.com/blog/windows-uia-support-update).
- The first requests turn on only `kNativeAPIs`, with which "[the contents of web pages will not be accessible](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/ui/accessibility/ax_mode.h)". Asking a *web* node for its control type, name or `IsPassword` turns on web contents; asking it for a Text pattern adds the inline text boxes that lines and words need ([ax_platform_node_win.cc](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/ui/accessibility/platform/ax_platform_node_win.cc), `NotifyAPIObserverFor...`).
- The mode is [set for the whole browser process](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/content/browser/accessibility/browser_accessibility_state_impl.cc). The probe used a new profile each time, so each window was probably a new process: a second window of a running browser may not have the problem.
- **Unverified:** the exact order of steps between the Pane and the Document, and the build time. No figure was found in Chromium's docs.

**Our own threads.** The probe ran without clear-view. In the app, the caret thread is always on and, on every foreground or focus event, asks for the focused element and its Text pattern when MSAA gives no caret; with speech on, the focus thread also reads the focused control. These are the same requests as a first press, so the app probably wakes the browser before the user presses anything. That leaves a press made soon after the window opens. **Not measured with the app running.**

**Code.** `Reader::find` gives `Holder`, `Nothing` or `Password`; the thread waits in `thread::park` and an `unpark` wakes it at once.

## Options

1. **Bounded retry on the reader thread.** One press works, after up to 2 s. Costs a waiting state and a rule for when to wait. Each try is one `find`, 15 to 46 ms on a Pane. Easy to remove.
2. **Wake the page when a browser comes to the front.** A new job for a thread, on every switch to a browser. The caret thread already does nearly this, and it doesn't help a press made at once.
3. **Say "Page not ready, press again".** Smallest change: one note. The user has to repeat the key and guess when.
4. **Search down for a Document** from the window. One big search in the browser, which finds nothing while the tree doesn't exist. Later it can find a background tab's or side panel's page, and it would read the page when the focus is on a toolbar button. That changes ADR 0028's "focused element" rule.

None breaks an Invariant or PRODUCT.md. No saved data in any of them.

## Decision

Recommendation: **option 1.**

### When it waits
`find` gives a new `Found::NotReady` when the foreground window's class is `Chrome_WidgetWin_1` **and** one of:
- the walk found no Edit or Document, the focused element's own control type is Pane, and its `IsPassword` is false;
- the Document found has an empty `DocumentRange` (`CompareEndpoints` of its start and end is 0). An empty Edit is never "not ready".

The order inside `find` is: `Password`, `NotReady`, `Holder`, `Nothing`. Everything else answers at once as today: Explorer's file list, Terminal, a browser button or menu, Firefox. Other Chromium programs (Discord, VS Code) share the class and wait too; they start the same way.

### The wait
- `READ_RETRY_EVERY` = 100 ms, from the end of one try to the next. `READ_RETRY_FOR` = 2000 ms from the key press. No new try starts after that.
- `ReaderThread.waiting: Option<Waiting>` with `Waiting { want: Toggle | Steps(Vec<ReadStep>), at, window, next, tries }`. The session is idle while it is set: a resume or a step from an old place that meets `NotReady` first ends the session and drops the old document, then waits as a new start.
- The main loop doesn't change shape. At `Step::Wait` with `waiting` set: `thread::park_timeout` until `next`, else run one try. Never `sleep`. A wake before `next` only handles the messages.
- One try: compare the foreground window with `window`, then run the whole of `find` again. `Holder`: go on with `start_in`, or the step code, as an opening. `NotReady`: set `next`, or give up. Any other answer ends the wait and is said as today.

### What ends it

| Event | What happens |
|---|---|
| Silence (Ctrl, the panel's Stop) | cancelled, nothing said |
| R again | cancelled, then a fresh start with its own 2 s (its Ctrl has already cancelled the first) |
| A step key | cancelled, then its own opening step. Steps from before are not added: the first only opens |
| Another foreground window, ours included | cancelled, nothing said |
| Speech off, shutdown | cancelled; shutdown returns at once |
| 2 s passed | "Nothing to read here" (`ReadNote::Nothing`) |
| `find` times out | "Program not responding" |

Nothing is said while it waits: a spoken note would delay the first sentence, which queues behind it.

`at` stays the original key press for the sentences, steps and notes. The late-event rule (ADR 0013) needs no change: a silence after the press cancels the wait here, and the queue would refuse the text too.

### Password rule (Invariant 9)
Every try starts from the focused element again and runs `path_allowed` before the pattern is asked for anything, the empty-range check included. Nothing is kept between tries. `Password`, also from a "can't tell", ends the wait with "Password field". The range guard is unchanged.

### Log
`CV_READ_LOG=1`: `[read] not ready (pane)` or `(empty document)` once, then one of `[read] ready after N tries, M ms`, `[read] gave up after N tries, M ms`, `[read] wait cancelled: silence | key | window | speech off`. No name, no text.

### Tests
Pure functions in reading/map.rs: `not_ready(class, focused_kind, focused_password, found)` and `wait_step(now, pressed, next) -> Try | Sleep(Duration) | GiveUp`.
- `a_pane_in_a_browser_is_not_ready`, `a_pane_elsewhere_is_nothing`, `a_button_in_a_browser_is_nothing`
- `a_pane_that_may_be_a_password_field_does_not_wait`
- `an_empty_document_waits_and_an_empty_edit_does_not`
- `waits_100_ms_between_tries`, `gives_up_2_s_after_the_press`, `an_early_wake_does_not_try`
- `wait_lines_have_only_numbers_and_reasons`

### Roadmap
**12.6a** Reading and stepping wait up to 2 s for a browser page that is not ready (cv-platform-win `reading/`). First check, with today's build and clear-view running with speech on: 10 new browser processes each in Brave and Edge (temporary profile), R pressed as soon as the page shows. If no press says "Nothing to read here", don't build it: record that and close the sub-item. Verify: the same 20 presses; a step key first; Ctrl, R and Alt+Tab during the wait; a page with a password field focused; Explorer's file list and Terminal answer at once; speech off; `--no-default-features`.

## Consequences
- Easier: one press is enough in a new browser window, and the wait blocks nothing.
- Harder: the reader thread gains a timed wait, its first.
- A blank page, or a focused Pane with nothing to read, takes 2 s to say so.
- When the page's tree appears, the browser may also send a focus event. If the focus thread then announces the page, that announcement pauses the reading that just started (ADR 0028). Not measured; Verify covers it. If it happens, this ADR has to be raised again.
- Where reading then starts on a scrolled page is ADR 0036's.
- Revisit the 2 s once 12.6a's log gives real times.

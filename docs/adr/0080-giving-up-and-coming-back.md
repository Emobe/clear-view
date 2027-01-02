# 0080: When there is no picture, the magnifier steps aside, says why and comes back

Status: Accepted (auto: /flow:yolo, 2027-01-02)
Date: 2027-01-02
Item: 21.1, 21.2 (Phase 21, M13)
Supersedes: none (extends 0004's seams and 0009's capture loop)

## Context

**What the code does today** (read, not seen happening):

- The capture loop only prints an error and tries again every 250 ms. The overlay stays up with the last picture, or a black one, and the system cursor stays hidden.
- After a switch to a monitor that can't be captured the view is black for as long as it lasts.
- A failed draw leads to `resize` on every tick, 60 times a second, with a log line each time.
- `WgpuState::init` panics when there is no surface, adapter or device. wgpu's own handler for errors nobody catches also panics. Either ends the render thread: the desktop comes back, but the toolbar still says On and nothing says why.
- On a monitor turned to portrait the copy has the wrong size, so it fails in silence and the picture is black.

**What Windows says.**

- [`AcquireNextFrame`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutputduplication-acquirenextframe) returns `DXGI_ERROR_WAIT_TIMEOUT` when nothing changed. That is a still screen, not a failure. `DXGI_ERROR_ACCESS_LOST` is normal at a desktop switch or a mode change.
- [`DuplicateOutput`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutput1-duplicateoutput) gives `E_ACCESSDENIED` on the secure desktop (lock screen, admin prompt).
- [`GetUserObjectInformationW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getuserobjectinformationw) with `UOI_IO` says whether a desktop is the one that gets the user's input.
- [`GUID_SESSION_DISPLAY_STATUS`](https://learn.microsoft.com/en-us/windows/win32/power/power-setting-guids) says whether the session's display is on. Microsoft tells interactive programs to use this one.

**What wgpu 30.0.1 says** (its source). `Device::set_device_lost_callback` is called at once when a call finds the device lost; that loss does not go to the error handler. `on_uncaptured_error` takes the place of the handler that panics. `CurrentSurfaceTexture`: `Timeout` and `Occluded` mean skip this frame, `Outdated` means configure again, `Lost` means make the surface again. Making the pipeline takes about 2 s (ADR 0059).

**What goes wrong elsewhere** (docs/research/07-what-users-hate.md): black screens with no way out, and NVDA's magnifier turning itself off and on three times, which a developer called a seizure risk.

## Options

For who decides:

1. **The render thread, with a pure rule in cv-core.** It already knows whether the magnifier is on, which monitor it shows and when it last drew. Small; tested with the fake host and renderer.
2. **A watchdog thread.** It would also notice a stuck render thread, but it needs to hide a window another thread owns, and it can be wrong by itself.
3. **Switch the magnifier off.** Simple, but it does not come back, and the user has to find out that it can be switched on again.

For a lost graphics device:

1. **Rebuild all of the drawing side on the render thread.** The thread stands still for about 2 s while the pipeline is made, with the overlay hidden.
2. **Rebuild on another thread.** No standstill, but a second thread that shares the window's surface.
3. **End the program and start it again.** Loses speech, and needs a second process.

## Decision

Option 1 for both.

**When the picture counts as good.** The newest frame is of the monitor being magnified and has its size, and capture is not failing. Capture is failing from the first error until the next frame, or until it has waited for a second without an error. A timeout alone never makes it fail. A captured texture that does not have the size of our copy is an error, so a portrait monitor fails openly instead of showing black.

**When the magnifier steps aside** (`cv_core::picture::PictureWatch`, pure, with the time passed in):

- capture has been failing for 2 s;
- there has been no good picture for 3 s since the magnifier was switched on or went to another monitor;
- the graphics device is lost: at once, because nothing can be drawn.

Then the overlay gets `Layout::Hidden`, which also hides the pan window and shows the system cursor. `enabled` does not change: the hotkey still switches off and on, and the magnifier comes back by itself.

**Switching on waits for the picture.** The overlay is never shown before the first good picture. Until now it came up black and filled in later. In normal use the picture is already there, so nothing changes. A switch to another monitor does not hide the overlay: that would flash.

**When it comes back.** At the next good picture, and not sooner than 1 s after it stepped aside, so that it can't blink.

**A lost graphics device.** All of the drawing side is dropped and made again, after a pause of 1 s, 2 s and 4 s, at most three times within five minutes. A rebuild that works and is lost again counts too. After the third, the magnifier stays away until the user switches it off and on, which starts the count again. Lost means: wgpu's callback, any error nobody caught, a `Lost` surface, or 2 s of draws that all failed. After a failed draw the surface is configured again at most four times a second. `Timeout` is a failed draw too, because the picture stands still, but nothing is configured again for it. `Occluded` is none: nobody can see the window. Each rebuild ends with one draw while the overlay is still hidden, so a device that is lost again at once is never shown.

**Quiet when nobody can see it.** While another desktop has the input (lock screen, admin prompt) or the display is off, no clock runs, nothing is rebuilt and nothing is said. The clocks start anew when our desktop is back. They also start anew after a gap of more than a second between two ticks, which is how sleep looks from inside. The question is a new method of `OverlayHost`, asked only while something is wrong.

**What is said.** Each time the picture goes, and when it is back, by a callback from the render thread to app, as the hotkey thread reports its failures. Not a `CoreEvent`: no other thread needs it. app speaks it and the toolbar shows a line on both tabs while it lasts:

| Case | Spoken | On the toolbar |
|---|---|---|
| No picture | "No picture of the screen. The magnifier will be back when there is one." | "No picture of the screen from Windows. The magnifier will be back when there is one." |
| Device lost | "The graphics card stopped. Starting the magnifier again." | the same |
| Three rebuilds used | "The graphics card does not work. Switch the magnifier off and on to try again." | the same |
| The render thread ended | "The magnifier has stopped. Exit Clearview and start it again." | the same |
| Back | "The magnifier is back." | nothing |

It is spoken as `Kind::Launch`, which now means "what Clearview says about itself": focus speech waits behind it, because a window often opens at the same moment (ADR 0042). With speech off only the toolbar shows it. The toolbar is not brought to the front: that would take the keyboard from what the user is typing in. Switched off by the user, the line goes and nothing is said.

**To try it** (dev switches, seconds from the start of the program): `CV_FAIL_CAPTURE=10,8` makes capture fail from second 10 for 8 s, without the second number for good. `CV_FAIL_GRAPHICS=10` loses the graphics device at second 10; `CV_FAIL_GRAPHICS=10,3` also loses the next two that are made.

**Seams.** `CaptureSource` is unchanged. `OverlayHost` gains one method. `Renderer` gains `lost` and `rebuild`. cv-magnifier still has no `windows` dependency.

## Consequences

- No failure we know of leaves a black or frozen picture for more than about 3 s, and each one is said.
- The render thread stands still for about 2 s during a rebuild. A close in that time falls back to showing the cursor from the closing thread, as for any stuck thread.
- A black window of a protected program can't be told from a black screen. It is shown as it is.
- A portrait monitor is still not magnified; now it says so. Turning the picture is not planned (docs/research/08 section 1c).
- A second capture method, for machines where this one never works, stays a later step (section 1e).
- A test makes a real device lose itself twice and come back, in windows on a hidden desktop (`a_real_device_is_lost_and_made_again`, ignored by `cargo test`). Not checked here: a real driver reset, sleep and wake. 21.7 does that.
- Revisit the 2 s, 3 s and 1 s after the tester's week.

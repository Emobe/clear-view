//! Redrawn text on Windows (roadmap Phase 14, ADR 0061 to 0069): the text thread, which reads the text
//! in and around the magnified view through UI Automation, checks it against the picture and hands the
//! render thread what matches, drawn from its font.
//!
//! - It sleeps (`thread::park`) until the render thread writes a view into the `TextShare`, which it
//!   does only while `AppState::redraw_wanted()`. Until the first one there is no UI Automation object
//!   at all. While there is a view it looks every 30 ms: at the view and at the captured frame. When
//!   the view goes, it lets go of the scene and of everything it read, and sleeps again.
//! - MTA COM; it owns no window, hooks nothing and adds no UI Automation event handlers. It has its own
//!   `CUIAutomation8` with the caret thread's 500 ms timeouts, so a hung browser delays only redrawn
//!   text. No COM object leaves the thread.
//! - What happens on a look is work.rs; the calls are read.rs and range.rs, where the text is fetched
//!   and password fields are kept out; what one text element gives is rows.rs; the drawing is draw.rs.
//! - `CV_TEXT_LOG=1` gives one `[text]` line per read: why, counts, ms. Never text or a font's name.
//! - It changes nothing system-wide.

mod draw;
mod range;
mod read;
mod rows;
mod work;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use cv_core::{FrameState, screen_text::TextShare};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use crate::caret::create_uia;
use read::Reader;
use work::{Shared, Worker};

pub use draw::{NotDrawn, Placed, TextDrawer};

/// How long `shutdown` waits for the thread. A call blocked in a hung program can take up to about
/// twice the UI Automation timeout; after this the thread is left to end with the process.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

/// Handle to the text thread started by [`spawn_text_source`].
pub struct TextHandle {
    thread: JoinHandle<()>,
    stop: Arc<AtomicBool>,
}

impl TextHandle {
    /// Asks the thread to exit, then waits up to `SHUTDOWN_WAIT` for it. A read that is running ends
    /// after the call it is in.
    pub fn shutdown(self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.thread().unpark();
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while !self.thread.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if self.thread.is_finished() {
            let _ = self.thread.join();
        } else {
            eprintln!("[text] thread did not stop in time; it ends with the process");
        }
    }
}

/// Starts the text thread. `share` is what the render thread has too; `frames` holds the capture
/// thread's newest frame.
pub fn spawn_text_source(share: Arc<TextShare>, frames: FrameState) -> TextHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Shared { share, frames, stop: stop.clone() };
    TextHandle { thread: thread::spawn(move || run(shared)), stop }
}

fn run(shared: Shared) {
    let (share, stop) = (shared.share.clone(), shared.stop.clone());
    let stopped = || stop.load(Ordering::Relaxed);
    // Before the first look, so that no view is missed.
    share.wake_me();
    while share.view().is_none() {
        if stopped() {
            return;
        }
        thread::park();
    }

    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    if let Err(e) = &com {
        eprintln!("[text] CoInitializeEx failed: {e}; uia may not answer");
    }
    let tools = create_uia("text", "text is not redrawn").and_then(|uia| {
        let made = Reader::new(uia).and_then(|reader| Ok((reader, TextDrawer::new()?)));
        made.map_err(|e| eprintln!("[text] could not start: {e}; text is not redrawn")).ok()
    });
    if let Some((reader, drawer)) = tools {
        let log = std::env::var("CV_TEXT_LOG").is_ok_and(|v| v == "1");
        let mut worker = Worker::new(reader, drawer, Instant::now, shared, log);
        while !stopped() {
            match worker.tick() {
                Some(wait) => thread::park_timeout(wait),
                None => thread::park(),
            }
        }
        share.set_scene(None);
    }
    // Every COM object is gone by now: the worker held them.
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

// No console window in a release build (ADR 0082); the log goes to a file. A debug build keeps it.
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod app;
mod settings;
mod toolbar;
mod window;

use std::sync::{Arc, Mutex, OnceLock, atomic::{AtomicBool, Ordering}};

use cv_core::Action;

// The platform backend (ADR 0004). One per target; only Windows exists before v1.
#[cfg(windows)]
use cv_platform_win as platform;
#[cfg(not(windows))]
compile_error!("clear-view has a platform backend for Windows only");

/// Stops the render thread when dropped, so a panic in `main` still shows the system cursor and
/// removes the overlay window.
struct OverlayGuard(Option<platform::OverlayHandle>);

impl OverlayGuard {
    fn shutdown(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.shutdown();
        }
    }
}

impl Drop for OverlayGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Stops the caret thread when dropped, so a panic in `main` still unhooks it.
struct CaretGuard(Option<platform::CaretHandle>);

impl CaretGuard {
    fn shutdown(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.shutdown();
        }
    }
}

impl Drop for CaretGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Stops the text thread when dropped, so a panic in `main` still ends it.
struct TextGuard(Option<platform::TextHandle>);

impl TextGuard {
    fn shutdown(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.shutdown();
        }
    }
}

impl Drop for TextGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Stops the focus thread when dropped, so a panic in `main` still unhooks it. Only with `tts`.
#[cfg(feature = "tts")]
struct FocusGuard(Option<platform::FocusHandle>);

#[cfg(feature = "tts")]
impl FocusGuard {
    fn shutdown(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.shutdown();
        }
    }
}

#[cfg(feature = "tts")]
impl Drop for FocusGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Stops the hover thread when dropped, so a panic in `main` still ends it. Only with `tts`.
#[cfg(feature = "tts")]
struct HoverGuard(Option<platform::HoverHandle>);

#[cfg(feature = "tts")]
impl HoverGuard {
    fn shutdown(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.shutdown();
        }
    }
}

#[cfg(feature = "tts")]
impl Drop for HoverGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Stops the reader thread when dropped, so a panic in `main` still ends it. Only with `tts`.
#[cfg(feature = "tts")]
struct ReaderGuard(Option<platform::ReaderHandle>);

#[cfg(feature = "tts")]
impl ReaderGuard {
    fn shutdown(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.shutdown();
        }
    }
}

#[cfg(feature = "tts")]
impl Drop for ReaderGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Where the log is, for those who look for it. Menu > About says so too.
const LOG_DIR: &str = "clear-view";

/// Log lines go to a file when they would go nowhere else (ADR 0082). A release build leaves out what a
/// panic says, unless it is a fixed text: a bad index into a string prints that string, which may be
/// what is being read or typed.
fn start_log() {
    if let Some(dir) = dirs::data_local_dir() {
        let about = format!("{} {} {}", toolbar::TITLE, env!("CARGO_PKG_VERSION"), env!("CV_BUILD"));
        platform::log_to(&dir.join(LOG_DIR), about.trim_end());
    }
    if !cfg!(debug_assertions) {
        std::panic::set_hook(Box::new(|info| {
            let thread = std::thread::current();
            let said = info.payload().downcast_ref::<&'static str>().unwrap_or(&"no fixed text");
            let at = info.location().map(ToString::to_string).unwrap_or_default();
            eprintln!("[panic] thread {} at {at}: {said}", thread.name().unwrap_or("without a name"));
        }));
    }
}

/// What the return hotkey and a second start do (ADR 0074, 0082). The handle is copied out first, so no
/// lock is held during the call. No window yet, or no longer: nothing happens.
fn show_toolbar(panel: &app::Panel, wake: impl Fn()) {
    let window = *panel.window.lock().unwrap();
    if let Some(window) = window {
        platform::bring_to_front(window);
        panel.called.store(true, Ordering::Relaxed);
        wake();
    }
}

fn main() -> eframe::Result {
    // Before any window or thread: everything below works in physical pixels.
    platform::set_dpi_awareness();

    // One running copy (ADR 0082). Before the log file, which belongs to the copy that runs.
    let started = platform::claim();
    match &started {
        platform::Start::First(_) | platform::Start::Unknown(_) => {}
        platform::Start::Shown => return Ok(()),
        platform::Start::NoAnswer => {
            platform::message(toolbar::TITLE, cv_core::wording::not_answering());
            return Ok(());
        }
    }
    start_log();
    if let platform::Start::Unknown(why) = &started {
        eprintln!("[system] no way to tell whether Clearview runs already: {why}");
    }

    // Windows build and multiplane overlay support, for the docked overlay (ADR 0007).
    platform::log_system_info();

    // Load before any thread starts so the TTS thread's initial volume and rate come from the file.
    let loaded = settings::load();
    // Speech is on at this start: one line says that Clearview runs, once (ADR 0039, 0043). It holds
    // whether defaults were used for everything, which picks the line. Only with `tts`.
    let launch_line = (cfg!(feature = "tts") && loaded.state.tts_enabled).then_some(loaded.fresh);
    let shared = cv_core::shared_from(loaded.state);
    // The frames, the monitor the render thread wants them of, and whether capture fails.
    let link = cv_magnifier::CaptureLink::default();

    // Enumerate monitors once at startup.
    let outputs = platform::enumerate_outputs();

    // Capture thread: the backend's source → CPU frames → link.frames. Left running; the source is
    // created on that thread.
    let _capture = cv_magnifier::spawn_capture(platform::Capturer::new_for_output, link.clone());

    // Core events (ADR 0008). The caret thread publishes caret moves here and logs `[caret]`
    // lines; the render thread subscribes for the tracking policy.
    let events = Arc::new(cv_core::EventHub::new());

    // Speech thread (ADR 0013), only with `tts`. It makes the engines when speech is turned on
    // and does nothing while it is off.
    // The panel does not poll, so the thread wakes it when the voice list or state changes.
    let repaint: app::RepaintSlot = Arc::new(OnceLock::new());
    #[cfg(feature = "tts")]
    let speech = {
        let repaint = repaint.clone();
        cv_tts::spawn_speech(shared.clone(), events.clone(), move || {
            if let Some(ctx) = repaint.get() {
                ctx.request_repaint();
            }
        })
    };
    // The speech thread reads the settings before it handles a request, on its first pass too, so
    // this finds the engines made. With no usable voice nothing is said (ADR 0039). `Kind::Launch`:
    // the focus reading of the window in front at launch waits behind the line (ADR 0042).
    #[cfg(feature = "tts")]
    if let Some(fresh) = launch_line {
        if fresh {
            eprintln!("[settings] first launch: speech is on");
        }
        speech.say(cv_core::Utterance::new(cv_core::Kind::Launch, cv_core::wording::launch_spoken(fresh)));
    }
    #[cfg(not(feature = "tts"))]
    let _ = launch_line;

    // What the render thread and the text thread hand each other (ADR 0067): the view one way, the
    // text to draw the other.
    let text_share: Arc<cv_core::screen_text::TextShare> = Arc::default();

    // Why the magnifier is away, when it is (ADR 0080): said on the render thread, which then wakes
    // the panel.
    let panel: app::PanelSlot = Arc::default();
    let tell = {
        let (panel, repaint) = (panel.clone(), repaint.clone());
        #[cfg(feature = "tts")]
        let speech = speech.clone();
        move |news| {
            use cv_core::picture::News;
            *panel.trouble.lock().unwrap() = match news {
                News::Gone(why) => Some(why),
                News::Back | News::Off => None,
            };
            if let Some(ctx) = repaint.get() {
                ctx.request_repaint();
            }
            // `Kind::Launch`: another window often comes to the front at the same moment, and its
            // reading waits behind the line.
            #[cfg(feature = "tts")]
            if let Some(line) = cv_core::wording::picture_spoken(news) {
                speech.say(cv_core::Utterance::new(cv_core::Kind::Launch, line));
            }
        }
    };

    // Renderer thread: overlay window, reads the frames + app state and drains its core events.
    // The guard stops it and restores the machine on return or panic; Ctrl+C and closing the
    // console are handled inside the backend.
    let mut overlay = OverlayGuard(Some(platform::spawn_overlay(
        link.clone(),
        shared.clone(),
        outputs,
        events.subscribe(),
        text_share.clone(),
        Arc::new(tell),
    )));

    let mut caret = CaretGuard(Some(platform::spawn_caret_source(events.clone())));

    // Text thread (redrawn text, ADR 0061, 0067). It sleeps until the render thread writes a view,
    // which it does only while the magnifier and `redraw_text` are on, from 2x.
    let mut text = TextGuard(Some(platform::spawn_text_source(text_share, link.frames)));

    // Focus thread (ADR 0015), only with `tts`. It takes WinEvents but reads nothing while speech
    // is off; the speech on/off hotkey and the panel wake it.
    #[cfg(feature = "tts")]
    let mut focus = FocusGuard(Some(platform::spawn_focus_source(events.clone(), shared.clone())));
    #[cfg(feature = "tts")]
    let focus_waker = focus.0.as_ref().map(|h| h.waker()).expect("the focus thread was just spawned");
    // Hover thread (mouse echo, ADR 0022), only with `tts`. It sleeps until mouse echo is on; the
    // speech and mouse echo hotkeys and the panel wake it.
    #[cfg(feature = "tts")]
    let mut hover = HoverGuard(Some(platform::spawn_hover_source(events.clone(), shared.clone())));
    #[cfg(feature = "tts")]
    let hover_waker = hover.0.as_ref().map(|h| h.waker()).expect("the hover thread was just spawned");
    // Reader thread (reading a document, ADR 0028), only with `tts`. It sleeps until the read key
    // is pressed; each silence goes to it before speech.
    #[cfg(feature = "tts")]
    let mut reader = ReaderGuard(Some(platform::spawn_reader(events.clone(), shared.clone())));
    #[cfg(feature = "tts")]
    let reader_waker = reader.0.as_ref().map(|h| h.waker()).expect("the reader thread was just spawned");
    // Typing echo and caret speech (ADR 0020, 0021): which keys the hotkey thread forwards, and
    // whether it translates them. Nothing without `tts`.
    let key_flags = Arc::new(if cfg!(feature = "tts") {
        app::KeyFlags::new(&shared.read())
    } else {
        app::KeyFlags::default()
    });

    // Hotkey thread: Ctrl+Alt+Shift+Z toggles enabled (shows/hides overlay), +Up and +Down zoom, +C
    // brings the panel back.
    // The panel does not poll, so the thread wakes it after a change or a failed registration.
    let hotkey_failures: app::HotkeyFailures = Arc::new(Mutex::new(Vec::new()));
    {
        let wake = {
            let repaint = repaint.clone();
            move || {
                if let Some(ctx) = repaint.get() {
                    ctx.request_repaint();
                }
            }
        };
        let failures = hotkey_failures.clone();
        let wake_failures = wake.clone();
        let state = shared.clone();
        let panel = panel.clone();
        #[cfg(feature = "tts")]
        let speech = speech.clone();
        #[cfg(feature = "tts")]
        let reader_waker = reader_waker.clone();
        let wanted = key_flags.clone();
        #[cfg(feature = "tts")]
        let flags = key_flags.clone();
        platform::spawn_hotkey_thread(
            // Speech keys (silence on a lone Ctrl, speech on/off, typing echo) only with `tts`
            // (ADR 0014, 0020).
            cfg!(feature = "tts"),
            move || wanted.get(),
            // The focus thread runs each stroke through the password gate (ADR 0020).
            move |_stroke| {
                #[cfg(feature = "tts")]
                focus_waker.typed(_stroke);
            },
            // After the push, so a panel that was already drawn repaints with the failures.
            move |lines| {
                failures.lock().unwrap().extend(lines);
                wake_failures();
            },
            move |action| {
                match action {
                    // Changes no state (ADR 0074).
                    Action::ShowToolbar => {
                        eprintln!("[keys] show toolbar");
                        show_toolbar(&panel, &wake);
                        return;
                    }
                    Action::Silence => {
                        eprintln!("[keys] silence");
                        #[cfg(feature = "tts")]
                        {
                            // The reader first, so a press of the read key can tell its own Ctrl
                            // from an earlier silence (ADR 0028).
                            reader_waker.command(platform::ReaderCommand::Silence, std::time::Instant::now());
                            speech.silence();
                        }
                        return;
                    }
                    // Start, pause or resume reading the document (ADR 0028): the reader thread
                    // decides which.
                    Action::ReadToggle => {
                        eprintln!("[keys] read document");
                        #[cfg(feature = "tts")]
                        reader_waker.command(platform::ReaderCommand::Toggle, std::time::Instant::now());
                        return;
                    }
                    // Speak the next or previous unit of the document (ADR 0029).
                    Action::ReadNext | Action::ReadPrevious => {
                        eprintln!("[keys] {}", if action == Action::ReadNext { "read next" } else { "read previous" });
                        #[cfg(feature = "tts")]
                        {
                            use cv_core::reading::ReadStep;
                            let step = if action == Action::ReadNext { ReadStep::Next } else { ReadStep::Previous };
                            reader_waker.command(platform::ReaderCommand::Step(step), std::time::Instant::now());
                        }
                        return;
                    }
                    Action::ToggleSpeech => eprintln!("[keys] speech on/off"),
                    // The reading commands (roadmap 9.8a) change no state: the speech thread
                    // answers from the last focus event.
                    // The window read (roadmap 9.8b2) asks the focus thread, which answers with a
                    // core event the speech thread speaks.
                    Action::ReadWindow => {
                        eprintln!("[keys] read window");
                        #[cfg(feature = "tts")]
                        focus_waker.read_window();
                        return;
                    }
                    Action::ReadTitle | Action::RepeatFocus => {
                        let what = if action == Action::ReadTitle { "read title" } else { "repeat focus" };
                        eprintln!("[keys] {what}");
                        #[cfg(feature = "tts")]
                        if let Some(command) = action.read_command() {
                            speech.read(command);
                        }
                        return;
                    }
                    _ => {}
                }
                state.write().apply(action);
                #[cfg(feature = "tts")]
                if matches!(action, Action::ToggleSpeech | Action::CycleTypingEcho | Action::CycleMouseEcho) {
                    flags.update(&state.read());
                    // After the state change, so the threads see the new value.
                    speech.wake();
                    focus_waker.wake();
                    hover_waker.wake();
                    reader_waker.wake();
                }
                // Typing echo cycle (roadmap 10.3): say the new mode. The speech thread drops it
                // while speech is off; the panel shows it either way.
                #[cfg(feature = "tts")]
                if action == Action::CycleTypingEcho {
                    let mode = state.read().tts_typing_echo;
                    eprintln!("[keys] typing echo {}", mode.label());
                    speech.say(cv_core::Utterance::new(
                        cv_core::Kind::Command,
                        cv_core::wording::typing_echo_mode_spoken(mode),
                    ));
                }
                // Mouse echo cycle (ADR 0022): the same, for the mouse echo mode.
                #[cfg(feature = "tts")]
                if action == Action::CycleMouseEcho {
                    let mode = state.read().tts_mouse_echo;
                    eprintln!("[keys] mouse echo {}", mode.label());
                    speech.say(cv_core::Utterance::new(
                        cv_core::Kind::Command,
                        cv_core::wording::mouse_echo_mode_spoken(mode),
                    ));
                }
                // Reading step cycle (ADR 0029): the same, for what the step keys move by. The reader
                // thread reads the setting at each step.
                #[cfg(feature = "tts")]
                if action == Action::CycleReadUnit {
                    let unit = state.read().tts_read_unit;
                    eprintln!("[keys] step by {}", unit.label());
                    speech.say(cv_core::Utterance::new(
                        cv_core::Kind::Command,
                        cv_core::wording::read_unit_spoken(unit),
                    ));
                }
                wake();
            },
        );
    }

    // Clearview started once more brings up the toolbar (ADR 0082). While it closes it does not answer,
    // so that the other start takes its place.
    if let platform::Start::First(copy) = started {
        let (panel, repaint) = (panel.clone(), repaint.clone());
        copy.answer(move || {
            let hung = panel.window.lock().unwrap().is_some_and(platform::is_hung);
            if hung || panel.closing.load(Ordering::SeqCst) {
                return false;
            }
            eprintln!("[system] started again: show toolbar");
            show_toolbar(&panel, || {
                if let Some(ctx) = repaint.get() {
                    ctx.request_repaint();
                }
            });
            true
        });
    }

    // Settings saver thread: writes settings.json when AppState changes
    let settings_shutdown = Arc::new(AtomicBool::new(false));
    let settings_handle = settings::spawn_saver(shared.clone(), loaded.unknown, settings_shutdown.clone());

    // The toolbar on the main thread (ADR 0073).
    let state_for_egui = shared.clone();
    let panel_for_egui = panel.clone();
    let events_for_egui = events.clone();
    // The window is made before the toolbar can set its zoom factor (`ClearViewApp::new`).
    let scale = shared.read().toolbar_size.scale();
    #[cfg(feature = "tts")]
    let speech_for_panel = speech.clone();
    let result = eframe::run_native(
        toolbar::TITLE,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                // Its size follows what it shows (`ClearViewApp::fit_window`).
                .with_inner_size([toolbar::look::WIDTH * scale, 240.0 * scale])
                .with_min_inner_size(toolbar::look::MIN_SIZE * scale)
                .with_always_on_top(),
            ..Default::default()
        },
        Box::new(|cc| {
            Ok(Box::new(app::ClearViewApp::new(
                cc,
                state_for_egui,
                repaint,
                panel_for_egui,
                events_for_egui,
                hotkey_failures,
                #[cfg(feature = "tts")]
                app::SpeechParts { speech: speech_for_panel, focus: focus_waker, hover: hover_waker, reader: reader_waker, key_flags },
            )))
        }),
    );

    panel.closing.store(true, Ordering::SeqCst);
    // winit only posts the window's destruction, so it can still be there while the threads stop.
    *panel.window.lock().unwrap() = None;

    // Before the other threads stop, so the system cursor is back first.
    overlay.shutdown();
    caret.shutdown();
    // After the caret thread and before the speech side's (ADR 0061).
    text.shutdown();
    #[cfg(feature = "tts")]
    focus.shutdown();
    // After the focus thread and before speech (ADR 0022).
    #[cfg(feature = "tts")]
    hover.shutdown();
    // After the hover thread and before speech (ADR 0028).
    #[cfg(feature = "tts")]
    reader.shutdown();
    #[cfg(feature = "tts")]
    speech.shutdown();

    // The saver does a final write after it sees the flag, so the last change is not lost.
    settings_shutdown.store(true, Ordering::Relaxed);
    settings_handle.join().ok();

    result
}

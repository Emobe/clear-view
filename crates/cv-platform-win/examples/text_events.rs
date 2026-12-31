//! Runs the app's text thread (roadmap 14.4, ADR 0061 to 0069) on one window, without the magnifier.
//! A dev tool; not shipped.
//!
//! It stands in for the capture thread, with the window's own picture (`PrintWindow`), and for the
//! render thread, with a view at a place in the window. It uses no keys, pointer or focus, so it can
//! run with that window on a hidden desktop. It prints a line for each scene the thread hands over:
//! when, how many runs, how many in the view. Never text. `CV_TEXT_LOG=1` adds the thread's own
//! `[text]` line for each read.
//!
//! Run: `cargo run --release -p cv-platform-win --example text_events -- --title <part of a title>`.
//! `--pid` picks the window by its process, `--at 0.5,0.4` where the view's middle is in it, `--zoom`
//! (10), `--seconds` (8), `--move 300` moves the view that many pixels down halfway. `--picture <file>`
//! writes what the view would look like at the end, as a PPM: **it shows the page's text**.

#[cfg(windows)]
#[path = "common/window_picture.rs"]
mod window_picture;

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    probe::run();
}

#[cfg(windows)]
mod probe {
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering::Relaxed},
        },
        thread,
        time::{Duration, Instant},
    };

    use cv_core::{
        Frame, FrameState, OutputInfo, ScreenPoint, ScreenRect,
        screen_text::{TextScene, TextShare, TextView, same_pixels},
    };
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::HWND_TOPMOST};

    use crate::window_picture::{picture_of, place, window_of};

    /// The magnifier's window, for the size of the view.
    const SCREEN: (u32, u32) = (2560, 1440);

    struct Options {
        title: String,
        pid: Option<u32>,
        at: (f64, f64),
        zoom: f32,
        seconds: f64,
        move_by: i32,
        picture: Option<String>,
    }

    fn options() -> Options {
        let mut options =
            Options { title: String::new(), pid: None, at: (0.5, 0.4), zoom: 10.0, seconds: 8.0, move_by: 0, picture: None };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let value = args.next().unwrap_or_default();
            match arg.as_str() {
                "--title" => options.title = value,
                "--pid" => options.pid = value.parse().ok(),
                "--at" => {
                    if let Some((x, y)) = value.split_once(',') {
                        options.at = (x.parse().unwrap_or(0.5), y.parse().unwrap_or(0.4));
                    }
                }
                "--zoom" => options.zoom = value.parse().unwrap_or(10.0f32).max(2.0),
                "--seconds" => options.seconds = value.parse().unwrap_or(8.0),
                "--move" => options.move_by = value.parse().unwrap_or(0),
                "--picture" => options.picture = Some(value),
                other => eprintln!("[probe] unknown argument {other:?} ignored"),
            }
        }
        options
    }

    /// The window's picture as if it were a monitor's.
    fn frame_of(window: HWND) -> Option<(OutputInfo, Frame)> {
        let (ScreenRect { left, top, width, height }, data) = picture_of(window)?;
        Some((OutputInfo { idx: 0, left, top, width, height }, Frame { width, height, data, output: 0 }))
    }

    pub fn run() {
        let options = options();
        cv_platform_win::set_dpi_awareness();
        if options.title.is_empty() && options.pid.is_none() {
            eprintln!("[probe] --title <part of the window's title> or --pid is needed");
            return;
        }
        let Some(window) = window_of(&options.title, options.pid) else {
            println!("no such window on this desktop");
            return;
        };
        place(window, HWND_TOPMOST);
        thread::sleep(Duration::from_secs(1));
        let Some((output, first)) = frame_of(window) else {
            println!("no picture of the window");
            return;
        };

        let frames: FrameState = Arc::new(Mutex::new(Some(Arc::new(first))));
        let stop = Arc::new(AtomicBool::new(false));
        let capture = {
            let (frames, stop, handle, output) = (frames.clone(), stop.clone(), window.0 as isize, output.clone());
            thread::spawn(move || {
                let all = ScreenRect { left: output.left, top: output.top, width: output.width, height: output.height };
                while !stop.load(Relaxed) {
                    // Like Desktop Duplication: a new frame only when something changed.
                    if let Some((_, now)) = frame_of(HWND(handle as *mut _)).filter(|(place, _)| *place == output) {
                        let last = frames.lock().unwrap().clone();
                        if last.is_none_or(|last| !same_pixels(&last, &now, &output, &all)) {
                            *frames.lock().unwrap() = Some(Arc::new(now));
                        }
                    }
                    thread::sleep(Duration::from_millis(30));
                }
            })
        };

        let size = (SCREEN.0 as f32 / options.zoom, SCREEN.1 as f32 / options.zoom);
        let target = ScreenPoint {
            x: output.left + (f64::from(output.width) * options.at.0) as i32,
            y: output.top + (f64::from(output.height) * options.at.1) as i32,
        };
        let view_at = |target: ScreenPoint| TextView {
            epoch: 1,
            output: output.clone(),
            view: ScreenRect {
                left: target.x - (size.0 / 2.0) as i32,
                top: target.y - (size.1 / 2.0) as i32,
                width: size.0.ceil() as u32,
                height: size.1.ceil() as u32,
            },
            scale: options.zoom,
            target,
            caret: None,
        };
        let mut view = view_at(target);
        let share: Arc<TextShare> = Arc::default();
        let text = cv_platform_win::spawn_text_source(share.clone(), frames.clone());
        println!("view {} of window {}x{} at {}x", view.view, output.width, output.height, options.zoom);
        let started = Instant::now();
        share.set_view(Some(view.clone()));

        let end = Duration::from_secs_f64(options.seconds);
        let (mut last, mut moved) = (0, options.move_by == 0);
        while started.elapsed() < end {
            if !moved && started.elapsed() >= end / 2 {
                moved = true;
                view = view_at(ScreenPoint { y: target.y + options.move_by, ..target });
                println!("{:>6} ms: the view moves", started.elapsed().as_millis());
                share.set_view(Some(view.clone()));
            }
            if let Some(scene) = share.scene().filter(|s| s.id != last) {
                last = scene.id;
                let seen = scene.runs.iter().filter(|r| r.rect.intersects(&view.view)).count();
                println!(
                    "{:>6} ms: scene {}: {} runs, {seen} in the view, {} masks",
                    started.elapsed().as_millis(),
                    scene.id,
                    scene.runs.len(),
                    scene.masks.len()
                );
            }
            thread::sleep(Duration::from_millis(5));
        }

        if let Some(file) = &options.picture {
            let frame = frames.lock().unwrap().clone().expect("there was a first one");
            let ppm = drawn(&view, &output, &frame, share.scene().as_deref());
            if let Err(e) = std::fs::write(file, ppm) {
                eprintln!("[probe] could not write the picture: {e}");
            }
        }
        share.set_view(None);
        thread::sleep(Duration::from_millis(200));
        println!("after the view went: {}", if share.scene().is_none() { "no scene" } else { "A SCENE IS LEFT" });
        let stopping = Instant::now();
        text.shutdown();
        println!("the thread stopped in {} ms", stopping.elapsed().as_millis());
        stop.store(true, Relaxed);
        let _ = capture.join();
    }

    /// The view at its zoom: the picture in plain squares, the scene's runs over it as the shader
    /// draws them. A run whose pixels are not those it was checked against is left out.
    fn drawn(view: &TextView, output: &OutputInfo, frame: &Frame, scene: Option<&TextScene>) -> Vec<u8> {
        let (width, height) = (SCREEN.0 as usize, SCREEN.1 as usize);
        let scale = view.scale;
        let mut pixels = vec![[0u8; 3]; width * height];
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let x = view.view.left - output.left + ((i % width) as f32 / scale) as i32;
            let y = view.view.top - output.top + ((i / width) as f32 / scale) as i32;
            if (0..frame.width as i32).contains(&x) && (0..frame.height as i32).contains(&y) {
                let at = (y as usize * frame.width as usize + x as usize) * 4;
                *pixel = [frame.data[at + 2], frame.data[at + 1], frame.data[at]];
            }
        }
        let mut fill = |left: f32, top: f32, w: u32, h: u32, colour: [u8; 3], cover: &dyn Fn(usize) -> u8| {
            for (y, x) in (0..h as i32).flat_map(|y| (0..w as i32).map(move |x| (y, x))) {
                let (to_x, to_y) = (left.round() as i32 + x, top.round() as i32 + y);
                if (0..width as i32).contains(&to_x) && (0..height as i32).contains(&to_y) {
                    let part = u32::from(cover((y as u32 * w + x as u32) as usize));
                    let pixel = &mut pixels[to_y as usize * width + to_x as usize];
                    for (to, from) in pixel.iter_mut().zip(colour) {
                        *to = ((u32::from(*to) * (255 - part) + u32::from(from) * part) / 255) as u8;
                    }
                }
            }
        };
        let unchanged = |r: &ScreenRect| scene.is_some_and(|s| same_pixels(&s.frame, frame, output, r));
        for run in scene.iter().flat_map(|s| &s.runs).filter(|r| unchanged(&r.rect)) {
            let at = |r: &ScreenRect| ((r.left - view.view.left) as f32 * scale, (r.top - view.view.top) as f32 * scale);
            let sized = |v: u32| (v as f32 * scale).round() as u32;
            let (left, top) = at(&run.rect);
            fill(left, top, sized(run.rect.width), sized(run.rect.height), run.background, &|_| 255);
            for glyph in &run.glyphs {
                let mask = &scene.expect("it has runs").masks[glyph.mask];
                let (x, y) = (left + glyph.x * scale, top + glyph.y * scale);
                fill(x, y, mask.width, mask.height, run.colour, &|i| mask.data[i]);
            }
            if let Some(line) = &run.underline {
                let (x, y) = at(line);
                fill(x, y, sized(line.width), sized(line.height), run.colour, &|_| 255);
            }
        }
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        ppm.extend_from_slice(pixels.as_flattened());
        ppm
    }
}

//! Redrawn text probe (roadmap 14.1, ADR 0061, 0063). A dev tool for measuring how fast the text on
//! the screen can be read through UI Automation with its fonts, and what the check against the
//! picture says of it; not shipped.
//!
//! It reads one window of its own desktop and uses no keys, pointer or focus, so it can run with
//! that window on a hidden desktop (`scripts/verify/t-14.1.ps1`). It never prints page text, window
//! titles or names of elements: only counts, sizes, fonts, rectangles and times.
//!
//! - `view` lines: a view of the magnifier (`--zoom`, 10) at several places in the window. For each
//!   one the Document or Edit with a Text pattern at its middle (at most 32 control-view parents
//!   up, every element on the way `IsPassword` false), its visible ranges, the rectangle of every
//!   line, and for the lines in the view with half a view around it the range guard, the text and
//!   the attributes. A line of mixed attributes, or whose rectangles do not join, is split by
//!   Format, then by Word. `ms` is from `GetVisibleRanges` to the last attribute; `find` is before
//!   it. `one call` reads the attributes with `GetAttributeValues`, `one by one` with a call each
//!   (only for the first view with text).
//! - `window`: the same for the whole window, the first view's lines first.
//! - `check`: every run of the window drawn at 1x with DirectWrite and compared with the window's
//!   picture (ADR 0063; common/text_check.rs). `covered` is what `ElementFromPoint` at the run's
//!   middle says: an element that neither holds the run, nor lies around it, nor has the run's
//!   words in its own name is on top of it. None of those may pass.
//! - `census`: where no view found a text element: the kinds of element in the window, and how many
//!   of each have a Text pattern.
//! - `stop`: ADR 0061's rule, over 300 ms.
//!
//! Run: `cargo run --release -p cv-platform-win --example text_probe -- --title <part of a title>`.
//! `--pid` picks the window by its process instead, or as well; `--front` first puts it in front of
//! the other windows of its desktop. `--scale 1.5` for a browser started at 150%, `--repeat` for the reads per view (5), `--timeout` for UI
//! Automation's limit in ms (500, the app's; more shows how long a call that fails with it takes),
//! `--list` for the windows of this desktop.

#[cfg(windows)]
fn main() {
    probe::run();
}

#[cfg(not(windows))]
fn main() {}

/// The pure rules, unit-tested.
#[path = "common/text_check.rs"]
mod text_check;

/// The app's own range guard, so that what is measured is what the app would do.
#[cfg(windows)]
#[path = "../src/range_guard.rs"]
#[allow(dead_code)] // The probe uses only some of it.
mod range_guard;

/// What range_guard.rs takes from the hover thread's read.rs, as there.
#[cfg(windows)]
mod hover {
    pub(crate) mod read {
        use std::{
            sync::atomic::{AtomicU32, Ordering::Relaxed},
            time::Instant,
        };

        use windows::{
            Win32::{
                System::{
                    Com::SAFEARRAY,
                    Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
                    Variant::{VARENUM, VT_ARRAY, VT_I4},
                },
                UI::Accessibility::{IUIAutomationElement, UIA_E_TIMEOUT, UIA_RuntimeIdPropertyId},
            },
            core::Result,
        };

        /// UI Automation's timeout, 500 ms as on the app's threads; `--timeout` changes it.
        pub(crate) static UIA_TIMEOUT_MS: AtomicU32 = AtomicU32::new(500);

        pub(crate) struct Failed {
            pub(crate) hung: bool,
        }

        fn failed(code: i32, started: Instant) -> Failed {
            let long = started.elapsed().as_millis() >= 2 * u128::from(UIA_TIMEOUT_MS.load(Relaxed));
            Failed { hung: code == UIA_E_TIMEOUT as i32 || long }
        }

        pub(crate) fn timed<T>(call: impl FnOnce() -> Result<T>) -> std::result::Result<T, Failed> {
            let started = Instant::now();
            call().map_err(|e| failed(e.code().0, started))
        }

        pub(crate) fn timed_opt<T>(call: impl FnOnce() -> Result<T>) -> std::result::Result<Option<T>, Failed> {
            let started = Instant::now();
            match call() {
                Ok(value) => Ok(Some(value)),
                Err(e) if e.code().is_ok() => Ok(None),
                Err(e) => Err(failed(e.code().0, started)),
            }
        }

        pub(crate) fn cached_password(element: &IUIAutomationElement) -> Option<bool> {
            unsafe { element.CachedIsPassword() }.ok().map(|b| b.as_bool())
        }

        pub(crate) fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
            let variant = unsafe { element.GetCachedPropertyValue(UIA_RuntimeIdPropertyId) }.ok()?;
            // SAFETY: the union field reads are the ones `vt` says are set.
            let (vt, array): (VARENUM, *mut SAFEARRAY) = unsafe {
                let inner = &*variant.Anonymous.Anonymous;
                (inner.vt, inner.Anonymous.parray)
            };
            if vt != VARENUM(VT_ARRAY.0 | VT_I4.0) || array.is_null() {
                return None;
            }
            let low = unsafe { SafeArrayGetLBound(array, 1) }.ok()?;
            let high = unsafe { SafeArrayGetUBound(array, 1) }.ok()?;
            let mut out = Vec::new();
            for i in low..=high {
                let mut value = 0i32;
                unsafe { SafeArrayGetElement(array, &i, (&mut value as *mut i32).cast()) }.ok()?;
                out.push(value);
            }
            Some(out)
        }
    }
}

#[cfg(windows)]
mod probe {
    use std::{
        collections::BTreeMap,
        ffi::c_void,
        sync::atomic::Ordering::Relaxed,
        time::{Duration, Instant},
    };

    use cv_core::{ScreenPoint, ScreenRect};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, POINT, RECT},
            Graphics::{
                Direct2D::{
                    Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
                    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
                    ID2D1SolidColorBrush,
                },
                DirectWrite::{
                    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_LINE_METRICS,
                    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
                    IDWriteFactory, IDWriteFontCollection, IDWriteTextLayout, IDWriteTextLayout1,
                },
                Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
                Gdi::{
                    BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
                    DeleteObject, GdiFlush, GetMonitorInfoW, HBITMAP, HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO,
                    MonitorFromWindow, SelectObject,
                },
            },
            Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
            System::{
                Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, SAFEARRAY},
                Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
                Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_I4, VT_R8, VT_UNKNOWN},
            },
            UI::{
                Accessibility::{
                    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition,
                    IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange, IUIAutomationTextRange3,
                    IUIAutomationTreeWalker, TextPatternRangeEndpoint_End as END,
                    TextPatternRangeEndpoint_Start as START, TextUnit, TextUnit_Format, TextUnit_Line, TextUnit_Word,
                    TreeScope_Subtree, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
                    UIA_FontNameAttributeId, UIA_FontSizeAttributeId, UIA_FontWeightAttributeId,
                    UIA_ForegroundColorAttributeId, UIA_IsItalicAttributeId, UIA_IsPasswordPropertyId,
                    UIA_RuntimeIdPropertyId, UIA_TEXTATTRIBUTE_ID, UIA_TextPatternId, UIA_UnderlineStyleAttributeId,
                },
                WindowsAndMessaging::{
                    EnumWindows, GA_ROOT, GetAncestor, GetClassNameW, GetWindowRect, GetWindowTextW,
                    GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, IsHungAppWindow, IsWindowVisible, SWP_NOACTIVATE, SWP_NOMOVE,
                    SWP_NOSIZE, SetWindowPos, WindowFromPhysicalPoint,
                },
            },
        },
        core::{BOOL, HSTRING, IUnknown, Interface, Result, w},
    };

    use crate::{
        hover::read::{Failed, UIA_TIMEOUT_MS, cached_password, runtime_id, timed, timed_opt},
        range_guard::{PathEntry, TextElement, Tools, guard, rules::range_allowed},
        text_check::{
            Coverage, Cut, Fit, Verdict, check, fit, has_icon, intersects, joined, may_read, median, read_order,
            size_px, with_margin,
        },
    };

    /// ADR 0061: the most control-view parents on the way to the text element, and the guard's walk.
    const WALK: usize = 32;
    /// ADR 0061: a 10x view that takes longer than this stops the phase.
    const LIMIT_MS: f64 = 300.0;
    /// The most lines looked at in one read; a page that has more is cut there, and it says so.
    const LINES_MAX: usize = 3000;
    /// This many lines in a row with no new place end the walk through a visible range.
    const NOTHING_NEW_MAX: usize = 10;
    /// The longest text asked for.
    const TEXT_MAX: i32 = 2000;
    /// The font used where the page's own is not known (ADR 0063).
    const SIMILAR: &str = "Segoe UI";
    /// Draws DirectComposition content too. Not in Microsoft's page for `PrintWindow`.
    const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
    /// How long a window may take to have a text element.
    const READY_MAX: Duration = Duration::from_secs(10);
    /// Where the views' middles are, in parts of the window.
    const VIEWS: [(f64, f64); 6] = [(0.3, 0.3), (0.5, 0.4), (0.7, 0.4), (0.3, 0.6), (0.5, 0.7), (0.6, 0.9)];
    const ATTRIBUTES: [UIA_TEXTATTRIBUTE_ID; 6] = [
        UIA_FontNameAttributeId,
        UIA_FontSizeAttributeId,
        UIA_FontWeightAttributeId,
        UIA_IsItalicAttributeId,
        UIA_ForegroundColorAttributeId,
        UIA_UnderlineStyleAttributeId,
    ];

    type Outcome<T> = std::result::Result<T, Failed>;

    struct Options {
        title: Option<String>,
        pid: Option<u32>,
        front: bool,
        scale: f32,
        zoom: u32,
        repeat: usize,
        list: bool,
    }

    fn options() -> Options {
        let mut options = Options { title: None, pid: None, front: false, scale: 1.0, zoom: 10, repeat: 5, list: false };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = || args.next().unwrap_or_default();
            match arg.as_str() {
                "--list" => options.list = true,
                "--title" => options.title = Some(value()),
                "--pid" => options.pid = value().parse().ok(),
                "--front" => options.front = true,
                "--scale" => options.scale = value().parse().unwrap_or(options.scale),
                "--zoom" => options.zoom = value().parse().unwrap_or(options.zoom).max(1),
                "--timeout" => UIA_TIMEOUT_MS.store(value().parse().unwrap_or(500), Relaxed),
                "--repeat" => options.repeat = value().parse().unwrap_or(options.repeat).max(1),
                other => eprintln!("[probe] unknown argument {other:?} ignored"),
            }
        }
        options
    }

    pub fn run() {
        let options = options();
        // Physical pixels everywhere, as in the app.
        cv_platform_win::set_dpi_awareness();
        if options.list {
            list();
            return;
        }
        let title = options.title.as_deref().unwrap_or_default();
        if title.is_empty() && options.pid.is_none() {
            eprintln!("[probe] --title <part of the window's title> or --pid is needed, or --list");
            return;
        }
        let wanted = |w: &HWND| title_of(*w).contains(title) && options.pid.is_none_or(|pid| pid_of(*w) == pid);
        // The largest: a program may have small helper windows too.
        let area = |w: &HWND| rect_of(*w).map_or(0, |r| u64::from(r.width) * u64::from(r.height));
        let Some(window) = windows().into_iter().filter(wanted).max_by_key(area) else {
            println!("no such window on this desktop");
            return;
        };
        if unsafe { IsHungAppWindow(window) }.as_bool() {
            println!("the window is not answering");
            return;
        }
        if options.front {
            // Plain HWND_TOP does not get above the active window from another process.
            place(window, HWND_TOPMOST);
            std::thread::sleep(Duration::from_secs(1));
        }
        // MTA first, on a thread that owns no window (ADR 0003).
        if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
            eprintln!("[probe] CoInitializeEx failed: {e}");
        }
        let probe = Reader::new().and_then(|reader| Ok((reader, Drawer::new()?)));
        match probe {
            Ok((reader, drawer)) => measure(&reader, &drawer, window, &options),
            Err(e) => eprintln!("[probe] could not start: {e}"),
        }
        if options.front {
            place(window, HWND_NOTOPMOST);
        }
    }

    fn place(window: HWND, after: HWND) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if let Err(e) = unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, flags) } {
            eprintln!("[probe] could not bring the window to the front: {e}");
        }
    }

    // ── Windows ──────────────────────────────────────────────────────────────────

    /// The visible top-level windows of this thread's desktop, front to back.
    fn windows() -> Vec<HWND> {
        unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
            if unsafe { IsWindowVisible(window) }.as_bool() {
                // SAFETY: `list` is the vector below, which outlives the enumeration.
                unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
            }
            true.into()
        }
        let mut found: Vec<HWND> = Vec::new();
        let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut found as isize)) };
        found
    }

    fn title_of(window: HWND) -> String {
        let mut buffer = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, &mut buffer) };
        String::from_utf16_lossy(&buffer[..length.max(0) as usize])
    }

    fn class_of(window: HWND) -> String {
        let mut buffer = [0u16; 128];
        let length = unsafe { GetClassNameW(window, &mut buffer) };
        String::from_utf16_lossy(&buffer[..length.max(0) as usize])
    }

    fn pid_of(window: HWND) -> u32 {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        pid
    }

    fn rect_of(window: HWND) -> Option<ScreenRect> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(window, &mut r) }.ok()?;
        (r.right > r.left && r.bottom > r.top).then(|| ScreenRect {
            left: r.left,
            top: r.top,
            width: (r.right - r.left) as u32,
            height: (r.bottom - r.top) as u32,
        })
    }

    fn list() {
        for window in windows() {
            let pid = pid_of(window);
            let rect = rect_of(window).map_or("no size".into(), |r| r.to_string());
            println!("window pid {pid} class {} {rect}", class_of(window));
        }
    }

    /// The size of the monitor the window is on.
    fn monitor_size(window: HWND) -> Option<(u32, u32)> {
        let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then(|| {
            let r = info.rcMonitor;
            ((r.right - r.left) as u32, (r.bottom - r.top) as u32)
        })
    }

    // ── Reading ──────────────────────────────────────────────────────────────────

    struct Reader {
        uia: IUIAutomation,
        request: IUIAutomationCacheRequest,
        walker: IUIAutomationTreeWalker,
        /// Every element, for telling what lies on top of what.
        raw: IUIAutomationTreeWalker,
        password_condition: IUIAutomationCondition,
        /// The object that stands for "mixed". "Not supported" is another one.
        mixed: IUnknown,
    }

    /// The text element at a point, with the elements walked through on the way up to it.
    struct Holder {
        pattern: IUIAutomationTextPattern,
        id: Option<Vec<i32>>,
        path: Vec<PathEntry>,
    }

    enum Found {
        Text(Box<Holder>),
        /// Another window is in front at the point: its class and process.
        OtherWindow(String, u32),
        Nothing,
        /// A password field, or it can't be told.
        Password,
    }

    /// The milliseconds of one read, by what they went to.
    #[derive(Default, Clone, Copy)]
    struct Times {
        find: f64,
        ranges: f64,
        rects: f64,
        guard: f64,
        text: f64,
        attributes: f64,
        /// Until the lines of the view were done.
        view: f64,
        /// Until all were.
        all: f64,
    }

    #[derive(Default)]
    struct Read {
        times: Times,
        ranges: usize,
        /// Lines whose rectangles were asked for, and the most in one visible range.
        looked: usize,
        longest: usize,
        /// Ranges left before their end, because the next unit was the same again.
        stuck: usize,
        lines: usize,
        /// The lines in the view, with the half view around it.
        in_view: usize,
        refused: usize,
        split: usize,
        /// Text whose rectangles do not join even word by word.
        scattered: usize,
        cut: bool,
        runs: Vec<Run>,
    }

    /// No `Debug`: the text is never printed.
    struct Run {
        range: IUIAutomationTextRange,
        words: Words,
    }

    struct Words {
        text: String,
        rect: ScreenRect,
        look: Look,
    }

    /// What a run looks like. `None` for what the program did not say.
    #[derive(Default, Clone)]
    struct Look {
        font: Option<String>,
        points: Option<f64>,
        weight: Option<i32>,
        italic: Option<bool>,
        colour: Option<[u8; 3]>,
        underline: Option<i32>,
    }

    /// One attribute's value.
    enum Value {
        /// Not supported, or not of a type any of the six has.
        Unknown,
        Mixed,
        Text(String),
        Double(f64),
        Int(i32),
        Bool(bool),
    }

    fn clock<T>(slot: &mut f64, f: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let value = f();
        *slot += ms(started.elapsed());
        value
    }

    fn ms(d: Duration) -> f64 {
        d.as_secs_f64() * 1000.0
    }

    impl Reader {
        fn new() -> Result<Self> {
            let uia: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
            let uia2: IUIAutomation2 = uia.cast()?;
            let timeout = UIA_TIMEOUT_MS.load(Relaxed);
            unsafe {
                uia2.SetConnectionTimeout(timeout)?;
                uia2.SetTransactionTimeout(timeout)?;
            }
            let request = unsafe { uia.CreateCacheRequest() }?;
            for property in [UIA_ControlTypePropertyId, UIA_IsPasswordPropertyId, UIA_RuntimeIdPropertyId] {
                unsafe { request.AddProperty(property) }?;
            }
            unsafe { request.AddPattern(UIA_TextPatternId) }?;
            let walker = unsafe { uia.ControlViewWalker() }?;
            let raw = unsafe { uia.RawViewWalker() }?;
            let password_condition = unsafe { uia.CreatePropertyCondition(UIA_IsPasswordPropertyId, &true.into()) }?;
            let mixed = unsafe { uia.ReservedMixedAttributeValue() }?;
            Ok(Self { uia, request, walker, raw, password_condition, mixed })
        }

        fn at(&self, p: ScreenPoint) -> Outcome<Option<IUIAutomationElement>> {
            timed_opt(|| unsafe { self.uia.ElementFromPointBuildCache(POINT { x: p.x, y: p.y }, &self.request) })
        }

        /// ADR 0061: the Document or Edit with a Text pattern that holds the point.
        fn find(&self, window: HWND, p: ScreenPoint) -> Outcome<Found> {
            let root = unsafe { GetAncestor(WindowFromPhysicalPoint(POINT { x: p.x, y: p.y }), GA_ROOT) };
            if root != window {
                return Ok(Found::OtherWindow(class_of(root), pid_of(root)));
            }
            let Some(mut current) = self.at(p)? else { return Ok(Found::Nothing) };
            let mut passwords = Vec::new();
            let mut path = Vec::new();
            for _ in 0..=WALK {
                passwords.push(cached_password(&current));
                let kind = unsafe { current.CachedControlType() }.unwrap_or_default();
                if kind == UIA_DocumentControlTypeId || kind == UIA_EditControlTypeId {
                    let pattern =
                        unsafe { current.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
                    if let Ok(pattern) = pattern {
                        if !may_read(&passwords) {
                            return Ok(Found::Password);
                        }
                        return Ok(Found::Text(Box::new(Holder { pattern, id: runtime_id(&current), path })));
                    }
                }
                let parent =
                    timed_opt(|| unsafe { self.walker.GetParentElementBuildCache(&current, &self.request) })?;
                path.push(PathEntry { id: runtime_id(&current), element: current });
                let Some(parent) = parent else { return Ok(Found::Nothing) };
                current = parent;
            }
            Ok(Found::Nothing)
        }

        /// The lines with a rectangle in `limit`, those in `first` read first.
        fn read(&self, holder: &Holder, limit: &ScreenRect, first: &ScreenRect, batched: bool) -> Outcome<Read> {
            let started = Instant::now();
            let mut read = Read::default();
            let (lines, rects) = self.lines(holder, limit, &mut read)?;
            let (order, in_view) = read_order(&rects, first);
            read.lines = lines.len();
            read.in_view = in_view;
            let tools = Tools {
                walker: &self.walker,
                request: &self.request,
                password_condition: &self.password_condition,
                walk: WALK,
            };
            let element = TextElement { pattern: &holder.pattern, id: holder.id.as_deref(), path: &holder.path };
            if in_view == 0 {
                read.times.view = ms(started.elapsed());
            }
            for (done, i) in order.into_iter().enumerate() {
                let line = &lines[i];
                let looked = clock(&mut read.times.guard, || guard(&tools, &element, line))?;
                if range_allowed(&looked.facts) {
                    self.line(line, &rects[i], batched, &mut read)?;
                } else {
                    read.refused += 1;
                }
                if done + 1 == in_view {
                    read.times.view = ms(started.elapsed());
                }
            }
            read.times.all = ms(started.elapsed());
            Ok(read)
        }

        /// The visible lines that have a rectangle in `limit`, with their rectangles.
        #[allow(clippy::type_complexity)]
        fn lines(
            &self,
            holder: &Holder,
            limit: &ScreenRect,
            read: &mut Read,
        ) -> Outcome<(Vec<IUIAutomationTextRange>, Vec<Vec<ScreenRect>>)> {
            let (mut lines, mut all) = (Vec::new(), Vec::new());
            let visible =
                clock(&mut read.times.ranges, || timed_opt(|| unsafe { holder.pattern.GetVisibleRanges() }))?;
            let Some(visible) = visible else { return Ok((lines, all)) };
            let count = timed(|| unsafe { visible.Length() })?;
            read.ranges = count.max(0) as usize;
            for i in 0..count {
                let range = timed(|| unsafe { visible.GetElement(i) })?;
                // The whole range first: most of a page's ranges may lie outside.
                let rects = clock(&mut read.times.rects, || rects(&range))?;
                if !rects.iter().any(|r| intersects(r, limit)) {
                    continue;
                }
                let mut at = timed(|| unsafe { range.Clone() })?;
                timed(|| unsafe { at.MoveEndpointByRange(END, &at, START) })?;
                let before = read.looked;
                let (mut seen, mut nothing_new) = (Vec::new(), 0);
                loop {
                    let line = clock(&mut read.times.rects, || next(&at, &range, TextUnit_Line, &mut read.stuck))?;
                    let Some(line) = line else { break };
                    read.looked += 1;
                    read.longest = read.longest.max(read.looked - before);
                    if read.looked > LINES_MAX {
                        read.cut = true;
                        return Ok((lines, all));
                    }
                    let rects = clock(&mut read.times.rects, || self::rects(&line))?;
                    // A place it has been before, or nowhere, although the ends say that it is
                    // further on: some elements of a page send the walk round for ever.
                    if rects.is_empty() || seen.contains(&rects) {
                        nothing_new += 1;
                        if nothing_new >= NOTHING_NEW_MAX {
                            read.stuck += 1;
                            break;
                        }
                        at = line;
                        continue;
                    }
                    nothing_new = 0;
                    seen.push(rects.clone());
                    if rects.iter().any(|r| intersects(r, limit)) {
                        lines.push(line.clone());
                        all.push(rects);
                    }
                    at = line;
                }
            }
            Ok((lines, all))
        }

        /// The runs of a line the guard allows: the line, or its parts by Format, then by Word. Its
        /// parts never reach past it, so they need no guard of their own.
        fn line(
            &self,
            line: &IUIAutomationTextRange,
            rects: &[ScreenRect],
            batched: bool,
            read: &mut Read,
        ) -> Outcome<()> {
            if self.run(line, rects, batched, read)? {
                return Ok(());
            }
            read.split += 1;
            for format in parts(line, TextUnit_Format, &mut read.times.rects, &mut read.stuck)? {
                let rects = clock(&mut read.times.rects, || self::rects(&format))?;
                if rects.is_empty() || self.run(&format, &rects, batched, read)? {
                    continue;
                }
                for word in parts(&format, TextUnit_Word, &mut read.times.rects, &mut read.stuck)? {
                    let rects = clock(&mut read.times.rects, || self::rects(&word))?;
                    if !rects.is_empty() && !self.run(&word, &rects, batched, read)? {
                        read.scattered += 1;
                    }
                }
            }
            Ok(())
        }

        /// Reads `range` as one run; false when it has to be split.
        fn run(
            &self,
            range: &IUIAutomationTextRange,
            rects: &[ScreenRect],
            batched: bool,
            read: &mut Read,
        ) -> Outcome<bool> {
            let Some(rect) = joined(rects) else { return Ok(false) };
            let look = clock(&mut read.times.attributes, || attributes(range, &self.mixed, batched))?;
            let Some(look) = look else { return Ok(false) };
            let text = clock(&mut read.times.text, || timed(|| unsafe { range.GetText(TEXT_MAX) }))?;
            let text = text.to_string();
            let text = text.trim_end_matches(['\r', '\n']).to_string();
            if !text.trim().is_empty() {
                read.runs.push(Run { range: range.clone(), words: Words { text, rect, look } });
            }
            Ok(true)
        }

        /// The runtime ids of an element and everything around it, itself first.
        fn around(&self, element: IUIAutomationElement) -> Outcome<Vec<Option<Vec<i32>>>> {
            let mut ids = Vec::new();
            let mut current = Some(element);
            while let Some(element) = current.take() {
                ids.push(runtime_id(&element));
                if ids.len() <= 2 * WALK {
                    current = timed_opt(|| unsafe { self.raw.GetParentElementBuildCache(&element, &self.request) })?;
                }
            }
            Ok(ids)
        }

        /// Whether something else lies on the run's middle. `None` when it can't be told.
        fn covered(&self, run: &Run) -> Option<bool> {
            let r = run.words.rect;
            let middle = ScreenPoint { x: r.left + (r.width / 2) as i32, y: r.top + (r.height / 2) as i32 };
            let holder = run.range.cast::<IUIAutomationTextRange3>().ok()?;
            let holder = unsafe { holder.GetEnclosingElementBuildCache(&self.request) }.ok()?;
            let holder = self.around(holder).ok()?;
            let top = self.at(middle).ok()??;
            let hit = self.around(top.clone()).ok()?;
            let (holder_id, hit_id) = (holder.first()?.as_ref()?, hit.first()?.as_ref()?);
            let on = |ids: &[Option<Vec<i32>>], id: &Vec<i32>| ids.iter().any(|i| i.as_ref() == Some(id));
            if on(&hit, holder_id) || on(&holder, hit_id) {
                return Some(false);
            }
            // The same words are on top: a page may hold them twice, as the BBC's cookie banner does.
            let name = unsafe { top.CurrentName() }.map(|n| n.to_string()).unwrap_or_default();
            Some(!name.contains(run.words.text.trim()))
        }

        /// Where no text element was found: every kind of element, and how many have a Text pattern.
        fn census(&self, window: HWND) -> Outcome<()> {
            let started = Instant::now();
            let root = timed(|| unsafe { self.uia.ElementFromHandle(window) })?;
            let all = timed(|| unsafe { self.uia.CreateTrueCondition() })?;
            let found = timed_opt(|| unsafe { root.FindAllBuildCache(TreeScope_Subtree, &all, &self.request) })?;
            let Some(found) = found else { return Ok(()) };
            let mut kinds: BTreeMap<i32, (usize, usize)> = BTreeMap::new();
            for i in 0..timed(|| unsafe { found.Length() })? {
                let element = timed(|| unsafe { found.GetElement(i) })?;
                let kind = kinds.entry(unsafe { element.CachedControlType() }.map_or(0, |t| t.0)).or_default();
                kind.0 += 1;
                let text = unsafe { element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
                kind.1 += usize::from(text.is_ok());
            }
            println!("census {:.0} ms", ms(started.elapsed()));
            for (kind, (count, text)) in kinds {
                println!("census control type {kind}: {count}, with a Text pattern {text}");
            }
            Ok(())
        }
    }

    /// The next `unit` after `at`, not past `within`'s end. Its start is `at`'s end, so nothing
    /// between two units is lost; `None` at the end.
    fn next(
        at: &IUIAutomationTextRange,
        within: &IUIAutomationTextRange,
        unit: TextUnit,
        stuck: &mut usize,
    ) -> Outcome<Option<IUIAutomationTextRange>> {
        let part = timed(|| unsafe { at.Clone() })?;
        timed(|| unsafe { part.MoveEndpointByRange(START, at, END) })?;
        if timed(|| unsafe { part.CompareEndpoints(START, within, END) })? >= 0
            || timed(|| unsafe { part.MoveEndpointByUnit(END, unit, 1) })? == 0
        {
            return Ok(None);
        }
        if timed(|| unsafe { part.CompareEndpoints(END, within, END) })? > 0 {
            timed(|| unsafe { part.MoveEndpointByRange(END, within, END) })?;
        }
        // At some places a browser gives the unit it has just given, again and again. `Move` may get
        // past it; if not, the rest of `within` is lost, and counted.
        if timed(|| unsafe { part.CompareEndpoints(END, at, END) })? > 0 {
            return Ok(Some(part));
        }
        let part = timed(|| unsafe { at.Clone() })?;
        if timed(|| unsafe { part.Move(unit, 1) })? > 0
            && timed(|| unsafe { part.CompareEndpoints(END, at, END) })? > 0
            && timed(|| unsafe { part.CompareEndpoints(START, within, END) })? < 0
        {
            return Ok(Some(part));
        }
        *stuck += 1;
        Ok(None)
    }

    fn parts(
        range: &IUIAutomationTextRange,
        unit: TextUnit,
        spent: &mut f64,
        stuck: &mut usize,
    ) -> Outcome<Vec<IUIAutomationTextRange>> {
        clock(spent, || {
            let mut at = timed(|| unsafe { range.Clone() })?;
            timed(|| unsafe { at.MoveEndpointByRange(END, range, START) })?;
            let mut parts = Vec::new();
            while let Some(part) = next(&at, range, unit, stuck)? {
                parts.push(part.clone());
                at = part;
                if parts.len() >= LINES_MAX {
                    break;
                }
            }
            Ok(parts)
        })
    }

    fn rects(range: &IUIAutomationTextRange) -> Outcome<Vec<ScreenRect>> {
        let array = match timed(|| unsafe { range.GetBoundingRectangles() }) {
            Ok(array) => array,
            Err(Failed { hung: true }) => return Err(Failed { hung: true }),
            Err(_) => return Ok(Vec::new()),
        };
        let values = elements::<f64>(array);
        let whole = |v: f64| v.round() as i32;
        Ok(values
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|r| r[2] >= 1.0 && r[3] >= 1.0)
            .map(|r| ScreenRect { left: whole(r[0]), top: whole(r[1]), width: whole(r[2]) as u32, height: whole(r[3]) as u32 })
            .collect())
    }

    /// The elements of a one-dimensional array of `T`, which is freed. Empty when it can't be read.
    fn elements<T: Default>(array: *mut SAFEARRAY) -> Vec<T> {
        if array.is_null() {
            return Vec::new();
        }
        let mut values = Vec::new();
        let bounds = unsafe { (SafeArrayGetLBound(array, 1), SafeArrayGetUBound(array, 1)) };
        if let (Ok(low), Ok(high)) = bounds {
            for i in low..=high {
                let mut value = T::default();
                // SAFETY: the callers ask for the type the array is documented to hold. A `VARIANT`
                // comes as a copy of its own.
                if unsafe { SafeArrayGetElement(array, &i, (&raw mut value).cast()) }.is_err() {
                    break;
                }
                values.push(value);
            }
        }
        let _ = unsafe { SafeArrayDestroy(array) };
        values
    }

    /// The six attributes; `None` when one of them is mixed.
    fn attributes(range: &IUIAutomationTextRange, mixed: &IUnknown, batched: bool) -> Outcome<Option<Look>> {
        let range3 = range.cast::<IUIAutomationTextRange3>();
        let values: Vec<VARIANT> = match (batched, range3) {
            (true, Ok(range3)) => elements(timed(|| unsafe { range3.GetAttributeValues(&ATTRIBUTES) })?),
            _ => {
                let one = |id: &UIA_TEXTATTRIBUTE_ID| timed(|| unsafe { range.GetAttributeValue(*id) });
                ATTRIBUTES.iter().map(one).collect::<Outcome<_>>()?
            }
        };
        let mut look = Look::default();
        for (id, value) in ATTRIBUTES.iter().zip(&values) {
            match value_of(value, mixed) {
                Value::Mixed => return Ok(None),
                Value::Text(v) if *id == UIA_FontNameAttributeId => look.font = Some(v),
                Value::Double(v) if *id == UIA_FontSizeAttributeId => look.points = Some(v),
                Value::Int(v) if *id == UIA_FontWeightAttributeId => look.weight = Some(v),
                Value::Bool(v) if *id == UIA_IsItalicAttributeId => look.italic = Some(v),
                // A COLORREF: red in the lowest byte.
                Value::Int(v) if *id == UIA_ForegroundColorAttributeId => {
                    let [r, g, b, _] = v.to_le_bytes();
                    look.colour = Some([r, g, b]);
                }
                Value::Int(v) if *id == UIA_UnderlineStyleAttributeId => look.underline = Some(v),
                _ => {}
            }
        }
        Ok(Some(look))
    }

    fn value_of(variant: &VARIANT, mixed: &IUnknown) -> Value {
        // SAFETY: the union field reads are the ones `vt` says are set.
        unsafe {
            let inner = &*variant.Anonymous.Anonymous;
            match inner.vt {
                VT_BSTR => Value::Text(inner.Anonymous.bstrVal.to_string()),
                VT_R8 => Value::Double(inner.Anonymous.dblVal),
                VT_I4 => Value::Int(inner.Anonymous.lVal),
                VT_BOOL => Value::Bool(inner.Anonymous.boolVal.as_bool()),
                VT_UNKNOWN if inner.Anonymous.punkVal.as_ref() == Some(mixed) => Value::Mixed,
                _ => Value::Unknown,
            }
        }
    }

    // ── Pictures ─────────────────────────────────────────────────────────────────

    /// A picture in memory, 32 bits a pixel, that GDI and Direct2D can draw into.
    struct Dib {
        dc: HDC,
        bitmap: HBITMAP,
        bits: *mut u8,
        width: usize,
        height: usize,
    }

    impl Dib {
        fn new(width: usize, height: usize) -> Result<Self> {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    // Negative: the top row first.
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            unsafe {
                let dc = CreateCompatibleDC(None);
                let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                    Ok(bitmap) => bitmap,
                    Err(e) => {
                        let _ = DeleteDC(dc);
                        return Err(e);
                    }
                };
                SelectObject(dc, bitmap.into());
                Ok(Self { dc, bitmap, bits: bits.cast(), width, height })
            }
        }

        /// Blue, green, red and one unused byte for each pixel.
        fn pixels(&self) -> &[[u8; 4]] {
            let _ = unsafe { GdiFlush() };
            // SAFETY: the section is `width * height` pixels of 4 bytes and lives as long as `self`.
            unsafe { std::slice::from_raw_parts(self.bits.cast(), self.width * self.height) }
        }
    }

    impl Drop for Dib {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteDC(self.dc);
                let _ = DeleteObject(self.bitmap.into());
            }
        }
    }

    /// The window's picture and where it lies on the screen.
    struct Picture {
        dib: Dib,
        rect: ScreenRect,
    }

    impl Picture {
        /// `None` when it can't be made, or comes back in one colour.
        fn of(window: HWND) -> Option<Self> {
            let rect = rect_of(window)?;
            let dib = Dib::new(rect.width as usize, rect.height as usize).ok()?;
            if !unsafe { PrintWindow(window, dib.dc, PW_RENDERFULLCONTENT) }.as_bool() {
                return None;
            }
            let blank = {
                let pixels = dib.pixels();
                let first = pixels[pixels.len() / 2];
                pixels.iter().filter(|p| **p != first).count() < pixels.len() / 1000
            };
            (!blank).then_some(Self { dib, rect })
        }

        /// `None` when some of `rect` lies outside the window.
        fn cut(&self, rect: &ScreenRect) -> Option<Cut> {
            let (x, y) = (rect.left - self.rect.left, rect.top - self.rect.top);
            let (width, height) = (rect.width as usize, rect.height as usize);
            let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
            if x + width > self.dib.width || y + height > self.dib.height {
                return None;
            }
            let all = self.dib.pixels();
            let mut pixels = Vec::with_capacity(width * height);
            for row in y..y + height {
                let row = &all[row * self.dib.width..][x..x + width];
                pixels.extend(row.iter().map(|[b, g, r, _]| [*r, *g, *b]));
            }
            Some(Cut { width, height, pixels })
        }
    }

    /// Draws runs at 1x, black on white, with DirectWrite's grey antialiasing.
    struct Drawer {
        dwrite: IDWriteFactory,
        fonts: IDWriteFontCollection,
        target: ID2D1DCRenderTarget,
        black: ID2D1SolidColorBrush,
    }

    /// A run that was not checked, and why.
    enum Skip {
        Icon,
        NoLook,
        Outside,
        Width,
        Failed,
    }

    impl Drawer {
        fn new() -> Result<Self> {
            unsafe {
                let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
                let mut fonts = None;
                dwrite.GetSystemFontCollection(&mut fonts, false)?;
                let fonts = fonts.ok_or_else(windows::core::Error::empty)?;
                let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    // One unit is one pixel.
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                })?;
                target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let black = target.CreateSolidColorBrush(&D2D1_COLOR_F { a: 1.0, ..Default::default() }, None)?;
                Ok(Self { dwrite, fonts, target, black })
            }
        }

        /// The font's ascent and descent for a size of 1; `None` when it is not installed.
        fn font(&self, family: &str, weight: DWRITE_FONT_WEIGHT, italic: bool) -> Option<(f32, f32)> {
            let (mut index, mut exists) = (0, BOOL(0));
            let style = if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
            let mut m = DWRITE_FONT_METRICS::default();
            unsafe {
                self.fonts.FindFamilyName(&HSTRING::from(family), &mut index, &mut exists).ok()?;
                if !exists.as_bool() {
                    return None;
                }
                let family = self.fonts.GetFontFamily(index).ok()?;
                family.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, style).ok()?.GetMetrics(&mut m);
            }
            let em = f32::from(m.designUnitsPerEm);
            Some((f32::from(m.ascent) / em, f32::from(m.descent) / em))
        }

        /// The run at 1x in a picture as big as its rectangle, and whether that is with the
        /// similar font.
        fn draw(&self, run: &Words, scale: f32) -> std::result::Result<(Coverage, bool), Skip> {
            if has_icon(&run.text) {
                return Err(Skip::Icon);
            }
            let look = &run.look;
            let (Some(points), Some(_)) = (look.points, look.colour) else { return Err(Skip::NoLook) };
            let weight = DWRITE_FONT_WEIGHT(look.weight.filter(|w| (1..=999).contains(w)).unwrap_or(400));
            let italic = look.italic.unwrap_or(false);
            let own = look.font.as_deref().filter(|f| !f.is_empty() && *f != ".");
            let own = own.and_then(|f| Some((f, self.font(f, weight, italic)?)));
            let similar = own.is_none();
            let (family, metrics) = match own {
                Some(own) => own,
                None => (SIMILAR, self.font(SIMILAR, weight, italic).ok_or(Skip::Failed)?),
            };

            let wanted = run.rect.width as f32;
            let mut size = size_px(points as f32);
            let layout = |size| self.layout(run, family, weight, italic, size).map_err(|_| Skip::Failed);
            let mut text = layout(size)?;
            let mut how = fit(text.width(wanted), wanted, scale, similar);
            if how == Fit::Rescale {
                size *= scale;
                text = layout(size)?;
                how = fit(text.width(wanted), wanted, 1.0, similar);
            }
            // Where the browser puts the baseline: the font's own box, in whole pixels, in the
            // middle of the rectangle.
            let (ascent, descent) = ((metrics.0 * size).round(), (metrics.1 * size).round());
            let top = ((run.rect.height as f32 - ascent - descent) / 2.0 + ascent - text.baseline).round() as i32;
            let height = run.rect.height as usize;
            match how {
                Fit::Spread => {
                    text.spread(wanted).map_err(|_| Skip::Failed)?;
                    self.picture(&text.layout, run.rect.width as usize, height, top)
                }
                Fit::Stretch => {
                    let width = text.width(wanted).round().max(1.0) as usize;
                    self.picture(&text.layout, width, height, top).map(|c| c.stretched(run.rect.width as usize))
                }
                Fit::Rescale | Fit::No => return Err(Skip::Width),
            }
            .map(|coverage| (coverage, similar))
            .map_err(|_| Skip::Failed)
        }

        fn layout(&self, run: &Words, family: &str, weight: DWRITE_FONT_WEIGHT, italic: bool, size: f32) -> Result<Text> {
            let style = if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
            let text: Vec<u16> = run.text.encode_utf16().collect();
            let whole = DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 };
            unsafe {
                let format = self.dwrite.CreateTextFormat(
                    &HSTRING::from(family),
                    None::<&IDWriteFontCollection>,
                    weight,
                    style,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let layout = self.dwrite.CreateTextLayout(&text, &format, 1.0e5, 1.0e4)?;
                if run.look.underline.is_some_and(|u| u != 0) {
                    layout.SetUnderline(true, whole)?;
                }
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                let (mut lines, mut count) = ([DWRITE_LINE_METRICS::default(); 1], 0);
                layout.GetLineMetrics(Some(&mut lines), &mut count)?;
                Ok(Text {
                    layout,
                    whole,
                    baseline: lines[0].baseline,
                    widths: [metrics.width, metrics.widthIncludingTrailingWhitespace],
                })
            }
        }

        /// `layout` in a picture of `width` x `height`, moved down by `top`.
        fn picture(&self, layout: &IDWriteTextLayout, width: usize, height: usize, top: i32) -> Result<Coverage> {
            // Room above and below, so that a run moved up or down still lies inside.
            let room = top.unsigned_abs() as usize + height;
            let dib = Dib::new(width, height + 2 * room)?;
            // SAFETY: as in `pixels`; nothing else reads it here. White, where nothing is drawn.
            unsafe { std::ptr::write_bytes(dib.bits, 0xFF, dib.width * dib.height * 4) };
            let from = room as i32 + top;
            let part = RECT { left: 0, top: from, right: width as i32, bottom: dib.height as i32 };
            unsafe {
                self.target.BindDC(dib.dc, &part)?;
                self.target.BeginDraw();
                self.target.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
                self.target.DrawTextLayout(Default::default(), layout, &self.black, D2D1_DRAW_TEXT_OPTIONS_NONE);
                self.target.EndDraw(None, None)?;
            }
            let values = dib.pixels()[room * width..][..height * width].iter();
            Ok(Coverage { width, height, values: values.map(|p| 1.0 - f32::from(p[1]) / 255.0).collect() })
        }
    }

    /// A run laid out.
    struct Text {
        layout: IDWriteTextLayout,
        whole: DWRITE_TEXT_RANGE,
        baseline: f32,
        /// Without and with the spaces at its end.
        widths: [f32; 2],
    }

    impl Text {
        /// The natural width: with the spaces at the end or without, whichever is nearer to
        /// `wanted`, as the programs differ in whether a rectangle covers them.
        fn width(&self, wanted: f32) -> f32 {
            let [without, with] = self.widths;
            if (with - wanted).abs() < (without - wanted).abs() { with } else { without }
        }

        /// Spreads the difference to `wanted` between the letters (ADR 0062).
        fn spread(&self, wanted: f32) -> Result<()> {
            let each = (wanted - self.width(wanted)) / self.whole.length.max(1) as f32;
            let layout: IDWriteTextLayout1 = self.layout.cast()?;
            unsafe { layout.SetCharacterSpacing(0.0, each, 0.0, self.whole) }
        }
    }

    // ── What is measured ─────────────────────────────────────────────────────────

    fn measure(reader: &Reader, drawer: &Drawer, window: HWND, options: &Options) {
        let (Some(rect), Some((width, height))) = (rect_of(window), monitor_size(window)) else {
            println!("the window has no size");
            return;
        };
        let size = (width / options.zoom, height / options.zoom);
        println!(
            "window class {} {rect}, monitor {width}x{height}, view at {}x {}x{}, scale {}",
            class_of(window),
            options.zoom,
            size.0,
            size.1,
            options.scale
        );

        let middle_of = |(x, y): (f64, f64)| ScreenPoint {
            x: rect.left + (f64::from(rect.width) * x) as i32,
            y: rect.top + (f64::from(rect.height) * y) as i32,
        };
        // A browser builds what it answers from only when it is first asked.
        let started = Instant::now();
        let ready = loop {
            let found = |at| matches!(reader.find(window, middle_of(at)), Ok(Found::Text(_)));
            if VIEWS.into_iter().any(found) {
                break true;
            }
            if started.elapsed() >= READY_MAX {
                break false;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        println!("text element {} after {:.0} ms", if ready { "found" } else { "NOT found" }, ms(started.elapsed()));

        let mut medians = Vec::new();
        let mut first_text = None;
        for (i, at) in VIEWS.into_iter().enumerate() {
            let middle = middle_of(at);
            let view = with_margin(ScreenRect {
                left: middle.x - (size.0 / 2) as i32,
                top: middle.y - (size.1 / 2) as i32,
                width: size.0,
                height: size.1,
            });
            match view_block(reader, window, i, middle, &view, options.repeat, first_text.is_none()) {
                Ok(Some(median)) => {
                    medians.extend(median);
                    first_text.get_or_insert((middle, view));
                }
                Ok(None) => {}
                Err(failed) => println!("view {i}: {}", why(&failed)),
            }
        }

        let Some((middle, view)) = first_text else {
            println!("no view found a Document or an Edit with a Text pattern");
            if let Err(failed) = reader.census(window) {
                println!("census: {}", why(&failed));
            }
            return;
        };
        if let Err(failed) = window_block(reader, drawer, window, middle, &view, &rect, options) {
            println!("window: {}", why(&failed));
        }
        match (median(&medians), medians.iter().copied().reduce(f64::max)) {
            (Some(middle), Some(worst)) => println!(
                "stop: a view takes {middle:.0} ms (median of {} views' medians, worst {worst:.0}), limit {LIMIT_MS:.0}: {}",
                medians.len(),
                if middle > LIMIT_MS { "OVER, stop" } else { "passes" }
            ),
            _ => println!("stop: no view with text in it"),
        }
    }

    fn why(failed: &Failed) -> &'static str {
        if failed.hung { "TIMED OUT" } else { "a call failed" }
    }

    /// One place's reads. `None` when there is no text element; else its median ms, where lines
    /// were in the view.
    fn view_block(
        reader: &Reader,
        window: HWND,
        i: usize,
        middle: ScreenPoint,
        view: &ScreenRect,
        repeat: usize,
        compare: bool,
    ) -> Outcome<Option<Option<f64>>> {
        let read = |batched| -> Outcome<std::result::Result<Read, String>> {
            let mut find = 0.0;
            let holder = match clock(&mut find, || reader.find(window, middle))? {
                Found::Text(holder) => holder,
                Found::OtherWindow(class, pid) => return Ok(Err(format!("a window of class {class}, pid {pid}, is in front there"))),
                Found::Nothing => return Ok(Err("no text element".into())),
                Found::Password => return Ok(Err("a password field, or can't tell: not read".into())),
            };
            let mut read = reader.read(&holder, view, view, batched)?;
            read.times.find = find;
            Ok(Ok(read))
        };

        // The first one is listed apart: a browser may only now build what it answers from.
        let first = match read(true)? {
            Ok(read) => read,
            Err(why) => {
                println!("view {i} at {middle}: {why}");
                return Ok(None);
            }
        };
        println!("view {i} at {middle}: first read {} visible ranges, {} lines", first.ranges, first.lines);
        print_times("first", &[first.times]);
        let mut result = None;
        for (name, batched) in [("one call", true), ("one by one", false)] {
            if !batched && !compare {
                continue;
            }
            let mut times = Vec::new();
            let mut last = None;
            for _ in 0..repeat {
                match read(batched)? {
                    Ok(read) => {
                        times.push(read.times);
                        last = Some(read);
                    }
                    Err(why) => println!("view {i}: {why} on a later read"),
                }
            }
            print_times(name, &times);
            if batched && let Some(last) = last {
                print_facts(&last);
                if last.lines > 0 {
                    result = median(&times.iter().map(|t| t.all).collect::<Vec<_>>());
                }
            }
        }
        Ok(Some(result))
    }

    fn print_facts(read: &Read) {
        println!(
            "  {} visible ranges, {} lines looked at (most in a range {}, stuck {}), {} lines read, {} refused, {} \
             split, {} scattered, {} runs{}",
            read.ranges,
            read.looked,
            read.longest,
            read.stuck,
            read.lines,
            read.refused,
            read.split,
            read.scattered,
            read.runs.len(),
            if read.cut { ", CUT at the most lines looked at" } else { "" }
        );
    }

    /// The medians of some reads, part by part.
    fn print_times(name: &str, times: &[Times]) {
        let of = |f: fn(&Times) -> f64| median(&times.iter().map(f).collect::<Vec<_>>()).unwrap_or(f64::NAN);
        let worst = times.iter().map(|t| t.all).fold(0.0, f64::max);
        println!(
            "  {name:<10} {:>6.1} ms (worst {worst:.1}); view done {:.1}; ranges {:.1}, rects {:.1}, guard {:.1}, \
             text {:.1}, attributes {:.1}; find {:.1}",
            of(|t| t.all),
            of(|t| t.view),
            of(|t| t.ranges),
            of(|t| t.rects),
            of(|t| t.guard),
            of(|t| t.text),
            of(|t| t.attributes),
            of(|t| t.find),
        );
    }

    /// The whole window: its reads, then the check of every run.
    fn window_block(
        reader: &Reader,
        drawer: &Drawer,
        window: HWND,
        middle: ScreenPoint,
        view: &ScreenRect,
        rect: &ScreenRect,
        options: &Options,
    ) -> Outcome<()> {
        let Found::Text(holder) = reader.find(window, middle)? else {
            println!("window: the text element is gone");
            return Ok(());
        };
        let mut times = Vec::new();
        for _ in 1..options.repeat {
            times.push(reader.read(&holder, rect, view, true)?.times);
        }
        // The picture before and after the last read: what differs in between was moving.
        let before = Picture::of(window);
        let read = reader.read(&holder, rect, view, true)?;
        let after = Picture::of(window);
        times.push(read.times);
        println!("window: {} lines in the first view", read.in_view);
        print_times("one call", &times);
        print_facts(&read);
        match (before, after) {
            (Some(before), Some(after)) => check_block(reader, drawer, &read.runs, &before, &after, options.scale),
            _ => println!("check: NO PICTURE of the window (it failed or came back in one colour)"),
        }
        Ok(())
    }

    /// What the check said of the runs with one kind of font.
    #[derive(Default)]
    struct Tally {
        passed: usize,
        failed: usize,
        moved: usize,
        covered_passed: usize,
        covered_failed: usize,
        unknown: usize,
        scores: Vec<f64>,
        backgrounds: Vec<f64>,
    }

    fn check_block(reader: &Reader, drawer: &Drawer, runs: &[Run], before: &Picture, after: &Picture, scale: f32) {
        let mut tallies = [Tally::default(), Tally::default()];
        let (mut icon, mut no_look, mut outside, mut width, mut failed, mut changed) = (0, 0, 0, 0, 0, 0);
        let mut fonts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut shown = 0;
        let mut spent = 0.0;
        for whole in runs {
            let run = &whole.words;
            *fonts.entry(run.look.font.as_deref().unwrap_or("(none)")).or_default() += 1;
            let checked = clock(&mut spent, || {
                let cut = after.cut(&run.rect).ok_or(Skip::Outside)?;
                let (drawn, similar) = drawer.draw(run, scale)?;
                // `draw` has made sure of the colour.
                let colour = run.look.colour.ok_or(Skip::NoLook)?;
                Ok((check(&cut, colour, &drawn, similar), similar, cut))
            });
            let (verdict, similar, cut): (Verdict, bool, Cut) = match checked {
                Ok(checked) => checked,
                Err(skip) => {
                    *match skip {
                        Skip::Icon => &mut icon,
                        Skip::NoLook => &mut no_look,
                        Skip::Outside => &mut outside,
                        Skip::Width => &mut width,
                        Skip::Failed => &mut failed,
                    } += 1;
                    continue;
                }
            };
            if before.cut(&run.rect).is_none_or(|b| b.pixels != cut.pixels) {
                changed += 1;
                continue;
            }
            let covered = reader.covered(whole);
            let tally = &mut tallies[usize::from(similar)];
            match (covered, verdict.pass) {
                (Some(true), true) => tally.covered_passed += 1,
                (Some(true), false) => tally.covered_failed += 1,
                (_, true) => tally.passed += 1,
                (_, false) => tally.failed += 1,
            }
            tally.unknown += usize::from(covered.is_none());
            if covered != Some(true) {
                tally.moved += usize::from(verdict.pass && verdict.shift != (0, 0));
                tally.scores.extend(verdict.score.map(f64::from));
                tally.backgrounds.push(f64::from(verdict.background));
            }
            // What needs a look: a covered run that passed, or a clear one that failed.
            let wrong = verdict.pass && covered == Some(true);
            if wrong || (!verdict.pass && covered != Some(true) && shown < 20) {
                shown += usize::from(!wrong);
                println!(
                    "check: {} {} {} pt weight {} {} characters, background {:.0}%, score {}, {}{}",
                    run.rect,
                    run.look.font.as_deref().unwrap_or("(none)"),
                    run.look.points.unwrap_or_default(),
                    run.look.weight.unwrap_or_default(),
                    run.text.chars().count(),
                    verdict.background * 100.0,
                    verdict.score.map_or("none".into(), |s| format!("{s:.2}")),
                    if verdict.pass { "PASSED ALTHOUGH COVERED" } else { "failed" },
                    if similar { ", similar font" } else { "" },
                );
            }
        }

        for (name, tally) in ["own font", "similar font"].into_iter().zip(&tallies) {
            let n = tally.passed + tally.failed;
            println!(
                "check {name}: {n} clear runs, {} passed ({} moved by a pixel), {} failed; score {}; background {}",
                tally.passed,
                tally.moved,
                tally.failed,
                spread_of(&tally.scores),
                spread_of(&tally.backgrounds),
            );
            println!(
                "check {name}: covered runs that passed {}, that failed {}; can't tell whether covered {}",
                tally.covered_passed, tally.covered_failed, tally.unknown
            );
        }
        println!(
            "check not checked: icon or picture {icon}, no size or colour {no_look}, partly outside {outside}, width \
             off {width}, drawing failed {failed}, changed while read {changed}"
        );
        println!("check {spent:.0} ms for {} runs, drawing included", runs.len());
        for (font, count) in fonts {
            println!("font {font:?}: {count} runs");
        }
    }

    /// The lowest, the lowest tenth and the middle.
    fn spread_of(values: &[f64]) -> String {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        match (sorted.first(), sorted.get(sorted.len() / 10), median(values)) {
            (Some(low), Some(tenth), Some(middle)) => {
                format!("lowest {low:.2}, lowest tenth {tenth:.2}, middle {middle:.2}")
            }
            _ => "none".into(),
        }
    }

    /// Real drawing with DirectWrite, into memory: no window and no UI Automation.
    #[cfg(test)]
    mod tests {
        use super::*;

        fn words(text: &str, font: &str, width: u32) -> Words {
            let look = Look {
                font: Some(font.into()),
                points: Some(12.0),
                weight: Some(400),
                italic: Some(false),
                colour: Some([0; 3]),
                underline: Some(0),
            };
            Words { text: text.into(), rect: ScreenRect { left: 0, top: 0, width, height: 21 }, look }
        }

        /// The width the text has by itself.
        fn natural(drawer: &Drawer, text: &str) -> u32 {
            let layout = drawer.layout(&words(text, SIMILAR, 1), SIMILAR, DWRITE_FONT_WEIGHT(400), false, 16.0);
            layout.unwrap().widths[0].round() as u32
        }

        /// `drawn` as a picture in black on white, `down` pixels lower.
        fn cut(drawn: &Coverage, down: usize) -> Cut {
            let mut pixels = vec![[255; 3]; down * drawn.width];
            pixels.extend(drawn.values.iter().map(|c| [((1.0 - c) * 255.0) as u8; 3]));
            pixels.truncate(drawn.width * drawn.height);
            Cut { width: drawn.width, height: drawn.height, pixels }
        }

        fn draw(drawer: &Drawer, words: &Words) -> (Coverage, bool) {
            drawer.draw(words, 1.0).unwrap_or_else(|_| panic!("not drawn"))
        }

        #[test]
        fn drawn_text_matches_itself_and_no_other() {
            let drawer = Drawer::new().unwrap();
            let width = natural(&drawer, "The quick brown fox");
            let (fox, similar) = draw(&drawer, &words("The quick brown fox", SIMILAR, width));
            assert!(!similar);
            // Letters, inside the rectangle: some of it is covered, and none of its edge rows.
            let share = fox.values.iter().sum::<f32>() / fox.values.len() as f32;
            assert!((0.05..0.4).contains(&share), "{share}");
            assert!(fox.values[..fox.width].iter().all(|c| *c < 0.05));

            let verdict = check(&cut(&fox, 0), [0; 3], &fox, false);
            assert!(verdict.pass && verdict.shift == (0, 0), "{verdict:?}");
            assert_eq!(check(&cut(&fox, 1), [0; 3], &fox, false).shift, (0, 1));
            let (other, _) = draw(&drawer, &words("Accept all cookies", SIMILAR, width));
            let verdict = check(&cut(&other, 0), [0; 3], &fox, false);
            assert!(!verdict.pass, "{verdict:?}");
        }

        #[test]
        fn spread_text_reaches_its_width() {
            let drawer = Drawer::new().unwrap();
            let width = natural(&drawer, "Hamburg") * 110 / 100;
            let (drawn, _) = draw(&drawer, &words("Hamburg", SIMILAR, width));
            let last = (0..drawn.width).rev().find(|x| (0..drawn.height).any(|y| drawn.values[y * drawn.width + x] > 0.5));
            assert!(last.unwrap() + 5 >= drawn.width, "{last:?} of {}", drawn.width);
        }

        #[test]
        fn unknown_font_uses_the_similar_one() {
            let drawer = Drawer::new().unwrap();
            let width = natural(&drawer, "Top stories");
            for font in [".", "", "No Such Font 14.1"] {
                assert!(draw(&drawer, &words("Top stories", font, width)).1, "{font:?}");
            }
            assert!(matches!(drawer.draw(&words("Top stories", ".", width * 2), 1.0), Err(Skip::Width)));
            assert!(matches!(drawer.draw(&words("\u{E700}", SIMILAR, 16), 1.0), Err(Skip::Icon)));
        }

        #[test]
        fn size_off_by_the_scale_is_drawn_larger() {
            let drawer = Drawer::new().unwrap();
            let mut run = words("Scaled", SIMILAR, natural(&drawer, "Scaled") * 3 / 2);
            run.rect.height = 32;
            assert!(matches!(drawer.draw(&run, 1.0), Err(Skip::Width)));
            assert!(drawer.draw(&run, 1.5).is_ok());
        }
    }
}

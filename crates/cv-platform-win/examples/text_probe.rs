//! Redrawn text probe (roadmap 14.1, 14.2a, 14.2b, ADR 0061 to 0068). A dev tool for measuring how
//! fast the text on the screen can be read through UI Automation with its fonts, and what the check
//! against the picture says of it; not shipped.
//!
//! The rules it measures are the app's own: cv-core's `text_walk`, `text_check` and `screen_text`.
//! It reads one window of its own desktop and uses no keys, pointer or focus, so it can run with
//! that window on a hidden desktop. It never prints page text, window titles or names of elements:
//! only counts, sizes, fonts, rectangles and times.
//!
//! - `raw check`: whether `FindAll` for an element's children gives what the raw view walker gives.
//! - `place` lines: the page as it is and, with `--scroll 0,15,45,80`, scrolled there with UI
//!   Automation's own scroll call. After a scroll, `after scroll` says what the reads 150, 650, 1150
//!   and 1650 ms later gave.
//! - `view` lines: a view of the magnifier (`--zoom`, 10) at several places in the window, read as
//!   ADR 0066 says: the holder at its middle (or at another point of the view), the walk down the raw
//!   tree by the page's boxes, then each leaf's rectangles, enclosing element, attributes and text,
//!   those in the view first. `ms` is all of it, the finding included; `its view` is when the leaves
//!   in the view itself were read.
//! - `window`: the same for the whole window, with nine times nine points besides, for the check and
//!   for what the views missed.
//! - `check`: every run of the window drawn at 1x with DirectWrite and compared with the window's
//!   picture. `covered` is what `ElementFromPoint` at the run's middle says: an element that neither
//!   holds the run, nor lies around it, nor has the run's words in its own name is on top of it.
//! - `wrong text`: the words of the page's other runs, drawn in each clear run's place and look: they
//!   must fail.
//! - `password`: with `--secret <the test page's password>`, how many runs may hold a password, for
//!   every view, the window, and a view at the middle of every text box. `--around <word>` counts the
//!   runs with a word that stands around the fields, so that reading nothing is no pass.
//! - `census`: where no view found a text element: the kinds of element in the window, and how many
//!   of each have a Text pattern.
//! - `stop`: ADR 0064's rule, a place whose views take over 300 ms.
//!
//! Run: `cargo run --release -p cv-platform-win --example text_probe -- --title <part of a title>`.
//! `--pid` picks the window by its process instead, or as well; `--front` first puts it in front of
//! the other windows of its desktop. `--scale 1.5` for a browser started at 150%, `--repeat` for the
//! reads per view (5), `--timeout` for UI Automation's limit in ms (500, the app's), `--list` for the
//! windows of this desktop.

#[cfg(windows)]
fn main() {
    probe::run();
}

#[cfg(not(windows))]
fn main() {}

/// What the measurements are judged with, unit-tested.
#[path = "common/text_worth.rs"]
mod text_worth;

/// Calls with their failures sorted, and cached properties, as in the hover thread's read.rs.
#[cfg(windows)]
mod uia {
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
    pub static UIA_TIMEOUT_MS: AtomicU32 = AtomicU32::new(500);

    pub struct Failed {
        pub hung: bool,
    }

    fn failed(code: i32, started: Instant) -> Failed {
        let long = started.elapsed().as_millis() >= 2 * u128::from(UIA_TIMEOUT_MS.load(Relaxed));
        Failed { hung: code == UIA_E_TIMEOUT as i32 || long }
    }

    pub fn timed<T>(call: impl FnOnce() -> Result<T>) -> std::result::Result<T, Failed> {
        let started = Instant::now();
        call().map_err(|e| failed(e.code().0, started))
    }

    pub fn timed_opt<T>(call: impl FnOnce() -> Result<T>) -> std::result::Result<Option<T>, Failed> {
        let started = Instant::now();
        match call() {
            Ok(value) => Ok(Some(value)),
            Err(e) if e.code().is_ok() => Ok(None),
            Err(e) => Err(failed(e.code().0, started)),
        }
    }

    pub fn cached_password(element: &IUIAutomationElement) -> Option<bool> {
        unsafe { element.CachedIsPassword() }.ok().map(|b| b.as_bool())
    }

    pub fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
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

#[cfg(windows)]
mod probe {
    use std::{
        collections::BTreeMap,
        ffi::c_void,
        sync::atomic::Ordering::Relaxed,
        time::{Duration, Instant},
    };

    use cv_core::{
        Frame, OutputInfo, ScreenPoint, ScreenRect,
        screen_text::{Look, NoRun, ODD_STYLE, TextRun, WidthFit, baseline, same_pixels, width_fit},
        text_check::{Coverage, Cut, Drawn, Verdict, check},
        text_walk::{
            Children, ElementId, Facts, HOLDER_PARENTS_MAX, Holder, LEAF_LINES_MAX, Leaf, POINT_PARENTS_MAX, READ_MAX,
            Step, StepKind, accepts, find, holder, holder_points, in_order, joined, line_text, points, read_area,
            with_margin, without_slivers,
        },
    };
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
                Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_EMPTY, VT_I4, VT_R8, VT_UNKNOWN},
            },
            UI::{
                Accessibility::{
                    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition,
                    IUIAutomationElement, IUIAutomationScrollPattern, IUIAutomationTextPattern, IUIAutomationTextRange, IUIAutomationTextRange3,
                    IUIAutomationTreeWalker, TextPatternRangeEndpoint_End as END,
                    TextPatternRangeEndpoint_Start as START, TextUnit, TextUnit_Format, TextUnit_Line, TextUnit_Word,
                    TreeScope_Children, TreeScope_Subtree, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
                    UIA_FontNameAttributeId, UIA_FontSizeAttributeId, UIA_FontWeightAttributeId,
                    UIA_ForegroundColorAttributeId, UIA_IsItalicAttributeId, UIA_IsPasswordPropertyId, UIA_OverlineStyleAttributeId,
                    UIA_PROPERTY_ID, UIA_RuntimeIdPropertyId, UIA_ScrollPatternId, UIA_ScrollPatternNoScroll, UIA_StrikethroughStyleAttributeId, UIA_TEXTATTRIBUTE_ID, UIA_TextControlTypeId, UIA_TextPatternId, UIA_UnderlineStyleAttributeId,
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
        text_worth::{ALIKE_MAX, alike, leaks, median},
        uia::{Failed, UIA_TIMEOUT_MS, cached_password, runtime_id, timed, timed_opt},
    };

    /// ADR 0064: a 10x view that takes longer than this stops the phase.
    const LIMIT_MS: f64 = 300.0;
    /// For the whole window, read only for the check: with nine times nine points, and looking into
    /// what is left out.
    const WINDOW_MAX: Duration = Duration::from_secs(20);
    /// This many lines in a row with no new place end the walk through a leaf.
    const NOTHING_NEW_MAX: usize = 10;
    /// The longest text asked for.
    const TEXT_MAX: i32 = 2000;
    /// Draws DirectComposition content too. Not in Microsoft's page for `PrintWindow`.
    const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
    /// How long a window may take to have a text element.
    const READY_MAX: Duration = Duration::from_secs(10);
    /// Where the views' middles are, in parts of the window.
    const VIEWS: [(f64, f64); 6] = [(0.3, 0.3), (0.5, 0.4), (0.7, 0.4), (0.3, 0.6), (0.5, 0.7), (0.6, 0.9)];
    const ATTRIBUTES: [UIA_TEXTATTRIBUTE_ID; 8] = [
        UIA_FontNameAttributeId,
        UIA_FontSizeAttributeId,
        UIA_FontWeightAttributeId,
        UIA_IsItalicAttributeId,
        UIA_ForegroundColorAttributeId,
        UIA_UnderlineStyleAttributeId,
        UIA_StrikethroughStyleAttributeId,
        UIA_OverlineStyleAttributeId,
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
        scroll: Vec<f64>,
        secret: Option<String>,
        around: Option<String>,
    }

    fn options() -> Options {
        let mut options = Options {
            title: None,
            pid: None,
            front: false,
            scale: 1.0,
            zoom: 10,
            repeat: 5,
            list: false,
            scroll: vec![0.0],
            secret: None,
            around: None,
        };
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
                "--scroll" => options.scroll = value().split(',').filter_map(|v| v.parse().ok()).collect(),
                "--secret" => options.secret = Some(value()),
                "--around" => options.around = Some(value()),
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
        whole(&r)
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
        /// Caches in the raw view.
        request: IUIAutomationCacheRequest,
        /// The control view, for finding the holder.
        walker: IUIAutomationTreeWalker,
        /// Every element.
        raw: IUIAutomationTreeWalker,
        everything: IUIAutomationCondition,
        /// The object that stands for "mixed". "Not supported" is another one.
        mixed: IUnknown,
    }

    /// The element that holds the text at a point.
    struct Page {
        element: IUIAutomationElement,
        pattern: IUIAutomationTextPattern,
        facts: Facts,
        id: ElementId,
        rect: ScreenRect,
        /// The elements from the point up to it.
        way: Vec<ElementId>,
    }

    enum Found {
        Text(Box<Page>),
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
        points: f64,
        walk: f64,
        rects: f64,
        enclosing: f64,
        attributes: f64,
        text: f64,
        all: f64,
        /// When the leaves in the view itself were read, from the start.
        view: f64,
    }

    #[derive(Default)]
    struct Read {
        times: Times,
        /// The nine points were asked, as the walk had found nothing.
        asked_points: bool,
        elements: usize,
        passwords: usize,
        failed: usize,
        leaves: usize,
        without_rect: usize,
        /// Leaves whose range has another enclosing element, but the one they are the only child of.
        links: usize,
        /// Leaves whose range has any other enclosing element, or none that can be told: not read.
        foreign: usize,
        /// Leaves read line by line.
        in_lines: usize,
        split: usize,
        /// Text whose rectangles do not join even word by word.
        scattered: usize,
        /// Walks through a leaf left before its end, because the next unit was the same again.
        stuck: usize,
        cut: bool,
        timed_out: bool,
        runs: Vec<Run>,
    }

    /// No `Debug`: the text is never printed.
    struct Run {
        range: IUIAutomationTextRange,
        text: String,
        rect: ScreenRect,
        look: Look,
    }

    impl Run {
        fn text_run(&self) -> std::result::Result<TextRun, NoRun> {
            TextRun::new(&self.text, self.rect, &self.look)
        }
    }

    /// One attribute's value.
    enum Value {
        /// Not supported, or empty.
        Unsaid,
        /// Of a type none of them has.
        Odd,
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
            for property in [
                UIA_ControlTypePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_RuntimeIdPropertyId,
                UIA_BoundingRectanglePropertyId,
            ] {
                unsafe { request.AddProperty(property) }?;
            }
            unsafe {
                request.AddPattern(UIA_TextPatternId)?;
                request.SetTreeFilter(&uia.RawViewCondition()?)?;
            }
            let walker = unsafe { uia.ControlViewWalker() }?;
            let raw = unsafe { uia.RawViewWalker() }?;
            let everything = unsafe { uia.CreateTrueCondition() }?;
            let mixed = unsafe { uia.ReservedMixedAttributeValue() }?;
            Ok(Self { uia, request, walker, raw, everything, mixed })
        }

        fn at(&self, p: ScreenPoint) -> Outcome<Option<IUIAutomationElement>> {
            timed_opt(|| unsafe { self.uia.ElementFromPointBuildCache(POINT { x: p.x, y: p.y }, &self.request) })
        }

        /// ADR 0066: the element that holds the text at the point.
        fn find(&self, window: HWND, p: ScreenPoint) -> Outcome<Found> {
            let root = unsafe { GetAncestor(WindowFromPhysicalPoint(POINT { x: p.x, y: p.y }), GA_ROOT) };
            if root != window {
                return Ok(Found::OtherWindow(class_of(root), pid_of(root)));
            }
            let (mut way, mut steps) = (Vec::new(), Vec::new());
            let mut current = self.at(p)?;
            while let Some(element) = current.take() {
                let password = cached_password(&element);
                let kind = unsafe { element.CachedControlType() }.unwrap_or_default();
                let kind = match () {
                    _ if text_pattern(&element).is_none() || runtime_id(&element).is_none() => StepKind::Other,
                    _ if rect_in_cache(&element).is_none() => StepKind::Other,
                    _ if kind == UIA_DocumentControlTypeId => StepKind::Document,
                    _ if kind == UIA_EditControlTypeId => StepKind::Edit,
                    _ => StepKind::Other,
                };
                steps.push(Step { kind, password });
                way.push(element.clone());
                if password == Some(false) && steps.len() <= HOLDER_PARENTS_MAX {
                    current =
                        timed_opt(|| unsafe { self.walker.GetParentElementBuildCache(&element, &self.request) })?;
                }
            }
            let at = match holder(&steps) {
                Holder::At(at) => at,
                Holder::Password => return Ok(Found::Password),
                Holder::Nothing => return Ok(Found::Nothing),
            };
            let element = way.swap_remove(at);
            let (Some(pattern), Some(id), Some(rect)) =
                (text_pattern(&element), runtime_id(&element), rect_in_cache(&element))
            else {
                return Ok(Found::Nothing);
            };
            let way = way.iter().take(at).filter_map(runtime_id).collect();
            Ok(Found::Text(Box::new(Page { facts: facts(&element), element, pattern, id, rect, way })))
        }

        /// ADR 0064, 0066: the text in and around `view`, followed at `target`. The inner error says
        /// why there is none. `thorough` is for the whole window: `view` itself, with nine times nine
        /// points besides.
        fn read(
            &self,
            window: HWND,
            target: ScreenPoint,
            view: &ScreenRect,
            thorough: bool,
        ) -> Outcome<std::result::Result<Read, String>> {
            let limit = if thorough { WINDOW_MAX } else { READ_MAX };
            let started = Instant::now();
            let mut read = Read::default();
            let mut page = None;
            let mut nothing = String::new();
            for p in holder_points(target, view) {
                match clock(&mut read.times.find, || self.find(window, p))? {
                    Found::Text(found) => {
                        page = Some(found);
                        break;
                    }
                    Found::OtherWindow(class, pid) => {
                        nothing = format!("a window of class {class}, pid {pid}, is in front there");
                    }
                    Found::Nothing => nothing = "no text element".into(),
                    Found::Password => return Ok(Err("a password field, or can't tell: not read".into())),
                }
            }
            let Some(page) = page else { return Ok(Err(nothing)) };
            let area = if thorough { view.intersection(&page.rect) } else { read_area(view, &page.rect) };
            let Some(area) = area else {
                return Ok(Err(format!("the text element at {} does not meet the view", page.rect)));
            };
            let mut kept = page.way.clone();
            if thorough {
                let third = (area.width / 3, area.height / 3);
                let part = |p: &ScreenPoint| ScreenRect {
                    left: p.x - (third.0 / 2) as i32,
                    top: p.y - (third.1 / 2) as i32,
                    width: third.0,
                    height: third.1,
                };
                let at: Vec<_> = points(&area).iter().flat_map(|p| points(&part(p))).collect();
                kept.extend(clock(&mut read.times.points, || self.kept(&page, &at))?);
            }
            let late = || started.elapsed() >= limit;
            let mut asking = 0.0;
            let walked = clock(&mut read.times.walk, || {
                let ask = || clock(&mut asking, || self.kept(&page, &points(&area))).ok();
                find((&page.element, &page.facts), &area, &kept, late, |e| self.children(e), ask)
            });
            read.times.points += asking;
            read.times.walk -= asking;
            read.asked_points = walked.asked_points;
            read.elements = walked.elements;
            read.passwords = walked.passwords;
            read.failed = walked.failed;
            read.leaves = walked.leaves.len();
            read.without_rect = walked.without_rect;
            read.cut = walked.cut;
            read.timed_out = walked.timed_out;
            let (seen, around) = in_order(walked.leaves, view, target);
            let in_view = seen.len();
            for (i, leaf) in seen.iter().chain(&around).enumerate() {
                if i == in_view {
                    read.times.view = ms(started.elapsed());
                }
                if read.timed_out || late() {
                    read.cut |= !read.timed_out;
                    break;
                }
                match self.leaf(&page, leaf, &area, &mut read) {
                    Ok(()) => {}
                    Err(Failed { hung: true }) => read.timed_out = true,
                    Err(_) => read.failed += 1,
                }
            }
            read.times.all = ms(started.elapsed());
            if read.times.view == 0.0 {
                read.times.view = read.times.all;
            }
            Ok(Ok(read))
        }

        /// The runtime ids of the elements around the points, up to the holder.
        fn kept(&self, page: &Page, points: &[ScreenPoint]) -> Outcome<Vec<ElementId>> {
            let mut kept: Vec<ElementId> = Vec::new();
            for p in points {
                let mut current = match self.at(*p) {
                    Ok(element) => element,
                    Err(Failed { hung: true }) => return Err(Failed { hung: true }),
                    Err(_) => None,
                };
                let mut way = Vec::new();
                while let Some(element) = current.take() {
                    let Some(id) = runtime_id(&element) else { break };
                    if id == page.id || kept.contains(&id) {
                        kept.append(&mut way);
                        break;
                    }
                    way.push(id);
                    if way.len() < POINT_PARENTS_MAX {
                        let parent = || unsafe { self.raw.GetParentElementBuildCache(&element, &self.request) };
                        current = match timed_opt(parent) {
                            Ok(parent) => parent,
                            Err(Failed { hung: true }) => return Err(Failed { hung: true }),
                            Err(_) => None,
                        };
                    }
                }
            }
            Ok(kept)
        }

        fn children(&self, element: &IUIAutomationElement) -> Children<IUIAutomationElement> {
            let all = || -> Outcome<Vec<(IUIAutomationElement, Facts)>> {
                let find = || unsafe { element.FindAllBuildCache(TreeScope_Children, &self.everything, &self.request) };
                let Some(found) = timed_opt(find)? else { return Ok(Vec::new()) };
                (0..timed(|| unsafe { found.Length() })?)
                    .map(|i| timed(|| unsafe { found.GetElement(i) }).map(|e| (e.clone(), facts(&e))))
                    .collect()
            };
            match all() {
                Ok(found) => Children::These(found),
                Err(Failed { hung: true }) => Children::TimedOut,
                Err(_) => Children::Failed,
            }
        }

        /// The runs of one leaf in the area. Its range is only the text of elements the walk has
        /// checked: everything from the holder down said `IsPassword` false.
        fn leaf(
            &self,
            page: &Page,
            leaf: &Leaf<IUIAutomationElement>,
            area: &ScreenRect,
            read: &mut Read,
        ) -> Outcome<()> {
            let of_leaf = || timed(|| unsafe { page.pattern.RangeFromChild(&leaf.node) });
            let range = clock(&mut read.times.rects, of_leaf)?;
            let whole = clock(&mut read.times.rects, || rects(&range))?;
            if whole.is_empty() {
                read.without_rect += 1;
                return Ok(());
            }
            if !whole.iter().any(|r| r.intersects(area)) {
                return Ok(());
            }
            let enclosing = clock(&mut read.times.enclosing, || self.enclosing(&range))?;
            if !accepts(leaf, enclosing.as_ref()) {
                read.foreign += 1;
                return Ok(());
            }
            read.links += usize::from(enclosing != leaf.id);
            if joined(&whole).is_some() {
                return self.part(&range, &whole, false, area, read);
            }
            read.in_lines += 1;
            for (line, rects) in self.lines(&range, read)? {
                let (rects, sliver) = without_slivers(&rects);
                if rects.iter().any(|r| r.intersects(area)) {
                    self.part(&line, &rects, sliver, area, read)?;
                }
            }
            Ok(())
        }

        /// The runtime id of the innermost element around `range`.
        fn enclosing(&self, range: &IUIAutomationTextRange) -> Outcome<Option<Vec<i32>>> {
            let element = match range.cast::<IUIAutomationTextRange3>() {
                Ok(range) => timed(|| unsafe { range.GetEnclosingElementBuildCache(&self.request) })?,
                Err(_) => return Ok(None),
            };
            Ok(runtime_id(&element))
        }

        /// A leaf's lines that have a place, with their rectangles.
        #[allow(clippy::type_complexity)]
        fn lines(
            &self,
            range: &IUIAutomationTextRange,
            read: &mut Read,
        ) -> Outcome<Vec<(IUIAutomationTextRange, Vec<ScreenRect>)>> {
            let mut lines: Vec<(IUIAutomationTextRange, Vec<ScreenRect>)> = Vec::new();
            let mut at = timed(|| unsafe { range.Clone() })?;
            timed(|| unsafe { at.MoveEndpointByRange(END, range, START) })?;
            let mut nothing_new = 0;
            for _ in 0..LEAF_LINES_MAX {
                let line = clock(&mut read.times.rects, || next(&at, range, TextUnit_Line, &mut read.stuck))?;
                let Some(line) = line else { return Ok(lines) };
                let rects = clock(&mut read.times.rects, || rects(&line))?;
                // A place it has been before, or nowhere, although the ends say that it is further
                // on: some elements of a page send the walk round for ever.
                if rects.is_empty() || lines.iter().any(|(_, r)| *r == rects) {
                    nothing_new += 1;
                    if nothing_new >= NOTHING_NEW_MAX {
                        read.stuck += 1;
                        return Ok(lines);
                    }
                } else {
                    nothing_new = 0;
                    lines.push((line.clone(), rects));
                }
                at = line;
            }
            read.cut = true;
            Ok(lines)
        }

        /// The runs of one row: all of it, or its parts by Format, then by Word.
        fn part(
            &self,
            row: &IUIAutomationTextRange,
            place: &[ScreenRect],
            sliver: bool,
            area: &ScreenRect,
            read: &mut Read,
        ) -> Outcome<()> {
            if self.run(row, place, sliver, area, read)? {
                return Ok(());
            }
            read.split += 1;
            for format in parts(row, TextUnit_Format, &mut read.times.rects, &mut read.stuck)? {
                let (place, sliver) = without_slivers(&clock(&mut read.times.rects, || rects(&format))?);
                if place.is_empty() || self.run(&format, &place, sliver, area, read)? {
                    continue;
                }
                for word in parts(&format, TextUnit_Word, &mut read.times.rects, &mut read.stuck)? {
                    let (place, sliver) = without_slivers(&clock(&mut read.times.rects, || rects(&word))?);
                    if !place.is_empty() && !self.run(&word, &place, sliver, area, read)? {
                        read.scattered += 1;
                    }
                }
            }
            Ok(())
        }

        /// Reads `range` as one run; false when it has to be split. The text comes last, and only
        /// inside the area.
        fn run(
            &self,
            range: &IUIAutomationTextRange,
            place: &[ScreenRect],
            sliver: bool,
            area: &ScreenRect,
            read: &mut Read,
        ) -> Outcome<bool> {
            let Some(rect) = joined(place) else { return Ok(false) };
            if !rect.intersects(area) {
                return Ok(true);
            }
            let look = clock(&mut read.times.attributes, || attributes(range, &self.mixed))?;
            let Some(look) = look else { return Ok(false) };
            let text = clock(&mut read.times.text, || timed(|| unsafe { range.GetText(TEXT_MAX) }))?.to_string();
            let text = line_text(&text, sliver).to_string();
            if !text.trim().is_empty() {
                read.runs.push(Run { range: range.clone(), text, rect, look });
            }
            Ok(true)
        }

        /// Scrolls the text element at `at` to `percent`; what it then says it is at.
        fn scroll(&self, window: HWND, at: ScreenPoint, percent: f64) -> Outcome<Option<f64>> {
            let Found::Text(page) = self.find(window, at)? else { return Ok(None) };
            let pattern = unsafe { page.element.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) };
            let Ok(pattern) = pattern else { return Ok(None) };
            timed(|| unsafe { pattern.SetScrollPercent(UIA_ScrollPatternNoScroll, percent) })?;
            // Asked at once, a browser still says where it was.
            std::thread::sleep(Duration::from_millis(100));
            timed(|| unsafe { pattern.CurrentVerticalScrollPercent() }).map(Some)
        }

        /// The rectangles of the window's elements with `property` equal to `value`.
        fn places(&self, window: HWND, property: UIA_PROPERTY_ID, value: VARIANT) -> Outcome<Vec<ScreenRect>> {
            let root = timed(|| unsafe { self.uia.ElementFromHandle(window) })?;
            let condition = timed(|| unsafe { self.uia.CreatePropertyCondition(property, &value) })?;
            let found = timed_opt(|| unsafe { root.FindAllBuildCache(TreeScope_Subtree, &condition, &self.request) })?;
            let Some(found) = found else { return Ok(Vec::new()) };
            let mut places = Vec::new();
            for i in 0..timed(|| unsafe { found.Length() })? {
                places.extend(rect_in_cache(&timed(|| unsafe { found.GetElement(i) })?));
            }
            Ok(places)
        }

        /// Whether `FindAll` gives the children the raw view walker gives, for up to 300 elements.
        fn raw_check(&self, window: HWND, at: ScreenPoint) -> Outcome<()> {
            let Found::Text(page) = self.find(window, at)? else { return Ok(()) };
            let (mut waiting, mut looked, mut differ) = (vec![page.element], 0, 0);
            while let Some(element) = waiting.pop()
                && looked < 300
            {
                looked += 1;
                let Children::These(found) = self.children(&element) else { continue };
                let mut walked = Vec::new();
                let mut child =
                    timed_opt(|| unsafe { self.raw.GetFirstChildElementBuildCache(&element, &self.request) })?;
                while let Some(element) = child {
                    walked.push(runtime_id(&element));
                    child = timed_opt(|| unsafe { self.raw.GetNextSiblingElementBuildCache(&element, &self.request) })?;
                }
                differ += usize::from(found.iter().map(|(_, f)| f.id.clone()).ne(walked));
                waiting.extend(found.into_iter().map(|(e, _)| e));
            }
            println!("raw check: {looked} elements, children differ for {differ}");
            Ok(())
        }

        /// The runtime ids of an element and everything around it, itself first.
        fn around(&self, element: IUIAutomationElement) -> Outcome<Vec<Option<Vec<i32>>>> {
            let mut ids = Vec::new();
            let mut current = Some(element);
            while let Some(element) = current.take() {
                ids.push(runtime_id(&element));
                if ids.len() <= POINT_PARENTS_MAX {
                    current = timed_opt(|| unsafe { self.raw.GetParentElementBuildCache(&element, &self.request) })?;
                }
            }
            Ok(ids)
        }

        /// Whether something else lies on the run's middle. `None` when it can't be told.
        fn covered(&self, run: &Run) -> Option<bool> {
            let r = run.rect;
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
            Some(!name.contains(run.text.trim()))
        }

        /// Where no text element was found: every kind of element, and how many have a Text pattern.
        fn census(&self, window: HWND) -> Outcome<()> {
            let started = Instant::now();
            let root = timed(|| unsafe { self.uia.ElementFromHandle(window) })?;
            let all = &self.everything;
            let found = timed_opt(|| unsafe { root.FindAllBuildCache(TreeScope_Subtree, all, &self.request) })?;
            let Some(found) = found else { return Ok(()) };
            let mut kinds: BTreeMap<i32, (usize, usize)> = BTreeMap::new();
            for i in 0..timed(|| unsafe { found.Length() })? {
                let element = timed(|| unsafe { found.GetElement(i) })?;
                let kind = kinds.entry(unsafe { element.CachedControlType() }.map_or(0, |t| t.0)).or_default();
                kind.0 += 1;
                kind.1 += usize::from(text_pattern(&element).is_some());
            }
            println!("census {:.0} ms", ms(started.elapsed()));
            for (kind, (count, text)) in kinds {
                println!("census control type {kind}: {count}, with a Text pattern {text}");
            }
            Ok(())
        }
    }

    fn facts(element: &IUIAutomationElement) -> Facts {
        Facts {
            id: runtime_id(element),
            password: cached_password(element),
            rect: rect_in_cache(element),
            text: unsafe { element.CachedControlType() }.is_ok_and(|t| t == UIA_TextControlTypeId),
        }
    }

    fn text_pattern(element: &IUIAutomationElement) -> Option<IUIAutomationTextPattern> {
        unsafe { element.GetCachedPatternAs(UIA_TextPatternId) }.ok()
    }

    /// `None` when it is empty.
    fn rect_in_cache(element: &IUIAutomationElement) -> Option<ScreenRect> {
        whole(&unsafe { element.CachedBoundingRectangle() }.ok()?)
    }

    fn whole(r: &RECT) -> Option<ScreenRect> {
        (r.right > r.left && r.bottom > r.top).then(|| ScreenRect {
            left: r.left,
            top: r.top,
            width: (r.right - r.left) as u32,
            height: (r.bottom - r.top) as u32,
        })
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
                if parts.len() >= LEAF_LINES_MAX {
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
        let near = |v: f64| v.round() as i32;
        Ok(values
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|r| r[2] >= 1.0 && r[3] >= 1.0)
            .map(|r| ScreenRect { left: near(r[0]), top: near(r[1]), width: near(r[2]) as u32, height: near(r[3]) as u32 })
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

    /// The eight attributes; `None` when one of them is mixed.
    fn attributes(range: &IUIAutomationTextRange, mixed: &IUnknown) -> Outcome<Option<Look>> {
        let values: Vec<VARIANT> = match range.cast::<IUIAutomationTextRange3>() {
            Ok(range3) => elements(timed(|| unsafe { range3.GetAttributeValues(&ATTRIBUTES) })?),
            Err(_) => {
                let one = |id: &UIA_TEXTATTRIBUTE_ID| timed(|| unsafe { range.GetAttributeValue(*id) });
                ATTRIBUTES.iter().map(one).collect::<Outcome<_>>()?
            }
        };
        let mut look = Look::default();
        for (id, value) in ATTRIBUTES.iter().zip(&values) {
            let style = [UIA_UnderlineStyleAttributeId, UIA_StrikethroughStyleAttributeId, UIA_OverlineStyleAttributeId]
                .iter()
                .position(|s| s == id);
            match value_of(value, mixed) {
                Value::Mixed => return Ok(None),
                Value::Unsaid => {}
                value if let Some(style) = style => {
                    let value = if let Value::Int(v) = value { v } else { ODD_STYLE };
                    [&mut look.underline, &mut look.strikethrough, &mut look.overline][style].replace(value);
                }
                Value::Text(v) if *id == UIA_FontNameAttributeId => look.font = Some(v),
                Value::Double(v) if *id == UIA_FontSizeAttributeId => look.points = Some(v),
                Value::Int(v) if *id == UIA_FontWeightAttributeId => look.weight = Some(v),
                Value::Bool(v) if *id == UIA_IsItalicAttributeId => look.italic = Some(v),
                // A COLORREF: red in the lowest byte.
                Value::Int(v) if *id == UIA_ForegroundColorAttributeId => {
                    let [r, g, b, _] = v.to_le_bytes();
                    look.colour = Some([r, g, b]);
                }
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
                VT_UNKNOWN | VT_EMPTY => Value::Unsaid,
                _ => Value::Odd,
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

    /// The window's picture, as if it were a monitor's.
    struct Picture {
        frame: Frame,
        place: OutputInfo,
    }

    impl Picture {
        /// `None` when it can't be made, or comes back in one colour.
        fn of(window: HWND) -> Option<Self> {
            let rect = rect_of(window)?;
            let dib = Dib::new(rect.width as usize, rect.height as usize).ok()?;
            if !unsafe { PrintWindow(window, dib.dc, PW_RENDERFULLCONTENT) }.as_bool() {
                return None;
            }
            let pixels = dib.pixels();
            let first = pixels[pixels.len() / 2];
            let blank = pixels.iter().filter(|p| **p != first).count() < pixels.len() / 1000;
            let ScreenRect { left, top, width, height } = rect;
            (!blank).then(|| Self {
                frame: Frame { width, height, data: pixels.as_flattened().to_vec(), output: 0 },
                place: OutputInfo { idx: 0, left, top, width, height },
            })
        }

        fn cut(&self, rect: &ScreenRect) -> Option<Cut> {
            Cut::of(&self.frame, &self.place, rect)
        }
    }

    /// Draws runs at 1x, black on white, with DirectWrite's grey antialiasing.
    struct Drawer {
        dwrite: IDWriteFactory,
        fonts: IDWriteFontCollection,
        target: ID2D1DCRenderTarget,
        black: ID2D1SolidColorBrush,
    }

    /// Why a run was not checked.
    enum Skip {
        No(NoRun),
        NotInstalled,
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

        /// The run at 1x in a picture as big as its rectangle, without its underline.
        fn draw(&self, run: &TextRun, scale: f32) -> std::result::Result<Drawn, Skip> {
            let (ascent, descent) =
                self.font(&run.font, DWRITE_FONT_WEIGHT(run.weight.into()), run.italic).ok_or(Skip::NotInstalled)?;
            let mut size_px = run.size_px;
            let layout = |size_px| self.layout(run, size_px).map_err(|_| Skip::Failed);
            let mut text = layout(size_px)?;
            let mut fit = width_fit(text.widths, run.rect.width, scale);
            if fit == WidthFit::Rescale {
                size_px *= scale;
                text = layout(size_px)?;
                fit = width_fit(text.widths, run.rect.width, 1.0);
            }
            let WidthFit::Spread(all) = fit else { return Err(Skip::Width) };
            let spread = all / text.whole.length.max(1) as f32;
            let baseline = baseline(run.rect.height, ascent, descent, size_px);
            let coverage = text.spread(spread).and_then(|()| self.picture(&text, &run.rect, baseline));
            Ok(Drawn { coverage: coverage.map_err(|_| Skip::Failed)?, baseline, size_px, spread })
        }

        fn layout(&self, run: &TextRun, size_px: f32) -> Result<Text> {
            let style = if run.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
            let text: Vec<u16> = run.text.encode_utf16().collect();
            let whole = DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 };
            unsafe {
                let format = self.dwrite.CreateTextFormat(
                    &HSTRING::from(run.font.as_str()),
                    None::<&IDWriteFontCollection>,
                    DWRITE_FONT_WEIGHT(run.weight.into()),
                    style,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_px,
                    w!(""),
                )?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let layout = self.dwrite.CreateTextLayout(&text, &format, 1.0e5, 1.0e4)?;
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

        /// `text` in a picture as big as `rect`, its letters standing on row `baseline`.
        fn picture(&self, text: &Text, rect: &ScreenRect, baseline: i32) -> Result<Coverage> {
            let (width, height) = (rect.width as usize, rect.height as usize);
            // Direct2D puts a line's baseline on a whole pixel: the nearest is the one wanted.
            let top = (baseline as f32 - text.baseline).round() as i32;
            // Room above, as the layout may start over the rectangle's top.
            let room = top.unsigned_abs() as usize;
            let dib = Dib::new(width, height + 2 * room)?;
            let part = RECT { left: 0, top: room as i32 + top, right: width as i32, bottom: dib.height as i32 };
            // SAFETY: as in `pixels`; nothing else reads it here. White, where nothing is drawn.
            unsafe { std::ptr::write_bytes(dib.bits, 0xFF, dib.width * dib.height * 4) };
            unsafe {
                self.target.BindDC(dib.dc, &part)?;
                self.target.BeginDraw();
                self.target.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
                self.target.DrawTextLayout(Default::default(), &text.layout, &self.black, D2D1_DRAW_TEXT_OPTIONS_NONE);
                self.target.EndDraw(None, None)?;
            }
            let values = dib.pixels()[room * width..][..height * width].iter();
            let values = values.map(|p| 1.0 - f32::from(p[1]) / 255.0).collect();
            Ok(Coverage { width, height, values })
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
        /// Adds `each` after every character (ADR 0062).
        fn spread(&self, each: f32) -> Result<()> {
            let layout: IDWriteTextLayout1 = self.layout.cast()?;
            unsafe { layout.SetCharacterSpacing(0.0, each, 0.0, self.whole) }
        }
    }

    // ── What is measured ─────────────────────────────────────────────────────────

    /// How many were tried and how many of those passed.
    #[derive(Default, Clone, Copy)]
    struct Count {
        passed: usize,
        tried: usize,
    }

    impl Count {
        fn add(&mut self, pass: bool) {
            self.tried += 1;
            self.passed += usize::from(pass);
        }

        fn join(&mut self, other: Count) {
            self.passed += other.passed;
            self.tried += other.tried;
        }
    }

    impl std::fmt::Display for Count {
        fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "{} of {}", self.passed, self.tried)
        }
    }

    /// How many runs with the page's own words passed the check, and how many with other words.
    #[derive(Default, Clone, Copy)]
    struct Worth {
        right: Count,
        wrong: Count,
    }

    impl Worth {
        fn join(&mut self, other: &Worth) {
            self.right.join(other.right);
            self.wrong.join(other.wrong);
        }

        fn print(&self, name: &str) {
            println!("{name}: right text kept {}, wrong text let through {}", self.right, self.wrong);
        }
    }

    /// The window that is measured.
    struct Target<'a> {
        window: HWND,
        rect: ScreenRect,
        /// A view's size.
        size: (u32, u32),
        options: &'a Options,
    }

    impl Target<'_> {
        fn at(&self, (x, y): (f64, f64)) -> ScreenPoint {
            ScreenPoint {
                x: self.rect.left + (f64::from(self.rect.width) * x) as i32,
                y: self.rect.top + (f64::from(self.rect.height) * y) as i32,
            }
        }

        /// The view around `middle`.
        fn view(&self, middle: ScreenPoint) -> ScreenRect {
            ScreenRect {
                left: middle.x - (self.size.0 / 2) as i32,
                top: middle.y - (self.size.1 / 2) as i32,
                width: self.size.0,
                height: self.size.1,
            }
        }
    }

    fn measure(reader: &Reader, drawer: &Drawer, window: HWND, options: &Options) {
        let (Some(rect), Some((width, height))) = (rect_of(window), monitor_size(window)) else {
            println!("the window has no size");
            return;
        };
        let target = Target { window, rect, size: (width / options.zoom, height / options.zoom), options };
        println!(
            "window class {} {rect}, monitor {width}x{height}, view at {}x {}x{}, scale {}",
            class_of(window),
            options.zoom,
            target.size.0,
            target.size.1,
            options.scale
        );
        ready(reader, &target);
        let middle = target.at((0.5, 0.5));
        if let Err(failed) = reader.raw_check(window, middle) {
            println!("raw check: {}", why(&failed));
        }

        let mut stops = Vec::new();
        let mut worth = Worth::default();
        for (i, percent) in options.scroll.iter().enumerate() {
            // The page as it was loaded needs no scrolling.
            if i > 0 || *percent > 0.0 {
                match reader.scroll(window, middle, *percent) {
                    Ok(Some(now)) => println!("place {percent}%: scrolled, now at {now:.1}%"),
                    Ok(None) => {
                        println!("place {percent}%: can't be scrolled, not measured");
                        continue;
                    }
                    Err(failed) => {
                        println!("place {percent}%: {}", why(&failed));
                        continue;
                    }
                }
                after_scroll(reader, drawer, &target);
            } else {
                println!("place {percent}%: as loaded");
            }
            let medians = measure_place(reader, drawer, &target, &mut worth);
            stops.push((*percent, medians));
        }
        if let Some(secret) = &options.secret {
            text_boxes(reader, &target, secret);
        }
        worth.print("all places");
        for (percent, medians) in stops {
            match (median(&medians), medians.iter().copied().reduce(f64::max)) {
                (Some(middle), Some(worst)) => println!(
                    "stop {percent}%: a view takes {middle:.0} ms (median of {} views' medians, lowest {:.0}, highest \
                     {worst:.0}), limit {LIMIT_MS:.0}: {}",
                    medians.len(),
                    medians.iter().copied().fold(f64::MAX, f64::min),
                    if middle > LIMIT_MS { "OVER, stop" } else { "passes" }
                ),
                _ => println!("stop {percent}%: no view with text in it"),
            }
        }
    }

    /// Waits for text with a place: a browser builds what it answers from only when it is first
    /// asked, and gives the elements before their rectangles.
    fn ready(reader: &Reader, target: &Target) {
        let started = Instant::now();
        let mut found = false;
        while !found && started.elapsed() < READY_MAX {
            found = VIEWS.into_iter().any(|at| {
                let middle = target.at(at);
                let read = reader.read(target.window, middle, &target.view(middle), false);
                matches!(read, Ok(Ok(read)) if !read.runs.is_empty())
            });
            if !found {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        println!("text {} after {:.0} ms", if found { "found" } else { "NOT found" }, ms(started.elapsed()));
    }

    fn why(failed: &Failed) -> &'static str {
        if failed.hung { "TIMED OUT" } else { "a call failed" }
    }

    /// What the reads right after a scroll give (ADR 0065's second read).
    fn after_scroll(reader: &Reader, drawer: &Drawer, target: &Target) {
        let started = Instant::now();
        let middle = target.at((0.5, 0.5));
        for at in [150, 650, 1150, 1650] {
            std::thread::sleep(Duration::from_millis(at).saturating_sub(started.elapsed()));
            let read = match reader.read(target.window, middle, &target.view(middle), false) {
                Ok(Ok(read)) => read,
                Ok(Err(why)) => {
                    println!("after scroll {at} ms: {why}");
                    continue;
                }
                Err(failed) => {
                    println!("after scroll {at} ms: {}", why(&failed));
                    continue;
                }
            };
            let picture = Picture::of(target.window);
            let matched = |run: &&Run| {
                let Ok(run) = run.text_run() else { return false };
                let cut = picture.as_ref().and_then(|p| p.cut(&run.rect));
                let (Ok(drawn), Some(cut)) = (drawer.draw(&run, target.options.scale), cut) else { return false };
                check(&cut, run.colour, &drawn, run.underline).fit.is_some()
            };
            println!(
                "after scroll {at} ms: {:.0} ms, {} leaves, {} without a rectangle, {} runs, {} match the picture{}",
                read.times.all,
                read.leaves,
                read.without_rect,
                read.runs.len(),
                read.runs.iter().filter(matched).count(),
                if read.timed_out { ", TIMED OUT" } else { "" },
            );
        }
    }

    /// One place of the page: its views' reads and the check of the window. The views' medians.
    fn measure_place(reader: &Reader, drawer: &Drawer, target: &Target, worth: &mut Worth) -> Vec<f64> {
        let fields = target.options.secret.as_ref().map(|_| {
            reader.places(target.window, UIA_IsPasswordPropertyId, true.into()).unwrap_or_else(|failed| {
                println!("password: the fields can't be looked for: {}", why(&failed));
                Vec::new()
            })
        });
        if let Some(fields) = &fields {
            println!("password: {} fields on the page", fields.len());
        }
        let mut medians = Vec::new();
        let mut first = None;
        let mut views = Vec::new();
        for (i, at) in VIEWS.into_iter().enumerate() {
            let middle = target.at(at);
            match view_block(reader, target, i, middle, fields.as_deref()) {
                Ok(Some((median, seen))) => {
                    medians.extend(median);
                    views.push((i, middle, seen));
                    first.get_or_insert(middle);
                }
                Ok(None) => {}
                Err(failed) => println!("view {i}: {}", why(&failed)),
            }
        }
        let Some(middle) = first else {
            println!("no view found a Document or an Edit with a Text pattern");
            if let Err(failed) = reader.census(target.window) {
                println!("census: {}", why(&failed));
            }
            return medians;
        };
        match window_block(reader, drawer, target, middle, fields.as_deref(), &views) {
            Ok(here) => worth.join(&here),
            Err(failed) => println!("window: {}", why(&failed)),
        }
        medians
    }

    /// How many of a read's runs may hold a password.
    fn password_line(name: &str, read: &Read, fields: &[ScreenRect], options: &Options) {
        let secret = options.secret.as_deref().unwrap_or_default();
        let leaked = read.runs.iter().filter(|r| leaks(&r.text, &r.rect, fields, secret)).count();
        println!(
            "password {name}: {} runs, {leaked} may hold a password{}; {} elements dropped",
            read.runs.len(),
            if leaked > 0 { " STOP" } else { "" },
            read.passwords
        );
        if let Some(word) = &options.around {
            let around = read.runs.iter().filter(|r| r.text.contains(word.as_str())).count();
            println!("password {name}: {around} runs hold the word that stands around the fields");
        }
    }

    /// A view at the middle of every text box, password fields with them.
    fn text_boxes(reader: &Reader, target: &Target, secret: &str) {
        let boxes = reader
            .places(target.window, UIA_ControlTypePropertyId, UIA_EditControlTypeId.0.into())
            .and_then(|b| Ok((b, reader.places(target.window, UIA_IsPasswordPropertyId, true.into())?)));
        let (boxes, fields) = match boxes {
            Ok(both) => both,
            Err(failed) => {
                println!("text boxes: {}", why(&failed));
                return;
            }
        };
        for (i, r) in boxes.iter().enumerate() {
            let middle = ScreenPoint { x: r.left + (r.width / 2) as i32, y: r.top + (r.height / 2) as i32 };
            let kind = if fields.contains(r) { "password field" } else { "text box" };
            match reader.read(target.window, middle, &target.view(middle), false) {
                Ok(Ok(read)) => {
                    let leaked = read.runs.iter().filter(|r| leaks(&r.text, &r.rect, &fields, secret)).count();
                    println!(
                        "text box {i} ({kind}): {} elements, {} leaves, {} runs, {leaked} may hold a password{}",
                        read.elements,
                        read.leaves,
                        read.runs.len(),
                        if leaked > 0 { " STOP" } else { "" }
                    );
                }
                Ok(Err(why)) => println!("text box {i} ({kind}): {why}"),
                Err(failed) => println!("text box {i} ({kind}): {}", why(&failed)),
            }
        }
    }

    /// One place's reads. `None` when there is no text element; else its median ms, where runs
    /// were in the view, and the rectangles of those runs.
    #[allow(clippy::type_complexity)]
    fn view_block(
        reader: &Reader,
        target: &Target,
        i: usize,
        middle: ScreenPoint,
        fields: Option<&[ScreenRect]>,
    ) -> Outcome<Option<(Option<f64>, Vec<ScreenRect>)>> {
        let view = target.view(middle);
        let read = || reader.read(target.window, middle, &view, false);
        // The first one is listed apart: a browser may only now build what it answers from.
        let first = match read()? {
            Ok(read) => read,
            Err(why) => {
                println!("view {i} at {middle}: {why}");
                return Ok(None);
            }
        };
        println!("view {i} at {middle}: first read {:.1} ms, {} runs", first.times.all, first.runs.len());
        let mut times = Vec::new();
        let mut last = first;
        for _ in 0..target.options.repeat {
            match read()? {
                Ok(read) => {
                    times.push(read.times);
                    last = read;
                }
                Err(why) => println!("view {i}: {why} on a later read"),
            }
        }
        print_times(&times);
        print_facts(&last);
        if let Some(fields) = fields {
            password_line(&format!("view {i}"), &last, fields, target.options);
        }
        let all: Vec<f64> = times.iter().map(|t| t.all).collect();
        // A read that ended early says nothing of how long the view takes.
        let took = if last.runs.is_empty() && !last.timed_out && !last.cut { None } else { median(&all) };
        Ok(Some((took, last.runs.iter().map(|r| r.rect).collect())))
    }

    fn print_facts(read: &Read) {
        println!(
            "  {} elements ({} dropped as password, {} failed), {} leaves ({} without a rectangle, {} links, {} foreign, \
             {} in lines, stuck {}), {} split, {} scattered, {} runs{}{}{}",
            read.elements,
            read.passwords,
            read.failed,
            read.leaves,
            read.without_rect,
            read.links,
            read.foreign,
            read.in_lines,
            read.stuck,
            read.split,
            read.scattered,
            read.runs.len(),
            if read.asked_points { ", the nine points asked" } else { "" },
            if read.cut { ", CUT by a limit" } else { "" },
            if read.timed_out { ", TIMED OUT" } else { "" },
        );
    }

    /// The medians of some reads, part by part.
    fn print_times(times: &[Times]) {
        let of = |f: fn(&Times) -> f64| median(&times.iter().map(f).collect::<Vec<_>>()).unwrap_or(f64::NAN);
        let worst = times.iter().map(|t| t.all).fold(0.0, f64::max);
        println!(
            "  {:.1} ms (worst {worst:.1}), its view {:.1}; find {:.1}, points {:.1}, walk {:.1}, rects {:.1}, enclosing {:.1}, \
             attributes {:.1}, text {:.1}",
            of(|t| t.all),
            of(|t| t.view),
            of(|t| t.find),
            of(|t| t.points),
            of(|t| t.walk),
            of(|t| t.rects),
            of(|t| t.enclosing),
            of(|t| t.attributes),
            of(|t| t.text),
        );
    }

    /// The whole window, read for the check of every run.
    fn window_block(
        reader: &Reader,
        drawer: &Drawer,
        target: &Target,
        middle: ScreenPoint,
        fields: Option<&[ScreenRect]>,
        views: &[(usize, ScreenPoint, Vec<ScreenRect>)],
    ) -> Outcome<Worth> {
        // The picture before and after the read: what differs in between was moving.
        let before = Picture::of(target.window);
        let read = match reader.read(target.window, middle, &target.rect, true)? {
            Ok(read) => read,
            Err(why) => {
                println!("window: {why}");
                return Ok(Worth::default());
            }
        };
        let after = Picture::of(target.window);
        println!("window: one read");
        print_times(&[read.times]);
        print_facts(&read);
        if let Some(fields) = fields {
            password_line("window", &read, fields, target.options);
        }
        for (i, middle, seen) in views {
            let area = with_margin(&target.view(*middle));
            let here = read.runs.iter().map(|r| r.rect).filter(|r| r.intersects(&area));
            let (all, missed) = here.fold((0, 0), |(n, m), r| (n + 1, m + usize::from(!seen.contains(&r))));
            println!("view {i}: {missed} of the window's {all} runs there were missed");
        }
        match (before, after) {
            (Some(before), Some(after)) => {
                Ok(check_block(reader, drawer, &read.runs, &before, &after, target.options.scale))
            }
            _ => {
                println!("check: NO PICTURE of the window (it failed or came back in one colour)");
                Ok(Worth::default())
            }
        }
    }

    /// What the check said of the runs.
    #[derive(Default)]
    struct Tally {
        passed: usize,
        failed: usize,
        moved: usize,
        /// Those that failed only for one of their parts (ADR 0068).
        by_parts: usize,
        /// Those said to be underlined that passed, and that did not.
        underlined: Count,
        covered_passed: usize,
        covered_failed: usize,
        unknown: usize,
        scores: Vec<f64>,
        inks: Vec<f64>,
        part_inks: Vec<f64>,
        part_grounds: Vec<f64>,
    }

    fn check_block(
        reader: &Reader,
        drawer: &Drawer,
        runs: &[Run],
        before: &Picture,
        after: &Picture,
        scale: f32,
    ) -> Worth {
        let mut tally = Tally::default();
        let mut skipped: BTreeMap<&str, usize> = BTreeMap::new();
        let mut fonts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut shown = 0;
        let mut spent = 0.0;
        // The places where other words are tried: nothing on top, and not moving.
        let mut clear = Vec::new();
        for whole in runs {
            *fonts.entry(whole.look.font.as_deref().unwrap_or("(none)")).or_default() += 1;
            let checked = clock(&mut spent, || {
                let run = whole.text_run().map_err(Skip::No)?;
                let cut = after.cut(&run.rect).ok_or(Skip::Outside)?;
                let drawn = drawer.draw(&run, scale)?;
                Ok((check(&cut, run.colour, &drawn, run.underline), run, cut))
            });
            let (verdict, run, cut): (Verdict, TextRun, Cut) = match checked {
                Ok(checked) => checked,
                Err(skip) => {
                    let why = match skip {
                        Skip::No(NoRun::Blank) => "blank",
                        Skip::No(NoRun::Icon) => "icon or picture",
                        Skip::No(NoRun::Font) => "font not named",
                        Skip::No(NoRun::Look) => "no size or colour",
                        Skip::No(NoRun::Lines) => "lines other than a plain underline",
                        Skip::NotInstalled => "font not installed",
                        Skip::Outside => "partly outside",
                        Skip::Width => "width off",
                        Skip::Failed => "drawing failed",
                    };
                    *skipped.entry(why).or_default() += 1;
                    continue;
                }
            };
            if !same_pixels(&before.frame, &after.frame, &after.place, &run.rect) {
                *skipped.entry("changed while read").or_default() += 1;
                continue;
            }
            let pass = verdict.fit.is_some();
            let covered = reader.covered(whole);
            match (covered, pass) {
                (Some(true), true) => tally.covered_passed += 1,
                (Some(true), false) => tally.covered_failed += 1,
                (_, true) => tally.passed += 1,
                (_, false) => tally.failed += 1,
            }
            tally.unknown += usize::from(covered.is_none());
            // What needs a look: a covered run that passed, or a clear one that failed.
            let wrong = pass && covered == Some(true);
            if wrong || (!pass && covered != Some(true) && shown < 20) {
                shown += usize::from(!wrong);
                let of = |v: Option<f32>| v.map_or("none".into(), |v| format!("{v:.2}"));
                println!(
                    "check: {} {} {} px weight {}{} {} characters, background {:.0}%, score {}, ink {}, parts {} {}, {}",
                    run.rect,
                    run.font,
                    run.size_px,
                    run.weight,
                    if run.underline { " underlined" } else { "" },
                    run.text.chars().count(),
                    verdict.share * 100.0,
                    of(verdict.score),
                    of(verdict.ink),
                    of(verdict.parts.map(|p| p.ink)),
                    of(verdict.parts.map(|p| p.ground)),
                    if wrong { "PASSED ALTHOUGH COVERED" } else { "failed" },
                );
            }
            if covered != Some(true) {
                tally.moved += usize::from(verdict.fit.is_some_and(|f| f.shift != (0, 0)));
                tally.by_parts += usize::from(!pass && verdict.parts.is_some());
                if run.underline {
                    tally.underlined.add(pass);
                }
                tally.scores.extend(verdict.score.map(f64::from));
                tally.inks.extend(verdict.ink.map(f64::from));
                tally.part_inks.extend(verdict.parts.map(|p| f64::from(p.ink)));
                tally.part_grounds.extend(verdict.parts.map(|p| f64::from(p.ground)));
                clear.push((run, cut, pass));
            }
        }

        println!(
            "check: {} clear runs, {} passed ({} moved by a pixel), {} failed, {} of them only by their parts; \
             underlined {} passed; score {}; ink {}",
            tally.passed + tally.failed,
            tally.passed,
            tally.moved,
            tally.failed,
            tally.by_parts,
            tally.underlined,
            spread_of(&tally.scores),
            spread_of(&tally.inks),
        );
        let highest = |values: &[f64]| values.iter().copied().fold(0.0, f64::max);
        println!(
            "check: worst square: ink off by {:.2}, ground of another colour {:.2}",
            highest(&tally.part_inks),
            highest(&tally.part_grounds)
        );
        println!(
            "check: covered runs that passed {}, that failed {}; can't tell whether covered {}",
            tally.covered_passed, tally.covered_failed, tally.unknown
        );
        for (why, count) in skipped {
            println!("check: not checked, {why}: {count}");
        }
        println!("check {spent:.0} ms for {} runs, drawing included", runs.len());
        for (font, count) in fonts {
            println!("font {font:?}: {count} runs");
        }

        let mut texts: Vec<String> = runs.iter().filter_map(|r| r.text_run().ok()).map(|r| r.text).collect();
        texts.sort_unstable();
        texts.dedup();
        let worth = wrong_text(drawer, &clear, &texts, scale);
        worth.print("wrong text");
        worth
    }

    /// Draws the page's other texts in each clear run's place and look (ADR 0065). Those that do
    /// not fit its width are not counted: the width limits refuse them before the check.
    fn wrong_text(drawer: &Drawer, clear: &[(TextRun, Cut, bool)], texts: &[String], scale: f32) -> Worth {
        let mut worth = Worth::default();
        // The lengths of the wrong texts that passed.
        let mut lengths = Vec::new();
        for (run, cut, pass) in clear {
            worth.right.add(*pass);
            for text in texts.iter().filter(|t| alike(t, &run.text) <= ALIKE_MAX) {
                let other = TextRun { text: text.clone(), ..run.clone() };
                let Ok(drawn) = drawer.draw(&other, scale) else { continue };
                let pass = check(cut, run.colour, &drawn, run.underline).fit.is_some();
                worth.wrong.add(pass);
                if pass {
                    lengths.push(text.trim().chars().count());
                }
            }
        }
        lengths.sort_unstable();
        println!("wrong text: characters in those let through: {lengths:?}");
        worth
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

        const FONT: &str = "Segoe UI";

        fn run(text: &str, font: &str, width: u32) -> TextRun {
            let look = Look { font: Some(font.into()), points: Some(12.0), colour: Some([0; 3]), ..Look::default() };
            TextRun::new(text, ScreenRect { left: 0, top: 0, width, height: 21 }, &look).unwrap()
        }

        /// The width the text has by itself.
        fn natural(drawer: &Drawer, text: &str) -> u32 {
            drawer.layout(&run(text, FONT, 1), 16.0).unwrap().widths[0].round() as u32
        }

        /// `drawn` as a picture in black on white, `down` pixels lower, with a line across `line`.
        fn cut(drawn: &Coverage, down: usize, line: std::ops::Range<usize>) -> Cut {
            let mut pixels = vec![[255; 3]; down * drawn.width];
            pixels.extend(drawn.values.iter().map(|c| [((1.0 - c) * 255.0) as u8; 3]));
            pixels.truncate(drawn.width * drawn.height);
            pixels[line.start * drawn.width..line.end * drawn.width].fill([0; 3]);
            Cut { width: drawn.width, height: drawn.height, pixels }
        }

        fn draw(drawer: &Drawer, run: &TextRun) -> Drawn {
            drawer.draw(run, 1.0).unwrap_or_else(|_| panic!("not drawn"))
        }

        #[test]
        fn drawn_text_matches_itself_and_no_other() {
            let drawer = Drawer::new().unwrap();
            let width = natural(&drawer, "The quick brown fox");
            let fox = draw(&drawer, &run("The quick brown fox", FONT, width));
            // Letters, inside the rectangle: some of it is covered, and none of its edge rows.
            let values = &fox.coverage.values;
            let share = values.iter().sum::<f32>() / values.len() as f32;
            assert!((0.05..0.4).contains(&share), "{share}");
            assert!(values[..fox.coverage.width].iter().all(|c| *c < 0.05));

            let look = |cut: &Cut| check(cut, [0; 3], &fox, false);
            let verdict = look(&cut(&fox.coverage, 0, 0..0));
            assert_eq!(verdict.fit.map(|f| f.shift), Some((0, 0)), "{verdict:?}");
            assert_eq!(look(&cut(&fox.coverage, 1, 0..0)).fit.map(|f| f.shift), Some((0, 1)));
            let other = draw(&drawer, &run("Accept all cookies", FONT, width));
            let verdict = look(&cut(&other.coverage, 0, 0..0));
            assert_eq!(verdict.fit, None, "{verdict:?}");
        }

        #[test]
        fn letters_stand_on_the_baseline() {
            let drawer = Drawer::new().unwrap();
            // Flat feet, nothing below them.
            let drawn = draw(&drawer, &run("HILTI", FONT, natural(&drawer, "HILTI")));
            let Coverage { width, values, .. } = &drawn.coverage;
            let row = |y: usize| values[y * width..][..*width].iter().sum::<f32>();
            let baseline = drawn.baseline as usize;
            assert!(row(baseline - 1) > 5.0 && row(baseline) < 1.0, "{} {}", row(baseline - 1), row(baseline));
        }

        #[test]
        fn an_underline_is_found_where_the_picture_has_it() {
            let drawer = Drawer::new().unwrap();
            let link = draw(&drawer, &run("Privacy policy", FONT, natural(&drawer, "Privacy policy")));
            let from = link.baseline as usize + 2;
            let verdict = check(&cut(&link.coverage, 0, from..from + 1), [0; 3], &link, true);
            assert_eq!(verdict.fit.and_then(|f| f.underline), Some((2, 1)), "{verdict:?}");
            assert_eq!(check(&cut(&link.coverage, 0, 0..0), [0; 3], &link, true).fit, None);
        }

        #[test]
        fn spread_text_reaches_its_width() {
            let drawer = Drawer::new().unwrap();
            let width = natural(&drawer, "Hamburg") * 110 / 100;
            let drawn = draw(&drawer, &run("Hamburg", FONT, width));
            assert!(drawn.spread > 0.5);
            let Coverage { width, height, values } = &drawn.coverage;
            let last = (0..*width).rev().find(|x| (0..*height).any(|y| values[y * width + x] > 0.5));
            assert!(last.unwrap() + 5 >= *width, "{last:?} of {width}");
        }

        #[test]
        fn a_font_not_installed_is_not_drawn() {
            let drawer = Drawer::new().unwrap();
            let run = run("Top stories", "No Such Font 14.1", natural(&drawer, "Top stories"));
            assert!(matches!(drawer.draw(&run, 1.0), Err(Skip::NotInstalled)));
        }

        #[test]
        fn size_off_by_the_scale_is_drawn_larger() {
            let drawer = Drawer::new().unwrap();
            let mut run = run("Scaled", FONT, natural(&drawer, "Scaled") * 3 / 2);
            run.rect.height = 32;
            assert!(matches!(drawer.draw(&run, 1.0), Err(Skip::Width)));
            assert_eq!(drawer.draw(&run, 1.5).map_or(0.0, |d| d.size_px), 24.0);
        }
    }
}

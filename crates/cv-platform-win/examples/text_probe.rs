//! Redrawn text probe (roadmap 14.1, 14.2a, ADR 0061, 0063 to 0065). A dev tool for measuring how
//! fast the text on the screen can be read through UI Automation with its fonts, and what the check
//! against the picture says of it; not shipped.
//!
//! It reads one window of its own desktop and uses no keys, pointer or focus, so it can run with
//! that window on a hidden desktop (`scripts/verify/t-14.2a.ps1`). It never prints page text, window
//! titles or names of elements: only counts, sizes, fonts, rectangles and times.
//!
//! - `raw check`: whether `FindAll` for an element's children gives what the raw view walker gives.
//! - `place` lines: the page as it is and, with `--scroll 0,15,45,80`, scrolled there with UI
//!   Automation's own scroll call. After a scroll, `after scroll` says what the reads 150, 650, 1150
//!   and 1650 ms later gave.
//! - `view` lines: a view of the magnifier (`--zoom`, 10) at several places in the window, read as
//!   ADR 0064 says: the Document or Edit with a Text pattern at its middle (at most 32 control-view
//!   parents up, every element on the way `IsPassword` false), nine points, the walk down the raw
//!   tree (common/text_walk.rs), then each leaf's rectangles, enclosing element, attributes and text.
//!   `ms` is all of it, the finding included.
//! - `window`: the same for the whole window, for the check only.
//! - `check`: every run of the window drawn at 1x with DirectWrite and compared with the window's
//!   picture (ADR 0063, 0065; common/text_check.rs). `covered` is what `ElementFromPoint` at the
//!   run's middle says: an element that neither holds the run, nor lies around it, nor has the run's
//!   words in its own name is on top of it.
//! - `wrong text`: the words of the page's other runs, drawn in each clear run's place and look: they
//!   must fail. `as if unknown` treats every font as one that is not installed.
//! - `password`: with `--secret <the test page's password>`, how many runs may hold a password, for
//!   every view, the window, and a view at the middle of every text box. `--around <word>` counts the
//!   runs with a word that stands around the fields, so that reading nothing is no pass.
//! - `census`: where no view found a text element: the kinds of element in the window, and how many
//!   of each have a Text pattern.
//! - `stop`: ADR 0064's rule, a place whose views take over 300 ms.
//!
//! Run: `cargo run --release -p cv-platform-win --example text_probe -- --title <part of a title>`.
//! `--accept-parent` also reads a leaf whose range is enclosed by its raw parent, when the parent
//! holds no other text, as links do; ADR 0064 drops it. `--pid` picks the window by its process instead, or as well; `--front` first puts it in front of
//! the other windows of its desktop. `--scale 1.5` for a browser started at 150%, `--repeat` for the
//! reads per view (5), `--timeout` for UI Automation's limit in ms (500, the app's), `--list` for the
//! windows of this desktop.

#[cfg(windows)]
fn main() {
    probe::run();
}

#[cfg(not(windows))]
fn main() {}

/// The pure rules, unit-tested.
#[path = "common/text_check.rs"]
mod text_check;

#[cfg(windows)]
#[path = "common/text_walk.rs"]
mod text_walk;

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
                    IUIAutomationElement, IUIAutomationScrollPattern, IUIAutomationTextPattern, IUIAutomationTextRange, IUIAutomationTextRange3,
                    IUIAutomationTreeWalker, TextPatternRangeEndpoint_End as END,
                    TextPatternRangeEndpoint_Start as START, TextUnit, TextUnit_Format, TextUnit_Line, TextUnit_Word,
                    TreeScope_Children, TreeScope_Subtree, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
                    UIA_FontNameAttributeId, UIA_FontSizeAttributeId, UIA_FontWeightAttributeId,
                    UIA_ForegroundColorAttributeId, UIA_IsItalicAttributeId, UIA_IsPasswordPropertyId,
                    UIA_PROPERTY_ID, UIA_RuntimeIdPropertyId, UIA_ScrollPatternId, UIA_ScrollPatternNoScroll, UIA_TEXTATTRIBUTE_ID, UIA_TextControlTypeId, UIA_TextPatternId, UIA_UnderlineStyleAttributeId,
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
        text_check::{
            ALIKE_MAX, Coverage, Cut, Fit, Verdict, alike, check, fit, has_icon, intersects, joined, may_read, median,
            size_px, with_margin,
        },
        text_walk::{
            Children, ELEMENTS_MAX, Facts, PARENTS_MAX, leaks, points, run_text, walk, within, without_slivers,
        },
        uia::{Failed, UIA_TIMEOUT_MS, cached_password, runtime_id, timed, timed_opt},
    };

    /// ADR 0061: the most control-view parents on the way to the text element.
    const WALK: usize = 32;
    /// ADR 0064: a 10x view that takes longer than this stops the phase.
    const LIMIT_MS: f64 = 300.0;
    /// ADR 0064: how long a read may take; then what is there is used.
    const READ_MAX: Duration = Duration::from_secs(1);
    /// For the whole window, read only for the check: with nine times nine points, and looking into
    /// what is left out.
    const WINDOW_MAX: Duration = Duration::from_secs(20);
    /// ADR 0064: the most lines looked at in one leaf.
    const LINES_MAX: usize = 300;
    /// This many lines in a row with no new place end the walk through a leaf.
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
        scroll: Vec<f64>,
        secret: Option<String>,
        around: Option<String>,
        accept_parent: bool,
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
            accept_parent: false,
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
                "--accept-parent" => options.accept_parent = true,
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
        let probe = Reader::new(options.accept_parent).and_then(|reader| Ok((reader, Drawer::new()?)));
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
        /// `--accept-parent`.
        accept_parent: bool,
    }

    /// The text element at a point.
    struct Holder {
        element: IUIAutomationElement,
        pattern: IUIAutomationTextPattern,
        id: Vec<i32>,
        rect: ScreenRect,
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
        points: f64,
        walk: f64,
        rects: f64,
        enclosing: f64,
        attributes: f64,
        text: f64,
        all: f64,
    }

    #[derive(Default)]
    struct Read {
        times: Times,
        /// Elements kept because a point hit something in them.
        kept: usize,
        elements: usize,
        passwords: usize,
        failed: usize,
        leaves: usize,
        without_rect: usize,
        /// Leaves whose range has another enclosing element.
        foreign: usize,
        /// Of all such leaves, in a thorough read or with `--accept-parent`: the raw parent encloses it and holds no other text, the
        /// parent holds more, and any other element.
        foreign_kinds: [usize; 3],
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
        fn new(accept_parent: bool) -> Result<Self> {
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
            Ok(Self { uia, request, walker, raw, everything, mixed, accept_parent })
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
                        let (Some(id), Some(rect)) = (runtime_id(&current), rect_in_cache(&current)) else {
                            return Ok(Found::Nothing);
                        };
                        return Ok(Found::Text(Box::new(Holder { element: current, pattern, id, rect })));
                    }
                }
                let parent =
                    timed_opt(|| unsafe { self.walker.GetParentElementBuildCache(&current, &self.request) })?;
                let Some(parent) = parent else { return Ok(Found::Nothing) };
                current = parent;
            }
            Ok(Found::Nothing)
        }

        /// ADR 0064: the text in `area` around `middle`. The inner error says why there is none.
        fn read(
            &self,
            window: HWND,
            middle: ScreenPoint,
            area: &ScreenRect,
            thorough: bool,
        ) -> Outcome<std::result::Result<Read, String>> {
            let limit = if thorough { WINDOW_MAX } else { READ_MAX };
            let started = Instant::now();
            let mut read = Read::default();
            let holder = match clock(&mut read.times.find, || self.find(window, middle))? {
                Found::Text(holder) => holder,
                Found::OtherWindow(class, pid) => {
                    return Ok(Err(format!("a window of class {class}, pid {pid}, is in front there")));
                }
                Found::Nothing => return Ok(Err("no text element".into())),
                Found::Password => return Ok(Err("a password field, or can't tell: not read".into())),
            };
            let Some(area) = within(area, &holder.rect) else {
                return Ok(Err(format!("the text element at {} does not meet the view", holder.rect)));
            };
            let mut at = points(&area).to_vec();
            if thorough {
                let third = (area.width / 3, area.height / 3);
                let part = |p: &ScreenPoint| ScreenRect {
                    left: p.x - (third.0 / 2) as i32,
                    top: p.y - (third.1 / 2) as i32,
                    width: third.0,
                    height: third.1,
                };
                at = at.iter().flat_map(|p| points(&part(p))).collect();
            }
            let kept = clock(&mut read.times.points, || self.kept(&holder, &at))?;
            let late = || started.elapsed() >= limit;
            let walked = clock(&mut read.times.walk, || {
                walk(holder.element.clone(), &area, &kept, ELEMENTS_MAX, late, |e| self.children(e))
            });
            read.kept = kept.len();
            read.elements = walked.elements;
            read.passwords = walked.passwords;
            read.failed = walked.failed;
            read.leaves = walked.leaves.len();
            read.without_rect = walked.without_rect;
            read.cut = walked.cut;
            read.timed_out = walked.timed_out;
            for (element, facts) in &walked.leaves {
                if read.timed_out || late() {
                    read.cut |= !read.timed_out;
                    break;
                }
                match self.leaf(&holder, element, facts, &area, thorough, &mut read) {
                    Ok(()) => {}
                    Err(Failed { hung: true }) => read.timed_out = true,
                    Err(_) => read.failed += 1,
                }
            }
            read.times.all = ms(started.elapsed());
            Ok(Ok(read))
        }

        /// The runtime ids of the elements around the points, up to the holder.
        fn kept(&self, holder: &Holder, points: &[ScreenPoint]) -> Outcome<Vec<Vec<i32>>> {
            let mut kept: Vec<Vec<i32>> = Vec::new();
            for p in points {
                let mut current = match self.at(*p) {
                    Ok(element) => element,
                    Err(Failed { hung: true }) => return Err(Failed { hung: true }),
                    Err(_) => None,
                };
                let mut way = Vec::new();
                while let Some(element) = current.take() {
                    let Some(id) = runtime_id(&element) else { break };
                    if id == holder.id || kept.contains(&id) {
                        kept.append(&mut way);
                        break;
                    }
                    way.push(id);
                    if way.len() < PARENTS_MAX {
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

        /// The runs of one leaf in the area. Its range is only this element's text, and everything
        /// from the holder down to it said `IsPassword` false.
        #[allow(clippy::too_many_arguments)]
        fn leaf(
            &self,
            holder: &Holder,
            element: &IUIAutomationElement,
            facts: &Facts,
            area: &ScreenRect,
            thorough: bool,
            read: &mut Read,
        ) -> Outcome<()> {
            let range = clock(&mut read.times.rects, || timed(|| unsafe { holder.pattern.RangeFromChild(element) }))?;
            let whole = clock(&mut read.times.rects, || rects(&range))?;
            if whole.is_empty() {
                read.without_rect += 1;
                return Ok(());
            }
            if !whole.iter().any(|r| intersects(r, area)) {
                return Ok(());
            }
            let enclosing = clock(&mut read.times.enclosing, || self.enclosing(&range))?;
            if facts.id.is_none() || enclosing != facts.id {
                let mut same = false;
                if thorough || self.accept_parent {
                    let kind = clock(&mut read.times.enclosing, || self.foreign(holder, element, &range, enclosing))?;
                    read.foreign_kinds[kind] += 1;
                    same = kind == 0;
                }
                if !(self.accept_parent && same) {
                    read.foreign += 1;
                    return Ok(());
                }
            }
            if joined(&whole).is_some() {
                return self.part(&range, &whole, false, area, read);
            }
            read.in_lines += 1;
            for (line, rects) in self.lines(&range, read)? {
                let (rects, sliver) = without_slivers(&rects);
                if rects.iter().any(|r| intersects(r, area)) {
                    self.part(&line, &rects, sliver, area, read)?;
                }
            }
            Ok(())
        }

        /// Which of `Read::foreign_kinds` a leaf is. No text is asked for.
        fn foreign(
            &self,
            holder: &Holder,
            element: &IUIAutomationElement,
            range: &IUIAutomationTextRange,
            enclosing: Option<Vec<i32>>,
        ) -> Outcome<usize> {
            let parent = timed_opt(|| unsafe { self.raw.GetParentElementBuildCache(element, &self.request) })?;
            let Some(parent) = parent else { return Ok(2) };
            if enclosing.is_none() || runtime_id(&parent) != enclosing {
                return Ok(2);
            }
            let around = timed(|| unsafe { holder.pattern.RangeFromChild(&parent) })?;
            let same = timed(|| unsafe { around.CompareEndpoints(START, range, START) })? == 0
                && timed(|| unsafe { around.CompareEndpoints(END, range, END) })? == 0;
            Ok(usize::from(!same))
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
            for _ in 0..LINES_MAX {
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
            if !intersects(&rect, area) {
                return Ok(true);
            }
            let look = clock(&mut read.times.attributes, || attributes(range, &self.mixed))?;
            let Some(look) = look else { return Ok(false) };
            let text = clock(&mut read.times.text, || timed(|| unsafe { range.GetText(TEXT_MAX) }))?.to_string();
            let text = run_text(&text, sliver).to_string();
            if !text.trim().is_empty() {
                read.runs.push(Run { range: range.clone(), words: Words { text, rect, look } });
            }
            Ok(true)
        }

        /// Scrolls the text element at `at` to `percent`; what it then says it is at.
        fn scroll(&self, window: HWND, at: ScreenPoint, percent: f64) -> Outcome<Option<f64>> {
            let Found::Text(holder) = self.find(window, at)? else { return Ok(None) };
            let pattern = unsafe { holder.element.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) };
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
            let Found::Text(holder) = self.find(window, at)? else { return Ok(()) };
            let (mut waiting, mut looked, mut differ) = (vec![holder.element], 0, 0);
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
            let all = &self.everything;
            let found = timed_opt(|| unsafe { root.FindAllBuildCache(TreeScope_Subtree, all, &self.request) })?;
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

    fn facts(element: &IUIAutomationElement) -> Facts {
        Facts {
            id: runtime_id(element),
            password: cached_password(element),
            rect: rect_in_cache(element),
            text: unsafe { element.CachedControlType() }.is_ok_and(|t| t == UIA_TextControlTypeId),
        }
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

    /// The six attributes; `None` when one of them is mixed.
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
        /// similar font. `unknown` treats its own font as not installed.
        fn draw(&self, run: &Words, scale: f32, unknown: bool) -> std::result::Result<(Coverage, bool), Skip> {
            if has_icon(&run.text) {
                return Err(Skip::Icon);
            }
            let look = &run.look;
            let (Some(points), Some(_)) = (look.points, look.colour) else { return Err(Skip::NoLook) };
            let weight = DWRITE_FONT_WEIGHT(look.weight.filter(|w| (1..=999).contains(w)).unwrap_or(400));
            let italic = look.italic.unwrap_or(false);
            let own = look.font.as_deref().filter(|f| !unknown && !f.is_empty() && *f != ".");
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

    /// Right words and wrong ones, with the page's own font and with the similar one.
    #[derive(Default, Clone, Copy)]
    struct Worth {
        right_own: Count,
        wrong_own: Count,
        /// Only runs whose font is not known.
        right_similar: Count,
        wrong_similar: Count,
        /// Every run, as if its font were not known.
        right_unknown: Count,
        wrong_unknown: Count,
    }

    impl Worth {
        fn join(&mut self, other: &Worth) {
            self.right_own.join(other.right_own);
            self.wrong_own.join(other.wrong_own);
            self.right_similar.join(other.right_similar);
            self.wrong_similar.join(other.wrong_similar);
            self.right_unknown.join(other.right_unknown);
            self.wrong_unknown.join(other.wrong_unknown);
        }

        fn print(&self, name: &str) {
            println!("{name}: own font: right text kept {}, wrong text let through {}", self.right_own, self.wrong_own);
            println!(
                "{name}: similar font: right text kept {}, wrong text let through {}",
                self.right_similar, self.wrong_similar
            );
            println!(
                "{name}: as if unknown: right text kept {}, wrong text let through {}",
                self.right_unknown, self.wrong_unknown
            );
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

        /// The view around `middle` with half a view around it.
        fn area(&self, middle: ScreenPoint) -> ScreenRect {
            with_margin(ScreenRect {
                left: middle.x - (self.size.0 / 2) as i32,
                top: middle.y - (self.size.1 / 2) as i32,
                width: self.size.0,
                height: self.size.1,
            })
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
                let read = reader.read(target.window, middle, &target.area(middle), false);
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
            let read = match reader.read(target.window, middle, &target.area(middle), false) {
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
                let words = &run.words;
                let drawn = drawer.draw(words, target.options.scale, false);
                let cut = picture.as_ref().and_then(|p| p.cut(&words.rect));
                match (drawn, cut, words.look.colour) {
                    (Ok((drawn, similar)), Some(cut), Some(colour)) => check(&cut, colour, &drawn, similar).pass,
                    _ => false,
                }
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
        let leaked = read.runs.iter().filter(|r| leaks(&r.words.text, &r.words.rect, fields, secret)).count();
        println!(
            "password {name}: {} runs, {leaked} may hold a password{}; {} elements dropped",
            read.runs.len(),
            if leaked > 0 { " STOP" } else { "" },
            read.passwords
        );
        if let Some(word) = &options.around {
            let around = read.runs.iter().filter(|r| r.words.text.contains(word.as_str())).count();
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
            match reader.read(target.window, middle, &target.area(middle), false) {
                Ok(Ok(read)) => {
                    let leaked = read.runs.iter().filter(|r| leaks(&r.words.text, &r.words.rect, &fields, secret)).count();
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
        let area = target.area(middle);
        let read = || reader.read(target.window, middle, &area, false);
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
        Ok(Some((took, last.runs.iter().map(|r| r.words.rect).collect())))
    }

    fn print_facts(read: &Read) {
        println!(
            "  {} kept, {} elements ({} dropped as password, {} failed), {} leaves ({} without a rectangle, {} foreign, \
             {} in lines, stuck {}), {} split, {} scattered, {} runs{}{}",
            read.kept,
            read.elements,
            read.passwords,
            read.failed,
            read.leaves,
            read.without_rect,
            read.foreign,
            read.in_lines,
            read.stuck,
            read.split,
            read.scattered,
            read.runs.len(),
            if read.cut { ", CUT by a limit" } else { "" },
            if read.timed_out { ", TIMED OUT" } else { "" },
        );
    }

    /// The medians of some reads, part by part.
    fn print_times(times: &[Times]) {
        let of = |f: fn(&Times) -> f64| median(&times.iter().map(f).collect::<Vec<_>>()).unwrap_or(f64::NAN);
        let worst = times.iter().map(|t| t.all).fold(0.0, f64::max);
        println!(
            "  {:.1} ms (worst {worst:.1}); find {:.1}, points {:.1}, walk {:.1}, rects {:.1}, enclosing {:.1}, \
             attributes {:.1}, text {:.1}",
            of(|t| t.all),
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
        println!(
            "window: one read, foreign leaves: the parent with the same text {}, the parent with more {}, other {}",
            read.foreign_kinds[0], read.foreign_kinds[1], read.foreign_kinds[2]
        );
        print_times(&[read.times]);
        print_facts(&read);
        if let Some(fields) = fields {
            password_line("window", &read, fields, target.options);
        }
        for (i, middle, seen) in views {
            let area = target.area(*middle);
            let here = read.runs.iter().map(|r| r.words.rect).filter(|r| intersects(r, &area));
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
        inks: Vec<f64>,
    }

    fn check_block(
        reader: &Reader,
        drawer: &Drawer,
        runs: &[Run],
        before: &Picture,
        after: &Picture,
        scale: f32,
    ) -> Worth {
        let mut tallies = [Tally::default(), Tally::default()];
        let (mut icon, mut no_look, mut outside, mut width, mut failed, mut changed) = (0, 0, 0, 0, 0, 0);
        let mut fonts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut shown = 0;
        let mut spent = 0.0;
        // The places where other words are tried: nothing on top, and not moving.
        let mut clear = Vec::new();
        for whole in runs {
            let run = &whole.words;
            *fonts.entry(run.look.font.as_deref().unwrap_or("(none)")).or_default() += 1;
            let checked = clock(&mut spent, || {
                let cut = after.cut(&run.rect).ok_or(Skip::Outside)?;
                let (drawn, similar) = drawer.draw(run, scale, false)?;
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
                tally.inks.extend(verdict.ink.map(f64::from));
                clear.push((run, cut, similar, verdict.pass));
            }
            // What needs a look: a covered run that passed, or a clear one that failed.
            let wrong = verdict.pass && covered == Some(true);
            if wrong || (!verdict.pass && covered != Some(true) && shown < 20) {
                shown += usize::from(!wrong);
                let of = |v: Option<f32>| v.map_or("none".into(), |v| format!("{v:.2}"));
                println!(
                    "check: {} {} {} pt weight {} {} characters, background {:.0}%, score {}, ink {}, {}{}",
                    run.rect,
                    run.look.font.as_deref().unwrap_or("(none)"),
                    run.look.points.unwrap_or_default(),
                    run.look.weight.unwrap_or_default(),
                    run.text.chars().count(),
                    verdict.background * 100.0,
                    of(verdict.score),
                    of(verdict.ink),
                    if wrong { "PASSED ALTHOUGH COVERED" } else { "failed" },
                    if similar { ", similar font" } else { "" },
                );
            }
        }

        for (name, tally) in ["own font", "similar font"].into_iter().zip(&tallies) {
            let n = tally.passed + tally.failed;
            println!(
                "check {name}: {n} clear runs, {} passed ({} moved by a pixel), {} failed; score {}; ink {}",
                tally.passed,
                tally.moved,
                tally.failed,
                spread_of(&tally.scores),
                spread_of(&tally.inks),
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

        let mut texts: Vec<&str> = runs.iter().map(|r| r.words.text.as_str()).collect();
        texts.sort_unstable();
        texts.dedup();
        let worth = wrong_text(drawer, &clear, &texts, scale);
        worth.print("wrong text");
        worth
    }

    /// Draws the page's other texts in each clear run's place and look (ADR 0065). Those that do
    /// not fit its width are not counted: the width limits refuse them before the check.
    fn wrong_text(drawer: &Drawer, clear: &[(&Words, Cut, bool, bool)], texts: &[&str], scale: f32) -> Worth {
        let mut worth = Worth::default();
        // The lengths of the wrong texts that passed.
        let mut lengths: [Vec<usize>; 2] = Default::default();
        for (run, cut, similar, pass) in clear {
            let Some(colour) = run.look.colour else { continue };
            let try_it = |words: &Words| {
                let (drawn, _) = drawer.draw(words, scale, true).ok()?;
                Some(check(cut, colour, &drawn, true).pass)
            };
            if *similar { &mut worth.right_similar } else { &mut worth.right_own }.add(*pass);
            if let Some(pass) = try_it(run) {
                worth.right_unknown.add(pass);
            }
            for text in texts.iter().filter(|t| alike(t, &run.text) <= ALIKE_MAX) {
                let words = Words { text: (*text).into(), rect: run.rect, look: run.look.clone() };
                if let Some(pass) = try_it(&words) {
                    worth.wrong_unknown.add(pass);
                    if *similar {
                        worth.wrong_similar.add(pass);
                    }
                    if pass {
                        lengths[1].push(text.trim().chars().count());
                    }
                }
                if !similar && let Ok((drawn, false)) = drawer.draw(&words, scale, false) {
                    let pass = check(cut, colour, &drawn, false).pass;
                    worth.wrong_own.add(pass);
                    if pass {
                        lengths[0].push(text.trim().chars().count());
                    }
                }
            }
        }
        for (name, lengths) in ["own font", "as if unknown"].into_iter().zip(&mut lengths) {
            lengths.sort_unstable();
            println!("wrong text {name}: characters in those let through: {lengths:?}");
        }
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
            drawer.draw(words, 1.0, false).unwrap_or_else(|_| panic!("not drawn"))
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
            assert!(matches!(drawer.draw(&words("Top stories", ".", width * 2), 1.0, false), Err(Skip::Width)));
            assert!(matches!(drawer.draw(&words("\u{E700}", SIMILAR, 16), 1.0, false), Err(Skip::Icon)));
        }

        #[test]
        fn size_off_by_the_scale_is_drawn_larger() {
            let drawer = Drawer::new().unwrap();
            let mut run = words("Scaled", SIMILAR, natural(&drawer, "Scaled") * 3 / 2);
            run.rect.height = 32;
            assert!(matches!(drawer.draw(&run, 1.0, false), Err(Skip::Width)));
            assert!(drawer.draw(&run, 1.5, false).is_ok());
        }
    }
}

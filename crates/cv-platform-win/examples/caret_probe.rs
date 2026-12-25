//! Caret probe (roadmap 4.1). A dev tool for measuring caret sources; not shipped.
//!
//! Logs, once a second, the caret rectangle from each source Windows offers for the foreground
//! window: `GetGUIThreadInfo` (gui), the MSAA caret object (msaa) and UI Automation text patterns
//! (uia). Rectangles are physical virtual-screen pixels, like every coordinate in the app. The
//! sources are read 10 times a second and each one's rectangle is outlined on screen: red gui,
//! green msaa, blue uia, each a little further out so overlapping outlines stay visible. 4.2 runs it across the app list and records
//! which sources are right in docs/prototypes/caret-sources.md.
//!
//! Roadmap 4.8b: when uia finds a caret range with no rectangle (the Explorer address bar and
//! search box), the uia line is followed by three tries on the text next to the caret (A, B and
//! a control). The first of A and B that gives a rectangle is outlined in blue.
//!
//! Roadmap 10.4a (ADR 0021): each block ends with a `text` line, the same read 10.4c will make.
//! One cached read of the focused element (`IsPassword`, control type, process id,
//! `ValueIsReadOnly`, the Text patterns), its caret range (`TextPattern2.GetCaretRange`, else the
//! first `TextPattern.GetSelection` range), and the character, word and line at the caret
//! (`ExpandToEnclosingUnit` on a copy collapsed to its start, one capped `GetText` each). Text is
//! printed only when that same element says `IsPassword` false; "can't tell" withholds it. The app
//! also cuts the range to the focused element and runs the range guard (ADR 0038); this probe does
//! not, so it can print the bullets of a password field in or next to the focused one.
//! A `[key]` line follows each press of a navigation key (arrows, Home, End, Page Up, Page Down,
//! seen with `GetAsyncKeyState`; no other key is looked at): where the caret was at the press, at
//! 100 ms (`HOLD`) and at 300 ms, whether it had moved by 100 ms and stayed put after, and the text
//! ADR 0021's table would speak for that key, read at 100 ms. The line ends with ADR 0047's
//! numbers (B-019), -1, 0 or 1 and no text: how that unit lies to the element's `DocumentRange`
//! (`fit unit-doc <s-e> <e-s> <s-s> <e-e>`), the caret's start to it (`caret-doc <s-s> <s-e>`), and
//! the unit against the same unit taken at the document's end (`unit-at-doc-end <s-s> <e-e>`).
//!
//! The output holds the text of the fields you visit: use test text, and keep the log out of git.
//!
//! Run: `cargo run -p cv-platform-win --example caret_probe` (add `> probe.txt` to keep the
//! output). Ctrl+C stops it and the outlines go with the process; it changes nothing
//! system-wide, so there is nothing to restore.

fn main() {
    #[cfg(windows)]
    probe::run();
}

#[cfg(windows)]
mod probe {
    use super::outline;
    use std::{
        ffi::c_void,
        mem::size_of,
        ptr, thread,
        time::{Duration, Instant},
    };

    use cv_core::ScreenRect;
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HWND, POINT},
            Graphics::Gdi::ClientToScreen,
            System::{
                Com::{
                    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                    SAFEARRAY,
                },
                Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
                Threading::{
                    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                    QueryFullProcessImageNameW,
                },
                Variant::{VARIANT, VT_I4},
            },
            UI::{
                Accessibility::{
                    AccessibleObjectFromWindow, CUIAutomation8, IAccessible, IUIAutomation,
                    IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextPattern2,
                    IUIAutomationTextRange, TextPatternRangeEndpoint_End,
                    TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_TextPattern2Id,
                    UIA_TextPatternId,
                },
                HiDpi::{
                    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
                    DPI_AWARENESS_PER_MONITOR_AWARE, DPI_AWARENESS_SYSTEM_AWARE,
                    DPI_AWARENESS_UNAWARE, GetAwarenessFromDpiAwarenessContext, GetDpiForWindow,
                    GetWindowDpiAwarenessContext,
                },
                WindowsAndMessaging::{
                    CHILDID_SELF, GUI_CARETBLINKING, GUITHREADINFO, GetClassNameW, GetCursorPos,
                    GetForegroundWindow, GetGUIThreadInfo, GetWindowTextW,
                    GetWindowThreadProcessId, OBJID_CARET,
                },
            },
        },
        core::{BOOL, Error, Interface, PWSTR, Result},
    };

    /// How often the sources are read and the outlines redrawn.
    const SAMPLE_EVERY: Duration = Duration::from_millis(100);
    /// How often a block is printed, so the log stays readable.
    const PRINT_EVERY: Duration = Duration::from_secs(1);
    /// How often the navigation keys are looked at (roadmap 10.4a).
    const TICK: Duration = Duration::from_millis(10);

    pub fn run() {
        // Physical pixels everywhere, as in the app (a `[dpi]` line here means they aren't).
        cv_platform_win::set_dpi_awareness();

        // ADR 0003's rules for UIA: MTA first, on a thread that owns no window.
        if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
            eprintln!("[probe] CoInitializeEx failed: {}", describe(&e));
        }
        let uia: Option<IUIAutomation> =
            match unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) } {
                Ok(uia) => Some(uia),
                Err(e) => {
                    eprintln!("[probe] CUIAutomation8 unavailable: {}", describe(&e));
                    None
                }
            };

        // The outline window lives on its own thread: a UIA thread must not own windows
        // (ADR 0003).
        outline::spawn();

        let reader = uia.as_ref().and_then(|uia| match text::Reader::new(uia) {
            Ok(reader) => Some(reader),
            Err(e) => {
                eprintln!("[probe] text cache request failed: {}", describe(&e));
                None
            }
        });

        println!(
            "caret probe: one block a second, rects are x,y wxh in physical screen pixels. \
             Outlines: red gui, green msaa, blue uia. Text is shown only where IsPassword is \
             false. Ctrl+C to stop."
        );
        let start = Instant::now();
        let mut last_sample: Option<Instant> = None;
        let mut last_print: Option<Instant> = None;
        let mut keys = text::KeyWatch::default();
        loop {
            let now = Instant::now();
            if last_sample.is_none_or(|t| now.duration_since(t) >= SAMPLE_EVERY) {
                last_sample = Some(now);
                let print = last_print.is_none_or(|t| now.duration_since(t) >= PRINT_EVERY);
                if print {
                    last_print = Some(now);
                }
                sample(uia.as_ref(), reader.as_ref(), start, print);
            }
            keys.tick(reader.as_ref());
            thread::sleep(TICK.saturating_sub(now.elapsed()));
        }
    }

    /// Reads every source and updates the outlines. With `print`, also logs a block: the
    /// foreground app and pointer, then one line per source with its cost, then the text line.
    fn sample(
        uia: Option<&IUIAutomation>,
        reader: Option<&text::Reader>,
        start: Instant,
        print: bool,
    ) {
        let fg = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        let tid = unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
        if print {
            let mut pt = POINT::default();
            let pointer = match unsafe { GetCursorPos(&mut pt) } {
                Ok(()) => format!("{},{}", pt.x, pt.y),
                Err(_) => "?".into(),
            };
            println!(
                "[{:>4}s] fg {} \"{}\" pid {}   pointer {}",
                start.elapsed().as_secs(),
                process_name(pid),
                window_text(fg),
                pid,
                pointer
            );
        }

        let t = Instant::now();
        let info = gui_thread_info(tid);
        let gui = gui_reading(&info);
        let gui_ms = ms_since(t);

        // The caret object belongs to the window with keyboard focus.
        let focus = match &info {
            Ok(info) if !info.hwndFocus.is_invalid() => info.hwndFocus,
            _ => fg,
        };
        let t = Instant::now();
        let msaa = msaa_reading(focus);
        let msaa_ms = ms_since(t);

        let t = Instant::now();
        let uia = uia_reading(uia);
        let uia_ms = ms_since(t);

        outline::show([gui.rect, msaa.rect, uia.rect, None]);

        if print {
            print_source("gui", &gui, gui_ms);
            print_source("msaa", &msaa, msaa_ms);
            print_source("uia", &uia, uia_ms);
            println!("  text  {}", text::block_line(reader));
        }
    }

    fn ms_since(started: Instant) -> f64 {
        started.elapsed().as_secs_f64() * 1000.0
    }

    /// What one source reported: the log text and the rectangle to outline, if any.
    struct Reading {
        text: String,
        rect: Option<ScreenRect>,
    }

    impl Reading {
        fn found(rect: ScreenRect, details: String) -> Self {
            Self { text: format!("{}  {details}", fmt_rect(rect)), rect: Some(rect) }
        }

        fn missing(text: impl Into<String>) -> Self {
            Self { text: text.into(), rect: None }
        }
    }

    fn print_source(name: &str, reading: &Reading, ms: f64) {
        println!("  {name:<5} {}   {ms:.1} ms", reading.text);
    }

    // ── GetGUIThreadInfo ─────────────────────────────────────────────────────────

    fn gui_thread_info(tid: u32) -> Result<GUITHREADINFO> {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetGUIThreadInfo(tid, &mut info) }?;
        Ok(info)
    }

    /// `rcCaret` is in client coordinates of `hwndCaret`, logical for that window's DPI mode
    /// (Microsoft docs), so the window's DPI and awareness are printed with it.
    fn gui_reading(info: &Result<GUITHREADINFO>) -> Reading {
        let info = match info {
            Ok(info) => info,
            Err(e) => return Reading::missing(describe(e)),
        };
        let hwnd = info.hwndCaret;
        if hwnd.is_invalid() {
            return Reading::missing("none (no caret window)");
        }
        let rc = info.rcCaret;
        let mut origin = POINT { x: rc.left, y: rc.top };
        if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
            return Reading::missing(format!("error ClientToScreen failed  hwnd {}", hex(hwnd)));
        }
        let rect = ScreenRect {
            left: origin.x,
            top: origin.y,
            width: (rc.right - rc.left).max(0) as u32,
            height: (rc.bottom - rc.top).max(0) as u32,
        };
        let blinking = if info.flags.0 & GUI_CARETBLINKING.0 != 0 {
            "blinking"
        } else {
            "not blinking"
        };
        Reading::found(
            rect,
            format!("hwnd {} {}  {}  {}", hex(hwnd), class_name(hwnd), blinking, dpi_info(hwnd)),
        )
    }

    // ── MSAA caret object ────────────────────────────────────────────────────────

    fn msaa_reading(target: HWND) -> Reading {
        if target.is_invalid() {
            return Reading::missing("none (no focus window)");
        }
        let acc = match caret_object(target) {
            Ok(acc) => acc,
            Err(e) => return Reading::missing(format!("{}  hwnd {}", describe(&e), hex(target))),
        };
        let mut child = VARIANT::default();
        // SAFETY: a VT_I4 VARIANT holding CHILDID_SELF; the union field written matches `vt`.
        unsafe {
            let v = &mut *child.Anonymous.Anonymous;
            v.vt = VT_I4;
            v.Anonymous.lVal = CHILDID_SELF as i32;
        }
        let (mut left, mut top, mut width, mut height) = (0, 0, 0, 0);
        match unsafe { acc.accLocation(&mut left, &mut top, &mut width, &mut height, &child) } {
            Ok(()) if width == 0 && height == 0 => Reading::missing(format!(
                "none (empty location {left},{top})  hwnd {}",
                hex(target)
            )),
            Ok(()) => {
                let rect = ScreenRect {
                    left,
                    top,
                    width: width.max(0) as u32,
                    height: height.max(0) as u32,
                };
                Reading::found(rect, format!("hwnd {}", hex(target)))
            }
            Err(e) => Reading::missing(format!("{}  hwnd {}", describe(&e), hex(target))),
        }
    }

    /// The docs say to pass NULL for the caret object, but that only finds a caret on the
    /// calling thread; out of process, clients pass the focus window.
    fn caret_object(hwnd: HWND) -> Result<IAccessible> {
        let mut raw: *mut c_void = ptr::null_mut();
        unsafe { AccessibleObjectFromWindow(hwnd, OBJID_CARET.0 as u32, &IAccessible::IID, &mut raw) }?;
        if raw.is_null() {
            return Err(Error::empty());
        }
        // SAFETY: on success `raw` is an owned IAccessible pointer.
        Ok(unsafe { IAccessible::from_raw(raw) })
    }

    // ── UI Automation ────────────────────────────────────────────────────────────

    fn uia_reading(uia: Option<&IUIAutomation>) -> Reading {
        let Some(uia) = uia else {
            return Reading::missing("none (UI Automation unavailable)");
        };
        let element = match unsafe { uia.GetFocusedElement() } {
            Ok(element) => element,
            Err(e) => return Reading::missing(format!("{} (GetFocusedElement)", describe(&e))),
        };
        let about = element_info(&element);
        let (range, how) = match caret_range(&element) {
            Ok(found) => found,
            Err(msg) => return Reading::missing(format!("{msg}  {about}")),
        };
        match range_rect(&range) {
            Ok(Some((rect, count, expanded))) => {
                let mut notes = String::new();
                if expanded {
                    notes.push_str(" (expanded to char)");
                }
                if count > 1 {
                    notes.push_str(&format!(" ({count} rects, first shown)"));
                }
                Reading::found(rect, format!("{how}{notes}  {about}"))
            }
            Ok(None) => {
                let tries = neighbour_tries(&element, &range);
                match tries.rect {
                    Some(rect) => Reading::found(
                        rect,
                        format!("{how} (neighbour text, see tries)  {about}{}", tries.log),
                    ),
                    None => Reading::missing(format!(
                        "none (no rectangle: off-screen or hidden)  {how}  {about}{}",
                        tries.log
                    )),
                }
            }
            Err(e) => Reading::missing(format!(
                "{} (GetBoundingRectangles)  {how}  {about}",
                describe(&e)
            )),
        }
    }

    /// TextPattern2's caret range first; TextPattern's first selection range otherwise.
    fn caret_range(
        element: &IUIAutomationElement,
    ) -> std::result::Result<(IUIAutomationTextRange, String), String> {
        if let Ok(pattern) =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) }
        {
            let mut active = BOOL(0);
            return match unsafe { pattern.GetCaretRange(&mut active) } {
                Ok(range) => {
                    let state = if active.as_bool() { "active" } else { "inactive" };
                    Ok((range, format!("TextPattern2.GetCaretRange {state}")))
                }
                Err(e) => Err(format!("{} (TextPattern2.GetCaretRange)", describe(&e))),
            };
        }
        if let Ok(pattern) =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
        {
            let ranges = unsafe { pattern.GetSelection() }
                .map_err(|e| format!("{} (TextPattern.GetSelection)", describe(&e)))?;
            let count = unsafe { ranges.Length() }.unwrap_or(0);
            if count == 0 {
                return Err("none (TextPattern, no selection range)".into());
            }
            let range = unsafe { ranges.GetElement(0) }
                .map_err(|e| format!("{} (TextPattern selection range)", describe(&e)))?;
            return Ok((range, "TextPattern.GetSelection[0]".into()));
        }
        Err("none (focused element has no text pattern)".into())
    }

    /// The first bounding rectangle of `range`, how many there were, and whether the range had
    /// to be expanded: a degenerate range has none (Microsoft docs), so measure the character at
    /// the caret instead.
    fn range_rect(range: &IUIAutomationTextRange) -> Result<Option<(ScreenRect, usize, bool)>> {
        let rects = bounding_rects(range)?;
        if let Some(first) = rects.first() {
            return Ok(Some((*first, rects.len(), false)));
        }
        let wide = unsafe { range.Clone() }?;
        unsafe { wide.ExpandToEnclosingUnit(TextUnit_Character) }?;
        let rects = bounding_rects(&wide)?;
        Ok(rects.first().map(|first| (*first, rects.len(), true)))
    }

    /// What the neighbour-text tries gave (roadmap 4.8b): the rectangle to outline, if a try
    /// found one, and log lines for the block.
    struct Tries {
        rect: Option<ScreenRect>,
        log: String,
    }

    /// Roadmap 4.8b. The caret range and the character at the caret have no rectangle in the
    /// Explorer XAML boxes (4.2). Tries text next to the caret instead, each reported on its
    /// own line so one run shows which work:
    /// - A: the character before the caret (start moved back one character); the caret is put
    ///   on the right edge of its last rectangle.
    /// - B: the text from the start of the document to the caret; same rule.
    /// - control: the whole document range. If this has no rectangle either, the provider
    ///   gives none for any range and A and B cannot work.
    fn neighbour_tries(element: &IUIAutomationElement, caret: &IUIAutomationTextRange) -> Tries {
        let mut log = String::new();
        let pattern =
            unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };

        let (line_a, rect_a) = try_char_before(caret);
        log.push_str(&format!("\n          A char before caret:  {line_a}"));

        let (line_b, rect_b) = match &pattern {
            Ok(pattern) => try_start_to_caret(pattern, caret),
            Err(e) => (format!("error {} (TextPattern)", describe(e)), None),
        };
        log.push_str(&format!("\n          B start to caret:     {line_b}"));

        let control = match &pattern {
            Ok(pattern) => document_rects(pattern),
            Err(e) => format!("error {} (TextPattern)", describe(e)),
        };
        log.push_str(&format!("\n          control document:     {control}"));

        Tries { rect: rect_a.or(rect_b), log }
    }

    /// The caret as a 1 px wide rectangle on the right edge of the last of `rects`.
    fn caret_after(rects: &[ScreenRect]) -> Option<ScreenRect> {
        let last = rects.iter().rev().find(|r| r.width > 0 || r.height > 0)?;
        Some(ScreenRect {
            left: last.left + last.width as i32,
            top: last.top,
            width: 1,
            height: last.height,
        })
    }

    fn try_char_before(caret: &IUIAutomationTextRange) -> (String, Option<ScreenRect>) {
        let range = match unsafe { caret.Clone() } {
            Ok(range) => range,
            Err(e) => return (format!("error {} (Clone)", describe(&e)), None),
        };
        let moved = match unsafe {
            range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1)
        } {
            Ok(moved) => moved,
            Err(e) => return (format!("error {} (MoveEndpointByUnit)", describe(&e)), None),
        };
        if moved == 0 {
            return ("nothing before the caret (moved 0)".into(), None);
        }
        report_rects(&range, moved)
    }

    fn try_start_to_caret(
        pattern: &IUIAutomationTextPattern,
        caret: &IUIAutomationTextRange,
    ) -> (String, Option<ScreenRect>) {
        let range = match unsafe { pattern.DocumentRange() } {
            Ok(range) => range,
            Err(e) => return (format!("error {} (DocumentRange)", describe(&e)), None),
        };
        if let Err(e) = unsafe {
            range.MoveEndpointByRange(TextPatternRangeEndpoint_End, caret, TextPatternRangeEndpoint_Start)
        } {
            return (format!("error {} (MoveEndpointByRange)", describe(&e)), None);
        }
        report_rects(&range, 0)
    }

    fn report_rects(range: &IUIAutomationTextRange, moved: i32) -> (String, Option<ScreenRect>) {
        match bounding_rects(range) {
            Err(e) => (format!("error {} (GetBoundingRectangles)", describe(&e)), None),
            Ok(rects) => match caret_after(&rects) {
                Some(caret) => (
                    format!(
                        "{} rect(s), last {}, caret {}  (moved {moved})",
                        rects.len(),
                        fmt_rect(*rects.last().unwrap()),
                        fmt_rect(caret)
                    ),
                    Some(caret),
                ),
                None => (format!("no rectangle  (moved {moved})"), None),
            },
        }
    }

    fn document_rects(pattern: &IUIAutomationTextPattern) -> String {
        let range = match unsafe { pattern.DocumentRange() } {
            Ok(range) => range,
            Err(e) => return format!("error {} (DocumentRange)", describe(&e)),
        };
        match bounding_rects(&range) {
            Err(e) => format!("error {} (GetBoundingRectangles)", describe(&e)),
            Ok(rects) if rects.is_empty() => "no rectangle".into(),
            Ok(rects) => format!("{} rect(s), first {}", rects.len(), fmt_rect(rects[0])),
        }
    }

    /// `GetBoundingRectangles` gives doubles, four per line of text: left, top, width, height.
    fn bounding_rects(range: &IUIAutomationTextRange) -> Result<Vec<ScreenRect>> {
        let array = unsafe { range.GetBoundingRectangles() }?;
        if array.is_null() {
            return Ok(Vec::new());
        }
        let values = read_doubles(array);
        let _ = unsafe { SafeArrayDestroy(array) };
        Ok(values?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|r| ScreenRect {
                left: r[0].round() as i32,
                top: r[1].round() as i32,
                width: r[2].max(0.0).round() as u32,
                height: r[3].max(0.0).round() as u32,
            })
            .collect())
    }

    fn read_doubles(array: *const SAFEARRAY) -> Result<Vec<f64>> {
        let lower = unsafe { SafeArrayGetLBound(array, 1) }?;
        let upper = unsafe { SafeArrayGetUBound(array, 1) }?;
        let mut values = Vec::new();
        for i in lower..=upper {
            let mut value = 0f64;
            unsafe { SafeArrayGetElement(array, &i, &mut value as *mut f64 as *mut c_void) }?;
            values.push(value);
        }
        Ok(values)
    }

    /// The UIA framework and class of the focused element, which tell app types apart for 4.3.
    fn element_info(element: &IUIAutomationElement) -> String {
        let framework = unsafe { element.CurrentFrameworkId() }
            .map(|s| s.to_string())
            .unwrap_or_else(|_| "?".into());
        let class = unsafe { element.CurrentClassName() }
            .map(|s| s.to_string())
            .unwrap_or_else(|_| "?".into());
        format!("fw {framework:?} class {class:?}")
    }

    // ── Text at the caret (roadmap 10.4a, ADR 0021) ──────────────────────────────

    mod text {
        use super::{describe, ms_since};
        use std::time::{Duration, Instant};
        use windows::{
            Win32::{
                System::Variant::{VARIANT, VT_BOOL, VariantClear},
                UI::{
                    Accessibility::{
                        IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement,
                        IUIAutomationTextPattern, IUIAutomationTextPattern2,
                        IUIAutomationTextRange, TextPatternRangeEndpoint_End,
                        TextPatternRangeEndpoint_Start, TextUnit, TextUnit_Character,
                        TextUnit_Line, TextUnit_Word, UIA_ControlTypePropertyId,
                        UIA_IsPasswordPropertyId, UIA_ProcessIdPropertyId, UIA_TextPattern2Id,
                        UIA_TextPatternId, UIA_ValueIsReadOnlyPropertyId,
                    },
                    Input::KeyboardAndMouse::{
                        GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_END, VK_HOME,
                        VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_RWIN,
                        VK_SHIFT, VK_UP,
                    },
                },
            },
            core::BOOL,
        };

        /// Caps per unit. A unit is read with one more character than its cap, so a cut shows.
        /// The line cap is ADR 0021's `CARET_LINE_MAX`.
        const CHAR_MAX: usize = 8;
        const WORD_MAX: usize = 64;
        const LINE_MAX: usize = 300;

        /// When a key's caret is read after the press: ADR 0020's `HOLD`, and a late check that
        /// tells "had not moved yet" from "settled".
        const KEY_EARLY: Duration = Duration::from_millis(100);
        const KEY_LATE: Duration = Duration::from_millis(300);

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum Unit {
            Character,
            Word,
            Line,
        }

        impl Unit {
            const ALL: [Unit; 3] = [Unit::Character, Unit::Word, Unit::Line];

            fn uia(self) -> TextUnit {
                match self {
                    Unit::Character => TextUnit_Character,
                    Unit::Word => TextUnit_Word,
                    Unit::Line => TextUnit_Line,
                }
            }

            fn cap(self) -> usize {
                match self {
                    Unit::Character => CHAR_MAX,
                    Unit::Word => WORD_MAX,
                    Unit::Line => LINE_MAX,
                }
            }

            fn name(self) -> &'static str {
                match self {
                    Unit::Character => "char",
                    Unit::Word => "word",
                    Unit::Line => "line",
                }
            }
        }

        // ── The read ─────────────────────────────────────────────────────────────

        /// The UIA object and the one cache request every read uses.
        pub(super) struct Reader {
            uia: IUIAutomation,
            request: IUIAutomationCacheRequest,
        }

        /// What the cached read of the focused element said.
        struct Focused {
            element: IUIAutomationElement,
            /// `IsPassword`; `None` when it could not be read.
            password: Option<bool>,
            control_type: Option<i32>,
            pid: Option<i32>,
            /// `ValueIsReadOnly`; `None` when unsupported or unreadable.
            read_only: Option<bool>,
        }

        struct Caret {
            /// The Text pattern the caret came from, for its `DocumentRange`.
            pattern: IUIAutomationTextPattern,
            range: IUIAutomationTextRange,
            method: &'static str,
            /// `isActive` from `GetCaretRange`; `None` on the `GetSelection` path.
            active: Option<bool>,
        }

        impl Reader {
            pub(super) fn new(uia: &IUIAutomation) -> windows::core::Result<Self> {
                let request = unsafe { uia.CreateCacheRequest() }?;
                for property in [
                    UIA_IsPasswordPropertyId,
                    UIA_ControlTypePropertyId,
                    UIA_ProcessIdPropertyId,
                    UIA_ValueIsReadOnlyPropertyId,
                ] {
                    unsafe { request.AddProperty(property) }?;
                }
                for pattern in [UIA_TextPattern2Id, UIA_TextPatternId] {
                    unsafe { request.AddPattern(pattern) }?;
                }
                Ok(Self { uia: uia.clone(), request })
            }

            /// One cross-process call for the element and everything in the request.
            fn focused(&self) -> Result<Focused, String> {
                let element = unsafe { self.uia.GetFocusedElementBuildCache(&self.request) }
                    .map_err(|e| format!("{} (GetFocusedElementBuildCache)", describe(&e)))?;
                let password = unsafe { element.CachedIsPassword() }.ok().map(|b| b.as_bool());
                let control_type = unsafe { element.CachedControlType() }.ok().map(|t| t.0);
                let pid = unsafe { element.CachedProcessId() }.ok();
                let read_only =
                    unsafe { element.GetCachedPropertyValue(UIA_ValueIsReadOnlyPropertyId) }
                        .ok()
                        .and_then(variant_bool);
                Ok(Focused { element, password, control_type, pid, read_only })
            }
        }

        /// A VT_BOOL's value; anything else (UIA's "not supported" value is a VT_UNKNOWN) is
        /// `None`. The VARIANT is cleared either way.
        fn variant_bool(mut v: VARIANT) -> Option<bool> {
            // SAFETY: `vt` says which union field is live; `boolVal` is read only for VT_BOOL.
            let value = unsafe {
                let inner = &v.Anonymous.Anonymous;
                (inner.vt == VT_BOOL).then(|| inner.Anonymous.boolVal.as_bool())
            };
            let _ = unsafe { VariantClear(&mut v) };
            value
        }

        /// The caret range from the element's cached Text patterns: `GetCaretRange`, else the
        /// first selection range.
        fn caret(focused: &Focused) -> Result<Caret, String> {
            let element = &focused.element;
            if let Ok(pattern) = unsafe {
                element.GetCachedPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
            } {
                let mut active = BOOL(0);
                return match unsafe { pattern.GetCaretRange(&mut active) } {
                    Ok(range) => Ok(Caret {
                        pattern: (*pattern).clone(),
                        range,
                        method: "GetCaretRange",
                        active: Some(active.as_bool()),
                    }),
                    Err(e) => Err(format!("{} (TextPattern2.GetCaretRange)", describe(&e))),
                };
            }
            if let Ok(pattern) = unsafe {
                element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            } {
                let ranges = unsafe { pattern.GetSelection() }
                    .map_err(|e| format!("{} (TextPattern.GetSelection)", describe(&e)))?;
                if unsafe { ranges.Length() }.unwrap_or(0) == 0 {
                    return Err("none (TextPattern, no selection range)".into());
                }
                let range = unsafe { ranges.GetElement(0) }
                    .map_err(|e| format!("{} (TextPattern selection range)", describe(&e)))?;
                return Ok(Caret { pattern, range, method: "GetSelection[0]", active: None });
            }
            Err("none (focused element has no text pattern)".into())
        }

        /// The unit at the caret: a copy collapsed to its start, expanded, read with a cap.
        fn unit_text(caret: &IUIAutomationTextRange, unit: Unit) -> Result<String, String> {
            let range = unsafe { caret.Clone() }.map_err(|e| format!("{} (Clone)", describe(&e)))?;
            unsafe {
                range.MoveEndpointByRange(
                    TextPatternRangeEndpoint_End,
                    &range,
                    TextPatternRangeEndpoint_Start,
                )
            }
            .map_err(|e| format!("{} (collapse)", describe(&e)))?;
            unsafe { range.ExpandToEnclosingUnit(unit.uia()) }
                .map_err(|e| format!("{} (ExpandToEnclosingUnit)", describe(&e)))?;
            let text = unsafe { range.GetText(unit.cap() as i32 + 1) }
                .map_err(|e| format!("{} (GetText)", describe(&e)))?;
            Ok(quote(&text.to_string(), unit.cap()))
        }

        /// How the key's unit at the caret (`R`) lies to the focused element's `DocumentRange`
        /// (`D`), to the caret itself, and to the same unit taken at `D`'s end (`E`): ADR 0047's
        /// measurement. Numbers only (-1 earlier, 0 same place, 1 later), `<s-e>` being `R`'s
        /// start against the other range's end; no text is read, so it is printed for a
        /// password field too.
        fn fit_numbers(caret: &Caret, unit: Unit) -> String {
            use TextPatternRangeEndpoint_End as END;
            use TextPatternRangeEndpoint_Start as START;
            let run = || -> windows::core::Result<String> {
                let order = |a: &IUIAutomationTextRange, a_end, b: &IUIAutomationTextRange, b_end| {
                    unsafe { a.CompareEndpoints(a_end, b, b_end) }.map(i32::signum)
                };
                let d = unsafe { caret.pattern.DocumentRange() }?;
                let r = unsafe { caret.range.Clone() }?;
                unsafe { r.MoveEndpointByRange(END, &r, START) }?;
                unsafe { r.ExpandToEnclosingUnit(unit.uia()) }?;
                let e = unsafe { d.Clone() }?;
                unsafe { e.MoveEndpointByRange(START, &e, END) }?;
                unsafe { e.ExpandToEnclosingUnit(unit.uia()) }?;
                let c = &caret.range;
                Ok(fit_line(
                    [
                        order(&r, START, &d, END)?,
                        order(&r, END, &d, START)?,
                        order(&r, START, &d, START)?,
                        order(&r, END, &d, END)?,
                    ],
                    [order(c, START, &d, START)?, order(c, START, &d, END)?],
                    [order(&r, START, &e, START)?, order(&r, END, &e, END)?],
                ))
            };
            run().unwrap_or_else(|e| format!("fit error {}", describe(&e)))
        }

        /// The `fit` part of a `[key]` line, from the compares alone.
        pub(super) fn fit_line(unit_doc: [i32; 4], caret_doc: [i32; 2], unit_at_doc_end: [i32; 2]) -> String {
            let [se, es, ss, ee] = unit_doc;
            format!(
                "fit unit-doc {se} {es} {ss} {ee}  caret-doc {} {}  unit-at-doc-end {} {}",
                caret_doc[0], caret_doc[1], unit_at_doc_end[0], unit_at_doc_end[1]
            )
        }

        /// The block's text line: the element, the caret method, the three units (or why there
        /// is no text), and the cost.
        pub(super) fn block_line(reader: Option<&Reader>) -> String {
            let Some(reader) = reader else {
                return "none (UI Automation unavailable)".into();
            };
            let t = Instant::now();
            let focused = match reader.focused() {
                Ok(focused) => focused,
                Err(msg) => return format!("{msg}   {:.1} ms", ms_since(t)),
            };
            let about = element_about(&focused);
            let caret = match caret(&focused) {
                Ok(caret) => caret,
                Err(msg) => return format!("{msg}  {about}   {:.1} ms", ms_since(t)),
            };
            let how = caret_about(&caret);
            if !shown(focused.password) {
                return format!(
                    "{}  {about}  {how}   {:.1} ms",
                    withheld(focused.password),
                    ms_since(t)
                );
            }
            let head_ms = ms_since(t);
            let mut texts = String::new();
            let mut costs = format!("element+caret {head_ms:.1}");
            for unit in Unit::ALL {
                let u = Instant::now();
                let text = unit_text(&caret.range, unit).unwrap_or_else(|e| e);
                texts.push_str(&format!("  {} {text}", unit.name()));
                costs.push_str(&format!(", {} {:.1}", unit.name(), ms_since(u)));
            }
            format!("{about}  {how}{texts}   {:.1} ms ({costs})", ms_since(t))
        }

        fn element_about(f: &Focused) -> String {
            let kind = match f.control_type {
                Some(id) => format!("{} {id}", control_type_name(id)),
                None => "type ?".into(),
            };
            let pid = f.pid.map_or("?".to_string(), |p| p.to_string());
            format!("{kind}  pid {pid}  read-only {}", read_only_text(f.read_only))
        }

        fn caret_about(c: &Caret) -> String {
            match c.active {
                Some(true) => format!("{} active", c.method),
                Some(false) => format!("{} inactive", c.method),
                None => c.method.to_string(),
            }
        }

        // ── Navigation keys ──────────────────────────────────────────────────────

        /// The eight keys ADR 0021 calls navigation keys. Only these are looked at.
        const NAV_KEYS: [(VIRTUAL_KEY, &str); 8] = [
            (VK_LEFT, "Left"),
            (VK_RIGHT, "Right"),
            (VK_UP, "Up"),
            (VK_DOWN, "Down"),
            (VK_HOME, "Home"),
            (VK_END, "End"),
            (VK_PRIOR, "PageUp"),
            (VK_NEXT, "PageDown"),
        ];

        /// What ADR 0021's table speaks for a key: `None` for Shift variants. Alt and the
        /// Windows key are shortcuts and never reach here.
        pub(super) fn key_unit(key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> Option<Unit> {
            if shift {
                return None;
            }
            Some(match key {
                VK_LEFT | VK_RIGHT if ctrl => Unit::Word,
                VK_LEFT | VK_RIGHT | VK_HOME | VK_END if !ctrl => Unit::Character,
                _ => Unit::Line,
            })
        }

        fn down(key: VIRTUAL_KEY) -> bool {
            let state = unsafe { GetAsyncKeyState(key.0 as i32) };
            state < 0
        }

        /// One press being followed.
        struct Press {
            label: String,
            unit: Option<Unit>,
            pressed: Instant,
            at_press: Result<(IUIAutomationTextRange, f64), String>,
            /// The caret at `KEY_EARLY`, when it was read and the unit's text then.
            early: Option<(Result<IUIAutomationTextRange, String>, f64, String)>,
        }

        #[derive(Default)]
        pub(super) struct KeyWatch {
            down: [bool; 8],
            presses: Vec<Press>,
        }

        impl KeyWatch {
            /// Looks for new presses, then moves each followed press on.
            pub(super) fn tick(&mut self, reader: Option<&Reader>) {
                let Some(reader) = reader else { return };
                for (i, (key, name)) in NAV_KEYS.iter().enumerate() {
                    let now_down = down(*key);
                    let pressed = now_down && !self.down[i];
                    self.down[i] = now_down;
                    if !pressed {
                        continue;
                    }
                    let started = Instant::now();
                    if down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN) {
                        println!("[key] {name} with Alt or Windows: a shortcut, not followed");
                        continue;
                    }
                    let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
                    let mut label = String::new();
                    if ctrl {
                        label.push_str("Ctrl+");
                    }
                    if shift {
                        label.push_str("Shift+");
                    }
                    label.push_str(name);
                    let at_press = reader
                        .focused()
                        .and_then(|f| caret(&f))
                        .map(|c| (c.range, ms_since(started)));
                    self.presses.push(Press {
                        label,
                        unit: key_unit(*key, ctrl, shift),
                        pressed: started,
                        at_press,
                        early: None,
                    });
                }
                let mut i = 0;
                while i < self.presses.len() {
                    let press = &mut self.presses[i];
                    let age = press.pressed.elapsed();
                    if press.early.is_none() && age >= KEY_EARLY {
                        press.early = Some(early_read(reader, press.unit, press.pressed));
                    }
                    if press.early.is_some() && age >= KEY_LATE {
                        let press = self.presses.remove(i);
                        println!("{}", late_line(reader, press));
                        continue;
                    }
                    i += 1;
                }
            }
        }

        /// The caret at `KEY_EARLY`, and the text the key's unit gives there (password rule
        /// applied to the same cached element).
        fn early_read(
            reader: &Reader,
            unit: Option<Unit>,
            pressed: Instant,
        ) -> (Result<IUIAutomationTextRange, String>, f64, String) {
            let focused = match reader.focused() {
                Ok(f) => f,
                Err(msg) => return (Err(msg.clone()), ms_since(pressed), msg),
            };
            let caret = match caret(&focused) {
                Ok(c) => c,
                Err(msg) => return (Err(msg.clone()), ms_since(pressed), msg),
            };
            let at = ms_since(pressed);
            let spoken = match unit {
                None => "nothing (Shift: ADR 0021 speaks no selection)".to_string(),
                Some(unit) if !shown(focused.password) => {
                    format!("{}  {}", withheld(focused.password), fit_numbers(&caret, unit))
                }
                Some(unit) => format!(
                    "{} {}  ({}, {})  {}",
                    unit.name(),
                    unit_text(&caret.range, unit).unwrap_or_else(|e| e),
                    element_about(&focused),
                    caret_about(&caret),
                    fit_numbers(&caret, unit)
                ),
            };
            (Ok(caret.range), at, spoken)
        }

        /// The `[key]` line: whether the caret moved by `KEY_EARLY` and stayed after it.
        fn late_line(reader: &Reader, press: Press) -> String {
            let late = reader.focused().and_then(|f| caret(&f));
            let late_ms = ms_since(press.pressed);
            let (early, early_ms, spoken) = press.early.expect("read before the late check");
            let moved = match (&press.at_press, &early) {
                (Ok((a, _)), Ok(b)) => same_text(a, b).map(|same| yes_no(!same)),
                (Err(e), _) | (_, Err(e)) => Err(e.clone()),
            };
            let settled = match (&early, &late) {
                (Ok(a), Ok(b)) => same_text(a, &b.range).map(yes_no),
                (Err(e), _) => Err(e.clone()),
                (_, Err(e)) => Err(e.clone()),
            };
            let press_ms = press.at_press.as_ref().map_or(f64::NAN, |(_, ms)| *ms);
            format!(
                "[key] {}  moved @{press_ms:.0}→@{early_ms:.0}ms: {}  same @{early_ms:.0}→@{late_ms:.0}ms: {}  at @{early_ms:.0}ms: {spoken}",
                press.label,
                moved.unwrap_or_else(|e| e),
                settled.unwrap_or_else(|e| e),
            )
        }

        /// Whether two caret ranges start at the same place.
        fn same_text(a: &IUIAutomationTextRange, b: &IUIAutomationTextRange) -> Result<bool, String> {
            unsafe {
                a.CompareEndpoints(TextPatternRangeEndpoint_Start, b, TextPatternRangeEndpoint_Start)
            }
            .map(|order| order == 0)
            .map_err(|e| format!("{} (CompareEndpoints)", describe(&e)))
        }

        fn yes_no(b: bool) -> String {
            if b { "yes".into() } else { "no".into() }
        }

        // ── Pure helpers ─────────────────────────────────────────────────────────

        /// May the text be printed? Only when the element itself says it is not a password;
        /// "can't tell" counts as a password (ADR 0015, ADR 0021 condition 1).
        pub(super) fn shown(password: Option<bool>) -> bool {
            cv_core::focus::value_allowed(password, None)
        }

        pub(super) fn withheld(password: Option<bool>) -> &'static str {
            if password == Some(true) {
                "withheld: password"
            } else {
                "withheld: can't tell"
            }
        }

        /// The text quoted with Rust escapes (so `\r`, `\n` and `\t` show), cut at `cap`
        /// characters and marked `...` when longer.
        pub(super) fn quote(text: &str, cap: usize) -> String {
            if text.chars().count() > cap {
                let cut: String = text.chars().take(cap).collect();
                format!("{cut:?}...")
            } else {
                format!("{text:?}")
            }
        }

        pub(super) fn read_only_text(read_only: Option<bool>) -> &'static str {
            match read_only {
                Some(true) => "yes",
                Some(false) => "no",
                None => "unsupported",
            }
        }

        /// UI Automation control type ids 50000 to 50040, by name.
        fn control_type_name(id: i32) -> &'static str {
            const NAMES: [&str; 41] = [
                "Button", "Calendar", "CheckBox", "ComboBox", "Edit", "Hyperlink", "Image",
                "ListItem", "List", "Menu", "MenuBar", "MenuItem", "ProgressBar", "RadioButton",
                "ScrollBar", "Slider", "Spinner", "StatusBar", "Tab", "TabItem", "Text",
                "ToolBar", "ToolTip", "Tree", "TreeItem", "Custom", "Group", "Thumb", "DataGrid",
                "DataItem", "Document", "SplitButton", "Window", "Pane", "Header", "HeaderItem",
                "Table", "TitleBar", "Separator", "SemanticZoom", "AppBar",
            ];
            usize::try_from(id - 50000).ok().and_then(|i| NAMES.get(i)).copied().unwrap_or("?")
        }

        #[cfg(test)]
        mod tests {
            use super::*;

            #[test]
            fn the_fit_line_holds_numbers_only() {
                assert_eq!(
                    fit_line([1, 1, 1, 1], [0, -1], [0, 0]),
                    "fit unit-doc 1 1 1 1  caret-doc 0 -1  unit-at-doc-end 0 0"
                );
            }

            #[test]
            fn text_is_shown_only_when_is_password_is_false() {
                assert!(shown(Some(false)));
                assert!(!shown(Some(true)));
                assert!(!shown(None));
            }

            #[test]
            fn the_withheld_reason_names_password_or_cant_tell() {
                assert_eq!(withheld(Some(true)), "withheld: password");
                assert_eq!(withheld(None), "withheld: can't tell");
            }

            #[test]
            fn a_long_line_is_cut_at_the_cap_and_marked() {
                let long = "x".repeat(LINE_MAX + 1);
                assert_eq!(quote(&long, LINE_MAX), format!("\"{}\"...", "x".repeat(LINE_MAX)));
                assert_eq!(quote("abc", 3), "\"abc\"");
            }

            #[test]
            fn line_breaks_and_control_characters_are_shown_escaped() {
                assert_eq!(quote("a\r\n", CHAR_MAX), r#""a\r\n""#);
                assert_eq!(quote("\t", CHAR_MAX), r#""\t""#);
                assert_eq!(quote("", CHAR_MAX), r#""""#);
            }

            #[test]
            fn read_only_says_yes_no_or_unsupported() {
                assert_eq!(read_only_text(Some(true)), "yes");
                assert_eq!(read_only_text(Some(false)), "no");
                assert_eq!(read_only_text(None), "unsupported");
            }

            #[test]
            fn keys_follow_the_adr_0021_table() {
                for key in [VK_LEFT, VK_RIGHT, VK_HOME, VK_END] {
                    assert_eq!(key_unit(key, false, false), Some(Unit::Character));
                }
                for key in [VK_LEFT, VK_RIGHT] {
                    assert_eq!(key_unit(key, true, false), Some(Unit::Word));
                }
                for key in [VK_UP, VK_DOWN, VK_PRIOR, VK_NEXT] {
                    assert_eq!(key_unit(key, false, false), Some(Unit::Line));
                    assert_eq!(key_unit(key, true, false), Some(Unit::Line));
                }
                for key in [VK_HOME, VK_END] {
                    assert_eq!(key_unit(key, true, false), Some(Unit::Line));
                }
                for (key, _) in NAV_KEYS {
                    assert_eq!(key_unit(key, false, true), None);
                    assert_eq!(key_unit(key, true, true), None);
                }
            }

            #[test]
            fn control_types_are_named_and_unknown_ids_are_marked() {
                assert_eq!(control_type_name(50004), "Edit");
                assert_eq!(control_type_name(50030), "Document");
                assert_eq!(control_type_name(49999), "?");
            }
        }
    }

    // ── Helpers ──────────────────────────────────────────────────────────────────

    fn fmt_rect(r: ScreenRect) -> String {
        format!("{},{} {}x{}", r.left, r.top, r.width, r.height)
    }

    fn hex(hwnd: HWND) -> String {
        format!("{:#x}", hwnd.0 as usize)
    }

    fn describe(e: &Error) -> String {
        format!("error {:#010x} {}", e.code().0, e.message())
    }

    fn dpi_info(hwnd: HWND) -> String {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let context = unsafe { GetWindowDpiAwarenessContext(hwnd) };
        let awareness = if unsafe {
            AreDpiAwarenessContextsEqual(context, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        }
        .as_bool()
        {
            "per-monitor-v2"
        } else {
            let awareness = unsafe { GetAwarenessFromDpiAwarenessContext(context) };
            if awareness == DPI_AWARENESS_PER_MONITOR_AWARE {
                "per-monitor"
            } else if awareness == DPI_AWARENESS_SYSTEM_AWARE {
                "system"
            } else if awareness == DPI_AWARENESS_UNAWARE {
                "unaware"
            } else {
                "unknown"
            }
        };
        format!("dpi {dpi} {awareness}")
    }

    fn process_name(pid: u32) -> String {
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return "?".into();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let queried = unsafe {
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        };
        let _ = unsafe { CloseHandle(process) };
        match queried {
            Ok(()) => {
                let path = String::from_utf16_lossy(&buf[..len as usize]);
                path.rsplit('\\').next().unwrap_or(&path).to_string()
            }
            Err(_) => "?".into(),
        }
    }

    fn window_text(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) }.max(0) as usize;
        let text = String::from_utf16_lossy(&buf[..len]);
        // Long titles push the useful columns off screen.
        text.chars().take(60).collect()
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..len])
    }
}

#[cfg(windows)]
#[path = "common/outline.rs"]
mod outline;


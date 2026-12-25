//! Reading probe (roadmap 12.2a, ADR 0028). A dev tool for measuring how a document can be read
//! through UI Automation; not shipped. Built in the shape of the 11.1 hover probe.
//!
//! Focus a program and press Ctrl+Alt+Shift+R, the chord ADR 0014 keeps for reading. The probe
//! registers it itself, so close clear-view first. Each press prints one block:
//!
//! - `fg`: the foreground window's program and class, and whether Windows calls it hung (then
//!   nothing is asked).
//! - `elem`: the focused element, then its control-view parents up to `READ_WALK`, until one is an
//!   Edit or a Document with a Text pattern: steps, type, read-only, and every element's
//!   `IsPassword`. If any of them does not say `IsPassword` false the block ends there.
//! - `document`: the document range's start compared with its end, which is how the app tells an
//!   empty document (ADR 0035, B-021): `empty`, `not empty`, or the error the call gave.
//! - `start`: the five start points, each with ms, and the one the app's order picks: the caret
//!   (`GetCaretRange`, else the start of `GetSelection()[0]`), the pointer (`RangeFromPoint`, only
//!   when it is inside the element's rectangle), the visible part of a scrolled page, the first
//!   visible range, the document's start.
//! - `page`: how the third of them was found (ADR 0036): the scroll percentage, the visible part of
//!   the page, and for each of the 7 points the place, its line's rectangles and ms. The app stops at
//!   the first hit; the probe asks them all, and `page start` is the line the app would log. Rules
//!   from src/reading/page.rs.
//! - `para`, `line`: the paragraph and the line at the start: whether it is the whole document, the
//!   range guard, the length and the text (clipped). `para` also gives how far into the paragraph
//!   the start is, which the reader needs to find the sentence's beginning.
//! - `chars`: from the paragraph's start, the end moved N Characters, where N is a UTF-16 length;
//!   does `GetText` give those N units back? Once for part of the paragraph, once for all of it.
//! - `move`: an empty range moved by Paragraph, then by Line, one at a time to the document's end.
//!   No text is read.
//! - `walk`: ADR 0028's chunk loop from the start to the document's end: position to the end of the
//!   paragraph; over `READ_CHUNK_MAX`, 8 lines; still over, cut at a sentence end or a space. A
//!   refused paragraph is tried line by line. The first chunks are shown, then the totals.
//!
//! The range guard is ADR 0031's and 0037's (src/range_guard.rs), run before every `GetText`, walking up to
//! `READ_WALK` as the reader thread does. The `guard` lines say how many steps the walks took,
//! whether 8 (the hover thread's limit) would have refused, how many password fields were found
//! under the enclosing element and compared, and the search's ms. `walk` ends with the guards' ms.
//!
//! Refused text, and anything in a password field, is printed with neither text nor length.
//!
//! UI Automation's timeouts are 500 ms, as in the app; a timeout ends the block. `move` and `walk`
//! stop after 20 seconds each (`--secs`), or when the foreground window changes. The output holds
//! the text of the documents you visit: use test text, and keep the log out of git.
//!
//! With `--page` a block is only `fg`, `elem`, `start` and `page`, then the same again 3 seconds
//! later. No text is read. A blue outline shows the line of the first hit for 3 seconds: is it on
//! visible text? Leave the pointer outside the page.
//!
//! Run: `cargo run -p cv-platform-win --example read_probe` (add `> probe.txt` to keep the
//! output). Ctrl+C stops it and Windows frees the chord with the process; it changes nothing
//! system-wide, so there is nothing to restore.

fn main() {
    #[cfg(windows)]
    probe::run();
}

#[cfg(windows)]
mod probe {
    use super::{
        outline,
        page::{
            OnScreen, PAGE_DOWN, PAGE_START_MAX, PageEnd, Scrolled, on_screen, page_line,
            page_points, scrolled, search, visible_box,
        },
        rules::{Chain, RANGE_FIELDS_MAX, RangeFacts, overlaps, range_allowed},
    };
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use cv_core::{ScreenPoint, ScreenRect};
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HWND, POINT, RECT},
            Graphics::Gdi::{
                GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
            },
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
                Variant::{VARENUM, VARIANT, VT_ARRAY, VT_BOOL, VT_I4, VT_R8, VariantClear},
            },
            UI::{
                Accessibility::{
                    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest,
                    IUIAutomationCondition, IUIAutomationElement, IUIAutomationTextPattern,
                    IUIAutomationTextPattern2, IUIAutomationTextRange, IUIAutomationTextRange3,
                    IUIAutomationTreeWalker, TextPatternRangeEndpoint,
                    TextPatternRangeEndpoint_End as END, TextPatternRangeEndpoint_Start as START,
                    TextUnit, TextUnit_Character, TextUnit_Line, TextUnit_Paragraph,
                    TreeScope_Descendants, UIA_BoundingRectanglePropertyId,
                    UIA_ClassNamePropertyId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
                    UIA_E_TIMEOUT, UIA_EditControlTypeId, UIA_IsPasswordPropertyId,
                    UIA_RuntimeIdPropertyId, UIA_ScrollVerticalScrollPercentPropertyId,
                    UIA_TextPattern2Id, UIA_TextPatternId,
                    UIA_ValueIsReadOnlyPropertyId,
                },
                Input::KeyboardAndMouse::{
                    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, VK_R,
                },
                WindowsAndMessaging::{
                    GetClassNameW, GetForegroundWindow, GetMessageW, GetPhysicalCursorPos,
                    GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow, MSG, PM_REMOVE, PeekMessageW,
                    WM_HOTKEY,
                },
            },
        },
        core::{BOOL, Error, Interface, PWSTR, Result},
    };

    /// ADR 0028: the most control-view parents of the focused element looked at. The probe's
    /// guard walks as far too (see the top of the file).
    const READ_WALK: usize = 32;
    /// The hover thread's walk limit for the guard, the verdict printed next to `READ_WALK`'s.
    const HOVER_WALK: usize = 8;
    /// ADR 0028: the longest chunk, in UTF-16 units.
    const READ_CHUNK_MAX: usize = 2000;
    /// ADR 0028: a paragraph over the cap is read this many lines at a time.
    const CHUNK_LINES: i32 = 8;
    /// ADR 0028: this many blank chunks in a row end the session.
    const BLANK_MAX: usize = 200;
    /// UI Automation's timeouts, as on the app's threads.
    const UIA_TIMEOUT_MS: u32 = 500;
    /// The longest text printed; the rest is cut.
    const MAX_TEXT: usize = 80;
    /// How many of the walk's chunks are printed one by one.
    const CHUNKS_SHOWN: usize = 5;
    /// How long `move` (each unit) and `walk` may take, unless `--secs` says otherwise.
    const LIMIT_DEFAULT: Duration = Duration::from_secs(20);
    /// `--page`: from the first look to the second, and how long an outline stays.
    const PAGE_AGAIN: Duration = Duration::from_secs(3);

    pub fn run() {
        let Options { limit, page } = options();
        // Physical pixels everywhere, as in the app.
        cv_platform_win::set_dpi_awareness();

        // ADR 0003's rules for UIA: MTA first, on a thread that owns no window.
        if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
            eprintln!("[probe] CoInitializeEx failed: {}", describe(&e));
        }
        let reader = match create_uia().and_then(Reader::new) {
            Ok(reader) => reader,
            Err(e) => {
                eprintln!("[probe] UI Automation unavailable: {}", describe(&e));
                return;
            }
        };
        if page {
            // On its own thread: a UIA thread must not own windows.
            outline::spawn();
        }
        // No window: `WM_HOTKEY` comes to this thread's queue.
        let modifiers = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
        if let Err(e) = unsafe { RegisterHotKey(None, 1, modifiers, u32::from(VK_R.0)) } {
            eprintln!(
                "[probe] Ctrl+Alt+Shift+R could not be registered (close clear-view, or whatever \
                 else uses it): {}",
                describe(&e)
            );
            return;
        }

        println!(
            "read probe: focus a document and press Ctrl+Alt+Shift+R for one block. Text is shown \
             only where IsPassword is false. move and walk stop after {} s each. Ctrl+C to stop.",
            limit.as_secs()
        );
        let start = Instant::now();
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            if msg.message != WM_HOTKEY {
                continue;
            }
            println!("[{:>7.2}s]", start.elapsed().as_secs_f64());
            // On stderr too, so a redirected run shows when the next press can be made.
            eprintln!("[probe] reading, keep this window in front ...");
            let result = if page {
                page_block(&reader)
            } else {
                block(&reader, limit)
            };
            if page {
                outline::show([None; outline::SLOTS]);
            }
            match result {
                Ok(()) => println!("  done"),
                Err(Fail::TimedOut(what)) => {
                    println!("  TIMED OUT in {what}: the reader would stop (Hung)")
                }
                Err(Fail::Other(what)) => println!("  stopped: {what}"),
            }
            eprintln!("[probe] block done");
            // Presses made while the block ran are not wanted.
            while unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool()
            {
            }
        }
    }

    struct Options {
        limit: Duration,
        page: bool,
    }

    fn options() -> Options {
        let mut limit = LIMIT_DEFAULT;
        let mut page = false;
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--secs" => match args.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(secs) => limit = Duration::from_secs(secs),
                    None => eprintln!("[probe] --secs needs a number; keeping 20"),
                },
                "--page" => page = true,
                other => eprintln!("[probe] unknown argument {other:?} ignored"),
            }
        }
        Options { limit, page }
    }

    fn create_uia() -> Result<IUIAutomation> {
        let uia: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
        match uia.cast::<IUIAutomation2>() {
            Ok(uia2) => unsafe {
                let _ = uia2.SetConnectionTimeout(UIA_TIMEOUT_MS);
                let _ = uia2.SetTransactionTimeout(UIA_TIMEOUT_MS);
            },
            Err(e) => eprintln!(
                "[probe] IUIAutomation2 unavailable ({}); UIA timeouts stay 2 s and 20 s",
                describe(&e)
            ),
        }
        Ok(uia)
    }

    // ── Calls ────────────────────────────────────────────────────────────────────

    /// A call that failed, with its name and error. A timeout ends the block.
    #[derive(Debug)]
    enum Fail {
        TimedOut(String),
        Other(String),
    }

    type Outcome<T> = std::result::Result<T, Fail>;

    /// One UIA call. A timeout is told as in the app (focus/map.rs `is_hung`).
    fn call<T>(what: &str, f: impl FnOnce() -> Result<T>) -> Outcome<T> {
        let t = Instant::now();
        f().map_err(|e| {
            let text = format!("{} ({what})", describe(&e));
            if e.code().0 == UIA_E_TIMEOUT as i32
                || t.elapsed() >= Duration::from_millis(2 * u64::from(UIA_TIMEOUT_MS))
            {
                Fail::TimedOut(text)
            } else {
                Fail::Other(text)
            }
        })
    }

    /// As [`call`], where a null result with a success code means "there is none".
    fn call_opt<T>(what: &str, f: impl FnOnce() -> Result<T>) -> Outcome<Option<T>> {
        call(what, || match f() {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.code().is_ok() => Ok(None),
            Err(e) => Err(e),
        })
    }

    /// Keeps a failure that is not a timeout as text to print, so the block can go on.
    fn soft<T>(result: Outcome<T>) -> Outcome<std::result::Result<T, String>> {
        match result {
            Ok(v) => Ok(Ok(v)),
            Err(Fail::Other(text)) => Ok(Err(text)),
            Err(timeout) => Err(timeout),
        }
    }

    // ── The block ────────────────────────────────────────────────────────────────

    /// The UIA object, the one cache request every element read uses, the control-view walker and
    /// the `IsPassword == true` condition of the range guard.
    struct Reader {
        uia: IUIAutomation,
        request: IUIAutomationCacheRequest,
        walker: IUIAutomationTreeWalker,
        password_condition: IUIAutomationCondition,
    }

    impl Reader {
        fn new(uia: IUIAutomation) -> Result<Self> {
            let request = unsafe { uia.CreateCacheRequest() }?;
            for property in [
                UIA_ControlTypePropertyId,
                UIA_ClassNamePropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_RuntimeIdPropertyId,
                UIA_ValueIsReadOnlyPropertyId,
            ] {
                unsafe { request.AddProperty(property) }?;
            }
            for pattern in [UIA_TextPatternId, UIA_TextPattern2Id] {
                unsafe { request.AddPattern(pattern) }?;
            }
            let walker = unsafe { uia.ControlViewWalker() }?;
            let password_condition =
                unsafe { uia.CreatePropertyCondition(UIA_IsPasswordPropertyId, &true.into()) }?;
            Ok(Self {
                uia,
                request,
                walker,
                password_condition,
            })
        }

        fn parent(&self, element: &IUIAutomationElement) -> Outcome<Option<IUIAutomationElement>> {
            call_opt("GetParentElementBuildCache", || unsafe {
                self.walker
                    .GetParentElementBuildCache(element, &self.request)
            })
        }
    }

    /// The Edit or Document that is read.
    struct Holder {
        element: IUIAutomationElement,
        pattern: IUIAutomationTextPattern,
        id: Option<Vec<i32>>,
        document: IUIAutomationTextRange,
    }

    /// The `fg` line. `None` when the window is hung.
    fn front() -> Option<HWND> {
        let fg = unsafe { GetForegroundWindow() };
        let hung = !fg.is_invalid() && unsafe { IsHungAppWindow(fg) }.as_bool();
        println!(
            "  fg    {} class {:?}{}",
            process_name(fg),
            class_name(fg),
            if hung { "  HUNG, not asked" } else { "" }
        );
        (!hung).then_some(fg)
    }

    /// `--page`: the start points now and `PAGE_AGAIN` later, with nothing else in between.
    fn page_block(reader: &Reader) -> Outcome<()> {
        let Some(fg) = front() else { return Ok(()) };
        for again in [false, true] {
            if again {
                thread::sleep(PAGE_AGAIN);
                outline::show([None; outline::SLOTS]);
                if unsafe { GetForegroundWindow() } != fg {
                    println!("  stopped: another window is in front");
                    return Ok(());
                }
                println!("  -- {} s later", PAGE_AGAIN.as_secs());
            }
            // From the focused element again, as another press would.
            let Some(holder) = find_holder(reader)? else {
                return Ok(());
            };
            let (_, hit) = start_point(&holder, fg)?;
            let mut rects = [None; outline::SLOTS];
            rects[2] = hit;
            outline::show(rects);
        }
        thread::sleep(PAGE_AGAIN);
        Ok(())
    }

    fn block(reader: &Reader, limit: Duration) -> Outcome<()> {
        let Some(fg) = front() else { return Ok(()) };
        let Some(holder) = find_holder(reader)? else {
            return Ok(());
        };
        let (Some(start), _) = start_point(&holder, fg)? else {
            println!("  no start point: nothing to read");
            return Ok(());
        };

        let paragraph = unit_block(reader, &holder, &start, TextUnit_Paragraph, "para")?;
        unit_block(reader, &holder, &start, TextUnit_Line, "line")?;
        match paragraph {
            Some((range, text)) => chars_block(reader, &holder, &range, &text)?,
            None => println!("  chars not tried (no paragraph text)"),
        }
        for (unit, name) in [(TextUnit_Paragraph, "paragraph"), (TextUnit_Line, "line")] {
            if let Err(msg) = soft(move_block(&holder, &start, unit, name, fg, limit))? {
                println!("  move  by {name}: {msg}");
            }
        }
        walk_block(reader, &holder, &start, fg, limit)
    }

    /// The `elem` line. `None` when there is nothing to read, or something on the way up is, or
    /// may be, a password field.
    fn find_holder(reader: &Reader) -> Outcome<Option<Holder>> {
        let t = Instant::now();
        let focused = call("GetFocusedElementBuildCache", || unsafe {
            reader.uia.GetFocusedElementBuildCache(&reader.request)
        })?;
        let mut passwords = Vec::new();
        let mut current = focused.clone();
        let mut found = None;
        for step in 0..=READ_WALK {
            passwords.push(cached_password(&current));
            let kind = unsafe { current.CachedControlType() }.ok();
            let text = unsafe {
                current.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            };
            if let (Some(kind), Ok(pattern)) = (kind, text)
                && (kind == UIA_EditControlTypeId || kind == UIA_DocumentControlTypeId)
            {
                found = Some((current, pattern, step));
                break;
            }
            if step == READ_WALK {
                break;
            }
            match reader.parent(&current)? {
                Some(parent) => current = parent,
                None => break,
            }
        }
        let took = ms(t.elapsed());
        let Some((element, pattern, steps)) = found else {
            println!(
                "  elem  focused {}: no Edit or Document with a Text pattern in {} elements \
                 (Nothing)   {took}",
                element_about(&focused),
                passwords.len()
            );
            return Ok(None);
        };
        println!(
            "  elem  {}{}  password {}   {took}",
            element_about(&element),
            if steps == 0 {
                "  (focused)".to_string()
            } else {
                format!("  {steps} up from {}", element_about(&focused))
            },
            values(&passwords),
        );
        if !path_allowed(&passwords) {
            println!("  text  {}", withheld(&passwords));
            return Ok(None);
        }
        let document = call("DocumentRange", || unsafe { pattern.DocumentRange() })?;
        let t = Instant::now();
        let compare = soft(order(&document, START, &document, END))?;
        println!("  document {}   {}", document_line(&compare), ms(t.elapsed()));
        Ok(Some(Holder {
            id: runtime_id(&element),
            element,
            pattern,
            document,
        }))
    }

    /// The `document` line (B-021): what comparing the document range's own ends gave, which is how
    /// the app tells an empty document (ADR 0035). A number or an error, never text.
    fn document_line(compare: &std::result::Result<i32, String>) -> String {
        match compare {
            Ok(0) => "empty (start to end 0)".into(),
            Ok(n) => format!("not empty (start to end {n})"),
            Err(why) => format!("can't say: {why}"),
        }
    }

    // ── The start point ──────────────────────────────────────────────────────────

    const STARTS: [&str; 5] = ["caret", "pointer", "page", "visible", "document"];

    /// The `start` and `page` lines: the five points, each an empty range, the one that is used, and
    /// the line's rectangle when a point in the page was a hit.
    fn start_point(
        holder: &Holder,
        fg: HWND,
    ) -> Outcome<(Option<IUIAutomationTextRange>, Option<ScreenRect>)> {
        let mut found: [Option<IUIAutomationTextRange>; 5] = Default::default();
        let mut hit = None;
        for (i, name) in STARTS.iter().enumerate() {
            let t = Instant::now();
            let point = match i {
                0 => caret(holder),
                1 => at_pointer(holder),
                2 => page_start(holder, fg, &mut hit),
                3 => first_visible(holder),
                _ => Ok(Ok((holder.document.clone(), String::new()))),
            };
            // Any failure but a timeout means "this one has no start point".
            let point = match soft(point)? {
                Ok(point) => point,
                Err(msg) => Err(msg),
            };
            let line = match point {
                Ok((range, how)) => {
                    let at = collapsed(&range, START)?;
                    let place = place(&at, &holder.document)?;
                    found[i] = Some(at);
                    format!("{place}{how}")
                }
                Err(why) => format!("none: {why}"),
            };
            println!("  start {name:<8} {line}   {}", ms(t.elapsed()));
        }
        let picked = pick_start(&found.each_ref().map(|f| f.is_some()));
        println!("  start -> {}", picked.map_or("none", |i| STARTS[i]));
        Ok((picked.and_then(|i| found[i].take()), hit))
    }

    /// A start point with how it was found, or why there is none.
    type Point = Outcome<std::result::Result<(IUIAutomationTextRange, String), String>>;

    fn caret(holder: &Holder) -> Point {
        let mut first = String::new();
        if let Ok(pattern) = unsafe {
            holder
                .element
                .GetCachedPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
        } {
            let mut active = BOOL(0);
            let range = call_opt("GetCaretRange", || unsafe {
                pattern.GetCaretRange(&mut active)
            });
            match soft(range)? {
                Ok(Some(range)) => {
                    let state = if active.as_bool() {
                        "active"
                    } else {
                        "INACTIVE"
                    };
                    return Ok(Ok((range, format!("  (GetCaretRange, {state})"))));
                }
                Ok(None) => first = "GetCaretRange gave none; ".into(),
                Err(msg) => first = format!("{msg}; "),
            }
        }
        let ranges = call_opt("GetSelection", || unsafe { holder.pattern.GetSelection() })?;
        let count = match &ranges {
            Some(ranges) => call("Length", || unsafe { ranges.Length() })?,
            None => 0,
        };
        let Some(ranges) = ranges.filter(|_| count > 0) else {
            return Ok(Err(format!("{first}no selection range")));
        };
        let range = call("GetElement", || unsafe { ranges.GetElement(0) })?;
        Ok(Ok((range, format!("  ({first}GetSelection[0] of {count})"))))
    }

    fn at_pointer(holder: &Holder) -> Point {
        let mut pt = POINT::default();
        if let Err(e) = unsafe { GetPhysicalCursorPos(&mut pt) } {
            return Ok(Err(describe(&e)));
        }
        let inside = unsafe { holder.element.CachedBoundingRectangle() }.is_ok_and(|r| {
            (r.left..r.right).contains(&pt.x) && (r.top..r.bottom).contains(&pt.y)
        });
        if !inside {
            return Ok(Err(format!(
                "the pointer {},{} is outside the element",
                pt.x, pt.y
            )));
        }
        Ok(
            match call_opt("RangeFromPoint", || unsafe {
                holder.pattern.RangeFromPoint(pt)
            })? {
                Some(range) => Ok((range, format!("  ({},{})", pt.x, pt.y))),
                None => Err("RangeFromPoint gave none".into()),
            },
        )
    }

    /// One point of the page: what was found there, and when, from the start of the search.
    struct Looked {
        began: Duration,
        took: Duration,
        /// `None` when there is no place in the document.
        found: Option<(IUIAutomationTextRange, OnScreen)>,
        rects: Vec<ScreenRect>,
        note: String,
    }

    /// ADR 0036's start point. Asks every point, prints them, then ends as the app's search would.
    fn page_start(holder: &Holder, fg: HWND, hit: &mut Option<ScreenRect>) -> Point {
        if unsafe { holder.element.CachedControlType() }.ok() != Some(UIA_DocumentControlTypeId) {
            return Ok(Err("not a Document".into()));
        }
        let t = Instant::now();
        let percent = match soft(scroll_percent(holder))? {
            Ok((percent, vt)) => {
                println!(
                    "  page  scroll {}   {}",
                    percent.map_or(format!("not known (VARIANT type {vt})"), |p| format!("{p}%")),
                    ms(t.elapsed())
                );
                percent
            }
            Err(msg) => {
                println!("  page  scroll not known: {msg}");
                None
            }
        };
        match scrolled(percent) {
            Scrolled::Yes => {}
            Scrolled::Top => {
                println!("  page  {}", page_line(percent, PageEnd::Top, t.elapsed()));
                return Ok(Ok((holder.document.clone(), "  (not scrolled)".into())));
            }
            Scrolled::Unknown => return Ok(Err("the page does not say that it is scrolled".into())),
        }
        let Some(shown) = page_box(holder, fg) else {
            return Ok(Err("too little of the page is on the screen".into()));
        };

        let points = page_points(shown);
        let mut looks = Vec::new();
        for point in points {
            let began = t.elapsed();
            let (found, rects, note) = match soft(at_page_point(holder, point, shown))? {
                Ok(Ok((at, on, rects))) => {
                    let note = place(&at, &holder.document)?;
                    (Some((at, on)), rects, note.to_string())
                }
                Ok(Err(why)) | Err(why) => (None, Vec::new(), why),
            };
            let took = t.elapsed() - began;
            looks.push(Looked { began, took, found, rects, note });
        }
        println!("  page  box {shown}");
        for (i, look) in looks.iter().enumerate() {
            println!(
                "  page  point {} ({}%) at {}: {}, {}, {} rects{}   {}",
                i + 1,
                PAGE_DOWN[i],
                points[i],
                match &look.found {
                    Some((_, OnScreen::Hit)) => "hit",
                    Some((_, OnScreen::Miss)) => "miss",
                    Some((_, OnScreen::NoRects)) => "no rectangles",
                    None => "no place",
                },
                look.note,
                look.rects.len(),
                look.rects.first().map_or(String::new(), |r| format!(", the first {r}")),
                ms(look.took),
            );
        }

        // The app's search over the same answers.
        let mut next = 0;
        let mut last = Duration::ZERO;
        let mut left = looks.iter().map(|look| look.found.clone());
        let ended: Outcome<_> = search(
            &points,
            || {
                let in_time = looks[next].began < PAGE_START_MAX;
                if in_time {
                    last = looks[next].began + looks[next].took;
                    next += 1;
                }
                in_time
            },
            |_| Ok(left.next().flatten()),
        );
        let (end, place) = ended?;
        println!("  page  {}", page_line(percent, end, last));
        if let PageEnd::Hit(i) = end {
            *hit = looks[i].rects.first().copied();
        }
        Ok(place.map(|at| (at, String::new())).ok_or("no point gave a place".into()))
    }

    /// The document's vertical scroll position and the type of the answer. The default is not taken:
    /// it is 0, the same as at the top.
    fn scroll_percent(holder: &Holder) -> Outcome<(Option<f64>, u16)> {
        let value = call("GetCurrentPropertyValueEx", || unsafe {
            holder
                .element
                .GetCurrentPropertyValueEx(UIA_ScrollVerticalScrollPercentPropertyId, true)
        })?;
        let number = (value.vt() == VT_R8)
            .then(|| unsafe { value.Anonymous.Anonymous.Anonymous.dblVal });
        Ok((number, value.vt().0))
    }

    /// The part of the document on the screen.
    fn page_box(holder: &Holder, fg: HWND) -> Option<ScreenRect> {
        let document = unsafe { holder.element.CachedBoundingRectangle() }.ok()?;
        let mut window = RECT::default();
        unsafe { GetWindowRect(fg, &mut window) }.ok()?;
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), &mut monitor) }
            .ok()
            .ok()?;
        let [document, window, monitor] = [document, window, monitor.rcMonitor].map(|r| ScreenRect {
            left: r.left,
            top: r.top,
            width: (r.right - r.left).max(0) as u32,
            height: (r.bottom - r.top).max(0) as u32,
        });
        visible_box(document, window, monitor)
    }

    /// The place nearest a point with its line's rectangles, or why there is none.
    type PagePoint = std::result::Result<(IUIAutomationTextRange, OnScreen, Vec<ScreenRect>), String>;

    fn at_page_point(holder: &Holder, point: ScreenPoint, shown: ScreenRect) -> Outcome<PagePoint> {
        let pt = POINT { x: point.x, y: point.y };
        let range = call_opt("RangeFromPoint", || unsafe { holder.pattern.RangeFromPoint(pt) })?;
        let Some(range) = range else {
            return Ok(Err("RangeFromPoint gave none".into()));
        };
        let at = collapsed(&range, START)?;
        if order(&at, START, &holder.document, START)? < 0
            || order(&at, START, &holder.document, END)? > 0
        {
            return Ok(Err("outside the document".into()));
        }
        let line = expanded(&at, TextUnit_Line)?;
        let rects = call("GetBoundingRectangles", || bounding_rects(&line))?;
        Ok(Ok((at, on_screen(&rects, shown), rects)))
    }

    /// Doubles, four per line of text: left, top, width, height. Empty ones are left out, as in the app.
    fn bounding_rects(range: &IUIAutomationTextRange) -> Result<Vec<ScreenRect>> {
        let array = unsafe { range.GetBoundingRectangles() }?;
        if array.is_null() {
            return Ok(Vec::new());
        }
        let values = doubles(array);
        let _ = unsafe { SafeArrayDestroy(array) };
        Ok(values?
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|r| r[2] > 0.0 && r[3] > 0.0)
            .map(|r| ScreenRect {
                left: r[0].round() as i32,
                top: r[1].round() as i32,
                width: r[2].round() as u32,
                height: r[3].round() as u32,
            })
            .collect())
    }

    fn doubles(array: *const SAFEARRAY) -> Result<Vec<f64>> {
        let lower = unsafe { SafeArrayGetLBound(array, 1) }?;
        let upper = unsafe { SafeArrayGetUBound(array, 1) }?;
        let mut values = Vec::new();
        for i in lower..=upper {
            let mut value = 0f64;
            unsafe { SafeArrayGetElement(array, &i, (&mut value as *mut f64).cast()) }?;
            values.push(value);
        }
        Ok(values)
    }

    fn first_visible(holder: &Holder) -> Point {
        let ranges = call_opt("GetVisibleRanges", || unsafe {
            holder.pattern.GetVisibleRanges()
        })?;
        let count = match &ranges {
            Some(ranges) => call("Length", || unsafe { ranges.Length() })?,
            None => 0,
        };
        let Some(ranges) = ranges.filter(|_| count > 0) else {
            return Ok(Err("no visible range".into()));
        };
        let range = call("GetElement", || unsafe { ranges.GetElement(0) })?;
        // Microsoft: an empty range means that no text is visible.
        let empty = order(&range, START, &range, END)? == 0;
        let note = if empty {
            ", the first is EMPTY (nothing visible)"
        } else {
            ""
        };
        Ok(Ok((range, format!("  ({count} ranges{note})"))))
    }

    /// Where an empty range is in the document, without a length.
    fn place(
        at: &IUIAutomationTextRange,
        document: &IUIAutomationTextRange,
    ) -> Outcome<&'static str> {
        Ok(if order(at, START, document, START)? <= 0 {
            "at the document's start"
        } else if order(at, START, document, END)? >= 0 {
            "at the document's end"
        } else {
            "inside the document"
        })
    }

    // ── One unit, and Characters ─────────────────────────────────────────────────

    /// The `para` and `line` lines. Gives the range and its text when the guard allows it.
    fn unit_block(
        reader: &Reader,
        holder: &Holder,
        start: &IUIAutomationTextRange,
        unit: TextUnit,
        name: &str,
    ) -> Outcome<Option<(IUIAutomationTextRange, String)>> {
        let t = Instant::now();
        let range = match soft(expanded(start, unit))? {
            Ok(range) => range,
            Err(msg) => {
                println!("  {name}  FAILS: {msg}   {}", ms(t.elapsed()));
                return Ok(None);
            }
        };
        let whole = order(&range, START, &holder.document, START)? <= 0
            && order(&range, END, &holder.document, END)? >= 0;
        let expand = ms(t.elapsed());
        let read = match soft(guarded_text(reader, holder, &range))? {
            Ok(read) => read,
            Err(msg) => {
                println!("  {name}  {msg}   {}", ms(t.elapsed()));
                return Ok(None);
            }
        };
        println!(
            "  {name}  {}{}   (expand {expand}, guard {}, text {})",
            text_part(read.seen.allowed(), read.text.as_deref()),
            if whole {
                "  WHOLE DOCUMENT"
            } else {
                "  part of the document"
            },
            ms(read.guard_took),
            ms(read.text_took),
        );
        println!("  guard {}", read.seen.describe());
        let Some(text) = read.text else {
            return Ok(None);
        };
        if unit == TextUnit_Paragraph {
            // What the reader needs to find the beginning of the sentence at the start point.
            let t = Instant::now();
            let before = collapsed(&range, START)?;
            set_end(&before, start, START)?;
            let before = match soft(guarded_text(reader, holder, &before))? {
                Ok(before) => text_part(before.seen.allowed(), before.text.as_deref()),
                Err(msg) => msg,
            };
            println!("        before the start: {before}   {}", ms(t.elapsed()));
        }
        Ok(Some((range, text)))
    }

    /// The `chars` lines: does moving N Characters cover N UTF-16 units of the text?
    fn chars_block(
        reader: &Reader,
        holder: &Holder,
        paragraph: &IUIAutomationTextRange,
        text: &str,
    ) -> Outcome<()> {
        let part = cut_at_space(text, text.encode_utf16().count() / 2);
        let mut tries = vec![("part", part)];
        // A text over the cap was cut by GetText, maybe in the middle of a character.
        if text.encode_utf16().count() <= READ_CHUNK_MAX {
            tries.push(("all ", text));
        }
        for (name, expected) in tries {
            let count = expected.encode_utf16().count();
            if count == 0 {
                println!("  chars {name} not tried (no text)");
                continue;
            }
            let t = Instant::now();
            let line = match soft(move_and_check(reader, holder, paragraph, expected))? {
                Ok((moved, true, _)) => format!("MATCH, moved {moved} of {count}"),
                Ok((moved, false, got)) => format!("NO MATCH, moved {moved} of {count}, got {got}"),
                Err(msg) => msg,
            };
            println!("  chars {name} {line}   {}", ms(t.elapsed()));
        }
        Ok(())
    }

    /// Moves `expected`'s UTF-16 length in Characters from the start of `from` and reads what
    /// that covers: the units moved, whether it is `expected`, and what to print.
    fn move_and_check(
        reader: &Reader,
        holder: &Holder,
        from: &IUIAutomationTextRange,
        expected: &str,
    ) -> Outcome<(i32, bool, String)> {
        let range = collapsed(from, START)?;
        let count = expected.encode_utf16().count() as i32;
        let moved = call("MoveEndpointByUnit Character", || unsafe {
            range.MoveEndpointByUnit(END, TextUnit_Character, count)
        })?;
        let read = guarded_text(reader, holder, &range)?;
        let same = read.text.as_deref() == Some(expected);
        Ok((
            moved,
            same,
            text_part(read.seen.allowed(), read.text.as_deref()),
        ))
    }

    // ── To the end ───────────────────────────────────────────────────────────────

    /// A `move` line: an empty range moved one unit at a time to the document's end.
    fn move_block(
        holder: &Holder,
        start: &IUIAutomationTextRange,
        unit: TextUnit,
        name: &str,
        fg: HWND,
        limit: Duration,
    ) -> Outcome<()> {
        let mut at = collapsed(start, START)?;
        let mut times = Vec::new();
        let began = Instant::now();
        let end = loop {
            if began.elapsed() >= limit {
                break "time limit";
            }
            if unsafe { GetForegroundWindow() } != fg {
                break "foreground changed";
            }
            let next = collapsed(&at, START)?;
            let t = Instant::now();
            let moved = call("Move", || unsafe { next.Move(unit, 1) })?;
            times.push(t.elapsed());
            if moved == 0 {
                break "Move gave 0";
            }
            if order(&next, START, &at, START)? <= 0 {
                break "STUCK (Move did not advance)";
            }
            at = next;
        };
        println!(
            "  move  by {name}: {end}, {}   {}",
            place(&at, &holder.document)?,
            stats(&times)
        );
        Ok(())
    }

    /// What the chunk loop counted.
    #[derive(Default)]
    struct Totals {
        chunks: usize,
        units: usize,
        blank: usize,
        /// Paragraphs the guard refused, and lines of those.
        refused_paragraphs: usize,
        refused_lines: usize,
        /// Chunks the guard would refuse with the hover thread's walk limit but not with `READ_WALK`.
        refused_at_hover_walk: usize,
        most_steps: usize,
        most_fields: usize,
        /// How long each guard took.
        guards: Vec<Duration>,
        /// Chunks with more than the cap left in their paragraph, chunks still over it after 8 lines, and the restarts after
        /// those that did not match.
        over_cap: usize,
        cut: usize,
        cut_mismatch: usize,
    }

    /// The `walk` lines: ADR 0028's chunk loop.
    fn walk_block(
        reader: &Reader,
        holder: &Holder,
        start: &IUIAutomationTextRange,
        fg: HWND,
        limit: Duration,
    ) -> Outcome<()> {
        let mut totals = Totals::default();
        let mut progress = Progress::default();
        let mut times = Vec::new();
        let mut at = collapsed(start, START)?;
        // While set, the position is in a refused paragraph, read line by line up to its end.
        let mut lines_until: Option<IUIAutomationTextRange> = None;
        let began = Instant::now();
        let end = loop {
            if order(&at, START, &holder.document, END)? >= 0 {
                break "reached the document's end";
            }
            if began.elapsed() >= limit {
                break "time limit";
            }
            if unsafe { GetForegroundWindow() } != fg {
                break "foreground changed (the reader would pause)";
            }
            let t = Instant::now();
            let chunk = match next_chunk(reader, holder, &at, &mut lines_until, &mut totals) {
                Ok(chunk) => chunk,
                Err(Fail::Other(msg)) => {
                    println!("  walk  chunk {}: {msg}", totals.chunks);
                    break "a call failed";
                }
                Err(timeout) => {
                    println!(
                        "  walk  timed out at chunk {}   {}",
                        totals.chunks,
                        stats(&times)
                    );
                    return Err(timeout);
                }
            };
            times.push(t.elapsed());
            let blank = chunk.text.as_deref().is_some_and(is_blank);
            if totals.chunks < CHUNKS_SHOWN {
                println!(
                    "  walk  {} {} {}{}   {}",
                    totals.chunks,
                    chunk.how,
                    text_part(chunk.text.is_some(), chunk.text.as_deref()),
                    if blank { "  blank" } else { "" },
                    ms(t.elapsed())
                );
            }
            totals.chunks += 1;
            totals.blank += usize::from(blank);
            totals.units += chunk.text.map_or(0, |t| t.encode_utf16().count());
            if let Some(stop) = progress.step(order(&chunk.next, START, &at, START)?, blank) {
                break stop;
            }
            at = chunk.next;
        };
        println!("  walk  {end}   {}", stats(&times));
        println!(
            "        {} UTF-16 units read, blank chunks {}, refused paragraphs {} and lines {}, \
             refused only at {HOVER_WALK} steps {}, most steps {}, most password fields {}",
            totals.units,
            totals.blank,
            totals.refused_paragraphs,
            totals.refused_lines,
            totals.refused_at_hover_walk,
            totals.most_steps,
            totals.most_fields,
        );
        println!("        guard alone: {}", stats(&totals.guards));
        println!(
            "        chunks with over {READ_CHUNK_MAX} left in the paragraph: {}, still over after {CHUNK_LINES} lines: \
             {}, restarts by Character that did not match: {}",
            totals.over_cap, totals.cut, totals.cut_mismatch,
        );
        Ok(())
    }

    /// One chunk: how it was made, its text (`None` when refused) and where the next one starts.
    struct Chunk {
        how: &'static str,
        text: Option<String>,
        next: IUIAutomationTextRange,
    }

    fn next_chunk(
        reader: &Reader,
        holder: &Holder,
        at: &IUIAutomationTextRange,
        lines_until: &mut Option<IUIAutomationTextRange>,
        totals: &mut Totals,
    ) -> Outcome<Chunk> {
        // Out of the refused paragraph?
        if let Some(until) = lines_until.as_ref()
            && order(at, START, until, END)? >= 0
        {
            *lines_until = None;
        }

        if let Some(until) = lines_until.as_ref() {
            let line = from_to_end_of(at, &expanded(at, TextUnit_Line)?)?;
            clamp_end(&line, until)?;
            let read = guarded_text(reader, holder, &line)?;
            totals.saw(&read);
            if read.text.is_none() {
                totals.refused_lines += 1;
            }
            return Ok(Chunk {
                how: "line",
                text: read.text,
                next: collapsed(&line, END)?,
            });
        }

        let paragraph = from_to_end_of(at, &expanded(at, TextUnit_Paragraph)?)?;
        let read = guarded_text(reader, holder, &paragraph)?;
        totals.saw(&read);
        if order(&paragraph, END, at, START)? <= 0 {
            // The paragraph does not go past the position: the caller sees it did not advance.
            return Ok(Chunk {
                how: "paragraph",
                text: read.text,
                next: collapsed(&paragraph, END)?,
            });
        }
        let Some(text) = read.text else {
            // The position stays; the paragraph is read line by line from here.
            totals.refused_paragraphs += 1;
            *lines_until = Some(paragraph);
            return next_chunk(reader, holder, at, lines_until, totals);
        };
        if text.encode_utf16().count() <= READ_CHUNK_MAX {
            return Ok(Chunk {
                how: "paragraph",
                text: Some(text),
                next: collapsed(&paragraph, END)?,
            });
        }

        // Over the cap: the end becomes the position plus 8 lines.
        totals.over_cap += 1;
        let lines = collapsed(at, START)?;
        call("MoveEndpointByUnit Line", || unsafe {
            lines.MoveEndpointByUnit(END, TextUnit_Line, CHUNK_LINES)
        })?;
        clamp_end(&lines, &paragraph)?;
        let read = guarded_text(reader, holder, &lines)?;
        totals.saw(&read);
        let Some(text) = read.text else {
            totals.refused_paragraphs += 1;
            *lines_until = Some(paragraph);
            return next_chunk(reader, holder, at, lines_until, totals);
        };
        if text.encode_utf16().count() <= READ_CHUNK_MAX {
            return Ok(Chunk {
                how: "8 lines",
                text: Some(text),
                next: collapsed(&lines, END)?,
            });
        }

        // Still over: cut the text, and move the start by Characters.
        totals.cut += 1;
        let kept = chunk_cut(&text);
        let count = kept.encode_utf16().count() as i32;
        let next = collapsed(at, START)?;
        call("MoveEndpointByUnit Character", || unsafe {
            next.MoveEndpointByUnit(END, TextUnit_Character, count)
        })?;
        let next = if guarded_text(reader, holder, &next)?.text.as_deref() == Some(kept) {
            collapsed(&next, END)?
        } else {
            totals.cut_mismatch += 1;
            collapsed(&expanded(at, TextUnit_Line)?, END)?
        };
        Ok(Chunk {
            how: "cut",
            text: Some(kept.to_string()),
            next,
        })
    }

    impl Totals {
        fn saw(&mut self, read: &Read) {
            let seen = &read.seen;
            self.guards.push(read.guard_took);
            self.most_steps = self.most_steps.max(seen.facts.steps());
            self.most_fields = self.most_fields.max(seen.found);
            if seen.allowed() && !allowed_within(&seen.facts, HOVER_WALK) {
                self.refused_at_hover_walk += 1;
            }
        }
    }

    // ── Ranges ───────────────────────────────────────────────────────────────────

    /// An empty copy at one end of `range`.
    fn collapsed(
        range: &IUIAutomationTextRange,
        at: TextPatternRangeEndpoint,
    ) -> Outcome<IUIAutomationTextRange> {
        let copy = call("Clone", || unsafe { range.Clone() })?;
        let other = if at == START { END } else { START };
        call("MoveEndpointByRange", || unsafe {
            copy.MoveEndpointByRange(other, &copy, at)
        })?;
        Ok(copy)
    }

    /// The whole unit at an empty range.
    fn expanded(at: &IUIAutomationTextRange, unit: TextUnit) -> Outcome<IUIAutomationTextRange> {
        let range = collapsed(at, START)?;
        call("ExpandToEnclosingUnit", || unsafe {
            range.ExpandToEnclosingUnit(unit)
        })?;
        Ok(range)
    }

    /// From the position to the end of the unit it is in.
    fn from_to_end_of(
        at: &IUIAutomationTextRange,
        unit: &IUIAutomationTextRange,
    ) -> Outcome<IUIAutomationTextRange> {
        let range = collapsed(at, START)?;
        set_end(&range, unit, END)?;
        Ok(range)
    }

    fn set_end(
        range: &IUIAutomationTextRange,
        to: &IUIAutomationTextRange,
        at: TextPatternRangeEndpoint,
    ) -> Outcome<()> {
        call("MoveEndpointByRange", || unsafe {
            range.MoveEndpointByRange(END, to, at)
        })
    }

    /// Pulls the end back to the end of `until` when it is past it.
    fn clamp_end(range: &IUIAutomationTextRange, until: &IUIAutomationTextRange) -> Outcome<()> {
        if order(range, END, until, END)? > 0 {
            set_end(range, until, END)?;
        }
        Ok(())
    }

    /// Below 0 when `a`'s endpoint is earlier in the text than `b`'s, 0 when the same.
    fn order(
        a: &IUIAutomationTextRange,
        a_end: TextPatternRangeEndpoint,
        b: &IUIAutomationTextRange,
        b_end: TextPatternRangeEndpoint,
    ) -> Outcome<i32> {
        call("CompareEndpoints", || unsafe {
            a.CompareEndpoints(a_end, b, b_end)
        })
    }

    // ── The guard ────────────────────────────────────────────────────────────────

    /// A guarded read: what the guard saw, and the text when it allowed it.
    struct Read {
        seen: Seen,
        guard_took: Duration,
        text: Option<String>,
        text_took: Duration,
    }

    /// The only place that calls `GetText`: after the guard, and only when it allows the range.
    fn guarded_text(
        reader: &Reader,
        holder: &Holder,
        range: &IUIAutomationTextRange,
    ) -> Outcome<Read> {
        let t = Instant::now();
        let seen = guard(reader, holder, range)?;
        let guard_took = t.elapsed();
        let t = Instant::now();
        let text = if seen.allowed() {
            let text = call("GetText", || unsafe {
                range.GetText(READ_CHUNK_MAX as i32 + 1)
            })?;
            Some(text.to_string())
        } else {
            None
        };
        Ok(Read {
            seen,
            guard_took,
            text,
            text_took: t.elapsed(),
        })
    }

    #[derive(Default)]
    struct Seen {
        /// The elements enclosing the last character and the rest.
        last_in: String,
        body_in: String,
        /// The password fields found, and how long the search and the comparing took.
        found: usize,
        search_took: Duration,
        facts: RangeFacts,
    }

    impl Seen {
        fn allowed(&self) -> bool {
            range_allowed(&self.facts)
        }

        fn describe(&self) -> String {
            let chain = |name: &str, about: &str, chain: &Chain| {
                format!(
                    "{name} in {about}, {} steps up {} reached {}",
                    chain.passwords.len(),
                    values(&chain.passwords),
                    if chain.reached { "yes" } else { "NO" },
                )
            };
            let body = match &self.facts.body {
                Some(body) => chain("body", &self.body_in, body),
                None => "no body".into(),
            };
            let fields = if !self.facts.searched {
                "not searched".into()
            } else if self.facts.too_many {
                format!("{} password fields (over {RANGE_FIELDS_MAX}), {}", self.found, ms(self.search_took))
            } else {
                format!(
                    "{} password fields, overlap {}, {}",
                    self.found,
                    if self.facts.fields.contains(&true) { "YES" } else { "no" },
                    ms(self.search_took)
                )
            };
            let verdict = |allowed| if allowed { "allowed" } else { "REFUSED" };
            format!(
                "{}, {body}, {fields} -> {} (with {HOVER_WALK} steps: {})",
                chain("last", &self.last_in, &self.facts.last),
                verdict(self.allowed()),
                verdict(allowed_within(&self.facts, HOVER_WALK)),
            )
        }
    }

    /// The range guard of ADR 0031 and 0037, as the reader thread runs it (src/range_guard.rs `guard`). A failed
    /// call that is not a timeout ends the read here instead of refusing it.
    fn guard(reader: &Reader, holder: &Holder, range: &IUIAutomationTextRange) -> Outcome<Seen> {
        let mut seen = Seen::default();
        let body = call("Clone", || unsafe { range.Clone() })?;
        let moved = call("MoveEndpointByUnit", || unsafe {
            body.MoveEndpointByUnit(END, TextUnit_Character, -1)
        })?;
        let last = call("Clone", || unsafe { range.Clone() })?;
        let has_body = moved != 0 && order(&body, END, &body, START)? > 0;
        if has_body {
            call("MoveEndpointByRange", || unsafe {
                last.MoveEndpointByRange(START, &body, END)
            })?;
        }

        let (chain, enclosing) = walk_up(reader, holder, &last)?;
        seen.last_in = enclosing.as_ref().map_or("?".into(), element_about);
        // With no body, the last character's enclosing element is searched (ADR 0037).
        let mut clean = chain.clean();
        let mut enclosing = enclosing;
        seen.facts.last = chain;
        if has_body {
            let (chain, around) = walk_up(reader, holder, &body)?;
            clean = chain.clean();
            seen.facts.body = Some(chain);
            seen.body_in = around.as_ref().map_or("?".into(), element_about);
            enclosing = around;
        }
        let Some(enclosing) = enclosing.filter(|_| clean) else {
            return Ok(seen);
        };

        let t = Instant::now();
        let found = call_opt("FindAllBuildCache", || unsafe {
            enclosing.FindAllBuildCache(
                TreeScope_Descendants,
                &reader.password_condition,
                &reader.request,
            )
        })?;
        if let Some(found) = found {
            seen.found = call("fields Length", || unsafe { found.Length() })?.max(0) as usize;
            seen.facts.too_many = seen.found > RANGE_FIELDS_MAX;
            let compared = if seen.facts.too_many { 0 } else { seen.found };
            for i in 0..compared {
                let field = call("fields GetElement", || unsafe { found.GetElement(i as i32) })?;
                let overlap = soft(field_overlaps(holder, &field, range))?.unwrap_or(true);
                seen.facts.fields.push(overlap);
                if overlap {
                    break;
                }
            }
        }
        seen.facts.searched = true;
        seen.search_took = t.elapsed();
        Ok(seen)
    }

    /// The range's enclosing element and its control-view parents up to the Text element, and the
    /// enclosing element itself.
    fn walk_up(
        reader: &Reader,
        holder: &Holder,
        range: &IUIAutomationTextRange,
    ) -> Outcome<(Chain, Option<IUIAutomationElement>)> {
        let mut chain = Chain::default();
        let Ok(range) = range.cast::<IUIAutomationTextRange3>() else {
            return Ok((chain, None));
        };
        let enclosing = call_opt("GetEnclosingElementBuildCache", || unsafe {
            range.GetEnclosingElementBuildCache(&reader.request)
        })?;
        let mut next = enclosing.clone();
        while let Some(current) = next {
            let id = runtime_id(&current);
            if id.is_none() {
                break;
            }
            if id == holder.id {
                chain.reached = true;
                break;
            }
            chain.passwords.push(cached_password(&current));
            if chain.passwords.len() > READ_WALK {
                break;
            }
            next = reader.parent(&current)?;
        }
        Ok((chain, enclosing))
    }

    fn field_overlaps(
        holder: &Holder,
        field: &IUIAutomationElement,
        range: &IUIAutomationTextRange,
    ) -> Outcome<bool> {
        let field = call("RangeFromChild", || unsafe { holder.pattern.RangeFromChild(field) })?;
        Ok(overlaps(
            order(&field, START, range, END)?,
            order(&field, END, range, START)?,
            order(&field, START, range, START)?,
        ))
    }

    // ── Elements and windows ─────────────────────────────────────────────────────

    /// Type, class and read-only state. No name: a web page's is its title, a control's may be
    /// its content.
    fn element_about(element: &IUIAutomationElement) -> String {
        let kind = unsafe { element.CachedControlType() }.map_or(0, |t| t.0);
        let class = unsafe { element.CachedClassName() }
            .map(|c| c.to_string())
            .unwrap_or_default();
        let read_only = unsafe { element.GetCachedPropertyValue(UIA_ValueIsReadOnlyPropertyId) }
            .ok()
            .and_then(variant_bool);
        format!(
            "{} {class:?} read-only {}",
            control_type_name(kind),
            yes_no(read_only)
        )
    }

    fn cached_password(element: &IUIAutomationElement) -> Option<bool> {
        unsafe { element.CachedIsPassword() }
            .ok()
            .map(|b| b.as_bool())
    }

    /// A VT_BOOL's value; anything else (UIA's "not supported" value is a VT_UNKNOWN) is `None`.
    fn variant_bool(mut v: VARIANT) -> Option<bool> {
        // SAFETY: `vt` says which union field is live; `boolVal` is read only for VT_BOOL.
        let value = unsafe {
            let inner = &v.Anonymous.Anonymous;
            (inner.vt == VT_BOOL).then(|| inner.Anonymous.boolVal.as_bool())
        };
        let _ = unsafe { VariantClear(&mut v) };
        value
    }

    /// The cached runtime id, a `SAFEARRAY` of `i32`; the variant is cleared after.
    fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
        let mut variant =
            unsafe { element.GetCachedPropertyValue(UIA_RuntimeIdPropertyId) }.ok()?;
        // SAFETY: the union field read is used only when `vt` says it is set.
        let (vt, array): (VARENUM, *mut SAFEARRAY) = unsafe {
            let inner = &*variant.Anonymous.Anonymous;
            (inner.vt, inner.Anonymous.parray)
        };
        let mut id = None;
        if vt == VARENUM(VT_ARRAY.0 | VT_I4.0) && !array.is_null() {
            id = (|| {
                let low = unsafe { SafeArrayGetLBound(array, 1) }.ok()?;
                let high = unsafe { SafeArrayGetUBound(array, 1) }.ok()?;
                let mut out = Vec::new();
                for i in low..=high {
                    let mut value = 0i32;
                    unsafe { SafeArrayGetElement(array, &i, (&mut value as *mut i32).cast()) }
                        .ok()?;
                    out.push(value);
                }
                Some(out)
            })();
        }
        let _ = unsafe { VariantClear(&mut variant) };
        id
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    fn process_name(hwnd: HWND) -> String {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return "?".into();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let queried = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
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

    // ── Pure helpers ─────────────────────────────────────────────────────────────

    /// Whether the guard would also allow it walking up at most `walk` steps.
    fn allowed_within(facts: &RangeFacts, walk: usize) -> bool {
        range_allowed(facts) && facts.steps() <= walk
    }

    /// May anything be read? Only when the focused element and every element up to the one read
    /// say they are not a password.
    fn path_allowed(passwords: &[Option<bool>]) -> bool {
        !passwords.is_empty()
            && passwords
                .iter()
                .all(|p| cv_core::focus::value_allowed(*p, None))
    }

    fn withheld(passwords: &[Option<bool>]) -> &'static str {
        if passwords.contains(&Some(true)) {
            "<withheld: password>"
        } else {
            "<withheld: can't tell>"
        }
    }

    /// The text to print with its length in UTF-16 units and characters, or neither when the
    /// guard refused it.
    fn text_part(allowed: bool, text: Option<&str>) -> String {
        match text {
            Some(text) if allowed => format!(
                "{} ({} UTF-16, {} chars{})",
                quote(text),
                text.encode_utf16().count(),
                text.chars().count(),
                if text.encode_utf16().count() > READ_CHUNK_MAX {
                    ", over the cap"
                } else {
                    ""
                }
            ),
            _ => "<withheld: range guard>".into(),
        }
    }

    /// The app's order (ADR 0028, 0036): the first of `STARTS` there is.
    fn pick_start(found: &[bool; 5]) -> Option<usize> {
        found.iter().position(|f| *f)
    }

    /// Whether the walk goes on after a chunk.
    #[derive(Default)]
    struct Progress {
        blank_run: usize,
    }

    impl Progress {
        /// `order` is the next position against this one.
        fn step(&mut self, order: i32, blank: bool) -> Option<&'static str> {
            if order <= 0 {
                return Some("STUCK (the position did not advance)");
            }
            self.blank_run = if blank { self.blank_run + 1 } else { 0 };
            (self.blank_run >= BLANK_MAX).then_some("200 blank chunks in a row (Nothing)")
        }
    }

    /// Nothing to say: white space, control characters and U+FFFC only.
    fn is_blank(text: &str) -> bool {
        text.chars()
            .all(|c| c.is_whitespace() || c.is_control() || c == '\u{FFFC}')
    }

    /// The part of a text over the cap that is kept: up to the last sentence end inside the cap,
    /// else the last space, else the cap. The full sentence rule is 12.2b's; this one only finds
    /// an end mark before white space, or an ideographic one.
    fn chunk_cut(text: &str) -> &str {
        let head = head(text, READ_CHUNK_MAX);
        let mut end = None;
        let mut chars = text.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let after = i + c.len_utf8();
            if after > head.len() {
                break;
            }
            let ends = match c {
                '。' | '！' | '？' => true,
                '.' | '!' | '?' | '…' => chars.peek().is_none_or(|(_, n)| n.is_whitespace()),
                _ => false,
            };
            if ends {
                end = Some(after);
            }
        }
        match end {
            Some(end) => &text[..end],
            None => cut_at_space(text, READ_CHUNK_MAX),
        }
    }

    /// At most `max` UTF-16 units, up to and with the last space, else all of them.
    fn cut_at_space(text: &str, max: usize) -> &str {
        let head = head(text, max);
        match head.rfind(' ') {
            Some(i) if head.len() < text.len() => &head[..=i],
            _ => head,
        }
    }

    /// At most `max` UTF-16 units, never half a character.
    fn head(text: &str, max: usize) -> &str {
        let mut units = 0;
        for (i, c) in text.char_indices() {
            units += c.len_utf16();
            if units > max {
                return &text[..i];
            }
        }
        text
    }

    /// The text quoted with Rust escapes (so `\r` and `\n` show), the middle left out when it is
    /// long, so both ends of a chunk can be checked.
    fn quote(text: &str) -> String {
        let count = text.chars().count();
        if count <= MAX_TEXT {
            return format!("{text:?}");
        }
        let half = MAX_TEXT / 2;
        let first: String = text.chars().take(half).collect();
        let last: String = text.chars().skip(count - half).collect();
        format!("{first:?}...{last:?}")
    }

    /// Password flags: how many say no, and how many do not.
    fn values(passwords: &[Option<bool>]) -> String {
        if passwords.iter().all(|p| *p == Some(false)) {
            return "[all no]".into();
        }
        let list: Vec<_> = passwords.iter().map(|p| yes_no(*p)).collect();
        format!("[{}]", list.join(","))
    }

    fn stats(times: &[Duration]) -> String {
        let mut sorted = times.to_vec();
        sorted.sort();
        let Some(max) = sorted.last() else {
            return "0 steps".into();
        };
        format!(
            "{} steps, median {}, max {}, total {}",
            sorted.len(),
            ms(sorted[sorted.len() / 2]),
            ms(*max),
            ms(sorted.iter().sum())
        )
    }

    fn yes_no(b: Option<bool>) -> &'static str {
        match b {
            Some(true) => "YES",
            Some(false) => "no",
            None => "?",
        }
    }

    /// The control types met in documents, by name; the rest by number.
    fn control_type_name(id: i32) -> String {
        let name = match id {
            50000 => "Button",
            50004 => "Edit",
            50005 => "Hyperlink",
            50006 => "Image",
            50007 => "ListItem",
            50008 => "List",
            50020 => "Text",
            50025 => "Custom",
            50026 => "Group",
            50029 => "DataItem",
            50030 => "Document",
            50032 => "Window",
            50033 => "Pane",
            50036 => "Table",
            _ => return format!("type {id}"),
        };
        name.into()
    }

    fn ms(d: Duration) -> String {
        format!("{:.1} ms", d.as_secs_f64() * 1000.0)
    }

    fn describe(e: &Error) -> String {
        format!("error {:#010x} {}", e.code().0, e.message())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const NO: Option<bool> = Some(false);

        #[test]
        fn document_line_tells_empty_from_not_empty() {
            assert_eq!(document_line(&Ok(0)), "empty (start to end 0)");
            assert_eq!(document_line(&Ok(-1)), "not empty (start to end -1)");
            assert_eq!(
                document_line(&Err("error 0x80040201 (CompareEndpoints)".into())),
                "can't say: error 0x80040201 (CompareEndpoints)"
            );
        }

        #[test]
        fn guard_verdict_depends_on_the_walk_limit() {
            let steps = |n| RangeFacts {
                last: Chain {
                    passwords: vec![NO; n],
                    reached: true,
                },
                searched: true,
                ..RangeFacts::default()
            };
            assert!(allowed_within(&steps(8), HOVER_WALK));
            assert!(!allowed_within(&steps(9), HOVER_WALK));
            assert!(allowed_within(&steps(9), READ_WALK));
            assert!(!allowed_within(&RangeFacts::default(), READ_WALK), "nothing known");
        }

        #[test]
        fn any_password_on_the_way_up_withholds() {
            assert!(path_allowed(&[NO]));
            assert!(path_allowed(&[NO, NO, NO]));
            assert!(!path_allowed(&[]));
            for bad in [Some(true), None] {
                assert!(!path_allowed(&[bad]));
                assert!(!path_allowed(&[bad, NO]), "the focused element");
                assert!(!path_allowed(&[NO, bad]), "the element read");
            }
            assert_eq!(withheld(&[None, Some(true)]), "<withheld: password>");
            assert_eq!(withheld(&[NO, None]), "<withheld: can't tell>");
        }

        #[test]
        fn start_order_follows_adr_0028_and_0036() {
            assert_eq!(STARTS, ["caret", "pointer", "page", "visible", "document"]);
            assert_eq!(pick_start(&[true; 5]), Some(0));
            assert_eq!(pick_start(&[false, true, true, true, true]), Some(1));
            assert_eq!(pick_start(&[false, false, true, true, true]), Some(2));
            assert_eq!(pick_start(&[false, false, false, true, true]), Some(3));
            assert_eq!(pick_start(&[false, false, false, false, true]), Some(4));
            assert_eq!(pick_start(&[false; 5]), None);
        }

        #[test]
        fn chunk_cut_at_sentence_end_then_space() {
            let long = "word ".repeat(500);
            let text = format!("One. Costs 3.5 now. {long}");
            assert_eq!(chunk_cut(&text), "One. Costs 3.5 now.");
            let kept = chunk_cut(&long);
            assert_eq!(kept.len(), READ_CHUNK_MAX);
            assert!(kept.ends_with("word "));
            // An end mark past the cap does not count.
            let late = format!("{} end. more", "x".repeat(READ_CHUNK_MAX));
            assert_eq!(chunk_cut(&late), "x".repeat(READ_CHUNK_MAX));
            let ideographic = format!("一。{}", "二".repeat(READ_CHUNK_MAX));
            assert_eq!(chunk_cut(&ideographic), "一。");
        }

        #[test]
        fn chunk_cut_never_splits_a_surrogate_pair() {
            // One unit, then pairs: the cap falls in the middle of one.
            let text = format!("a{}", "😀".repeat(READ_CHUNK_MAX));
            let kept = chunk_cut(&text);
            assert_eq!(kept.encode_utf16().count(), READ_CHUNK_MAX - 1);
            assert!(kept.ends_with('😀'));
            assert_eq!(head("a😀", 2), "a");
            assert_eq!(head("a😀", 3), "a😀");
        }

        #[test]
        fn blank_is_white_space_controls_and_object_character() {
            for text in ["", "\r", " \t\r\n", "\u{FFFC}", "\u{A0}\u{FFFC}\u{7}"] {
                assert!(is_blank(text), "{text:?}");
            }
            assert!(!is_blank("."));
            assert!(!is_blank(" a\r"));
        }

        #[test]
        fn walk_stops_when_the_position_does_not_advance() {
            let mut progress = Progress::default();
            assert_eq!(progress.step(1, false), None);
            assert!(progress.step(0, false).is_some());
            assert!(progress.step(-1, false).is_some());
            // Blank chunks in a row, started again by any text.
            let mut progress = Progress::default();
            for _ in 0..BLANK_MAX - 1 {
                assert_eq!(progress.step(1, true), None);
            }
            assert_eq!(progress.step(1, false), None);
            for _ in 0..BLANK_MAX - 1 {
                assert_eq!(progress.step(1, true), None);
            }
            assert!(progress.step(1, true).is_some());
        }

        #[test]
        fn withheld_lines_have_no_text_or_length() {
            for line in [text_part(false, Some("secret")), text_part(false, None)] {
                assert_eq!(line, "<withheld: range guard>");
            }
            assert_eq!(
                text_part(true, Some("a😀\r")),
                "\"a😀\\r\" (4 UTF-16, 3 chars)"
            );
            for passwords in [[Some(true)], [None]] {
                let line = withheld(&passwords);
                assert!(!line.contains(|c: char| c.is_ascii_digit()));
            }
        }

        #[test]
        fn a_long_text_shows_both_ends() {
            let text = format!("start{}end", "-".repeat(MAX_TEXT));
            let shown = quote(&text);
            assert!(shown.starts_with("\"start") && shown.ends_with("end\""));
            assert!(shown.contains("..."));
        }
    }
}

#[cfg(windows)]
#[path = "../src/range_guard/rules.rs"]
#[allow(dead_code)] // Each probe uses only some of it.
mod rules;

#[cfg(windows)]
#[path = "../src/reading/page.rs"]
mod page;

#[cfg(windows)]
#[path = "common/outline.rs"]
mod outline;

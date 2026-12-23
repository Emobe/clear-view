//! Hover probe (roadmap 11.1). A dev tool for measuring what UI Automation says about the
//! pointer; not shipped. Built in the shape of the 9.1 focus probe.
//!
//! The pointer is polled every 20 ms with `GetPhysicalCursorPos` (never `GetCursorPos`: STATUS
//! "Speech audit (8.1)"). When it has rested within `RADIUS` pixels for `--rest` ms (default 300),
//! one block is printed, and nothing more until it moves away. Each block has:
//!
//! - `pointer`: the physical position, how long it rested, the window under it
//!   (`WindowFromPhysicalPoint`) and that window's root, program and class. A `GetCursorPos`
//!   value that differs from the physical one is printed too (it should not, per-monitor-v2).
//! - `uia`: the element under the pointer, from one `ElementFromPointBuildCache` call (name,
//!   control type, class, framework, pid, rectangle, `IsPassword`).
//! - `text`: the element holding a Text pattern: the element itself, else the nearest ancestor
//!   by the control view (`GetParentElementBuildCache`, at most `WALK_MAX` steps). Then
//!   `RangeFromPoint` (the nearest degenerate range, Microsoft docs), the range's enclosing
//!   element, and the character, word and line at the pointer (`ExpandToEnclosingUnit` on a copy
//!   collapsed to its start, one capped `GetText` each). Each unit says `hit yes` only when one of
//!   its bounding rectangles contains the pointer: over blank space `RangeFromPoint` still gives
//!   the nearest text.
//! - `guard`: the range guard of ADR 0031 and 0037, run on each unit's range as the hover thread runs it
//!   on the word or line: for the range's last character (`last`) and the rest of it (`body`) the
//!   enclosing element's control type, `IsPassword` of each element of the chain up to the Text
//!   element and whether it reached it; then the password fields under the body's enclosing
//!   element (the last character's when there is no body), whether each overlaps the range, and the search's ms; allowed or refused, and ms.
//!   A unit's text is printed only when its guard allows it.
//! - `value`: the Value pattern's value of the element under the pointer, then `value echo yes` or
//!   `value echo no (...)`: whether the hover thread would speak that value (ADR 0026).
//! - `msaa`: `AccessibleObjectFromPoint` (name, role, state), for comparison as in 9.1.
//! - `ia2`: only when the root window's class is LibreOffice's `SALFRAME` (ADR 0025, 0027): the
//!   hover thread's IAccessible2 read, step by step. `IsHungAppWindow`,
//!   `AccessibleObjectFromPoint` (the child: an empty variant or `CHILDID_SELF` is the object
//!   itself), `QueryService` for `IAccessibleText`, the chain of MSAA role and state from the
//!   object up to the first document and whether it was reached, then the chain check: `not
//!   document` (not reached) or `refused` (an unreadable or `PROTECTED` state) ends the line
//!   there, before anything is asked of the text. Otherwise `allowed`, `offsetAtPoint` and
//!   whether that character's extents contain the pointer, the word and line from
//!   `textAtOffset`, and ms. Words need LibreOffice 25.2 or newer.
//! - `same`: whether the element and the word are the ones of the previous block.
//!
//! Passwords: text and values are printed only when the element under the pointer and the element
//! holding the Text pattern both say `IsPassword` false and MSAA does not say `PROTECTED`
//! (`cv_core::focus::value_allowed`). "Can't tell" counts as a password. Names are printed, as in
//! 9.1.
//!
//! Outlines (off with `--no-outline`): green the element, blue the word, yellow the line. They
//! are click-through and answer `HTTRANSPARENT`; an element in our own process is marked
//! `own window` all the same.
//!
//! UI Automation's timeouts are 500 ms, as on the caret and focus threads, and every line gives
//! its ms. The output holds the text under the pointer: use test text, and keep the log out of
//! git.
//!
//! Run: `cargo run -p cv-platform-win --example hover_probe` (add `> probe.txt` to keep the
//! output; `-- --rest 500` changes the rest time). Ctrl+C stops it and the outlines go with the
//! process; it changes nothing system-wide, so there is nothing to restore.

fn main() {
    #[cfg(windows)]
    probe::run();
}

#[cfg(windows)]
mod probe {
    use super::{
        ia2_iface::{
            IA2_TEXT_BOUNDARY_LINE, IA2_TEXT_BOUNDARY_WORD, IAccessibleText, accessible_text,
        },
        outline,
        rules::{Chain, RANGE_FIELDS_MAX, RangeFacts, chain_join, overlaps, range_allowed},
    };
    use std::{
        ffi::c_void,
        thread,
        time::{Duration, Instant},
    };

    use cv_core::{ScreenPoint, ScreenRect};
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HWND, POINT, RECT},
            System::{
                Com::{
                    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                    SAFEARRAY,
                },
                Ole::{
                    SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
                },
                Threading::{
                    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                    QueryFullProcessImageNameW,
                },
                Variant::{VARENUM, VARIANT, VT_ARRAY, VT_EMPTY, VT_I4, VariantClear},
            },
            UI::{
                Accessibility::{
                    AccessibleObjectFromPoint, CUIAutomation8, GetRoleTextW, GetStateTextW,
                    ROLE_SYSTEM_DOCUMENT,
                    IAccessible, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest,
                    IUIAutomationCondition, IUIAutomationElement, IUIAutomationTextPattern,
                    IUIAutomationTextRange, IUIAutomationTextRange3, IUIAutomationTreeWalker,
                    IUIAutomationValuePattern, TextPatternRangeEndpoint, TextPatternRangeEndpoint_End,
                    TextPatternRangeEndpoint_Start, TextUnit, TextUnit_Character, TextUnit_Line,
                    TextUnit_Word, TreeScope_Descendants, UIA_BoundingRectanglePropertyId,
                    UIA_ClassNamePropertyId, UIA_ControlTypePropertyId, UIA_EditControlTypeId,
                    UIA_FrameworkIdPropertyId,
                    UIA_IsPasswordPropertyId, UIA_NamePropertyId, UIA_ProcessIdPropertyId,
                    UIA_RuntimeIdPropertyId, UIA_TextPatternId, UIA_ValuePatternId,
                },
                WindowsAndMessaging::{
                    CHILDID_SELF, GA_ROOT, GetAncestor, GetClassNameW, GetCursorPos,
                    GetPhysicalCursorPos, GetWindowTextW, GetWindowThreadProcessId,
                    IsHungAppWindow, WindowFromPhysicalPoint,
                },
            },
        },
        core::{BSTR, Error, Interface, PWSTR, Result},
    };

    /// How often the pointer is read.
    const POLL: Duration = Duration::from_millis(20);
    /// How long the pointer must rest before a block, unless `--rest` says otherwise.
    const REST_DEFAULT: Duration = Duration::from_millis(300);
    /// Movement up to this many pixels on either axis still counts as resting.
    const RADIUS: i32 = 3;
    /// The most control-view steps up from the element to find a Text pattern, and up from the
    /// range's enclosing element to the Text element (ADR 0031).
    const WALK_MAX: usize = 8;
    /// UI Automation's timeouts, as on the caret and focus threads.
    const UIA_TIMEOUT_MS: u32 = 500;
    /// Longest name, value or title printed; the rest is cut.
    const MAX_TEXT: usize = 80;
    /// `STATE_SYSTEM_PROTECTED`, the MSAA way of saying "password".
    const STATE_PROTECTED: u32 = 0x2000_0000;
    /// Root window classes read through IAccessible2 (ADR 0025), as the hover thread's.
    const IA2_CLASSES: &[&str] = &["SALFRAME"];

    /// The units read at the pointer, with the caps of caret_probe 10.4a. A unit is read with one
    /// more character than its cap, so a cut shows.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Unit {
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
                Unit::Character => 8,
                Unit::Word => 64,
                Unit::Line => 300,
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

    struct Options {
        rest: Duration,
        outline: bool,
    }

    fn options() -> Options {
        let mut options = Options {
            rest: REST_DEFAULT,
            outline: true,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--rest" => match args.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(ms) => options.rest = Duration::from_millis(ms),
                    None => eprintln!("[probe] --rest needs a number of ms; keeping 300"),
                },
                "--no-outline" => options.outline = false,
                other => eprintln!("[probe] unknown argument {other:?} ignored"),
            }
        }
        options
    }

    pub fn run() {
        let options = options();
        // Physical pixels everywhere, as in the app.
        cv_platform_win::set_dpi_awareness();

        // ADR 0003's rules for UIA: MTA first, on a thread that owns no window.
        if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
            eprintln!("[probe] CoInitializeEx failed: {}", describe(&e));
        }
        let reader = create_uia().and_then(|uia| match Reader::new(uia) {
            Ok(reader) => Some(reader),
            Err(e) => {
                eprintln!("[probe] cache request or walker failed: {}", describe(&e));
                None
            }
        });

        // The outline windows live on their own thread: a UIA thread must not own windows.
        if options.outline {
            outline::spawn();
        }

        println!(
            "hover probe: one block each time the pointer rests {} ms, points in physical screen \
             pixels. Outlines: green element, blue word, yellow line. Text and values are shown \
             only where IsPassword is false. Ctrl+C to stop.",
            options.rest.as_millis()
        );
        let start = Instant::now();
        let mut rest = Rest::new(options.rest);
        let mut last: Option<Last> = None;
        loop {
            let now = Instant::now();
            let mut pt = POINT::default();
            if unsafe { GetPhysicalCursorPos(&mut pt) }.is_ok() {
                match rest.tick(ScreenPoint { x: pt.x, y: pt.y }, now) {
                    Step::Rested(rested) => {
                        let (rects, next) =
                            report(reader.as_ref(), start, pt, rested, last.as_ref());
                        last = next;
                        if options.outline {
                            outline::show(rects);
                        }
                    }
                    Step::Moved if options.outline => outline::show([None; outline::SLOTS]),
                    Step::Moved | Step::Still => {}
                }
            }
            thread::sleep(POLL.saturating_sub(now.elapsed()));
        }
    }

    fn create_uia() -> Option<IUIAutomation> {
        use windows::core::Interface;
        let uia: IUIAutomation =
            match unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) } {
                Ok(uia) => uia,
                Err(e) => {
                    eprintln!("[probe] UI Automation unavailable: {}", describe(&e));
                    return None;
                }
            };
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
        Some(uia)
    }

    // ── Resting ──────────────────────────────────────────────────────────────────

    /// What one poll of the pointer means.
    #[derive(Debug, PartialEq)]
    enum Step {
        /// Still resting, or still moving, and nothing to do.
        Still,
        /// It has just left where it was: a new rest starts here.
        Moved,
        /// It has rested this long: read once.
        Rested(Duration),
    }

    /// Decides when the pointer has rested. The anchor is where a rest started; leaving it by more
    /// than `RADIUS` on either axis starts a new rest, so slow drift counts as movement.
    struct Rest {
        rest: Duration,
        anchor: Option<(ScreenPoint, Instant)>,
        read: bool,
    }

    impl Rest {
        fn new(rest: Duration) -> Self {
            Self {
                rest,
                anchor: None,
                read: false,
            }
        }

        fn tick(&mut self, p: ScreenPoint, now: Instant) -> Step {
            match self.anchor {
                Some((a, since)) if (p.x - a.x).abs() <= RADIUS && (p.y - a.y).abs() <= RADIUS => {
                    let rested = now.duration_since(since);
                    if !self.read && rested >= self.rest {
                        self.read = true;
                        Step::Rested(rested)
                    } else {
                        Step::Still
                    }
                }
                anchor => {
                    self.anchor = Some((p, now));
                    self.read = false;
                    if anchor.is_some() {
                        Step::Moved
                    } else {
                        Step::Still
                    }
                }
            }
        }
    }

    // ── UI Automation ────────────────────────────────────────────────────────────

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
                UIA_NamePropertyId,
                UIA_ControlTypePropertyId,
                UIA_ClassNamePropertyId,
                UIA_FrameworkIdPropertyId,
                UIA_ProcessIdPropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_RuntimeIdPropertyId,
            ] {
                unsafe { request.AddProperty(property) }?;
            }
            for pattern in [UIA_TextPatternId, UIA_ValuePatternId] {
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
    }

    /// The previous block's element and word, for the `same` line.
    struct Last {
        element: IUIAutomationElement,
        holder: Option<IUIAutomationElement>,
        word: Option<IUIAutomationTextRange>,
    }

    /// What the text read found.
    struct Holder {
        element: IUIAutomationElement,
        pattern: IUIAutomationTextPattern,
        /// Control-view steps up from the element under the pointer; 0 is the element itself.
        steps: usize,
        password: Option<bool>,
        id: Option<Vec<i32>>,
        /// The elements walked through, the element under the pointer first, the holder not
        /// included, each with its runtime id.
        path: Vec<(Option<Vec<i32>>, IUIAutomationElement)>,
    }

    /// Prints one block. Gives the outline rectangles (element, word, line) and what the next
    /// block's `same` line compares with.
    fn report(
        reader: Option<&Reader>,
        start: Instant,
        pt: POINT,
        rested: Duration,
        last: Option<&Last>,
    ) -> ([Option<ScreenRect>; outline::SLOTS], Option<Last>) {
        let point = ScreenPoint { x: pt.x, y: pt.y };
        let mut rects = [None; outline::SLOTS];
        println!(
            "[{:>7.2}s] pointer {},{} rested {} ms   window {}",
            start.elapsed().as_secs_f64(),
            pt.x,
            pt.y,
            rested.as_millis(),
            window_line(unsafe { WindowFromPhysicalPoint(pt) })
        );
        let mut logical = POINT::default();
        if unsafe { GetCursorPos(&mut logical) }.is_ok() && (logical.x, logical.y) != (pt.x, pt.y) {
            println!("  dpi   GetCursorPos differs: {},{}", logical.x, logical.y);
        }

        let Some(reader) = reader else {
            println!("  uia   none (UI Automation unavailable)");
            return (rects, None);
        };

        // The element under the pointer.
        let t = Instant::now();
        let element = match unsafe { reader.uia.ElementFromPointBuildCache(pt, &reader.request) } {
            Ok(element) => element,
            Err(e) => {
                println!(
                    "  uia   {} (ElementFromPointBuildCache)   {}",
                    describe(&e),
                    ms(t.elapsed())
                );
                println!("  msaa  {}", msaa_line(pt).0);
                return (rects, None);
            }
        };
        let took = t.elapsed();
        let password = cached_password(&element);
        let element_rect = cached_rect(&element);
        rects[1] = element_rect;
        println!(
            "  uia   {}   {}",
            element_about(&element, element_rect),
            ms(took)
        );

        // MSAA first, so its PROTECTED bit can gate the text and the value.
        let (msaa_text, protected) = msaa_line(pt);

        // The text.
        let t = Instant::now();
        let holder = find_holder(reader, &element, password);
        let mut word = None;
        match &holder {
            Err(msg) => println!("  text  {msg}   {}", ms(t.elapsed())),
            Ok(h) => {
                let found = ms(t.elapsed());
                let place = if h.steps == 0 {
                    "on the element".to_string()
                } else {
                    format!(
                        "via ancestor {} up: {} {:?}",
                        h.steps,
                        cached_type(&h.element),
                        bstr(unsafe { h.element.CachedName() })
                    )
                };
                println!("  text  {place}   {found}");
                let (line, guard, word_range, unit_rects) =
                    text_line(reader, h, point, password, protected);
                word = word_range;
                rects[2] = unit_rects[0];
                rects[3] = unit_rects[1];
                println!("        {line}");
                if let Some(guard) = guard {
                    println!("  guard {guard}");
                }
            }
        }

        // The value.
        let t = Instant::now();
        let value = if cv_core::focus::value_allowed(password, protected) {
            uia_value(&element)
        } else {
            withheld(password, protected).into()
        };
        println!("  value {value}   {}", ms(t.elapsed()));
        println!("        {}", value_echo_line(&element, holder.is_ok(), password));
        println!("  msaa  {msaa_text}");
        let window = unsafe { WindowFromPhysicalPoint(pt) };
        if !window.is_invalid() {
            let root = unsafe { GetAncestor(window, GA_ROOT) };
            let root = if root.is_invalid() { window } else { root };
            if IA2_CLASSES.contains(&class_name(root).as_str()) {
                println!("  ia2   {}", ia2_line(root, point));
            }
        }

        let holder_element = holder.ok().map(|h| h.element);
        println!(
            "  same  {}",
            same_line(
                reader,
                last,
                &element,
                holder_element.as_ref(),
                word.as_ref()
            )
        );
        (
            rects,
            Some(Last {
                element,
                holder: holder_element,
                word,
            }),
        )
    }

    /// The element itself when it has a Text pattern, else the nearest control-view ancestor
    /// that does, at most `WALK_MAX` steps up.
    fn find_holder(
        reader: &Reader,
        element: &IUIAutomationElement,
        password: Option<bool>,
    ) -> std::result::Result<Holder, String> {
        let mut current = element.clone();
        let mut current_password = password;
        let mut path = Vec::new();
        for steps in 0..=WALK_MAX {
            if let Ok(pattern) =
                unsafe { current.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
            {
                let id = runtime_id(&current);
                return Ok(Holder {
                    element: current,
                    pattern,
                    steps,
                    password: current_password,
                    id,
                    path,
                });
            }
            if steps == WALK_MAX {
                break;
            }
            path.push((runtime_id(&current), current.clone()));
            current = match unsafe {
                reader
                    .walker
                    .GetParentElementBuildCache(&current, &reader.request)
            } {
                Ok(parent) => parent,
                Err(e) if e.code().is_ok() => {
                    return Err(format!(
                        "none (no Text pattern up to the root, {} steps)",
                        steps + 1
                    ));
                }
                Err(e) => {
                    return Err(format!(
                        "{} (GetParentElementBuildCache, step {})",
                        describe(&e),
                        steps + 1
                    ));
                }
            };
            current_password = cached_password(&current);
        }
        Err(format!("none (no Text pattern within {WALK_MAX} steps)"))
    }

    /// The range line: the enclosing element, then each unit with its hit, or why there is no
    /// text; and the guard line, one part per unit. Gives the word range, and the word and line
    /// rectangles for the outlines.
    fn text_line(
        reader: &Reader,
        holder: &Holder,
        point: ScreenPoint,
        password: Option<bool>,
        protected: Option<bool>,
    ) -> (
        String,
        Option<String>,
        Option<IUIAutomationTextRange>,
        [Option<ScreenRect>; 2],
    ) {
        let t = Instant::now();
        let pt = POINT {
            x: point.x,
            y: point.y,
        };
        let range = match unsafe { holder.pattern.RangeFromPoint(pt) } {
            Ok(range) => range,
            Err(e) => {
                return (
                    format!("{} (RangeFromPoint)   {}", describe(&e), ms(t.elapsed())),
                    None,
                    None,
                    [None; 2],
                );
            }
        };
        let enclosing = match unsafe { range.GetEnclosingElement() } {
            Ok(e) => format!(
                "range in {} {:?}",
                current_type(&e),
                bstr(unsafe { e.CurrentName() })
            ),
            Err(e) => format!("range in ? ({})", describe(&e)),
        };
        if !text_allowed(password, holder.password, protected) {
            let reason = withheld(
                if password == Some(true) || holder.password == Some(true) {
                    Some(true)
                } else if password.is_none() || holder.password.is_none() {
                    None
                } else {
                    Some(false)
                },
                protected,
            );
            return (
                format!("{enclosing}  {reason}   {}", ms(t.elapsed())),
                None,
                None,
                [None; 2],
            );
        }
        let mut parts = enclosing;
        let mut guards = Vec::new();
        let mut word = None;
        let mut outline = [None; 2];
        for unit in Unit::ALL {
            let u = Instant::now();
            match unit_read(&range, unit) {
                Ok((unit_range, unit_rects)) => {
                    let g = Instant::now();
                    let (seen, allowed) = match guard(reader, &unit_range, holder) {
                        Ok(seen) => {
                            let allowed = range_allowed(&seen.facts);
                            (seen.describe(allowed), allowed)
                        }
                        Err(msg) => (format!("{msg} -> refused"), false),
                    };
                    guards.push(format!("{} {seen} ({})", unit.name(), ms(g.elapsed())));
                    let text = if allowed {
                        unsafe { unit_range.GetText(unit.cap() as i32 + 1) }
                            .map(|text| quote(&text.to_string(), unit.cap()))
                            .unwrap_or_else(|e| format!("{} (GetText)", describe(&e)))
                    } else {
                        "<withheld: range guard>".into()
                    };
                    let hit = hit(&unit_rects, point);
                    parts.push_str(&format!(
                        "  {} {text} hit {}",
                        unit.name(),
                        if unit_rects.is_empty() {
                            "? (no rect)"
                        } else if hit {
                            "yes"
                        } else {
                            "no"
                        }
                    ));
                    let shown = unit_rects
                        .iter()
                        .find(|r| r.contains(point))
                        .or(unit_rects.first())
                        .copied();
                    match unit {
                        Unit::Character => {}
                        Unit::Word => {
                            outline[0] = shown;
                            word = Some(unit_range);
                        }
                        Unit::Line => outline[1] = shown,
                    }
                }
                Err(msg) => parts.push_str(&format!("  {} {msg}", unit.name())),
            }
            parts.push_str(&format!(" ({})", ms(u.elapsed())));
        }
        (
            format!("{parts}   {}", ms(t.elapsed())),
            Some(guards.join("  |  ")),
            word,
            outline,
        )
    }

    /// The unit at the point: a copy collapsed to its start, expanded, and its bounding
    /// rectangles. Its text is read only after the guard allows it.
    fn unit_read(
        at: &IUIAutomationTextRange,
        unit: Unit,
    ) -> std::result::Result<(IUIAutomationTextRange, Vec<ScreenRect>), String> {
        let range = unsafe { at.Clone() }.map_err(|e| format!("{} (Clone)", describe(&e)))?;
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
        let rects = bounding_rects(&range).unwrap_or_default();
        Ok((range, rects))
    }

    /// What the range guard saw on one unit's range.
    #[derive(Default)]
    struct GuardSeen {
        /// The enclosing elements' control types.
        last_in: String,
        body_in: String,
        /// The password fields found, and how long the search and the comparing took.
        found: usize,
        search_took: Duration,
        facts: RangeFacts,
    }

    impl GuardSeen {
        fn describe(&self, allowed: bool) -> String {
            let chain = |name: &str, kind: &str, chain: &Chain| {
                let values: Vec<_> = chain.passwords.iter().map(|p| yes_no(*p)).collect();
                let reached = if chain.reached { "yes" } else { "no" };
                format!("{name} in {kind} [{}] reached {reached}", values.join(","))
            };
            let body = match &self.facts.body {
                Some(body) => chain("body", &self.body_in, body),
                None => "no body".into(),
            };
            let fields = if !self.facts.searched {
                "not searched".into()
            } else if self.facts.too_many {
                format!("fields {} (over {RANGE_FIELDS_MAX}) in {}", self.found, ms(self.search_took))
            } else {
                format!(
                    "fields {}, overlap {} in {}",
                    self.found,
                    if self.facts.fields.contains(&true) { "yes" } else { "no" },
                    ms(self.search_took)
                )
            };
            format!(
                "{}, {body}, {fields} -> {}",
                chain("last", &self.last_in, &self.facts.last),
                if allowed { "allowed" } else { "refused" }
            )
        }
    }

    /// The range guard of ADR 0031 and 0037, as the hover thread runs it (src/range_guard.rs `guard`). Any
    /// failed call is an error here, which the caller prints as refused.
    fn guard(
        reader: &Reader,
        range: &IUIAutomationTextRange,
        holder: &Holder,
    ) -> std::result::Result<GuardSeen, String> {
        let failed = |what: &'static str| move |e: Error| format!("{} ({what})", describe(&e));
        let mut seen = GuardSeen::default();

        let body = unsafe { range.Clone() }.map_err(failed("Clone"))?;
        let moved = unsafe {
            body.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, -1)
        }
        .map_err(failed("MoveEndpointByUnit"))?;
        let last = unsafe { range.Clone() }.map_err(failed("Clone"))?;
        let length = order(
            &body,
            TextPatternRangeEndpoint_End,
            &body,
            TextPatternRangeEndpoint_Start,
        )?;
        let has_body = moved != 0 && length > 0;
        if has_body {
            unsafe {
                last.MoveEndpointByRange(
                    TextPatternRangeEndpoint_Start,
                    &body,
                    TextPatternRangeEndpoint_End,
                )
            }
            .map_err(failed("MoveEndpointByRange"))?;
        }

        let (chain, enclosing) = walk_up(reader, &last, holder)?;
        seen.last_in = enclosing.as_ref().map_or("?".into(), cached_type);
        // With no body, the last character's enclosing element is searched (ADR 0037).
        let mut clean = chain.clean();
        let mut enclosing = enclosing;
        seen.facts.last = chain;
        if has_body {
            let (chain, around) = walk_up(reader, &body, holder)?;
            clean = chain.clean();
            seen.facts.body = Some(chain);
            seen.body_in = around.as_ref().map_or("?".into(), cached_type);
            enclosing = around;
        }
        let Some(enclosing) = enclosing.filter(|_| clean) else {
            return Ok(seen);
        };

        let t = Instant::now();
        match unsafe {
            enclosing.FindAllBuildCache(
                TreeScope_Descendants,
                &reader.password_condition,
                &reader.request,
            )
        } {
            Ok(found) => {
                seen.found = unsafe { found.Length() }.map_err(failed("fields Length"))?.max(0) as usize;
                seen.facts.too_many = seen.found > RANGE_FIELDS_MAX;
                let compared = if seen.facts.too_many { 0 } else { seen.found };
                for i in 0..compared {
                    let field = unsafe { found.GetElement(i as i32) }
                        .map_err(failed("fields GetElement"))?;
                    let overlap = field_overlaps(holder, &field, range).unwrap_or(true);
                    seen.facts.fields.push(overlap);
                    if overlap {
                        break;
                    }
                }
            }
            Err(e) if e.code().is_ok() => {}
            Err(e) => return Err(format!("{} (FindAllBuildCache)", describe(&e))),
        }
        seen.facts.searched = true;
        seen.search_took = t.elapsed();
        Ok(seen)
    }

    /// The range's enclosing element and its control-view parents up to the Text element (or
    /// joined to `find_holder`'s path), and the enclosing element itself.
    fn walk_up(
        reader: &Reader,
        range: &IUIAutomationTextRange,
        holder: &Holder,
    ) -> std::result::Result<(Chain, Option<IUIAutomationElement>), String> {
        let mut chain = Chain::default();
        let Ok(range) = range.cast::<IUIAutomationTextRange3>() else {
            return Ok((chain, None));
        };
        let enclosing = match unsafe { range.GetEnclosingElementBuildCache(&reader.request) } {
            Ok(e) => e,
            Err(e) if e.code().is_ok() => return Ok((chain, None)),
            Err(e) => return Err(format!("{} (GetEnclosingElementBuildCache)", describe(&e))),
        };
        let mut current = enclosing.clone();
        loop {
            let Some(id) = runtime_id(&current) else {
                return Ok((chain, Some(enclosing)));
            };
            if holder.id.as_deref() == Some(id.as_slice()) {
                break;
            }
            if let Some(i) = chain_join(holder.path.iter().map(|(p, _)| p.as_deref()), &id) {
                chain
                    .passwords
                    .extend(holder.path[i..].iter().map(|(_, e)| cached_password(e)));
                break;
            }
            chain.passwords.push(cached_password(&current));
            if chain.passwords.len() > WALK_MAX {
                return Ok((chain, Some(enclosing)));
            }
            current = match unsafe {
                reader
                    .walker
                    .GetParentElementBuildCache(&current, &reader.request)
            } {
                Ok(parent) => parent,
                Err(e) if e.code().is_ok() => return Ok((chain, Some(enclosing))),
                Err(e) => return Err(format!("{} (chain GetParentElementBuildCache)", describe(&e))),
            };
        }
        chain.reached = true;
        Ok((chain, Some(enclosing)))
    }

    fn field_overlaps(
        holder: &Holder,
        field: &IUIAutomationElement,
        range: &IUIAutomationTextRange,
    ) -> std::result::Result<bool, String> {
        let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
        let field = unsafe { holder.pattern.RangeFromChild(field) }
            .map_err(|e| format!("{} (RangeFromChild)", describe(&e)))?;
        Ok(overlaps(
            order(&field, start, range, end)?,
            order(&field, end, range, start)?,
            order(&field, start, range, start)?,
        ))
    }

    /// Below 0 when `a`'s endpoint is earlier in the text than `b`'s, 0 when the same.
    fn order(
        a: &IUIAutomationTextRange,
        a_end: TextPatternRangeEndpoint,
        b: &IUIAutomationTextRange,
        b_end: TextPatternRangeEndpoint,
    ) -> std::result::Result<i32, String> {
        unsafe { a.CompareEndpoints(a_end, b, b_end) }
            .map_err(|e| format!("{} (CompareEndpoints)", describe(&e)))
    }

    /// The cached runtime id, a `SAFEARRAY` of `i32`; the variant is cleared after.
    fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
        let mut variant =
            unsafe { element.GetCachedPropertyValue(UIA_RuntimeIdPropertyId) }.ok()?;
        // SAFETY: the union field reads are the ones `vt` says are set.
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

    /// The Value pattern's value. Only called when `value_allowed` allowed it.
    fn uia_value(element: &IUIAutomationElement) -> String {
        match unsafe { element.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        {
            Ok(p) => match unsafe { p.CurrentValue() } {
                Ok(v) => format!("{:?}", clip(&v.to_string())),
                Err(e) => format!("{} (ValuePattern.CurrentValue)", describe(&e)),
            },
            Err(_) => "none (no Value pattern)".into(),
        }
    }

    /// Whether this block's element and word are the previous block's.
    fn same_line(
        reader: &Reader,
        last: Option<&Last>,
        element: &IUIAutomationElement,
        holder: Option<&IUIAutomationElement>,
        word: Option<&IUIAutomationTextRange>,
    ) -> String {
        let Some(last) = last else {
            return "first block".into();
        };
        let compare = |a: &IUIAutomationElement, b: &IUIAutomationElement| {
            unsafe { reader.uia.CompareElements(a, b) }
                .ok()
                .map(|b| b.as_bool())
        };
        let same_element = compare(element, &last.element);
        // Words are compared only inside the same Text pattern holder.
        let same_word = match (word, &last.word) {
            (None, None) => "none",
            (Some(a), Some(b)) => match (holder, &last.holder) {
                (Some(h), Some(last_h)) => match compare(h, last_h) {
                    Some(true) => yes_no(unsafe { a.Compare(b) }.ok().map(|b| b.as_bool())),
                    Some(false) => "no",
                    None => "?",
                },
                _ => "no",
            },
            _ => "no",
        };
        format!("element {}  word {same_word}", yes_no(same_element))
    }

    fn element_about(element: &IUIAutomationElement, rect: Option<ScreenRect>) -> String {
        let pid = unsafe { element.CachedProcessId() }.ok();
        let own = if pid == Some(std::process::id() as i32) {
            "  (own window)"
        } else {
            ""
        };
        format!(
            "name {:?}  type {}  class {:?}  fw {:?}  pid {}  rect {}  password {}{own}",
            bstr(unsafe { element.CachedName() }),
            cached_type(element),
            bstr(unsafe { element.CachedClassName() }),
            bstr(unsafe { element.CachedFrameworkId() }),
            pid.map_or("?".into(), |p| p.to_string()),
            rect.map_or("none".into(), fmt_rect),
            yes_no(cached_password(element)),
        )
    }

    fn cached_password(element: &IUIAutomationElement) -> Option<bool> {
        unsafe { element.CachedIsPassword() }
            .ok()
            .map(|b| b.as_bool())
    }

    fn cached_rect(element: &IUIAutomationElement) -> Option<ScreenRect> {
        unsafe { element.CachedBoundingRectangle() }
            .ok()
            .and_then(screen_rect)
    }

    fn cached_type(element: &IUIAutomationElement) -> String {
        match unsafe { element.CachedControlType() } {
            Ok(id) => format!("{} {}", control_type_name(id.0), id.0),
            Err(e) => describe(&e),
        }
    }

    fn current_type(element: &IUIAutomationElement) -> String {
        match unsafe { element.CurrentControlType() } {
            Ok(id) => format!("{} {}", control_type_name(id.0), id.0),
            Err(e) => describe(&e),
        }
    }

    fn screen_rect(r: RECT) -> Option<ScreenRect> {
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        (width > 0 && height > 0).then_some(ScreenRect {
            left: r.left,
            top: r.top,
            width: width as u32,
            height: height as u32,
        })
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

    // ── MSAA ─────────────────────────────────────────────────────────────────────

    /// The `msaa` line and the `PROTECTED` bit (`None` when the state could not be read).
    fn msaa_line(pt: POINT) -> (String, Option<bool>) {
        let t = Instant::now();
        let mut acc: Option<IAccessible> = None;
        let mut child = VARIANT::default();
        if let Err(e) = unsafe { AccessibleObjectFromPoint(pt, &mut acc, &mut child) } {
            return (
                format!(
                    "{} (AccessibleObjectFromPoint)   {}",
                    describe(&e),
                    ms(t.elapsed())
                ),
                None,
            );
        }
        let Some(acc) = acc else {
            let _ = unsafe { VariantClear(&mut child) };
            return (
                "none (AccessibleObjectFromPoint gave no object)".into(),
                None,
            );
        };
        let state = unsafe { acc.get_accState(&child) }
            .ok()
            .and_then(|v| variant_i4(&v));
        let protected = state.map(|s| s as u32 & STATE_PROTECTED != 0);
        let role = match unsafe { acc.get_accRole(&child) } {
            Ok(v) => match variant_i4(&v) {
                Some(role) => format!("{} {role}", role_text(role as u32)),
                None => "non-standard role".into(),
            },
            Err(e) => describe(&e),
        };
        let text = format!(
            "name {:?}  role {role}  child {}  state {}   {}",
            bstr(unsafe { acc.get_accName(&child) }),
            variant_i4(&child).map_or("?".to_string(), |c| {
                if c == CHILDID_SELF as i32 {
                    "self".into()
                } else {
                    c.to_string()
                }
            }),
            state.map_or("?".into(), |s| state_names(s as u32)),
            ms(t.elapsed())
        );
        let _ = unsafe { VariantClear(&mut child) };
        (text, protected)
    }

    fn variant_i4(v: &VARIANT) -> Option<i32> {
        // SAFETY: the union field read is the one `vt` says is set.
        unsafe {
            let inner = &*v.Anonymous.Anonymous;
            if inner.vt == VT_I4 {
                Some(inner.Anonymous.lVal)
            } else {
                None
            }
        }
    }

    fn role_text(role: u32) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetRoleTextW(role, Some(&mut buf)) } as usize;
        String::from_utf16_lossy(&buf[..len.min(buf.len())])
    }

    fn state_names(state: u32) -> String {
        if state == 0 {
            return "normal".into();
        }
        let mut names = Vec::new();
        for bit in (0..32).map(|i| 1u32 << i).filter(|bit| state & bit != 0) {
            let mut buf = [0u16; 64];
            let len = unsafe { GetStateTextW(bit, Some(&mut buf)) } as usize;
            names.push(String::from_utf16_lossy(&buf[..len.min(buf.len())]));
        }
        names.join(",")
    }

    // ── IAccessible2 (ADR 0025, 0027) ──────────────────────────────────────────────────

    /// The `ia2` line: the hover thread's IAccessible2 read, step by step, in ADR 0027's order.
    /// Nothing is asked of the text unless the chain check allows it.
    fn ia2_line(root: HWND, point: ScreenPoint) -> String {
        let t = Instant::now();
        if unsafe { IsHungAppWindow(root) }.as_bool() {
            return format!("root hung, not asked   {}", ms(t.elapsed()));
        }
        let pt = POINT {
            x: point.x,
            y: point.y,
        };
        let mut acc: Option<IAccessible> = None;
        let mut child = VARIANT::default();
        if let Err(e) = unsafe { AccessibleObjectFromPoint(pt, &mut acc, &mut child) } {
            return format!(
                "{} (AccessibleObjectFromPoint)   {}",
                describe(&e),
                ms(t.elapsed())
            );
        }
        // SAFETY: `vt` is always set.
        let vt = unsafe { child.Anonymous.Anonymous.vt.0 };
        let child_id = variant_i4(&child);
        let _ = unsafe { VariantClear(&mut child) };
        let Some(acc) = acc else {
            return format!("no object   {}", ms(t.elapsed()));
        };
        if !ia2_child_is_self(vt, child_id.unwrap_or(0)) {
            return format!(
                "child {} (not self), not asked   {}",
                child_id.map_or(format!("vt {vt}"), |c| c.to_string()),
                ms(t.elapsed())
            );
        }
        let Some(text) = accessible_text(&acc) else {
            return format!("QueryService failed (no IAccessibleText)   {}", ms(t.elapsed()));
        };
        let (chain, states, reached) = ia2_chain(&acc);
        let mut line = format!(
            "QueryService ok  chain [{}] reached {}",
            chain.join(" < "),
            if reached { "yes" } else { "no" }
        );
        // The chain check, before anything is asked of the text (ADR 0027).
        if !reached {
            return format!("{line}  not document   {}", ms(t.elapsed()));
        }
        if !ia2_allowed(&states, reached) {
            return format!("{line}  refused   {}", ms(t.elapsed()));
        }
        line.push_str("  allowed");
        let offset = match text.offset_at_point(point.x, point.y) {
            Ok(offset) => offset,
            Err(e) => return format!("{line}  offset {}   {}", describe(&e), ms(t.elapsed())),
        };
        line.push_str(&format!("  offset {offset}"));
        if offset < 0 {
            return format!("{line} (no char)   {}", ms(t.elapsed()));
        }
        match text.character_extents(offset) {
            Ok((x, y, w, h)) => {
                let hit = point.x >= x && point.x < x + w && point.y >= y && point.y < y + h;
                line.push_str(&format!(
                    "  extents {x},{y} {w}x{h} hit {}",
                    if hit { "yes" } else { "no" }
                ));
            }
            Err(e) => line.push_str(&format!("  extents {}", describe(&e))),
        }
        for (name, boundary, cap) in [
            ("word", IA2_TEXT_BOUNDARY_WORD, Unit::Word.cap()),
            ("line", IA2_TEXT_BOUNDARY_LINE, Unit::Line.cap()),
        ] {
            line.push_str(&format!("  {name} {}", ia2_unit(&text, offset, boundary, cap)));
        }
        format!("{line}   {}", ms(t.elapsed()))
    }

    /// The MSAA chain from the object up to the first document (included), at most `WALK_MAX`
    /// steps: "role state" for each, the states, and whether the document was reached.
    fn ia2_chain(acc: &IAccessible) -> (Vec<String>, Vec<Option<u32>>, bool) {
        let me = VARIANT::from(CHILDID_SELF as i32);
        let (mut names, mut states) = (Vec::new(), Vec::new());
        let mut current = acc.clone();
        for step in 0..=WALK_MAX {
            let state = unsafe { current.get_accState(&me) }
                .ok()
                .and_then(|v| variant_i4(&v))
                .map(|s| s as u32);
            states.push(state);
            let role = unsafe { current.get_accRole(&me) }
                .ok()
                .and_then(|v| variant_i4(&v));
            names.push(format!(
                "{} {}",
                role.map_or("?".into(), |r| role_text(r as u32)),
                state.map_or("?".into(), state_names)
            ));
            let Some(role) = role else {
                return (names, states, false);
            };
            if role as u32 == ROLE_SYSTEM_DOCUMENT {
                return (names, states, true);
            }
            if step == WALK_MAX {
                break;
            }
            let Some(parent) = unsafe { current.accParent() }
                .ok()
                .and_then(|d| d.cast::<IAccessible>().ok())
            else {
                break;
            };
            current = parent;
        }
        (names, states, false)
    }

    /// As the hover thread's `map::ia2_child_is_self` (ADR 0027): an empty child, which
    /// LibreOffice 25.2 and later leave when nothing smaller is under the point, or `VT_I4` with
    /// `CHILDID_SELF`, means the object itself.
    fn ia2_child_is_self(vt: u16, value: i32) -> bool {
        vt == VT_EMPTY.0 || (vt == VT_I4.0 && value == CHILDID_SELF as i32)
    }

    /// As the hover thread's `map::ia2_allowed`: the document reached, every state read and none
    /// `PROTECTED`.
    fn ia2_allowed(states: &[Option<u32>], reached: bool) -> bool {
        reached
            && !states.is_empty()
            && states
                .iter()
                .all(|s| s.is_some_and(|s| s & STATE_PROTECTED == 0))
    }

    /// One unit from `textAtOffset`: offsets and quoted text, or what stopped it.
    fn ia2_unit(text: &IAccessibleText, offset: i32, boundary: i32, cap: usize) -> String {
        match text.text_at_offset(offset, boundary) {
            Ok(Some((start, end, found))) if found.contains('\u{FFFC}') => {
                format!("{start}..{end} <refused: object character>")
            }
            Ok(Some((start, end, found))) => format!("{start}..{end} {}", quote(&found, cap)),
            Ok(None) => "S_FALSE (nothing)".into(),
            Err(e) => describe(&e),
        }
    }

    // ── Windows ──────────────────────────────────────────────────────────────────

    fn window_line(hwnd: HWND) -> String {
        if hwnd.is_invalid() {
            return "none".into();
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let mut line = format!(
            "{} {} class {:?}",
            hex(hwnd),
            process_name(pid),
            class_name(hwnd)
        );
        if !root.is_invalid() && root != hwnd {
            line.push_str(&format!(
                "  root {} \"{}\" class {:?}",
                hex(root),
                window_text(root),
                class_name(root)
            ));
        } else {
            line.push_str(&format!(" \"{}\"", window_text(hwnd)));
        }
        line
    }

    fn window_text(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) }.max(0) as usize;
        clip(&String::from_utf16_lossy(&buf[..len]))
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    fn process_name(pid: u32) -> String {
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

    /// May text read through `holder`'s Text pattern be printed? Only when the element under the
    /// pointer and the holder both say they are not a password, and MSAA does not say it is.
    fn text_allowed(point: Option<bool>, holder: Option<bool>, msaa: Option<bool>) -> bool {
        cv_core::focus::value_allowed(point, msaa) && cv_core::focus::value_allowed(holder, msaa)
    }

    /// What to print in place of text or a value that may not be shown.
    fn withheld(own: Option<bool>, other: Option<bool>) -> &'static str {
        if own == Some(true) || other == Some(true) {
            "<withheld: password>"
        } else {
            "<withheld: can't tell>"
        }
    }

    /// Whether one of the rectangles contains the point (left and top edges inclusive).
    fn hit(rects: &[ScreenRect], p: ScreenPoint) -> bool {
        rects.iter().any(|r| r.contains(p))
    }

    /// The text quoted with Rust escapes (so `\r`, `\n` and `\t` show), cut at `cap` characters
    /// and marked `...` when longer.
    fn quote(text: &str, cap: usize) -> String {
        if text.chars().count() > cap {
            let cut: String = text.chars().take(cap).collect();
            format!("{cut:?}...")
        } else {
            format!("{text:?}")
        }
    }

    /// One line, at most `MAX_TEXT` characters: control characters become spaces and a cut is
    /// marked with `...`.
    fn clip(s: &str) -> String {
        let flat: String = s
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if flat.chars().count() > MAX_TEXT {
            let mut cut: String = flat.chars().take(MAX_TEXT).collect();
            cut.push_str("...");
            cut
        } else {
            flat
        }
    }

    fn yes_no(b: Option<bool>) -> &'static str {
        match b {
            Some(true) => "yes",
            Some(false) => "no",
            None => "?",
        }
    }

    /// Whether the hover thread would speak this element's value (ADR 0026, hover/map.rs
    /// `value_echo_allowed`): no Text element within the walk, an Edit, `IsPassword` false.
    fn value_echo_line(element: &IUIAutomationElement, has_text: bool, password: Option<bool>) -> String {
        let id = unsafe { element.CachedControlType() }.map_or(0, |t| t.0);
        value_echo_text(id, has_text, password)
    }

    fn value_echo_text(control_type: i32, has_text: bool, password: Option<bool>) -> String {
        if has_text {
            return "value echo no (text element found)".into();
        }
        if control_type == UIA_EditControlTypeId.0 && password == Some(false) {
            return "value echo yes".into();
        }
        format!("value echo no ({}, IsPassword {})", control_type_name(control_type), yes_no(password))
    }

    /// UI Automation control type ids 50000 to 50040, by name.
    fn control_type_name(id: i32) -> &'static str {
        const NAMES: [&str; 41] = [
            "Button",
            "Calendar",
            "CheckBox",
            "ComboBox",
            "Edit",
            "Hyperlink",
            "Image",
            "ListItem",
            "List",
            "Menu",
            "MenuBar",
            "MenuItem",
            "ProgressBar",
            "RadioButton",
            "ScrollBar",
            "Slider",
            "Spinner",
            "StatusBar",
            "Tab",
            "TabItem",
            "Text",
            "ToolBar",
            "ToolTip",
            "Tree",
            "TreeItem",
            "Custom",
            "Group",
            "Thumb",
            "DataGrid",
            "DataItem",
            "Document",
            "SplitButton",
            "Window",
            "Pane",
            "Header",
            "HeaderItem",
            "Table",
            "TitleBar",
            "Separator",
            "SemanticZoom",
            "AppBar",
        ];
        usize::try_from(id - 50000)
            .ok()
            .and_then(|i| NAMES.get(i))
            .copied()
            .unwrap_or("?")
    }

    fn fmt_rect(r: ScreenRect) -> String {
        format!("{},{} {}x{}", r.left, r.top, r.width, r.height)
    }

    fn ms(d: Duration) -> String {
        format!("{:.1} ms", d.as_secs_f64() * 1000.0)
    }

    fn bstr(r: Result<BSTR>) -> String {
        match r {
            Ok(b) => clip(&b.to_string()),
            Err(e) => format!("?({:#x})", e.code().0),
        }
    }

    fn hex(hwnd: HWND) -> String {
        format!("{:#x}", hwnd.0 as usize)
    }

    fn describe(e: &Error) -> String {
        format!("error {:#010x} {}", e.code().0, e.message())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const REST: Duration = Duration::from_millis(300);

        #[test]
        fn value_echo_only_for_edit_without_text() {
            let edit = UIA_EditControlTypeId.0;
            assert_eq!(value_echo_text(edit, false, Some(false)), "value echo yes");
            assert_eq!(value_echo_text(edit, true, Some(false)), "value echo no (text element found)");
            assert_eq!(value_echo_text(edit, false, None), "value echo no (Edit, IsPassword ?)");
            assert_eq!(value_echo_text(edit, false, Some(true)), "value echo no (Edit, IsPassword yes)");
            assert!(value_echo_text(50033, false, Some(false)).starts_with("value echo no ("));
        }

        #[test]
        fn ia2_child_is_self_follows_adr_0027() {
            assert!(ia2_child_is_self(VT_EMPTY.0, 0));
            assert!(ia2_child_is_self(VT_I4.0, 0));
            assert!(!ia2_child_is_self(VT_I4.0, 3));
            assert!(!ia2_child_is_self(9, 0), "VT_DISPATCH: a child object");
        }

        #[test]
        fn ia2_allowed_follows_adr_0025() {
            assert!(ia2_allowed(&[Some(0), Some(0x40)], true));
            assert!(!ia2_allowed(&[Some(0), None], true));
            assert!(!ia2_allowed(&[Some(STATE_PROTECTED), Some(0)], true));
            assert!(!ia2_allowed(&[Some(0)], false));
            assert!(!ia2_allowed(&[], true));
        }

        fn p(x: i32, y: i32) -> ScreenPoint {
            ScreenPoint { x, y }
        }

        #[test]
        fn a_still_pointer_is_read_once_after_the_rest() {
            let t0 = Instant::now();
            let mut rest = Rest::new(REST);
            assert_eq!(rest.tick(p(10, 10), t0), Step::Still);
            assert_eq!(
                rest.tick(p(10, 10), t0 + Duration::from_millis(200)),
                Step::Still
            );
            assert_eq!(
                rest.tick(p(10, 10), t0 + Duration::from_millis(300)),
                Step::Rested(Duration::from_millis(300))
            );
            assert_eq!(
                rest.tick(p(10, 10), t0 + Duration::from_millis(900)),
                Step::Still
            );
        }

        #[test]
        fn a_moving_pointer_is_never_read() {
            let t0 = Instant::now();
            let mut rest = Rest::new(REST);
            assert_eq!(rest.tick(p(0, 0), t0), Step::Still);
            for i in 1..50 {
                let step = rest.tick(p(i * 10, 0), t0 + Duration::from_millis(20 * i as u64));
                assert_eq!(step, Step::Moved, "poll {i}");
            }
        }

        #[test]
        fn jitter_inside_the_radius_counts_as_still() {
            let t0 = Instant::now();
            let mut rest = Rest::new(REST);
            rest.tick(p(100, 100), t0);
            assert_eq!(
                rest.tick(
                    p(100 + RADIUS, 100 - RADIUS),
                    t0 + Duration::from_millis(100)
                ),
                Step::Still
            );
            assert_eq!(
                rest.tick(p(100 - RADIUS, 100), t0 + Duration::from_millis(200)),
                Step::Still
            );
            assert!(matches!(
                rest.tick(p(100, 100 + RADIUS), t0 + Duration::from_millis(300)),
                Step::Rested(_)
            ));
        }

        #[test]
        fn moving_away_rearms_the_read() {
            let t0 = Instant::now();
            let mut rest = Rest::new(REST);
            rest.tick(p(0, 0), t0);
            assert!(matches!(rest.tick(p(0, 0), t0 + REST), Step::Rested(_)));
            let t1 = t0 + Duration::from_millis(500);
            assert_eq!(rest.tick(p(RADIUS + 1, 0), t1), Step::Moved);
            assert_eq!(
                rest.tick(p(RADIUS + 1, 0), t1 + Duration::from_millis(299)),
                Step::Still
            );
            assert!(matches!(
                rest.tick(p(RADIUS + 1, 0), t1 + REST),
                Step::Rested(_)
            ));
        }

        #[test]
        fn text_is_shown_only_when_both_elements_say_not_password() {
            assert!(text_allowed(Some(false), Some(false), None));
            assert!(text_allowed(Some(false), Some(false), Some(false)));
            assert!(!text_allowed(Some(true), Some(false), None));
            assert!(!text_allowed(Some(false), Some(true), None));
            assert!(!text_allowed(Some(false), Some(false), Some(true)));
        }

        #[test]
        fn cant_tell_on_either_element_withholds() {
            assert!(!text_allowed(None, Some(false), Some(false)));
            assert!(!text_allowed(Some(false), None, Some(false)));
            assert_eq!(withheld(None, None), "<withheld: can't tell>");
            assert_eq!(withheld(None, Some(true)), "<withheld: password>");
            assert_eq!(withheld(Some(true), None), "<withheld: password>");
        }

        #[test]
        fn hit_is_yes_only_when_a_rect_contains_the_point() {
            let r = ScreenRect {
                left: 10,
                top: 20,
                width: 30,
                height: 10,
            };
            assert!(hit(&[r], p(10, 20)), "top-left edge is inside");
            assert!(hit(&[r], p(39, 29)));
            assert!(!hit(&[r], p(40, 25)), "right edge is outside");
            assert!(!hit(&[r], p(5, 25)));
            let second = ScreenRect {
                left: 0,
                top: 40,
                width: 50,
                height: 10,
            };
            assert!(
                hit(&[r, second], p(1, 45)),
                "any rect of a wrapped line counts"
            );
            assert!(!hit(&[], p(10, 20)));
        }

        #[test]
        fn a_long_line_is_cut_at_the_cap_and_marked() {
            assert_eq!(quote("hello", 8), "\"hello\"");
            assert_eq!(quote("a\r\n", 8), "\"a\\r\\n\"");
            assert_eq!(quote("abcdefghij", 8), "\"abcdefgh\"...");
            assert_eq!(clip("a\r\nb"), "a  b");
            assert_eq!(
                clip(&"x".repeat(MAX_TEXT + 1)),
                format!("{}...", "x".repeat(MAX_TEXT))
            );
        }

        #[test]
        fn control_types_are_named_and_unknown_ids_are_marked() {
            assert_eq!(control_type_name(50000), "Button");
            assert_eq!(control_type_name(50020), "Text");
            assert_eq!(control_type_name(50030), "Document");
            assert_eq!(control_type_name(50041), "?");
            assert_eq!(control_type_name(-1), "?");
        }

        #[test]
        fn empty_rects_are_no_rect() {
            assert_eq!(
                screen_rect(RECT {
                    left: 5,
                    top: 5,
                    right: 5,
                    bottom: 9
                }),
                None
            );
            assert_eq!(
                screen_rect(RECT {
                    left: 1,
                    top: 2,
                    right: 4,
                    bottom: 6
                }),
                Some(ScreenRect {
                    left: 1,
                    top: 2,
                    width: 3,
                    height: 4
                })
            );
        }
    }
}

#[cfg(windows)]
#[path = "common/outline.rs"]
mod outline;

#[cfg(windows)]
#[path = "../src/hover/ia2_iface.rs"]
mod ia2_iface;

#[cfg(windows)]
#[path = "../src/range_guard/rules.rs"]
#[allow(dead_code)] // Each probe uses only some of it.
mod rules;

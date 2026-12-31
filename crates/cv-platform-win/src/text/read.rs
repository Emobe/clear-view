//! What the text thread asks UI Automation (ADR 0061, 0064, 0066, 0067, 0071), all of it on that thread: the
//! element that holds the text, the walk down its element tree, then each text element's place, look
//! and words. The rules are cv-core's `text_walk`, `screen_text` and `read_again`; what one text element
//! gives is in rows.rs, and the text itself is fetched in range.rs only.
//!
//! Before any call: the root window at the point is not ours, is a browser we ask, is answering, and
//! is not left alone after timeouts.

use std::{
    cell::Cell,
    collections::HashMap,
    time::{Duration, Instant},
};

use cv_core::{
    ScreenPoint, ScreenRect,
    read_again::{CutShort, Timeouts},
    screen_text::{TextView, is_asked},
    text_walk::{
        Children, ElementId, Facts, HOLDER_PARENTS_MAX, Holder, Leaf, POINT_PARENTS_MAX, READ_MAX, Step, StepKind,
        find, holder, holder_points, in_order, points,
    },
};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Threading::GetCurrentProcessId,
        UI::{
            Accessibility::{
                IUIAutomation, IUIAutomationCondition, IUIAutomationElement, IUIAutomationTextPattern,
                IUIAutomationTreeWalker, TreeScope_Children, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId,
                UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_IsPasswordPropertyId, UIA_ProcessIdPropertyId,
                UIA_RuntimeIdPropertyId, UIA_TextControlTypeId, UIA_TextPatternId,
            },
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                GA_ROOT, GetAncestor, GetClassNameW, GetWindowThreadProcessId, IsHungAppWindow, WindowFromPhysicalPoint,
            },
        },
    },
    core::Result,
};

use super::{
    range::{Candidate, Times, Tools},
    rows::{Outcome, Piece, Rows, Wanted},
};
use crate::{
    caret::exe_name,
    hover::read::{Failed, cached_password, cached_rect, runtime_id, timed, timed_opt},
};

/// How many windows' programs are remembered.
const PROGRAMS_MAX: usize = 256;

/// What a read found, part by part.
pub(super) struct Part {
    pub pieces: Vec<Piece>,
    /// The display scale of the program's window, 1 at 100%.
    pub scale: f32,
}

/// How a read went. Counts and times only.
#[derive(Debug, Clone, Default)]
pub(super) struct Report {
    /// Why nothing was read, when no element that holds text was found.
    pub nothing: Option<&'static str>,
    pub times: Times,
    pub elements: usize,
    /// Elements dropped because they were not known not to be a password field.
    pub passwords: usize,
    pub leaves: usize,
    pub without_rect: usize,
    /// Text elements not read, because their text may lie in elements the walk has not checked.
    pub foreign: usize,
    pub in_lines: usize,
    pub split: usize,
    pub failed: usize,
    pub asked_points: bool,
    /// Whether a limit ended it, and where.
    pub cut: CutShort,
    pub timed_out: bool,
}

/// Reads the text in and around a view.
pub(super) trait Reads {
    /// Whether the window at the tracked point is left alone for now, because it did not answer. A
    /// read that is due waits for that.
    fn is_left_alone(&mut self, view: &TextView, now: Instant) -> bool;

    /// Reads the text in `area`: the view with its margin, or the view alone. `part` gets what was
    /// found: first in the view itself, then in the margin around it. The read ends early when `go_on`
    /// says no, which it is asked before each element.
    fn read(
        &mut self,
        view: &TextView,
        area: &ScreenRect,
        go_on: &dyn Fn() -> bool,
        part: &mut dyn FnMut(Part),
    ) -> Report;
}

/// A root window and its process: a handle alone may come back for another program.
type Window = (isize, u32);

pub(super) struct Reader {
    uia: IUIAutomation,
    tools: Tools,
    /// The control view, for finding the holder.
    walker: IUIAutomationTreeWalker,
    /// Every element.
    raw: IUIAutomationTreeWalker,
    everything: IUIAutomationCondition,
    own_pid: u32,
    /// Whether each window's text may be asked for, so that its program's name is asked for once.
    programs: HashMap<Window, bool>,
    timeouts: Timeouts<Window>,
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
    Nothing(&'static str),
    /// A password field, or it can't be told: the read ends.
    Password,
}

impl Reader {
    pub fn new(uia: IUIAutomation) -> Result<Self> {
        let request = unsafe { uia.CreateCacheRequest() }?;
        for property in [
            UIA_ControlTypePropertyId,
            UIA_ProcessIdPropertyId,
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
        Ok(Self {
            walker: unsafe { uia.ControlViewWalker() }?,
            raw: unsafe { uia.RawViewWalker() }?,
            everything: unsafe { uia.CreateTrueCondition() }?,
            tools: Tools { request, mixed: unsafe { uia.ReservedMixedAttributeValue() }?, times: Cell::default() },
            uia,
            own_pid: unsafe { GetCurrentProcessId() },
            programs: HashMap::new(),
            timeouts: Timeouts::new(),
        })
    }

    /// The root window at `p` when it may be asked for its text, by ADR 0067; else why not. No UI
    /// Automation call.
    fn window_at(&mut self, p: ScreenPoint, now: Instant) -> std::result::Result<Window, &'static str> {
        let under = unsafe { WindowFromPhysicalPoint(POINT { x: p.x, y: p.y }) };
        let root = if under.is_invalid() { under } else { unsafe { GetAncestor(under, GA_ROOT) } };
        if root.is_invalid() {
            return Err("no window");
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(root, Some(&mut pid)) };
        let window = (root.0 as isize, pid);
        if self.programs.len() >= PROGRAMS_MAX {
            self.programs.clear();
        }
        let ours = pid == self.own_pid;
        let asked = *self.programs.entry(window).or_insert_with(|| is_asked(&class_of(root), &exe_name(pid), ours));
        match () {
            _ if !asked => Err("another program"),
            _ if !self.timeouts.may_read(&window, now) => Err("left alone after timeouts"),
            _ if unsafe { IsHungAppWindow(root) }.as_bool() => Err("the window is hung"),
            _ => Ok(window),
        }
    }

    fn at(&self, p: ScreenPoint) -> Outcome<Option<IUIAutomationElement>> {
        timed_opt(|| unsafe { self.uia.ElementFromPointBuildCache(POINT { x: p.x, y: p.y }, &self.tools.request) })
    }

    /// The element that holds the text at `p` in `window` (ADR 0066).
    fn find(&self, window: Window, p: ScreenPoint) -> Outcome<Found> {
        let (mut way, mut steps) = (Vec::new(), Vec::new());
        let mut current = self.at(p)?;
        // Another window may have come up since `window_at`: ours, or a program that is not asked.
        let same = |e: &IUIAutomationElement| unsafe { e.CachedProcessId() }.is_ok_and(|pid| pid as u32 == window.1);
        if current.as_ref().is_some_and(|e| !same(e)) {
            return Ok(Found::Nothing("another program's element"));
        }
        while let Some(element) = current.take() {
            let password = cached_password(&element);
            steps.push(Step { kind: kind_of(&element), password });
            way.push(element.clone());
            if password == Some(false) && steps.len() <= HOLDER_PARENTS_MAX {
                let parent = || unsafe { self.walker.GetParentElementBuildCache(&element, &self.tools.request) };
                current = timed_opt(parent)?;
            }
        }
        let at = match holder(&steps) {
            Holder::At(at) => at,
            Holder::Password => return Ok(Found::Password),
            Holder::Nothing => return Ok(Found::Nothing("no text element")),
        };
        let element = way.swap_remove(at);
        let (Some(pattern), Some(id), Some(rect)) = (text_pattern(&element), runtime_id(&element), cached_rect(&element))
        else {
            return Ok(Found::Nothing("no text element"));
        };
        let way = way.iter().take(at).filter_map(runtime_id).collect();
        Ok(Found::Text(Box::new(Page { facts: facts(&element), element, pattern, id, rect, way })))
    }

    /// The runtime ids of the elements around the nine points, up to the holder.
    fn kept(&self, page: &Page, points: &[ScreenPoint], late: impl Fn() -> bool) -> Outcome<Vec<ElementId>> {
        // A call that failed ends one point; a timeout ends the read.
        let or_nothing = |found: Outcome<Option<IUIAutomationElement>>| match found {
            Err(Failed { hung: false }) => Ok(None),
            found => found,
        };
        let mut kept: Vec<ElementId> = Vec::new();
        for p in points {
            if late() {
                break;
            }
            let mut current = or_nothing(self.at(*p))?;
            let mut way = Vec::new();
            while let Some(element) = current.take() {
                let Some(id) = runtime_id(&element) else { break };
                if id == page.id || kept.contains(&id) {
                    kept.append(&mut way);
                    break;
                }
                way.push(id);
                if way.len() < POINT_PARENTS_MAX {
                    let parent = || unsafe { self.raw.GetParentElementBuildCache(&element, &self.tools.request) };
                    current = or_nothing(timed_opt(parent))?;
                }
            }
        }
        Ok(kept)
    }

    fn children(&self, element: &IUIAutomationElement) -> Children<IUIAutomationElement> {
        let all = || -> Outcome<Vec<(IUIAutomationElement, Facts)>> {
            let find = || unsafe { element.FindAllBuildCache(TreeScope_Children, &self.everything, &self.tools.request) };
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

    /// The runs of one text element in the area.
    fn leaf(&self, page: &Page, leaf: &Leaf<IUIAutomationElement>, wanted: &Wanted, read: &mut Reading) -> Outcome<()> {
        let candidate = Candidate::new(&page.pattern, leaf, &self.tools)?;
        let rects = candidate.rects()?;
        if rects.is_empty() {
            read.report.without_rect += 1;
            return Ok(());
        }
        if !rects.iter().any(|r| r.intersects(wanted.area)) {
            return Ok(());
        }
        match candidate.allow()? {
            Some(text) => read.rows.read(&text, &rects, wanted),
            None => {
                read.report.foreign += 1;
                Ok(())
            }
        }
    }

    /// The first holder at the tracked point or, with none there, in the view (ADR 0066), and its
    /// window; `None` with the reason in `report`.
    fn page(&mut self, view: &TextView, report: &mut Report) -> Option<(Window, Page)> {
        for p in holder_points(view.target, &view.view) {
            let window = match self.window_at(p, Instant::now()) {
                Ok(window) => window,
                Err(why) => {
                    report.nothing.get_or_insert(why);
                    continue;
                }
            };
            let found = self.find(window, p);
            if !matches!(found, Ok(Found::Text(_))) {
                let timed_out = matches!(found, Err(Failed { hung: true }));
                self.timeouts.read(&window, timed_out, Instant::now());
            }
            match found {
                Ok(Found::Text(page)) => {
                    report.nothing = None;
                    return Some((window, *page));
                }
                Ok(Found::Nothing(why)) => {
                    report.nothing.get_or_insert(why);
                }
                Ok(Found::Password) => {
                    report.nothing = Some("a password field, or can't tell");
                    return None;
                }
                Err(Failed { hung }) => {
                    report.failed += 1;
                    report.nothing.get_or_insert("a call failed");
                    if hung {
                        report.timed_out = true;
                        return None;
                    }
                }
            }
        }
        None
    }
}

/// What a read has so far.
struct Reading {
    report: Report,
    rows: Rows,
}

impl Reads for Reader {
    fn is_left_alone(&mut self, view: &TextView, now: Instant) -> bool {
        self.window_at(view.target, now) == Err("left alone after timeouts")
    }

    fn read(
        &mut self,
        view: &TextView,
        area: &ScreenRect,
        go_on: &dyn Fn() -> bool,
        part: &mut dyn FnMut(Part),
    ) -> Report {
        self.tools.times.set(Times::default());
        let started = Instant::now();
        // What `part` takes is not the read's: the limit is for asking the program.
        let elsewhere = Cell::new(Duration::ZERO);
        let late = || started.elapsed().saturating_sub(elsewhere.get()) >= READ_MAX || !go_on();
        let mut read = Reading { report: Report::default(), rows: Rows::default() };

        let page = self.page(view, &mut read.report);
        let mut times = self.tools.times.get();
        times.find = started.elapsed();
        self.tools.times.set(times);
        let Some((window, page)) = page else { return self.done(read) };
        let Some(area) = area.intersection(&page.rect) else {
            read.report.nothing = Some("the text element is not in the view");
            self.timeouts.read(&window, false, Instant::now());
            return self.done(read);
        };

        let asking = Cell::new(Duration::ZERO);
        let ask = || {
            let began = Instant::now();
            // Only a timeout gives none; other calls that failed leave out their point.
            let kept = self.kept(&page, &points(&area), late).ok();
            asking.set(began.elapsed());
            kept
        };
        let began = Instant::now();
        let walked = find((&page.element, &page.facts), &area, &page.way, late, |e| self.children(e), ask);
        let mut times = self.tools.times.get();
        (times.points, times.walk) = (asking.get(), began.elapsed().saturating_sub(asking.get()));
        self.tools.times.set(times);
        let report = &mut read.report;
        report.elements = walked.elements;
        report.passwords = walked.passwords;
        report.failed += walked.failed;
        report.leaves = walked.leaves.len();
        report.without_rect = walked.without_rect;
        report.asked_points = walked.asked_points;
        // The walk goes down the page, not out from the view: what it did not reach may be in the view.
        report.cut = if walked.cut { CutShort::View } else { CutShort::No };
        report.timed_out = walked.timed_out;

        // 0 for a window that is gone.
        let dpi = unsafe { GetDpiForWindow(HWND(window.0 as *mut _)) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let (seen, around) = in_order(walked.leaves, &view.view, view.target);
        let wanted = Wanted { area: &area, caret: view.caret, late: &late };
        for (leaves, place) in [(seen, CutShort::View), (around, CutShort::Margin)] {
            for leaf in &leaves {
                if read.report.timed_out {
                    break;
                }
                if late() {
                    read.rows.cut = true;
                    break;
                }
                match self.leaf(&page, leaf, &wanted, &mut read) {
                    Ok(()) => {}
                    Err(Failed { hung: true }) => read.report.timed_out = true,
                    Err(_) => read.report.failed += 1,
                }
            }
            if std::mem::take(&mut read.rows.cut) {
                read.report.cut = read.report.cut.max(place);
            }
            let pieces = std::mem::take(&mut read.rows.pieces);
            if !pieces.is_empty() {
                let began = Instant::now();
                part(Part { pieces, scale });
                elsewhere.set(elsewhere.get() + began.elapsed());
            }
        }
        self.timeouts.read(&window, read.report.timed_out, Instant::now());
        self.done(read)
    }
}

impl Reader {
    fn done(&self, Reading { report, rows }: Reading) -> Report {
        Report { times: self.tools.times.get(), in_lines: rows.in_lines, split: rows.split, ..report }
    }
}

fn class_of(window: HWND) -> String {
    let mut buffer = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

/// What an element on the way up from the tracked point is. Only one whose text, place and id are
/// known can hold the text.
fn kind_of(element: &IUIAutomationElement) -> StepKind {
    let kind = unsafe { element.CachedControlType() }.unwrap_or_default();
    match () {
        _ if text_pattern(element).is_none() || runtime_id(element).is_none() => StepKind::Other,
        _ if cached_rect(element).is_none() => StepKind::Other,
        _ if kind == UIA_DocumentControlTypeId => StepKind::Document,
        _ if kind == UIA_EditControlTypeId => StepKind::Edit,
        _ => StepKind::Other,
    }
}

fn facts(element: &IUIAutomationElement) -> Facts {
    Facts {
        id: runtime_id(element),
        password: cached_password(element),
        rect: cached_rect(element),
        text: unsafe { element.CachedControlType() }.is_ok_and(|t| t == UIA_TextControlTypeId),
    }
}

fn text_pattern(element: &IUIAutomationElement) -> Option<IUIAutomationTextPattern> {
    unsafe { element.GetCachedPatternAs(UIA_TextPatternId) }.ok()
}

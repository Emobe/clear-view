//! Core events (ADR 0004 rules, fields from ADR 0008). Plain data in physical virtual-screen
//! pixels plus a timestamp; no OS handles or COM pointers. Delivered by fan-out through
//! [`EventHub`]: each consumer has its own receiver and never blocks a source.

use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use crate::ScreenRect;
use crate::focus::{Control, DialogNode, ReadOutcome, Role, Value, WindowInfo};
use crate::reading::ReadUnit;
use crate::typing::{CaretUnit, TypedKey};

/// Something the core saw happen. New kinds (element, text) are added as new variants.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
    /// The caret moved, appeared, or focus moved to a new caret. Sent only when the rectangle,
    /// source or application changes.
    CaretMoved { at: Instant, rect: ScreenRect, source: CaretSource, app: AppId },
    /// The focused element has no caret any more, or no source gives one.
    CaretLost { at: Instant, app: AppId },
    /// Focus moved to a new control, or the foreground window changed (ADR 0015). Sent only
    /// after the focus filter: never for our own process, never twice for the same thing.
    FocusChanged {
        at: Instant,
        app: AppId,
        window: WindowInfo,
        /// The foreground window changed since the last `FocusChanged`: a foreground WinEvent
        /// arrived, or a read saw a new foreground window (ADR 0018).
        window_changed: bool,
        /// The window did not change, and focus entered an inner dialog (a property page, a
        /// prompt inside the window) other than the last one (ADR 0018).
        dialog_changed: bool,
        /// `None`: neither source could read the focused control (Task Manager, a hung window).
        control: Option<Control>,
    },
    /// The answer to a "read the window" request (ADR 0019): the window's controls in tree order.
    /// Not a focus change; nothing but speech uses it.
    WindowRead {
        /// When the key was pressed, not when the read ended, so a silence pressed after the key
        /// drops the answer (ADR 0013).
        at: Instant,
        /// `None`: our own window, or one with no program name.
        app: Option<AppId>,
        /// The title, the inner dialog's name and the dialog's cached text.
        window: WindowInfo,
        /// Depth first: a container, then its children. Empty when `outcome` is `Unreadable`.
        nodes: Vec<DialogNode>,
        outcome: ReadOutcome,
    },
    /// A key typed into a control that passed the typing gate (ADR 0020). Never sent for a
    /// password field, a field that can't be told, an app on the no-echo list or our own windows.
    /// Its `Debug` and [`describe`](Self::describe) never show the character.
    KeyTyped {
        /// When the key was received, not when it passed the gate.
        at: Instant,
        app: AppId,
        key: TypedKey,
    },
    /// The text at the caret after a navigation key moved it (ADR 0021): the character, word or
    /// line the key's unit names, read from a control that said it is not a password field.
    /// Its `Debug` and [`describe`](Self::describe) never show the text.
    CaretText {
        /// When the navigation key was received, not when the read ended.
        at: Instant,
        app: AppId,
        unit: CaretUnit,
        /// As read, capped by the reader at `wording::CARET_LINE_MAX` plus one character.
        text: HiddenText,
    },
    /// What lies under the pointer after it rested (ADR 0022): the word or line of text there, or
    /// the element by name and role. Its `Debug` and [`describe`](Self::describe) never show the
    /// text or the name.
    PointerText {
        /// When the rest was reached, not when the read ended.
        at: Instant,
        app: AppId,
        target: PointerTarget,
        /// Opaque: equal keys mean the same thing under the pointer, so speech can skip a repeat
        /// (`speech::PointerEcho`).
        key: u64,
    },
    /// One sentence of a document being read aloud (ADR 0028), from the reader thread. Its `Debug`
    /// and [`describe`](Self::describe) never show the text.
    ReadingText {
        /// When the key that started or resumed reading was pressed, so a later silence drops it.
        at: Instant,
        app: AppId,
        session: u32,
        /// Counts the session's sentences from 0.
        index: u32,
        text: HiddenText,
        /// No sentence follows this one.
        last: bool,
    },
    /// What became of a sentence, or of the unit of a step, which counts as sentence 0 of its
    /// session (ADR 0034). From the speech thread to the reader thread (ADR 0028).
    ReadingState { at: Instant, session: u32, state: ReadProgress },
    /// The reader thread ended or paused this session itself: a second press of the read key,
    /// another window, or a document that can't be read any more. The speech thread stops the
    /// session's sentences and nothing else, so an announcement that already replaced them goes on
    /// (roadmap 12.2c). On the same channel as [`ReadingText`](Self::ReadingText), so it never
    /// overtakes a sentence.
    ReadingStop { at: Instant, session: u32 },
    /// The unit a step key moved to (ADR 0029), from the reader thread. Its `Debug` and
    /// [`describe`](Self::describe) never show the text.
    ReadingStep {
        /// When the last of the step keys was pressed, so a later silence drops it.
        at: Instant,
        app: AppId,
        session: u32,
        unit: ReadUnit,
        /// As read; `wording::step_text` cleans and cuts it.
        text: HiddenText,
    },
    /// Where the word being spoken is on the screen, from the reader thread (ADR 0030). Its own
    /// event and not a `CaretMoved`, which would clear typing echo's word.
    ReadingWord {
        at: Instant,
        session: u32,
        /// `None`: no word is followed any more. Reading paused, stopped or ended, a step was
        /// spoken or cut off, following was switched off, or another window is in front.
        rect: Option<ScreenRect>,
    },
    /// Where the keyboard is on Clearview's own toolbar (ADR 0076), from the toolbar itself: no
    /// thread asks our window. Only while the toolbar is in front, and not for the mouse.
    ToolbarFocus {
        at: Instant,
        /// `None`: the toolbar is no longer in front.
        rect: Option<ScreenRect>,
    },
    /// The keyboard came to a control of Clearview's own toolbar, or that control changed (ADR
    /// 0077), from the toolbar itself. Only while speech is on and the toolbar is in front.
    ToolbarControl {
        at: Instant,
        /// The title of the toolbar's window.
        title: String,
        /// Not to be said, only remembered for "say again": a hotkey did it, or the toolbar asked
        /// speech for something else.
        quiet: bool,
        /// The toolbar came to the front, or was called there.
        arrived: bool,
        /// The names of the groups around the control that the last one was not in, the outermost
        /// first.
        entered: Vec<String>,
        control: Control,
        /// The same control as it was last said, when only it changed.
        before: Option<Control>,
    },
    /// Something reading has to say that is not text of the document (ADR 0028).
    ReadingNote { at: Instant, note: ReadNote },
}

/// Where a spoken word is in the text of its utterance, in UTF-16 units (ADR 0030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordSpan {
    pub start: u32,
    pub len: u32,
}

/// How far speech has got in a reading session (ADR 0028). The numbers are sentence indexes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadProgress {
    Started(u32),
    /// The voice reached this word of the sentence (ADR 0030).
    Word(u32, WordSpan),
    Finished(u32),
    /// Foreground speech, a silence or a new session ended it. Sent once per cut session or step.
    CutOff,
    /// Focus speech ended the session (ADR 0049), in place of [`CutOff`](Self::CutOff). Never sent
    /// for a step.
    CutOffByFocus,
}

/// What reading says about itself (ADR 0028). The words are `wording::reading_note`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadNote {
    /// No text to read at the focus, or 200 blank chunks in a row.
    Nothing,
    /// Our own window is in front.
    OwnWindow,
    /// The focused control is a password field, or can't be told from one.
    Password,
    /// The program did not answer in time.
    Hung,
    /// A part was not read because it may hold a password.
    Skipped,
    /// The end of the document was reached.
    End,
    /// A step found nothing before its place (ADR 0029).
    Top,
    /// A step found nothing after its place. Unlike [`End`](Self::End) it answers a key.
    StepEnd,
    /// A step came to a unit that may hold a password. Unlike [`Skipped`](Self::Skipped) it
    /// answers a key.
    StepSkipped,
}

/// Which text unit mouse echo reads (ADR 0022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerUnit {
    Word,
    Line,
}

impl PointerUnit {
    /// For logs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Word => "word",
            Self::Line => "line",
        }
    }
}

/// What a `PointerText` event says is under the pointer (ADR 0022).
#[derive(Clone, PartialEq)]
pub enum PointerTarget {
    /// Text from a control that said it is not a password field, capped by the reader.
    Text { unit: PointerUnit, text: HiddenText },
    /// No text there (or a password field, or one that can't be told): the element by name and
    /// role. Never a value. `password` is set unless `IsPassword` was read as false on the element
    /// ("can't tell" counts as a password, ADR 0023).
    Element { name: String, role: Role, password: bool },
}

impl PointerTarget {
    /// For logs: `word`, `line` or `element <role>`, never the text or the name.
    pub fn kind(&self) -> String {
        match self {
            Self::Text { unit, .. } => unit.name().to_string(),
            Self::Element { role, .. } => format!("element {role:?}"),
        }
    }
}

/// Never the text or the name.
impl std::fmt::Debug for PointerTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text { unit, .. } => f.debug_struct("Text").field("unit", unit).finish_non_exhaustive(),
            Self::Element { role, password, .. } => {
                f.debug_struct("Element").field("role", role).field("password", password).finish_non_exhaustive()
            }
        }
    }
}

/// Text read from another app, kept out of logs: its `Debug` shows only that there is text.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct HiddenText(pub String);

impl HiddenText {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Never the text.
impl std::fmt::Debug for HiddenText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HiddenText")
    }
}

impl CoreEvent {
    /// When it happened, for the speech queue's late-event rule (ADR 0013).
    pub fn at(&self) -> Instant {
        match self {
            Self::CaretMoved { at, .. }
            | Self::CaretLost { at, .. }
            | Self::FocusChanged { at, .. }
            | Self::WindowRead { at, .. }
            | Self::KeyTyped { at, .. }
            | Self::CaretText { at, .. }
            | Self::PointerText { at, .. }
            | Self::ReadingText { at, .. }
            | Self::ReadingState { at, .. }
            | Self::ReadingStop { at, .. }
            | Self::ReadingStep { at, .. }
            | Self::ReadingWord { at, .. }
            | Self::ToolbarFocus { at, .. }
            | Self::ToolbarControl { at, .. }
            | Self::ReadingNote { at, .. } => *at,
        }
    }

    /// One line for logs, for example `msaa (812, 64) 1240x32 in explorer.exe` or
    /// `lost in explorer.exe`. A focus event gives the role and source, never the name or the
    /// value.
    pub fn describe(&self) -> String {
        match self {
            Self::CaretMoved { rect, source, app, .. } => {
                format!("{} {rect} in {}", source.name(), app.exe)
            }
            Self::CaretLost { app, .. } => format!("lost in {}", app.exe),
            Self::FocusChanged { app, window_changed, dialog_changed, control, .. } => {
                let new_window = match (*window_changed, *dialog_changed) {
                    (true, _) => ", new window",
                    (false, true) => ", new dialog",
                    (false, false) => "",
                };
                match control {
                    Some(c) => {
                        let withheld = if c.value == Value::Withheld { " value withheld" } else { "" };
                        let place = c
                            .position
                            .map_or(String::new(), |p| format!(" item {} of {}", p.index, p.size));
                        format!(
                            "focus {:?} ({}){place}{withheld} in {}{new_window}",
                            c.role,
                            c.source.name(),
                            app.exe
                        )
                    }
                    None => format!("focus no control in {}{new_window}", app.exe),
                }
            }
            Self::WindowRead { app, nodes, outcome, .. } => format!(
                "window read {outcome:?}, {} nodes in {}",
                nodes.len(),
                app.as_ref().map_or("no program", |a| a.exe.as_str())
            ),
            Self::KeyTyped { app, key, .. } => format!("typed {} in {}", key.name(), app.exe),
            Self::CaretText { app, unit, .. } => format!("caret {} in {}", unit.name(), app.exe),
            Self::PointerText { app, target, .. } => format!("pointer {} in {}", target.kind(), app.exe),
            Self::ReadingText { app, session, index, last, .. } => format!(
                "reading session {session} sentence {index}{} in {}",
                if *last { " (last)" } else { "" },
                app.exe
            ),
            Self::ToolbarFocus { rect: Some(rect), .. } => format!("toolbar focus {rect}"),
            Self::ToolbarFocus { rect: None, .. } => "toolbar left".into(),
            Self::ToolbarControl { control, .. } => format!("toolbar control {:?}", control.role),
            Self::ReadingState { session, state, .. } => format!("reading session {session} {state:?}"),
            Self::ReadingStop { session, .. } => format!("reading session {session} stopped"),
            Self::ReadingStep { app, session, unit, .. } => {
                format!("reading session {session} step by {} in {}", unit.label().to_lowercase(), app.exe)
            }
            Self::ReadingWord { session, rect, .. } => match rect {
                Some(rect) => format!("reading session {session} word at {rect}"),
                None => format!("reading session {session} no word"),
            },
            Self::ReadingNote { note, .. } => format!("reading note {note:?}"),
        }
    }
}

/// Which API gave a caret position.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretSource {
    /// The MSAA caret object (`OBJID_CARET`).
    Msaa,
    /// UI Automation text patterns.
    Uia,
    /// `GetGUIThreadInfo`'s caret rectangle.
    Gui,
    /// Not a caret: the rectangle of a focused element that has a caret but no source gave its
    /// position.
    FocusRect,
}

impl CaretSource {
    /// Short name for logs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Msaa => "msaa",
            Self::Uia => "uia",
            Self::Gui => "gui",
            Self::FocusRect => "focus rect",
        }
    }
}

/// The foreground application: process id and executable file name (for example
/// "explorer.exe"). Read once per foreground change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppId {
    pub pid: u32,
    pub exe: String,
}

/// Called after an event is sent to a receiver made by [`EventHub::subscribe_with_wake`].
type Wake = Arc<dyn Fn() + Send + Sync>;

struct Subscriber {
    tx: Sender<CoreEvent>,
    wake: Option<Wake>,
}

/// Fan-out delivery of [`CoreEvent`]s. Each [`subscribe`](Self::subscribe) gets its own
/// unbounded receiver, so publishing never blocks on a slow consumer.
#[derive(Default)]
pub struct EventHub {
    senders: Mutex<Vec<Subscriber>>,
}

impl EventHub {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new receiver that gets every event published from now on.
    pub fn subscribe(&self) -> Receiver<CoreEvent> {
        let (tx, rx) = channel();
        self.senders.lock().push(Subscriber { tx, wake: None });
        rx
    }

    /// Like [`subscribe`](Self::subscribe), and `wake` is called on the publishing thread after
    /// each event has been sent to the receiver (ADR 0013). A subscriber that waits on something
    /// other than the channel (the speech thread waits on Win32 handles) uses it to wake up.
    /// `wake` must be cheap and must not block; the hub's lock is not held while it runs.
    pub fn subscribe_with_wake(
        &self,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Receiver<CoreEvent> {
        let (tx, rx) = channel();
        self.senders.lock().push(Subscriber { tx, wake: Some(Arc::new(wake)) });
        rx
    }

    /// Sends `event` to every live receiver and forgets receivers that were dropped.
    pub fn publish(&self, event: CoreEvent) {
        let mut wakes = Vec::new();
        self.senders.lock().retain(|sub| {
            let alive = sub.tx.send(event.clone()).is_ok();
            if alive && let Some(wake) = &sub.wake {
                wakes.push(wake.clone());
            }
            alive
        });
        for wake in wakes {
            wake();
        }
    }

    /// How many receivers are still subscribed, as of the last publish.
    pub fn subscribers(&self) -> usize {
        self.senders.lock().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> AppId {
        AppId { pid: 42, exe: "notepad.exe".into() }
    }

    fn moved(left: i32) -> CoreEvent {
        CoreEvent::CaretMoved {
            at: Instant::now(),
            rect: ScreenRect { left, top: 10, width: 2, height: 20 },
            source: CaretSource::Msaa,
            app: app(),
        }
    }

    #[test]
    fn at_is_the_time_each_kind_carries() {
        let at = Instant::now();
        assert_eq!(CoreEvent::CaretLost { at, app: app() }.at(), at);
        let e = CoreEvent::CaretMoved {
            at,
            rect: ScreenRect { left: 1, top: 2, width: 3, height: 4 },
            source: CaretSource::Gui,
            app: app(),
        };
        assert_eq!(e.at(), at);
        let e = CoreEvent::KeyTyped { at, app: app(), key: TypedKey::Enter };
        assert_eq!(e.at(), at);
        assert_eq!(e.describe(), "typed enter in notepad.exe");
    }

    #[test]
    fn caret_text_debug_and_describe_hide_the_text() {
        let at = Instant::now();
        let e = CoreEvent::CaretText {
            at,
            app: app(),
            unit: CaretUnit::Line,
            text: HiddenText("secret line".into()),
        };
        assert_eq!(e.at(), at);
        assert_eq!(e.describe(), "caret line in notepad.exe");
        assert!(!format!("{e:?}").contains("secret"));
        assert_eq!(HiddenText("x".into()).as_str(), "x");
    }

    #[test]
    fn pointer_text_debug_and_describe_hide_text_and_name() {
        let at = Instant::now();
        let text = CoreEvent::PointerText {
            at,
            app: app(),
            target: PointerTarget::Text { unit: PointerUnit::Word, text: HiddenText("secret".into()) },
            key: 7,
        };
        assert_eq!(text.at(), at);
        assert_eq!(text.describe(), "pointer word in notepad.exe");
        assert!(!format!("{text:?}").contains("secret"));

        let element = CoreEvent::PointerText {
            at,
            app: app(),
            target: PointerTarget::Element { name: "Private name".into(), role: Role::Button, password: false },
            key: 8,
        };
        assert_eq!(element.describe(), "pointer element Button in notepad.exe");
        let debug = format!("{element:?}");
        assert!(!debug.contains("Private"), "{debug}");
        assert!(debug.contains("Button"), "{debug}");
        assert_eq!(PointerUnit::Line.name(), "line");
    }

    #[test]
    fn password_element_debug_and_describe_hide_the_name() {
        let element = CoreEvent::PointerText {
            at: Instant::now(),
            app: app(),
            target: PointerTarget::Element { name: "Secret PIN".into(), role: Role::Edit, password: true },
            key: 9,
        };
        assert_eq!(element.describe(), "pointer element Edit in notepad.exe");
        let debug = format!("{element:?}");
        assert!(!debug.contains("Secret"), "{debug}");
        assert!(debug.contains("password: true"), "{debug}");
    }

    #[test]
    fn every_subscriber_gets_every_event() {
        let hub = EventHub::new();
        let a = hub.subscribe();
        let b = hub.subscribe();
        let e = moved(1);
        hub.publish(e.clone());
        assert_eq!(a.try_recv().unwrap(), e);
        assert_eq!(b.try_recv().unwrap(), e);
        assert!(a.try_recv().is_err());
    }

    #[test]
    fn events_arrive_in_order() {
        let hub = EventHub::new();
        let rx = hub.subscribe();
        let events: Vec<_> = (0..5).map(moved).collect();
        for e in &events {
            hub.publish(e.clone());
        }
        let got: Vec<_> = rx.try_iter().collect();
        assert_eq!(got, events);
    }

    #[test]
    fn dropped_receivers_are_forgotten_and_others_still_get_events() {
        let hub = EventHub::new();
        let kept = hub.subscribe();
        drop(hub.subscribe());
        assert_eq!(hub.subscribers(), 2);
        hub.publish(moved(1));
        assert_eq!(hub.subscribers(), 1);
        assert!(kept.try_recv().is_ok());
    }

    #[test]
    fn publish_with_no_subscribers_does_nothing() {
        let hub = EventHub::new();
        hub.publish(CoreEvent::CaretLost { at: Instant::now(), app: app() });
        assert_eq!(hub.subscribers(), 0);
    }

    #[test]
    fn a_late_subscriber_gets_only_later_events() {
        let hub = EventHub::new();
        hub.publish(moved(1));
        let rx = hub.subscribe();
        assert!(rx.try_recv().is_err());
        let later = moved(2);
        hub.publish(later.clone());
        assert_eq!(rx.try_recv().unwrap(), later);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn publishing_never_blocks_on_an_unread_receiver() {
        let hub = EventHub::new();
        let _unread = hub.subscribe();
        for i in 0..10_000 {
            hub.publish(moved(i));
        }
        assert_eq!(hub.subscribers(), 1);
    }

    #[test]
    fn a_wake_is_called_once_per_event_after_the_event_is_queued() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let hub = EventHub::new();
        let woken = Arc::new(AtomicUsize::new(0));
        let queued_at_wake = Arc::new(Mutex::new(Vec::new()));
        let slot: Arc<Mutex<Option<Receiver<CoreEvent>>>> = Arc::new(Mutex::new(None));
        let rx = {
            let (woken, seen, slot) = (woken.clone(), queued_at_wake.clone(), slot.clone());
            hub.subscribe_with_wake(move || {
                woken.fetch_add(1, Ordering::SeqCst);
                if let Some(rx) = slot.lock().as_ref() {
                    seen.lock().push(rx.try_recv().is_ok());
                }
            })
        };
        *slot.lock() = Some(rx);
        hub.publish(moved(1));
        hub.publish(moved(2));
        assert_eq!(woken.load(Ordering::SeqCst), 2);
        assert_eq!(*queued_at_wake.lock(), vec![true, true]);
    }

    #[test]
    fn plain_subscribers_and_wake_subscribers_both_get_events() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let hub = EventHub::new();
        let woken = Arc::new(AtomicUsize::new(0));
        let plain = hub.subscribe();
        let counter = woken.clone();
        let waking = hub.subscribe_with_wake(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let e = moved(3);
        hub.publish(e.clone());
        assert_eq!(plain.try_recv().unwrap(), e);
        assert_eq!(waking.try_recv().unwrap(), e);
        assert_eq!(woken.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_dropped_wake_receiver_is_forgotten_and_not_woken() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let hub = EventHub::new();
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = woken.clone();
        drop(hub.subscribe_with_wake(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        hub.publish(moved(1));
        assert_eq!(hub.subscribers(), 0);
        assert_eq!(woken.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_wake_may_subscribe_without_deadlocking_the_hub() {
        let hub = Arc::new(EventHub::new());
        let inner = hub.clone();
        let _rx = hub.subscribe_with_wake(move || {
            drop(inner.subscribe());
        });
        hub.publish(moved(1));
        assert!(hub.subscribers() >= 1);
    }

    #[test]
    fn describe_names_source_rect_and_app() {
        assert_eq!(moved(5).describe(), "msaa (5, 10) 2x20 in notepad.exe");
        let lost = CoreEvent::CaretLost { at: Instant::now(), app: app() };
        assert_eq!(lost.describe(), "lost in notepad.exe");
    }

    #[test]
    fn a_window_read_has_the_press_time_and_a_description_without_names() {
        use crate::focus::{DialogNode, ReadOutcome, Role, WindowInfo};
        let at = Instant::now();
        let e = CoreEvent::WindowRead {
            at,
            app: Some(app()),
            window: WindowInfo::new("Secret title"),
            nodes: vec![DialogNode::new("Secret", Role::Button, 0)],
            outcome: ReadOutcome::Cut,
        };
        assert_eq!(e.at(), at);
        assert_eq!(e.describe(), "window read Cut, 1 nodes in notepad.exe");
        let none = CoreEvent::WindowRead {
            at,
            app: None,
            window: WindowInfo::new(""),
            nodes: Vec::new(),
            outcome: ReadOutcome::Unreadable,
        };
        assert_eq!(none.describe(), "window read Unreadable, 0 nodes in no program");
    }

    #[test]
    fn describe_gives_a_focused_items_place_but_not_its_name() {
        use crate::focus::{Control, FocusSource, Position, Role, WindowInfo};
        let mut c = Control::new("Secret name", Role::ListItem, FocusSource::Uia);
        c.position = Position::from_raw(3, 7);
        let e = CoreEvent::FocusChanged {
            at: Instant::now(),
            app: app(),
            window: WindowInfo::new("Title"),
            window_changed: false,
            dialog_changed: false,
            control: Some(c),
        };
        assert_eq!(e.describe(), "focus ListItem (uia) item 3 of 7 in notepad.exe");
    }

    #[test]
    fn reading_events_never_show_text() {
        let at = Instant::now();
        let text = CoreEvent::ReadingText {
            at,
            app: app(),
            session: 4,
            index: 2,
            text: HiddenText("Secret sentence.".into()),
            last: true,
        };
        assert_eq!(text.at(), at);
        assert_eq!(text.describe(), "reading session 4 sentence 2 (last) in notepad.exe");
        assert!(!format!("{text:?}").contains("Secret"), "{text:?}");

        let state = CoreEvent::ReadingState { at, session: 4, state: ReadProgress::Started(2) };
        assert_eq!(state.at(), at);
        assert_eq!(state.describe(), "reading session 4 Started(2)");

        let stop = CoreEvent::ReadingStop { at, session: 4 };
        assert_eq!(stop.at(), at);
        assert_eq!(stop.describe(), "reading session 4 stopped");

        let note = CoreEvent::ReadingNote { at, note: ReadNote::Skipped };
        assert_eq!(note.at(), at);
        assert_eq!(note.describe(), "reading note Skipped");

        let rect = Some(ScreenRect { left: 5, top: 10, width: 40, height: 20 });
        let word = CoreEvent::ReadingWord { at, session: 4, rect };
        assert_eq!(word.at(), at);
        assert_eq!(word.describe(), "reading session 4 word at (5, 10) 40x20");
        let none = CoreEvent::ReadingWord { at, session: 4, rect: None };
        assert_eq!(none.describe(), "reading session 4 no word");
    }

    #[test]
    fn reading_step_hides_its_text() {
        let at = Instant::now();
        let step = CoreEvent::ReadingStep {
            at,
            app: app(),
            session: 5,
            unit: ReadUnit::Word,
            text: HiddenText("Secret".into()),
        };
        assert_eq!(step.at(), at);
        assert_eq!(step.describe(), "reading session 5 step by word in notepad.exe");
        assert!(!format!("{step:?}").contains("Secret"), "{step:?}");
    }
}

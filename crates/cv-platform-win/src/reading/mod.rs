//! The reader thread (ADR 0028, roadmap 12.2c): reads the focused document aloud. It reads the
//! text a chunk at a time and publishes it a sentence at a time as `CoreEvent::ReadingText`; the
//! speech thread speaks it and answers with `CoreEvent::ReadingState`.
//!
//! - MTA COM first; it owns no window, hooks nothing and adds no UI Automation event handlers. It
//!   has its own `CUIAutomation8` with the caret thread's 500 ms timeouts, so a hung document
//!   delays only reading. No COM object leaves the thread.
//! - It sleeps (`thread::park`) until a command or a core event wakes it, and makes no UI
//!   Automation call unless the read key was pressed. What happens when is cv-core's
//!   `reading::Session`; the calls are in read.rs, the other rules in map.rs.
//! - Commands go before core events that arrived with them, and one chunk is read per pass, so a
//!   silence is seen between two chunks.
//! - The foreground window is compared before every chunk; another one pauses reading. A timeout or
//!   any other failed call ends it.
//! - `CV_READ_LOG=1` gives `[read]` lines: session, sentence, character count, guard and ms. Never
//!   text.
//! - The step keys (ADR 0029) pause reading, move by the saved unit and speak the unit there as
//!   `CoreEvent::ReadingStep`. All that wait when the thread wakes are done as one.
//! - While the magnifier is on and the view follows the word or marks it, it looks up where the word being spoken
//!   is on the screen and publishes it as `CoreEvent::ReadingWord` (ADR 0030): after the next
//!   sentence went to speech, before the next chunk is read. A word out of view scrolls the document,
//!   once a sentence (ADR 0032). `rect: None` follows the last rectangle when reading pauses or ends,
//!   before any UI Automation call. The unit of a step is followed in the same way while it is
//!   spoken, although the session is paused then (ADR 0034).
//! - A browser page that is not there yet is looked for again every 100 ms, for at most 2 s after
//!   the key press (ADR 0035). `thread::park_timeout` waits for the next try, so every command is
//!   still handled at once.
//! - Focus speech that cuts reading off within 2 s of the key, with no key in between, is followed
//!   by reading going on by itself, once, when the focus still leads to the same document as it was
//!   (ADR 0049). Otherwise it stays paused, and nothing is said.
//! - It changes nothing system-wide, and never moves the app's caret.

mod map;
mod page;
mod read;

use std::{
    collections::VecDeque,
    fmt,
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle, Thread},
    time::{Duration, Instant},
};

use cv_core::{
    AppId, CoreEvent, EventHub, HiddenText, ReadNote, ReadProgress, ReadUnit, ScreenRect, SharedState, WordSpan,
    reading::{Place, Press, ReadStep, Sentence, Session, Step, Unchanged, clean, first_word, step_lead, waiting_moves},
};
use windows::Win32::{
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        Threading::GetCurrentProcessId,
    },
    UI::{Accessibility::IUIAutomationTextRange, WindowsAndMessaging::GetForegroundWindow},
};

use crate::{
    caret::{Foreground, create_uia, exe_name, foreground},
    focus::dialog::window_class,
    hover::read::Failed,
};
use map::{
    Cancel, NotReady, NotResumed, Order, READ_RETRY_EVERY, StepSaid, Voice, WaitLog, WaitStep, Walked, Went, WordBy,
};
use read::{Found, Holder, Position, Reader, Trace};

/// How long `shutdown` waits for the thread. A call blocked in a hung app can take up to about
/// twice the UI Automation timeout; after this the thread is left to end with the process.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

/// A `[read]` line when `CV_READ_LOG=1`. Only counts, names of steps and programs go in.
fn log(line: impl FnOnce() -> String) {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var("CV_READ_LOG").is_ok_and(|v| v == "1")) {
        eprintln!("{}", line());
    }
}

/// What a key asks of the reader thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderCommand {
    /// `Action::ReadToggle`: start, pause or resume.
    Toggle,
    /// `Action::ReadNext` or `ReadPrevious`: speak the unit after or before.
    Step(ReadStep),
    /// Speech is being silenced. Send it before the speech thread is told (ADR 0028), so a press
    /// of the read key can tell its own Ctrl from a silence before it.
    Silence,
}

enum Message {
    Command(ReaderCommand, Instant),
    /// The speech settings changed.
    Wake,
    Shutdown,
}

/// Sends commands to the reader thread. Cheap to clone; no call blocks, and after the thread has
/// ended they do nothing.
#[derive(Clone)]
pub struct ReaderWaker {
    tx: Sender<Message>,
    thread: Thread,
}

impl ReaderWaker {
    /// `at` is when the key was pressed; a silence after it drops what the press made.
    pub fn command(&self, command: ReaderCommand, at: Instant) {
        self.send(Message::Command(command, at));
    }

    /// Speech, following the word or its highlight was turned on or off: speech off ends reading.
    pub fn wake(&self) {
        self.send(Message::Wake);
    }

    fn send(&self, message: Message) {
        if self.tx.send(message).is_ok() {
            self.thread.unpark();
        }
    }
}

/// Handle to the reader thread started by [`spawn_reader`].
pub struct ReaderHandle {
    thread: JoinHandle<()>,
    waker: ReaderWaker,
}

impl ReaderHandle {
    pub fn waker(&self) -> ReaderWaker {
        self.waker.clone()
    }

    /// Asks the thread to exit, then waits up to `SHUTDOWN_WAIT` for it.
    pub fn shutdown(self) {
        self.waker.send(Message::Shutdown);
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while !self.thread.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if self.thread.is_finished() {
            let _ = self.thread.join();
        } else {
            eprintln!("[read] thread did not stop in time; it ends with the process");
        }
    }
}

/// Starts the reader thread. A command sent before it is ready waits for it.
pub fn spawn_reader(hub: Arc<EventHub>, state: SharedState) -> ReaderHandle {
    let (tx, commands) = mpsc::channel();
    let thread = thread::spawn(move || run(hub, state, commands));
    let waker = ReaderWaker { tx, thread: thread.thread().clone() };
    ReaderHandle { thread, waker }
}

fn run(hub: Arc<EventHub>, state: SharedState, commands: Receiver<Message>) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    if let Err(e) = &com {
        eprintln!("[read] CoInitializeEx failed: {e}; uia may not answer");
    }
    let reader = create_uia("read", "documents are not read").and_then(|uia| match Reader::new(uia) {
        Ok(reader) => Some(reader),
        Err(e) => {
            eprintln!("[read] cache request failed: {e}; documents are not read");
            None
        }
    });

    let me = thread::current();
    let events = hub.subscribe_with_wake(move || me.unpark());
    // Dropped, with every COM object in it, before CoUninitialize.
    ReaderThread {
        hub,
        state,
        reader,
        own_pid: unsafe { GetCurrentProcessId() },
        session: Session::new(),
        open: None,
        waiting: None,
        voice: Voice::default(),
        shown: false,
    }
    .run(&commands, &events);

    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

/// The document being read, or paused.
struct Open {
    /// When the key that started or resumed it was pressed.
    at: Instant,
    app: AppId,
    window: isize,
    holder: Holder,
    position: Position,
    /// The chunks that a sentence not yet finished may start in.
    chunks: VecDeque<Kept>,
    /// The chunk the last sentence handed out starts in.
    last_said: Option<u32>,
    /// The sentence being spoken and the one handed out after it, to look up their words. After a
    /// step, its unit.
    spoken: VecDeque<Spoken>,
    /// The app's caret when reading paused. `None`: not paused, or it could not be read.
    paused_caret: Option<Option<IUIAutomationTextRange>>,
    /// A step made this place, so reading goes on from the start of the sentence holding it.
    stepped: bool,
    /// It has gone on by itself after a focus announcement since the key at `at` (ADR 0049).
    resumed_after_focus: bool,
}

/// A chunk's place in the document, to resume from. No `Debug`: it holds text.
struct Kept {
    number: u32,
    start: IUIAutomationTextRange,
    text: String,
}

/// A sentence or the unit of a step handed to speech. No `Debug`: it holds text.
struct Spoken {
    index: u32,
    what: What,
    /// As the document has it, [`clean`].
    text: String,
    trail: Trail,
}

enum What {
    Sentence(Place),
    /// The unit of a step (ADR 0034). `lead`: how far into `text` the spoken text starts.
    Unit { unit: ReadUnit, lead: u32 },
}

/// Where a sentence is in the document (ADR 0030).
enum Trail {
    /// Not looked for yet.
    New,
    At(Trace),
    /// Not found, or a call timed out: none of its words are looked up any more.
    Lost,
}

impl Open {
    fn new(at: Instant, front: &Front, holder: Holder, start: IUIAutomationTextRange) -> Self {
        let app = AppId { pid: holder.pid, exe: exe_name(holder.pid) };
        Self {
            at,
            app,
            window: front.window,
            holder,
            position: Position::new(start),
            chunks: VecDeque::new(),
            last_said: None,
            spoken: VecDeque::new(),
            paused_caret: None,
            stepped: false,
            resumed_after_focus: false,
        }
    }

    /// Paused at the unit a step came to, which starts at `start`.
    fn stepped(at: Instant, front: &Front, holder: Holder, start: IUIAutomationTextRange, place: Place) -> Self {
        let caret = read::caret(&holder).ok();
        let mut open = Self::new(at, front, holder, start.clone());
        open.chunks.push_back(Kept { number: place.chunk, start, text: String::new() });
        open.paused_caret = caret;
        open.stepped = true;
        open
    }

    /// What is as it was when reading paused.
    fn unchanged(&self, front: &Front, holder: &Holder) -> Unchanged {
        Unchanged {
            window: front.window == self.window,
            element: holder.same(&self.holder),
            caret: caret_unmoved(self, holder),
        }
    }

    /// Forgets the chunks before the one the sentence speaking now starts in: the last sentence
    /// handed out before this one.
    fn said(&mut self, place: Place) {
        if let Some(speaking) = self.last_said.replace(place.chunk)
            && let Some(i) = self.chunks.iter().position(|c| c.number == speaking)
        {
            self.chunks.drain(..i);
        }
    }

    /// Where the word heard is on the screen, with one scroll for the sentence when it is out of
    /// view. `None` when that can't be told: the view stays where it is.
    fn look_up(&mut self, reader: &Reader, session: u32, heard: map::Heard) -> Option<ScreenRect> {
        let began = Instant::now();
        let index = heard.index;
        let Self { holder, chunks, spoken, .. } = self;
        let spoken = spoken.iter_mut().find(|s| s.index == index)?;
        let (lead, step) = match spoken.what {
            What::Sentence(_) => (0, None),
            What::Unit { unit, lead } => (lead, Some(unit)),
        };
        let span = match heard.span {
            Some(span) => WordSpan { start: span.start + lead, ..span },
            None => first_word(&spoken.text)?,
        };
        let said = |by, rect| log(|| map::word_line(session, index, span, by, rect, began.elapsed()));

        // The unit of a step is where it was read; only a sentence has to be found again.
        if let (Trail::New, What::Sentence(place)) = (&spoken.trail, &spoken.what) {
            let place = *place;
            spoken.trail = Trail::Lost;
            let chunk = chunks.iter().find(|c| c.number == place.chunk)?;
            let before = map::utf16_head(&chunk.text, place.offset);
            match reader.trace(holder, &chunk.start, before, &spoken.text) {
                Ok(Some(trace)) => spoken.trail = Trail::At(trace),
                Ok(None) => said(WordBy::NoSentence, None),
                Err(Failed { hung }) => said(WordBy::Call(Went::failed(hung)), None),
            }
        }
        let Trail::At(trace) = &mut spoken.trail else { return None };

        // The text of a Word step is not looked at again: all of the unit is the word.
        let word = if step == Some(ReadUnit::Word) {
            Ok((WordBy::Unit, Some(trace.whole())))
        } else {
            reader.word(holder, trace, &spoken.text, span)
        };
        let found = word.and_then(|(by, word)| {
            let rect = word.as_ref().map(read::word_rect).transpose()?.flatten();
            Ok((by, word, rect))
        });
        let (by, word, rect) = match found {
            Ok(found) => found,
            Err(Failed { hung }) => {
                said(WordBy::Call(Went::failed(hung)), None);
                // A step gives up at any failure (ADR 0034), a sentence only when the app hangs.
                if hung || step.is_some() {
                    spoken.trail = Trail::Lost;
                }
                return None;
            }
        };
        said(by, rect);
        let word = word?;
        let sentence = if step.is_some() { map::scrolls_for(&spoken.text, span.start) } else { 0 };
        if !map::may_scroll(rect.is_some(), trace.scrolled == Some(sentence)) {
            return rect;
        }

        // Whatever happens next, this sentence scrolls no more.
        trace.scrolled = Some(sentence);
        let scrolling = Instant::now();
        let (by, done) = reader.scroll_to(holder, &word);
        let rect = done.and_then(|()| read::word_rect(&word));
        let went = rect.as_ref().map_or_else(|failed| Went::failed(failed.hung), |_| Went::Ok);
        if went == Went::TimedOut {
            spoken.trail = Trail::Lost;
        }
        let rect = rect.ok().flatten();
        log(|| map::scroll_line(session, index, by, went, rect, scrolling.elapsed()));
        rect
    }
}

/// The foreground window with a document in it.
struct Front {
    window: isize,
}

/// Why there is no document to read.
enum Missed {
    /// Say this.
    Say(ReadNote),
    /// The page in this window is not there yet.
    NotReady(Front, NotReady),
}

impl From<ReadNote> for Missed {
    fn from(note: ReadNote) -> Self {
        Self::Say(note)
    }
}

/// A key press that waits for a browser's page (ADR 0035). Nothing of the document is kept: each
/// try starts from the focused element again.
struct Waiting {
    want: Want,
    /// When the key was pressed.
    at: Instant,
    window: isize,
    /// When the next try is due.
    next: Instant,
    tries: u32,
}

/// What to do when the page is there.
enum Want {
    Read,
    Steps(Vec<ReadStep>),
}

fn foreground_window() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

struct ReaderThread {
    hub: Arc<EventHub>,
    state: SharedState,
    /// `None`: no UI Automation, so there is nothing to read.
    reader: Option<Reader>,
    own_pid: u32,
    session: Session,
    open: Option<Open>,
    /// While set, the session is idle and nothing is open.
    waiting: Option<Waiting>,
    /// The word to look up next.
    voice: Voice,
    /// The last `ReadingWord` published had a rectangle, so one without must follow.
    shown: bool,
}

impl ReaderThread {
    fn run(&mut self, commands: &Receiver<Message>, events: &Receiver<CoreEvent>) {
        loop {
            // Taken before the commands and handled after them. A silence is sent here before
            // speech is told, so a `CutOff` it caused never arrives without it.
            let events: Vec<CoreEvent> = events.try_iter().collect();
            let mut waiting = Vec::new();
            for message in commands.try_iter() {
                match message {
                    Message::Shutdown => return,
                    Message::Wake => {}
                    Message::Command(command, at) => waiting.push((command, at)),
                }
            }
            for order in map::orders(waiting) {
                self.order(order);
            }
            if self.waiting.is_some() && !self.speech_on() {
                self.cancel_wait(Cancel::SpeechOff);
            }
            if self.open.is_some() && !self.speech_on() {
                log(|| "[read] speech is off: ended".into());
                self.session.stop();
                self.voice.end_step();
                self.open = None;
            }
            for event in events {
                if let CoreEvent::ReadingState { session, state, .. } = event {
                    let was_reading = self.session.is_reading() && session == self.session.id();
                    self.pausing(|s| s.progress(session, state));
                    self.voice.heard(self.session.id(), session, state);
                    if state == ReadProgress::CutOffByFocus && session == self.session.id() {
                        self.after_focus(was_reading);
                    }
                }
            }
            if !self.is_spoken() || !self.follows() {
                self.clear_word();
            }
            let step = self.session.step();
            // The voice comes first, then the view, then the text ahead.
            if matches!(step, Step::NeedChunk | Step::Wait) && self.follow() {
                continue;
            }
            match step {
                Step::Say(sentence) => self.say(sentence),
                Step::Note(note) => {
                    // Taken as the session gives it: the press it belongs to is still open.
                    let at = self.open.as_ref().map_or_else(Instant::now, |o| o.at);
                    if !self.session.is_reading() {
                        self.open = None;
                    }
                    self.note(at, note);
                }
                Step::NeedChunk => self.read_chunk(),
                Step::Wait => self.wait(),
            }
        }
    }

    /// Nothing to do until something wakes the thread, or the next try for a page is due. An unpark
    /// since the queues were read makes both parks return at once.
    fn wait(&mut self) {
        let Some(waiting) = &self.waiting else { return thread::park() };
        match map::wait_step(Instant::now(), waiting.at, waiting.next) {
            WaitStep::Sleep(time) => thread::park_timeout(time),
            WaitStep::Try => self.try_again(),
            // The window may have changed since the last try.
            WaitStep::GiveUp if foreground_window() != waiting.window => self.cancel_wait(Cancel::Window),
            WaitStep::GiveUp => {
                let (at, tries) = (waiting.at, waiting.tries);
                self.waiting = None;
                log(|| map::wait_line(WaitLog::GaveUp { tries, took: at.elapsed() }));
                self.note(at, ReadNote::Nothing);
            }
        }
    }

    /// Looks for the page once more, and does what the key asked for when it is there.
    fn try_again(&mut self) {
        let Some(mut waiting) = self.waiting.take() else { return };
        let began = Instant::now();
        let Some(front) = foreground().filter(|front| front.hwnd.0 as isize == waiting.window) else {
            return log(|| map::wait_line(WaitLog::Cancelled(Cancel::Window)));
        };
        waiting.tries += 1;
        let at = waiting.at;
        let found = self.find_in(&front);
        // The search starts from the system's focused element, so another window that came to the
        // front meanwhile may have answered it. Nothing of that answer is said or started (B-022).
        if !map::answer_stands(waiting.window, foreground_window()) {
            return log(|| map::wait_line(WaitLog::Cancelled(Cancel::Window)));
        }
        match found {
            Ok(found) => {
                log(|| map::wait_line(WaitLog::Ready { tries: waiting.tries, took: at.elapsed() }));
                match waiting.want {
                    Want::Read => self.start_in(at, began, found.0, found.1),
                    Want::Steps(steps) => self.step_in(&steps, at, began, found, None),
                }
            }
            Err(Missed::NotReady(..)) => {
                waiting.next = Instant::now() + READ_RETRY_EVERY;
                self.waiting = Some(waiting);
            }
            Err(Missed::Say(note)) => self.note(at, note),
        }
    }

    /// Says why nothing is read, or waits for the page. The caller has let go of the old document.
    fn missed(&mut self, missed: Missed, at: Instant, want: Want) {
        match missed {
            Missed::Say(note) => self.note(at, note),
            Missed::NotReady(front, why) => {
                log(|| map::wait_line(WaitLog::Began(why)));
                self.session.stop();
                let next = Instant::now() + READ_RETRY_EVERY;
                self.waiting = Some(Waiting { want, at, window: front.window, next, tries: 1 });
            }
        }
    }

    /// Nothing is said: the user did something else.
    fn cancel_wait(&mut self, why: Cancel) {
        if self.waiting.take().is_some() {
            log(|| map::wait_line(WaitLog::Cancelled(why)));
        }
    }

    fn speech_on(&self) -> bool {
        self.state.read().tts_enabled
    }

    /// Whether the words being spoken are looked up and scrolled to.
    fn follows(&self) -> bool {
        self.state.read().spoken_word_wanted()
    }

    /// Whether something of the document is being spoken: reading goes on, or a step is not done.
    fn is_spoken(&self) -> bool {
        self.session.is_reading() || self.voice.is_step()
    }

    fn order(&mut self, order: Order) {
        // Every key ends the step being spoken. Said before any UI Automation call (ADR 0033).
        if self.voice.end_step() {
            self.clear_word();
        }
        self.cancel_wait(if order == Order::Silence { Cancel::Silence } else { Cancel::Key });
        match order {
            Order::Silence => self.pausing(Session::silence),
            Order::Toggle(_) | Order::Steps(..) if !self.speech_on() => {}
            Order::Steps(steps, at) => self.steps(&steps, at),
            Order::Toggle(at) => {
                let press = self.pausing(Session::press);
                log(|| format!("[read] key: {}", press_name(press)));
                match press {
                    Press::Start => self.start(at),
                    Press::Pause => self.stop_voice(),
                    Press::Stay => {}
                    Press::Resume(place) => self.resume(at, place),
                }
            }
        }
    }

    /// Runs `change`, and remembers the app's caret when it paused reading.
    fn pausing<T>(&mut self, change: impl FnOnce(&mut Session) -> T) -> T {
        let was_reading = self.session.is_reading();
        let result = change(&mut self.session);
        if was_reading && !self.session.is_reading() {
            // Before the caret is asked for: a caret event held meanwhile must still be fresh
            // (ADR 0033).
            self.clear_word();
        }
        if was_reading
            && !self.session.is_reading()
            && let Some(open) = &mut self.open
        {
            open.paused_caret = read::caret(&open.holder).ok();
            log(|| format!("[read] session {} paused", self.session.id()));
        }
        result
    }

    /// Reading stopped with no silence: the speech thread drops what it still has of the session.
    fn stop_voice(&self) {
        self.hub.publish(CoreEvent::ReadingStop { at: Instant::now(), session: self.session.id() });
    }

    /// No word is followed any more. Said once after the last rectangle.
    fn clear_word(&mut self) {
        if std::mem::take(&mut self.shown) {
            self.publish_word(None);
        }
    }

    fn publish_word(&self, rect: Option<ScreenRect>) {
        self.hub.publish(CoreEvent::ReadingWord { at: Instant::now(), session: self.session.id(), rect });
    }

    /// Looks up the word the voice reached last and publishes where it is (ADR 0030, 0032). False
    /// when no word was waiting.
    fn follow(&mut self) -> bool {
        let Some(heard) = self.voice.take() else { return false };
        if !self.is_spoken() || !self.follows() {
            return true;
        }
        let (Some(reader), Some(open)) = (&self.reader, &mut self.open) else { return true };
        // Nothing is looked up or scrolled behind another window, and the caret there is followed.
        if foreground_window() != open.window {
            self.clear_word();
            return true;
        }
        let session = self.session.id();
        if let Some(rect) = open.look_up(reader, session, heard) {
            self.shown = true;
            self.publish_word(Some(rect));
        }
        true
    }

    fn note(&self, at: Instant, note: ReadNote) {
        log(|| format!("[read] note {note:?}"));
        self.hub.publish(CoreEvent::ReadingNote { at, note });
    }

    /// Finds the focused document, or why there is none.
    fn find(&self) -> Result<(Front, Holder), Missed> {
        self.find_in(&foreground().ok_or(ReadNote::Nothing)?)
    }

    fn find_in(&self, front: &Foreground) -> Result<(Front, Holder), Missed> {
        // Before any UI Automation call: our own window is never asked.
        if front.pid == self.own_pid {
            return Err(ReadNote::OwnWindow.into());
        }
        let reader = self.reader.as_ref().ok_or(ReadNote::Nothing)?;
        let class = window_class(front.hwnd);
        let front = Front { window: front.hwnd.0 as isize };
        match reader.find(&class) {
            Ok(Found::Holder(holder)) if holder.pid == self.own_pid => Err(ReadNote::OwnWindow.into()),
            Ok(Found::Holder(holder)) => Ok((front, holder)),
            Ok(Found::Nothing) => Err(ReadNote::Nothing.into()),
            Ok(Found::Password) => Err(ReadNote::Password.into()),
            Ok(Found::NotReady(why)) => Err(Missed::NotReady(front, why)),
            Err(failed) => Err(failed_note(failed).into()),
        }
    }

    fn start(&mut self, at: Instant) {
        let began = Instant::now();
        self.open = None;
        match self.find() {
            Ok((front, holder)) => self.start_in(at, began, front, holder),
            Err(missed) => self.missed(missed, at, Want::Read),
        }
    }

    fn start_in(&mut self, at: Instant, began: Instant, front: Front, holder: Holder) {
        let Some(reader) = &self.reader else { return };
        match reader.start(&holder, front.window) {
            Ok((from, start)) => {
                let session = self.session.open();
                let open = Open::new(at, &front, holder, start);
                log(|| {
                    let ms = began.elapsed().as_millis();
                    format!("[read] session {session} starts at {from:?} in {}, {ms} ms", open.app.exe)
                });
                self.open = Some(open);
            }
            Err(failed) => self.note(at, failed_note(failed)),
        }
    }

    /// Goes on at the sentence that was speaking when everything is as it was, else starts afresh.
    fn resume(&mut self, at: Instant, place: Place) {
        let began = Instant::now();
        let found = self.find();
        let old = self.open.take();
        let unchanged = match (&old, &found) {
            (Some(old), Ok((front, holder))) => old.unchanged(front, holder),
            _ => Unchanged { window: false, element: false, caret: false },
        };
        // The old document is asked for nothing when it is not the one in front.
        let as_it_was = unchanged.window && unchanged.element && unchanged.caret;
        let start = old
            .as_ref()
            .filter(|_| as_it_was)
            .zip(self.reader.as_ref())
            .and_then(|(old, reader)| {
                let start = resume_at(reader, old, place)?;
                if old.stepped { sentence_holding(reader, old, start) } else { Some(start) }
            });
        let (front, holder) = match found {
            Ok(found) => found,
            Err(missed) => {
                self.session.stop();
                return self.missed(missed, at, Want::Read);
            }
        };
        match start {
            Some(start) if self.session.resume(unchanged).is_some() => {
                self.open = Some(Open::new(at, &front, holder, start));
                log(|| format!("[read] session {} resumes, {} ms", self.session.id(), began.elapsed().as_millis()));
            }
            _ => {
                log(|| format!("[read] not as it was: {unchanged:?}"));
                self.session.stop();
                self.start_in(at, began, front, holder);
            }
        }
    }

    /// Focus speech cut the session off, which paused it. Reading goes on by itself when the
    /// announcement came just after the key and everything is as it was (ADR 0049); otherwise it
    /// stays paused. Nothing is said either way.
    fn after_focus(&mut self, was_reading: bool) {
        let Some(open) = &self.open else { return };
        let since_key = open.at.elapsed();
        let same_window = foreground_window() == open.window;
        let outcome =
            map::resumes_after_focus(was_reading, since_key, same_window, self.speech_on(), open.resumed_after_focus)
                .and_then(|()| self.resume_after_focus());
        log(|| map::resume_line(outcome, since_key));
    }

    /// Goes on at the sentence that was speaking, as the read key would, but only in the same
    /// document as it was. Unlike [`resume`](Self::resume) it never starts afresh, waits for a
    /// page or says a note: the old document is kept, paused.
    fn resume_after_focus(&mut self) -> Result<(), NotResumed> {
        let place = self.session.paused_place().ok_or(NotResumed::Changed)?;
        let (front, holder) = self.find().map_err(|_| NotResumed::NoDocument)?;
        let (Some(reader), Some(old)) = (&self.reader, &self.open) else { return Err(NotResumed::NoDocument) };
        let unchanged = old.unchanged(&front, &holder);
        if !(unchanged.window && unchanged.element && unchanged.caret) {
            return Err(NotResumed::Changed);
        }
        let start = resume_at(reader, old, place)
            .and_then(|start| if old.stepped { sentence_holding(reader, old, start) } else { Some(start) })
            .ok_or(NotResumed::Changed)?;
        let at = old.at;
        // Everything is as it was, so this opens the new session.
        self.session.resume(unchanged).ok_or(NotResumed::Changed)?;
        let mut open = Open::new(at, &front, holder, start);
        open.resumed_after_focus = true;
        self.open = Some(open);
        Ok(())
    }

    /// The step keys: moves by all of `steps` and speaks the unit it comes to. The first of them
    /// only opens when there is no place to step from.
    fn steps(&mut self, steps: &[ReadStep], at: Instant) {
        let began = Instant::now();
        let was_reading = self.session.is_reading();
        let place = self.pausing(Session::step_key);
        if was_reading {
            self.stop_voice();
        }
        let old = self.open.take();
        match self.find() {
            Ok(found) => self.step_in(steps, at, began, found, old.zip(place)),
            Err(missed) => {
                if matches!(missed, Missed::Say(_)) {
                    log(|| "[read] step failed: ended".into());
                }
                self.session.stop();
                self.missed(missed, at, Want::Steps(steps.to_vec()));
            }
        }
    }

    /// Does the steps in the document found. `old`: the document before, and the place in it.
    fn step_in(
        &mut self,
        steps: &[ReadStep],
        at: Instant,
        began: Instant,
        found: (Front, Holder),
        old: Option<(Open, Place)>,
    ) {
        match self.step_from(steps, at, began, found, old) {
            Ok(None) => {}
            Ok(Some(note)) => self.note(at, note),
            Err(note) => {
                log(|| "[read] step failed: ended".into());
                self.session.stop();
                self.open = None;
                self.note(at, note);
            }
        }
    }

    /// Sets the new place, and speaks the unit there or gives the note to say. `Err` when the
    /// document can't be read, which ends the session.
    fn step_from(
        &mut self,
        steps: &[ReadStep],
        at: Instant,
        began: Instant,
        (front, holder): (Front, Holder),
        old: Option<(Open, Place)>,
    ) -> Result<Option<ReadNote>, ReadNote> {
        let reader = self.reader.as_ref().ok_or(ReadNote::Nothing)?;
        // The old document is asked for nothing when it is not the one in front.
        let old = old.filter(|(old, _)| {
            let now = old.unchanged(&front, &holder);
            now.window && now.element && now.caret
        });
        let from = old.as_ref().and_then(|(old, place)| resume_at(reader, old, *place));
        let opening = from.is_none();
        let from = match from {
            Some(from) => from,
            None => reader.start(&holder, front.window).map_err(failed_note)?.1,
        };
        let unit = self.state.read().tts_read_unit;
        let moves = waiting_moves(steps, opening);
        let walked = reader.step(&holder, &from, unit, moves, opening).map_err(failed_note)?;

        let (reached, note, said) = match walked {
            Walked::Unit(reached) => match &reached.text {
                Some(text) => {
                    let characters = text.chars().count();
                    (Some(reached), None, StepSaid::Text(characters))
                }
                None => (Some(reached), Some(ReadNote::StepSkipped), StepSaid::Refused),
            },
            Walked::Edge { forward: true, reached } => (reached, Some(ReadNote::StepEnd), StepSaid::End),
            Walked::Edge { forward: false, reached } => (reached, Some(ReadNote::Top), StepSaid::Top),
            Walked::Blank(reached) => (Some(reached), Some(ReadNote::Nothing), StepSaid::Blank),
        };
        log(|| map::step_line(unit, moves, opening, said, began.elapsed()));
        let Some(reached) = reached else {
            // The place stays; without one there is nothing to go on from.
            self.open = old.filter(|_| !opening).map(|(old, _)| old);
            if self.open.is_none() {
                self.session.stop();
            }
            return Ok(note);
        };
        let start = reached.start().map_err(failed_note)?;
        let (session, place) = self.session.stepped();
        let trace = reached.trace(&start);
        let mut open = Open::stepped(at, &front, holder, start, place);
        let app = open.app.clone();
        let text = reached.text.filter(|_| note.is_none());
        if let Some(text) = &text {
            open.spoken.push_back(Spoken {
                index: 0,
                what: What::Unit { unit, lead: step_lead(text) as u32 },
                text: clean(text),
                trail: Trail::At(trace),
            });
            self.voice.begin_step();
        }
        self.open = Some(open);
        if let Some(text) = text {
            self.hub.publish(CoreEvent::ReadingStep { at, app, session, unit, text: HiddenText(text) });
        }
        Ok(note)
    }

    fn say(&mut self, sentence: Sentence) {
        let Sentence { session, index, text, last, place } = sentence;
        let Some(open) = &mut self.open else { return };
        open.said(place);
        log(|| map::sentence_line(session, index, text.as_str().chars().count(), last));
        open.spoken.push_back(Spoken {
            index,
            what: What::Sentence(place),
            text: text.as_str().to_string(),
            trail: Trail::New,
        });
        // The one before is being spoken now: this one was asked for when it started.
        while open.spoken.len() > 2 {
            open.spoken.pop_front();
        }
        let app = open.app.clone();
        self.hub.publish(CoreEvent::ReadingText { at: open.at, app, session, index, text, last });
    }

    fn read_chunk(&mut self) {
        let (Some(reader), Some(open)) = (&self.reader, &mut self.open) else {
            // A session is open only with both; end it rather than ask for the chunk for ever.
            return self.session.stop();
        };
        if foreground_window() != open.window {
            log(|| "[read] another window is in front".into());
            self.pausing(Session::pause);
            return self.stop_voice();
        }
        let began = Instant::now();
        match reader.chunk(&open.holder, &mut open.position) {
            Ok(Some(chunk)) => {
                let units = chunk.text.as_deref().map(map::utf16_len);
                log(|| map::chunk_line(self.session.id(), chunk.how, units, chunk.seen, began.elapsed()));
                let start = std::mem::replace(&mut open.position.at, chunk.next);
                match chunk.text {
                    Some(text) => {
                        let number = self.session.chunk(&text, chunk.end);
                        open.chunks.push_back(Kept { number, start, text });
                        if chunk.gap {
                            self.session.gap();
                        }
                    }
                    None => {
                        self.session.skipped();
                        if chunk.end == cv_core::reading::ChunkEnd::Document {
                            self.session.end();
                        }
                    }
                }
            }
            Ok(None) => self.session.end(),
            Err(Failed { hung }) => {
                log(|| format!("[read] session {} ended: a call {}", self.session.id(), Failure(hung)));
                let at = open.at;
                self.stop_voice();
                let skipped = self.session.fail();
                self.open = None;
                if let Some(note) = if hung { Some(ReadNote::Hung) } else { skipped } {
                    self.note(at, note);
                }
            }
        }
    }
}

/// How a failed call is named in the log.
struct Failure(bool);

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(if self.0 { "timed out" } else { "failed or did not advance" })
    }
}

/// What a press says when a call failed before reading began.
fn failed_note(failed: Failed) -> ReadNote {
    if failed.hung { ReadNote::Hung } else { ReadNote::Nothing }
}

fn press_name(press: Press) -> &'static str {
    match press {
        Press::Start => "start",
        Press::Pause => "pause",
        Press::Stay => "pause (its own Ctrl did it)",
        Press::Resume(_) => "resume",
    }
}

/// The caret is where it was at the pause, or there was none and still is none.
fn caret_unmoved(old: &Open, holder: &Holder) -> bool {
    match (&old.paused_caret, read::caret(holder).ok()) {
        (Some(Some(before)), Some(Some(now))) => read::same_place(before, &now),
        (Some(None), Some(None)) => true,
        _ => false,
    }
}

/// Where the sentence at `place` starts now, or its chunk when Characters and the text do not
/// match. `None` when the chunk is not kept or a call timed out.
fn resume_at(reader: &Reader, old: &Open, place: Place) -> Option<IUIAutomationTextRange> {
    let chunk = old.chunks.iter().find(|c| c.number == place.chunk)?;
    let before = map::utf16_head(&chunk.text, place.offset);
    match reader.forward(&old.holder, &chunk.start, before) {
        Ok(Some(start)) => Some(start),
        Ok(None) | Err(Failed { hung: false }) => Some(chunk.start.clone()),
        Err(Failed { hung: true }) => None,
    }
}

/// Where the sentence holding `start` begins, to read on after a step; `start` itself when that
/// can't be told. `None` when a call timed out.
fn sentence_holding(reader: &Reader, old: &Open, start: IUIAutomationTextRange) -> Option<IUIAutomationTextRange> {
    match reader.sentence_at(&old.holder, &start) {
        Ok(sentence) => Some(sentence),
        Err(Failed { hung: false }) => Some(start),
        Err(Failed { hung: true }) => None,
    }
}

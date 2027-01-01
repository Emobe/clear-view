//! The speech thread (roadmap 8.8b, ADR 0013). One thread owns the engines and talks to nothing
//! else but the core's `EventHub`, where it reports how far reading a document got (ADR 0028): no UI Automation, no MSAA, no pointer reads. What cuts off what is the pure
//! [`SpeechQueue`] in cv-core; this thread gives the engines one utterance at a time and reports
//! back what they finished.
//!
//! The thread is MTA with no window, so a plain `WaitForMultipleObjects` is enough. It waits on
//! the command event, the core-event event and the engines' own handles. That call returns only
//! the lowest signalled index, so every wake runs a whole pass over every source and never
//! trusts which handle fired.
//!
//! With speech off (`tts_enabled` false) no engine exists and no audio device is open. Requests
//! and core events are dropped. Engines are made when speech is first turned on and dropped when
//! it is turned off. `CV_TTS_LOG=1` prints a timestamped `[tts]` line for each step, to measure
//! the stop.

use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cv_core::voice::{
    SpeechState, SpeechStatus, VOICE_TRIES, VoiceId, VoiceInfo, VoiceOrder, voice_label, voice_order,
};
use cv_core::wording::step_text;
use cv_core::{
    CoreEvent, EventHub, FocusMemory, MouseEchoMode, PointerEcho, ReadCommand, ReadUnit, SharedState, SpeechOp, SpeechQueue,
    SpeechSettings, TypingEcho, TypingEchoMode, Utterance, Verbosity, utterances_for,
};
use windows::Win32::Foundation::WAIT_FAILED;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{INFINITE, WaitForMultipleObjects};

use crate::event::Event;
use crate::{Engines, SpeechBackend, display_language};

/// A OneCore synthesis that has not completed after this long is cancelled (ADR 0013).
const SYNTHESIS_TIMEOUT: Duration = Duration::from_secs(5);
/// How often to ask the engines what finished while something is speaking. Their handles wake
/// the thread too; this is the backstop `SpeechBackend::take_finished` asks for.
const PLAY_POLL: Duration = Duration::from_millis(50);
/// How long [`SpeechHandle::shutdown`] waits for the thread.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

enum Command {
    Say(Vec<Utterance>),
    /// Stop and clear the queue. Carries the time of the request, so a core event older than it
    /// is refused even when the thread handles the command late.
    Silence(Instant),
    /// Speak what a reading command says about the last focus event (roadmap 9.8a).
    Read(ReadCommand),
    /// Speech settings in `AppState` changed.
    Wake,
    /// Read the voice list again (the panel's voice picker was opened).
    RefreshVoices,
    Shutdown,
}

struct Inner {
    tx: Sender<Command>,
    command_event: Arc<Event>,
    status: Arc<Mutex<SpeechStatus>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// Talks to the speech thread. Cheap to clone, usable from any thread, and no call blocks: each
/// sends a plain-data request and signals the thread's event. After a failed start, or after
/// [`shutdown`](Self::shutdown), the calls do nothing.
#[derive(Clone)]
pub struct SpeechHandle {
    inner: Option<Arc<Inner>>,
}

impl SpeechHandle {
    /// Speak one utterance by its kind's rule (ignored while speech is off).
    pub fn say(&self, utterance: Utterance) {
        self.send(Command::Say(vec![utterance]));
    }

    /// Speak a list in order; the first item's kind decides what it cuts off.
    pub fn say_batch(&self, utterances: Vec<Utterance>) {
        self.send(Command::Say(utterances));
    }

    /// Answer a reading command (read the title, repeat the focused item) from the last focus
    /// event the thread saw. It cuts off what is speaking. Ignored while speech is off. The
    /// thread makes no UI Automation or MSAA call for it (ADR 0013).
    pub fn read(&self, command: ReadCommand) {
        self.send(Command::Read(command));
    }

    /// Stop speaking and clear the queue.
    pub fn silence(&self) {
        self.send(Command::Silence(Instant::now()));
    }

    /// The `tts_*` fields of `AppState` changed: the thread reads them again.
    pub fn wake(&self) {
        self.send(Command::Wake);
    }

    /// Read the voice list again; the status changes if it differs (ADR 0012: not polled).
    pub fn refresh_voices(&self) {
        self.send(Command::RefreshVoices);
    }

    /// What the settings panel shows about voices (roadmap 8.7d). A handle whose thread did not
    /// start reports `Failed`.
    pub fn status(&self) -> SpeechStatus {
        match &self.inner {
            Some(inner) => inner.status.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            None => SpeechStatus { state: SpeechState::Failed, ..SpeechStatus::default() },
        }
    }

    /// Stops the thread and waits up to one second for it; after that it ends with the process.
    pub fn shutdown(&self) {
        let Some(inner) = &self.inner else { return };
        self.send(Command::Shutdown);
        let Some(thread) = inner.thread.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while !thread.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if thread.is_finished() {
            let _ = thread.join();
        } else {
            eprintln!("[tts] speech thread did not stop in time; it ends with the process");
        }
    }

    fn send(&self, command: Command) {
        if let Some(inner) = &self.inner
            && inner.tx.send(command).is_ok()
        {
            inner.command_event.set();
        }
    }
}

/// Starts the speech thread (ADR 0013). It subscribes to `events` with a wake, so core events
/// reach it without polling. `on_change` is called from the speech thread each time the published
/// [`SpeechStatus`] changes (the settings panel repaints from it). If the thread's events cannot
/// be made the handle is inert and one line says so.
pub fn spawn_speech(
    state: SharedState,
    events: Arc<EventHub>,
    on_change: impl Fn() + Send + Sync + 'static,
) -> SpeechHandle {
    let (command_event, core_event) = match (Event::new(), Event::new()) {
        (Ok(c), Ok(e)) => (Arc::new(c), Arc::new(e)),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("[tts] speech thread not started: {e}");
            return SpeechHandle { inner: None };
        }
    };
    let (tx, commands) = mpsc::channel();
    let status = Arc::new(Mutex::new(SpeechStatus::default()));
    let publisher = Publisher { status: status.clone(), on_change: Box::new(on_change) };
    let core = {
        let core_event = core_event.clone();
        events.subscribe_with_wake(move || core_event.set())
    };
    let thread = {
        let command_event = command_event.clone();
        thread::Builder::new().name("speech".into()).spawn(move || {
            run_thread(state, commands, core, events, command_event, core_event, publisher);
        })
    };
    match thread {
        Ok(thread) => SpeechHandle {
            inner: Some(Arc::new(Inner {
                tx,
                command_event,
                status,
                thread: Mutex::new(Some(thread)),
            })),
        },
        Err(e) => {
            eprintln!("[tts] speech thread not started: {e}");
            SpeechHandle { inner: None }
        }
    }
}

fn run_thread(
    state: SharedState,
    commands: Receiver<Command>,
    core: Receiver<CoreEvent>,
    hub: Arc<EventHub>,
    command_event: Arc<Event>,
    core_event: Arc<Event>,
    publisher: Publisher,
) {
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        eprintln!("[tts] speech thread: CoInitializeEx failed: {e}");
        return;
    }
    {
        let mut speaker = Speaker {
            state,
            commands,
            core,
            hub,
            command_event,
            core_event,
            queue: SpeechQueue::new(),
            memory: FocusMemory::new(),
            echo: TypingEcho::new(),
            pointer: PointerEcho::new(),
            mouse_mode: None,
            engines: None,
            gave_up: false,
            publisher,
            voice_applied: None,
            rate: None,
            volume: None,
            speaking: None,
            synthesizing: false,
            log: Log::new(),
        };
        while speaker.pass() {
            speaker.wait();
        }
        speaker.stop_engines();
    }
    unsafe { CoUninitialize() };
}

/// Where the speech thread puts what the panel shows, and how it tells the panel.
struct Publisher {
    status: Arc<Mutex<SpeechStatus>>,
    on_change: Box<dyn Fn() + Send + Sync>,
}

impl Publisher {
    /// Stores `new` and calls `on_change`, only if it differs from what is published.
    fn publish(&self, new: SpeechStatus) {
        {
            let mut current = self.status.lock().unwrap_or_else(|e| e.into_inner());
            if *current == new {
                return;
            }
            *current = new;
        }
        (self.on_change)();
    }

    fn state(&self) -> SpeechState {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).state
    }
}

/// The `CV_TTS_LOG=1` lines: `[tts]`, milliseconds since the thread started, what happened.
struct Log {
    on: bool,
    base: Instant,
}

impl Log {
    fn new() -> Self {
        static ON: OnceLock<bool> = OnceLock::new();
        let on = *ON.get_or_init(|| std::env::var("CV_TTS_LOG").is_ok_and(|v| v == "1"));
        Self { on, base: Instant::now() }
    }

    fn line(&self, what: fmt::Arguments) {
        if self.on {
            eprintln!("[tts] {:>7} ms {what}", self.base.elapsed().as_millis());
        }
    }
}

struct Speaker {
    state: SharedState,
    commands: Receiver<Command>,
    core: Receiver<CoreEvent>,
    /// Where `ReadingState` goes (ADR 0028).
    hub: Arc<EventHub>,
    command_event: Arc<Event>,
    core_event: Arc<Event>,
    queue: SpeechQueue,
    /// The last focus event, for the reading commands. Cleared when speech goes off.
    memory: FocusMemory,
    /// The current word and dead key for typing echo (ADR 0020). Cleared when speech goes off.
    echo: TypingEcho,
    /// Mouse echo's last spoken key (ADR 0022). Reset when the mode changes or speech goes on.
    pointer: PointerEcho,
    /// The mouse echo mode `pointer` was last used with. None while speech is off, so turning
    /// speech on resets it.
    mouse_mode: Option<MouseEchoMode>,
    /// None while speech is off.
    engines: Option<Engines>,
    /// Speech is on but the engines could not start; not retried until it is turned off and on.
    gave_up: bool,
    publisher: Publisher,
    /// The saved voice the engines were last given (None inside: nothing saved). None outside:
    /// no voice chosen yet since the engines started.
    voice_applied: Option<Option<VoiceId>>,
    /// The neutral rate and volume last given to the engines.
    rate: Option<u32>,
    volume: Option<u32>,
    /// The id of the utterance the engines are speaking.
    speaking: Option<u32>,
    /// OneCore is still making the audio of `speaking`, for the `playing` log line.
    synthesizing: bool,
    log: Log,
}

impl Speaker {
    /// One pass over every source. False once a shutdown was asked for.
    fn pass(&mut self) -> bool {
        let now = Instant::now();
        let commands: Vec<Command> = self.commands.try_iter().collect();
        if commands.iter().any(|c| matches!(c, Command::Shutdown)) {
            return false;
        }
        // Settings before the commands, so a request sent right after speech was turned on finds
        // the engines made.
        self.sync_settings(now);
        // Events are taken before the commands, so a reading command sees a focus event that
        // arrived with it. Every one is remembered, also one the queue refuses as late below: a
        // late event still says where the focus is.
        let events: Vec<CoreEvent> = self.core.try_iter().collect();
        if self.engines.is_some() {
            for event in &events {
                self.memory.observe(event);
            }
        }
        for command in commands {
            match command {
                Command::Say(items) => {
                    if self.engines.is_some() {
                        let ops = self.queue.push_batch(now, items);
                        self.run_ops(now, ops);
                    }
                }
                Command::Read(command) => {
                    if self.engines.is_some() {
                        let settings =
                            SpeechSettings { enabled: true, verbosity: self.state.read().tts_verbosity, caret_echo: false };
                        let items = self.memory.utterances(command, &settings);
                        self.log.line(format_args!("read command {command:?}"));
                        let ops = self.queue.push_batch(now, items);
                        self.run_ops(now, ops);
                    }
                }
                Command::Silence(at) => self.silence(at),
                Command::RefreshVoices => self.refresh_voices(),
                Command::Wake | Command::Shutdown => {}
            }
        }
        if self.engines.is_some() {
            let (verbosity, echo_mode, caret_echo, mouse_mode) = {
                let s = self.state.read();
                (s.tts_verbosity, s.tts_typing_echo, s.tts_caret_echo, s.tts_mouse_echo)
            };
            let settings = SpeechSettings { enabled: true, verbosity, caret_echo };
            if self.mouse_mode != Some(mouse_mode) {
                self.mouse_mode = Some(mouse_mode);
                self.pointer.reset();
            }
            for event in &events {
                // Every event reaches the echo, also a late one: a late focus change still ends
                // the word. Only what the queue accepts is spoken.
                let items = event_utterances(&mut self.echo, event, echo_mode, &settings);
                let ops = reading_ops(&mut self.queue, now, event);
                self.run_ops(now, ops);
                if !self.queue.accepts_event(event.at()) {
                    continue;
                }
                if !items.is_empty() {
                    let ops = self.queue.push_batch(now, items);
                    self.run_ops(now, ops);
                }
                // After the pushes above, so foreground speech from this same pass blocks it.
                let blocked = self.queue.pointer_blocked();
                if let Some(item) = pointer_utterance(&mut self.pointer, event, mouse_mode, verbosity, blocked) {
                    let ops = self.queue.push_batch(now, vec![item]);
                    self.run_ops(now, ops);
                }
            }
        }
        // Words first: one is only of use while its sentence is still speaking.
        self.collect_words();
        self.collect_finished(now);
        self.queue.tick(now);
        self.check_synthesis_timeout(now);
        self.log_playing();
        // After everything that can change it, also a silence and speech going off.
        for state in reading_states(&mut self.queue, now) {
            self.log.line(format_args!("{}", state.describe()));
            self.hub.publish(state);
        }
        true
    }

    /// With `CV_TTS_LOG=1`: when OneCore's audio of the utterance starts to play, so the gap
    /// between two sentences can be read off (ADR 0028). SAPI gives no such moment here.
    fn log_playing(&mut self) {
        let synthesizing = self.engines.as_ref().is_some_and(|e| e.oldest_synthesis().is_some());
        if self.synthesizing
            && !synthesizing
            && let Some(id) = self.speaking
        {
            self.log.line(format_args!("playing id {id}"));
        }
        self.synthesizing = synthesizing;
    }

    /// Reads the speech fields, makes or drops the engines when speech goes on or off, gives the
    /// engines a changed voice, and gives a changed rate or volume to the engines (they apply
    /// from the next utterance).
    fn sync_settings(&mut self, now: Instant) {
        let (enabled, rate, volume, voice) = {
            let s = self.state.read();
            (s.tts_enabled, s.tts_rate_neutral, s.tts_volume, s.tts_voice.clone())
        };
        if !enabled {
            self.gave_up = false;
            if self.engines.is_some() {
                self.log.line(format_args!("speech off"));
                self.memory.clear();
                self.echo.clear();
                self.pointer.reset();
                self.mouse_mode = None;
                let ops = self.queue.silence(now);
                self.run_ops(now, ops);
                self.stop_engines();
            }
            self.publisher.publish(SpeechStatus::default());
            return;
        }
        if self.engines.is_none() && !self.gave_up {
            self.start_engines();
        }
        if self.engines.is_some() && self.voice_applied.as_ref() != Some(&voice) {
            self.apply_voice(&voice, true);
        }
        if let Some(engines) = &mut self.engines {
            if self.rate != Some(rate) {
                engines.set_rate(rate);
                self.rate = Some(rate);
            }
            if self.volume != Some(volume) {
                engines.set_volume(volume);
                self.volume = Some(volume);
            }
        }
    }

    fn start_engines(&mut self) {
        match Engines::new() {
            Ok(engines) => self.engines = Some(engines),
            Err(e) => {
                eprintln!("[tts] speech cannot start: {e}");
                self.gave_up = true;
                self.publisher.publish(SpeechStatus { state: SpeechState::Failed, ..SpeechStatus::default() });
            }
        }
    }

    /// Puts the voices in order for the saved one (ADR 0012, 0041), gives them to the engines in
    /// turn until one is taken, and publishes the list. A saved voice that is not installed, or
    /// that the engine refuses, is kept in the settings; one line each says so when `log` is set.
    /// With no voices at all, or none taken, speech cannot run: the engines are dropped and it is
    /// not retried until speech is turned off and on.
    fn apply_voice(&mut self, saved: &Option<VoiceId>, log: bool) {
        let Some(engines) = &mut self.engines else { return };
        let voices = engines.voices();
        let default = engines.onecore_default();
        let VoiceOrder { candidates, saved_missing } =
            voice_order(saved.as_ref(), &voices, default.as_ref(), &display_language());
        if candidates.is_empty() {
            eprintln!("[tts] speech cannot start: no voices are installed");
            self.gave_up = true;
            self.stop_engines();
            self.publisher.publish(SpeechStatus { state: SpeechState::NoVoices, ..SpeechStatus::default() });
            return;
        }
        let (taken, refused) = try_voices(&candidates, |id| engines.set_voice(id));
        if log {
            for voice in &refused {
                eprintln!("[tts] speech on: could not set voice {}", voice.name);
            }
        }
        match &taken {
            Some(voice) => {
                if log {
                    if saved_missing {
                        eprintln!("[tts] the saved voice is not installed; using {}", voice.name);
                    }
                    eprintln!("[tts] speech on: {:?} voice {}", voice.id.engine, voice.name);
                }
                self.voice_applied = Some(saved.clone());
            }
            None => {
                eprintln!("[tts] speech cannot start: none of the installed voices could be used");
                self.gave_up = true;
                self.stop_engines();
            }
        }
        self.publisher.publish(voice_status(voices, taken.as_ref(), &refused, saved_missing));
    }

    /// The panel's voice picker was opened: list the voices again.
    fn refresh_voices(&mut self) {
        if self.engines.is_none() || self.publisher.state() != SpeechState::On {
            return;
        }
        let saved = self.state.read().tts_voice.clone();
        self.apply_voice(&saved, false);
    }

    /// Drops the engines, which closes the audio device.
    fn stop_engines(&mut self) {
        if let Some(engines) = &mut self.engines {
            engines.stop();
        }
        self.engines = None;
        self.voice_applied = None;
        self.rate = None;
        self.volume = None;
        self.speaking = None;
    }

    fn silence(&mut self, at: Instant) {
        if self.engines.is_none() {
            return;
        }
        self.log.line(format_args!("silence handled {} ms after the request", at.elapsed().as_millis()));
        let ops = self.queue.silence(at);
        self.run_ops(Instant::now(), ops);
    }

    /// Does what the queue asked, in order. An utterance the engine refuses counts as finished,
    /// which may ask for the next one.
    fn run_ops(&mut self, now: Instant, ops: Vec<SpeechOp>) {
        let mut pending = std::collections::VecDeque::from(ops);
        while let Some(op) = pending.pop_front() {
            match op {
                SpeechOp::Stop => {
                    let began = Instant::now();
                    if let Some(engines) = &mut self.engines {
                        engines.stop();
                    }
                    self.speaking = None;
                    self.log.line(format_args!("engine stop took {} ms", began.elapsed().as_millis()));
                }
                SpeechOp::Speak { id, text, words } => {
                    let spoke = self.engines.as_mut().is_some_and(|e| e.speak(id, &text, words));
                    if spoke {
                        self.speaking = Some(id);
                        self.log.line(format_args!("speak id {id}: {} characters", text.chars().count()));
                    } else {
                        self.log.line(format_args!("speak id {id} refused"));
                        pending.extend(self.queue.finished(now, id));
                    }
                }
            }
        }
    }

    /// Tells the queue which words the voice reached (ADR 0030); it keeps the newest.
    fn collect_words(&mut self) {
        let Some(engines) = &mut self.engines else { return };
        for (id, span) in engines.take_words() {
            self.queue.word(id, span);
        }
    }

    fn collect_finished(&mut self, now: Instant) {
        let done = match &mut self.engines {
            Some(engines) => engines.take_finished(),
            None => return,
        };
        for id in done {
            self.log.line(format_args!("finished id {id}"));
            if self.speaking == Some(id) {
                self.speaking = None;
            }
            let ops = self.queue.finished(now, id);
            self.run_ops(now, ops);
        }
    }

    /// A OneCore synthesis that has run too long is cancelled and counts as finished.
    fn check_synthesis_timeout(&mut self, now: Instant) {
        let Some(started) = self.engines.as_ref().and_then(|e| e.oldest_synthesis()) else {
            return;
        };
        if now.saturating_duration_since(started) < SYNTHESIS_TIMEOUT {
            return;
        }
        eprintln!("[tts] synthesis timed out");
        if let Some(engines) = &mut self.engines {
            engines.stop();
        }
        if let Some(id) = self.speaking.take() {
            let ops = self.queue.finished(now, id);
            self.run_ops(now, ops);
        }
    }

    fn wait(&self) {
        let timeout = wait_timeout(
            Instant::now(),
            self.queue.next_deadline(),
            self.engines.as_ref().and_then(|e| e.oldest_synthesis()),
            self.speaking.is_some(),
        );
        let mut handles = vec![self.command_event.handle(), self.core_event.handle()];
        if let Some(engines) = &self.engines {
            handles.extend(engines.wait_handles());
        }
        // Rounded up, so a wake is never early; INFINITE is reserved for "no deadline".
        let ms = timeout.map_or(INFINITE, |d| d.as_micros().div_ceil(1000).min(u128::from(INFINITE - 1)) as u32);
        if unsafe { WaitForMultipleObjects(&handles, false, ms) } == WAIT_FAILED {
            eprintln!("[tts] waiting for speech events failed");
            thread::sleep(PLAY_POLL);
        }
    }
}

/// What one core event says: the stateless wording for it, then typing echo (ADR 0020). The echo
/// sees every event, so a focus change clears its word.
fn event_utterances(
    echo: &mut TypingEcho,
    event: &CoreEvent,
    mode: TypingEchoMode,
    settings: &SpeechSettings,
) -> Vec<Utterance> {
    let mut items = utterances_for(event, settings);
    items.extend(echo.utterances(event, mode, settings));
    items
}

/// What an event about reading a document does to the queue (ADR 0028). A sentence, step or note from
/// before the last silence is refused; a stop never is. Other events do nothing here.
fn reading_ops(queue: &mut SpeechQueue, now: Instant, event: &CoreEvent) -> Vec<SpeechOp> {
    match event {
        CoreEvent::ReadingStop { session, .. } => queue.stop_reading(now, *session),
        CoreEvent::ReadingText { at, session, index, text, last, .. } if queue.accepts_event(*at) => {
            queue.push_reading(now, *session, *index, text.as_str(), *last)
        }
        // The whole of a Word step is where its rectangle is, and a named character has no words of
        // the document in it (ADR 0034).
        CoreEvent::ReadingStep { at, session, unit, text, .. } if queue.accepts_event(*at) => {
            let words = *unit != ReadUnit::Word;
            queue.push_reading_step(now, *session, step_text(*unit, text.as_str()), words)
        }
        CoreEvent::ReadingNote { at, note } if queue.accepts_event(*at) => queue.push_reading_note(now, *note),
        _ => Vec::new(),
    }
}

/// How far reading got since the last call, for the reader thread.
fn reading_states(queue: &mut SpeechQueue, now: Instant) -> Vec<CoreEvent> {
    let states = queue.take_reading_states();
    states.into_iter().map(|(session, state)| CoreEvent::ReadingState { at: now, session, state }).collect()
}

/// What a `PointerText` event says (ADR 0022): nothing while mouse echo is off (an event read
/// before it was switched off), else `PointerEcho`'s answer, which skips a repeat of what was last
/// spoken and anything that arrives while foreground speech or reading is active (`blocked`).
fn pointer_utterance(
    echo: &mut PointerEcho,
    event: &CoreEvent,
    mode: MouseEchoMode,
    verbosity: Verbosity,
    blocked: bool,
) -> Option<Utterance> {
    if mode == MouseEchoMode::Off {
        return None;
    }
    echo.utterance(event, verbosity, blocked)
}

/// How long the thread may sleep: until the queue's next expiry, the synthesis timeout or the
/// next poll while speaking, whichever comes first. None means until something signals.
fn wait_timeout(
    now: Instant,
    queue_deadline: Option<Instant>,
    synthesis_started: Option<Instant>,
    speaking: bool,
) -> Option<Duration> {
    let until = |at: Instant| at.saturating_duration_since(now);
    [
        queue_deadline.map(until),
        synthesis_started.map(|started| until(started + SYNTHESIS_TIMEOUT)),
        speaking.then_some(PLAY_POLL),
    ]
    .into_iter()
    .flatten()
    .min()
}

/// Gives each candidate to `set` in turn until one is taken, at most [`VOICE_TRIES`] of them
/// (ADR 0041). Returns the voice taken, and the voices refused before it, in order.
fn try_voices(
    candidates: &[VoiceInfo],
    mut set: impl FnMut(&VoiceId) -> bool,
) -> (Option<VoiceInfo>, Vec<VoiceInfo>) {
    let mut refused = Vec::new();
    for voice in candidates.iter().take(VOICE_TRIES) {
        if set(&voice.id) {
            return (Some(voice.clone()), refused);
        }
        refused.push(voice.clone());
    }
    (None, refused)
}

/// What the panel is told once the voices were tried (ADR 0041). A voice taken after the first
/// was refused names that first one; none taken means speech cannot run.
fn voice_status(
    voices: Vec<VoiceInfo>,
    taken: Option<&VoiceInfo>,
    refused: &[VoiceInfo],
    saved_missing: bool,
) -> SpeechStatus {
    match taken {
        Some(voice) => SpeechStatus {
            state: SpeechState::On,
            refused: refused.first().map(|first| voice_label(first, &voices)),
            voices,
            speaking_with: Some(voice.id.clone()),
            saved_missing,
            display_language: display_language(),
        },
        None => SpeechStatus { state: SpeechState::NoUsableVoice, ..SpeechStatus::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(name: &str) -> VoiceInfo {
        let id = VoiceId { engine: cv_core::voice::Engine::Sapi, id: name.into() };
        VoiceInfo { id, name: name.into(), language: "en-GB".into() }
    }

    /// A backend that takes only the voices named in `takes`, and notes every voice it is given.
    fn tried(candidates: &[VoiceInfo], takes: &[&str]) -> (Option<VoiceInfo>, Vec<VoiceInfo>, Vec<String>) {
        let mut asked = Vec::new();
        let (taken, refused) = try_voices(candidates, |id| {
            asked.push(id.id.clone());
            takes.contains(&id.id.as_str())
        });
        (taken, refused, asked)
    }

    #[test]
    fn the_first_voice_taken_is_used_and_nothing_is_refused() {
        let list = [voice("a"), voice("b")];
        let (taken, refused, asked) = tried(&list, &["a", "b"]);
        assert_eq!(taken, Some(voice("a")));
        assert!(refused.is_empty());
        assert_eq!(asked, ["a"], "no voice after the one taken is tried");
        let status = voice_status(list.to_vec(), taken.as_ref(), &refused, false);
        assert_eq!((status.state, status.refused), (SpeechState::On, None));
    }

    #[test]
    fn when_the_first_two_voices_refuse_the_third_is_set_and_the_first_is_named() {
        let list = [voice("a"), voice("b"), voice("c"), voice("d")];
        let (taken, refused, asked) = tried(&list, &["c", "d"]);
        assert_eq!(taken, Some(voice("c")));
        assert_eq!(refused, [voice("a"), voice("b")]);
        assert_eq!(asked, ["a", "b", "c"]);
        let status = voice_status(list.to_vec(), taken.as_ref(), &refused, false);
        assert_eq!(status.state, SpeechState::On);
        assert_eq!(status.speaking_with, Some(voice("c").id));
        assert_eq!(status.refused.as_deref(), Some("a"));
        assert_eq!(status.voices.len(), 4);
    }

    #[test]
    fn when_every_voice_refuses_there_is_no_usable_voice() {
        let list = [voice("a"), voice("b")];
        let (taken, refused, _) = tried(&list, &[]);
        assert_eq!(taken, None);
        assert_eq!(refused.len(), 2);
        let status = voice_status(list.to_vec(), taken.as_ref(), &refused, true);
        assert_eq!(status, SpeechStatus { state: SpeechState::NoUsableVoice, ..SpeechStatus::default() });
    }

    #[test]
    fn at_most_eight_voices_are_tried() {
        let list: Vec<VoiceInfo> = (0..12).map(|i| voice(&format!("v{i}"))).collect();
        // The ninth would be taken, but it is never tried.
        let (taken, refused, asked) = tried(&list, &["v8"]);
        assert_eq!(taken, None);
        assert_eq!(asked.len(), VOICE_TRIES);
        assert_eq!(refused.len(), VOICE_TRIES);
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn typed(key: cv_core::TypedKey) -> CoreEvent {
        CoreEvent::KeyTyped {
            at: Instant::now(),
            app: cv_core::AppId { pid: 1, exe: "notepad.exe".into() },
            key,
        }
    }

    fn settings() -> SpeechSettings {
        SpeechSettings { enabled: true, verbosity: cv_core::Verbosity::default(), caret_echo: false }
    }

    fn texts(items: &[Utterance]) -> Vec<(cv_core::Kind, &str)> {
        items.iter().map(|u| (u.kind, u.text.as_str())).collect()
    }

    fn pointer_word(word: &str, key: u64) -> CoreEvent {
        use cv_core::{HiddenText, PointerTarget, PointerUnit};
        CoreEvent::PointerText {
            at: Instant::now(),
            app: cv_core::AppId { pid: 1, exe: "notepad.exe".into() },
            target: PointerTarget::Text { unit: PointerUnit::Word, text: HiddenText(word.into()) },
            key,
        }
    }

    #[test]
    fn pointer_text_is_dropped_while_mouse_echo_is_off() {
        let mut echo = PointerEcho::new();
        let event = pointer_word("hello", 1);
        let v = Verbosity::default();
        assert!(pointer_utterance(&mut echo, &event, MouseEchoMode::Off, v, false).is_none());
        // Not recorded: the same word speaks once mouse echo is on.
        let spoken = pointer_utterance(&mut echo, &event, MouseEchoMode::Word, v, false).expect("spoken");
        assert_eq!((spoken.kind, spoken.text.as_str()), (cv_core::Kind::Pointer, "hello"));
        assert!(pointer_utterance(&mut echo, &event, MouseEchoMode::Word, v, false).is_none(), "a repeat");
    }

    #[test]
    fn pointer_text_is_blocked_behind_focus_speech_in_the_same_pass() {
        let now = Instant::now();
        let mut queue = SpeechQueue::new();
        let _ = queue.push_batch(now, vec![Utterance::new(cv_core::Kind::Focus, "Save, button")]);
        let mut echo = PointerEcho::new();
        let event = pointer_word("hello", 1);
        let v = Verbosity::default();
        assert!(pointer_utterance(&mut echo, &event, MouseEchoMode::Word, v, queue.pointer_blocked()).is_none());
        // Once foreground speech is silenced, the same word speaks on the next rest over it.
        let _ = queue.silence(now);
        assert!(pointer_utterance(&mut echo, &event, MouseEchoMode::Word, v, queue.pointer_blocked()).is_some());
    }

    fn sentence(at: Instant, index: u32, text: &str) -> CoreEvent {
        CoreEvent::ReadingText {
            at,
            app: cv_core::AppId { pid: 1, exe: "notepad.exe".into() },
            session: 3,
            index,
            text: cv_core::HiddenText(text.into()),
            last: false,
        }
    }

    #[test]
    fn reading_text_goes_to_the_queue() {
        let now = Instant::now();
        let mut queue = SpeechQueue::new();
        let ops = reading_ops(&mut queue, now, &sentence(now, 0, "One."));
        assert_eq!(ops, [SpeechOp::Speak { id: 1, text: "One.".into(), words: true }]);
        assert!(reading_ops(&mut queue, now, &sentence(now, 1, "Two.")).is_empty());
        assert_eq!(queue.waiting(), 1);
        let stop = CoreEvent::ReadingStop { at: now, session: 3 };
        assert_eq!(reading_ops(&mut queue, now, &stop), [SpeechOp::Stop]);
        assert_eq!(queue.waiting(), 0);
        let note = CoreEvent::ReadingNote { at: now, note: cv_core::ReadNote::End };
        assert_eq!(reading_ops(&mut queue, now, &note), [SpeechOp::Speak { id: 2, text: "End of text".into(), words: false }]);
        assert!(reading_ops(&mut queue, now, &pointer_word("hello", 1)).is_empty());
    }

    #[test]
    fn late_reading_text_is_refused() {
        let pressed = Instant::now();
        let silenced = pressed + ms(10);
        let mut queue = SpeechQueue::new();
        let _ = queue.silence(silenced);
        assert!(reading_ops(&mut queue, silenced, &sentence(pressed, 0, "One.")).is_empty());
        let note = CoreEvent::ReadingNote { at: pressed, note: cv_core::ReadNote::Skipped };
        assert!(reading_ops(&mut queue, silenced, &note).is_empty());
        assert!(!reading_ops(&mut queue, silenced, &sentence(silenced, 0, "One.")).is_empty(), "a new press");
    }

    fn step(at: Instant, unit: ReadUnit, text: &str) -> CoreEvent {
        CoreEvent::ReadingStep {
            at,
            app: cv_core::AppId { pid: 1, exe: "notepad.exe".into() },
            session: 4,
            unit,
            text: cv_core::HiddenText(text.into()),
        }
    }

    #[test]
    fn reading_step_is_pushed_with_words() {
        let now = Instant::now();
        for unit in ReadUnit::ALL {
            let mut queue = SpeechQueue::new();
            let ops = reading_ops(&mut queue, now, &step(now, unit, " One.\r"));
            let words = unit != ReadUnit::Word;
            assert_eq!(ops, [SpeechOp::Speak { id: 1, text: "One.".into(), words }], "{unit:?}");
            // It is spoken once: nothing else makes an utterance of it.
            let items = event_utterances(&mut TypingEcho::new(), &step(now, unit, "One."), TypingEchoMode::Both, &settings());
            assert!(items.is_empty(), "{unit:?}");
        }
    }

    #[test]
    fn late_reading_step_is_refused() {
        let pressed = Instant::now();
        let silenced = pressed + ms(10);
        let mut queue = SpeechQueue::new();
        let _ = queue.silence(silenced);
        assert!(reading_ops(&mut queue, silenced, &step(pressed, ReadUnit::Line, "One.")).is_empty());
        assert!(reading_states(&mut queue, silenced).is_empty());
        assert!(!reading_ops(&mut queue, silenced, &step(silenced, ReadUnit::Line, "One.")).is_empty());
    }

    #[test]
    fn reading_states_are_published_once() {
        use cv_core::ReadProgress;
        let now = Instant::now();
        let mut queue = SpeechQueue::new();
        reading_ops(&mut queue, now, &sentence(now, 0, "One."));
        let _ = queue.silence(now);
        let states: Vec<_> = reading_states(&mut queue, now)
            .into_iter()
            .map(|e| match e {
                CoreEvent::ReadingState { session, state, .. } => (session, state),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(states, [(3, ReadProgress::Started(0)), (3, ReadProgress::CutOff)]);
        assert!(reading_states(&mut queue, now).is_empty());
    }

    #[test]
    fn a_typed_character_is_spoken_once_as_typing() {
        use cv_core::{Kind, TypedKey};
        let mut echo = TypingEcho::new();
        let items =
            event_utterances(&mut echo, &typed(TypedKey::Char("a".into())), TypingEchoMode::Characters, &settings());
        assert_eq!(texts(&items), [(Kind::Typing, "a")]);
        let items =
            event_utterances(&mut echo, &typed(TypedKey::Char(".".into())), TypingEchoMode::Both, &settings());
        // Both: the full stop ends the word "a", which is said in its place (roadmap 10.3).
        assert_eq!(texts(&items), [(Kind::Typing, "a")]);
        let items =
            event_utterances(&mut echo, &typed(TypedKey::Char(".".into())), TypingEchoMode::Both, &settings());
        assert_eq!(texts(&items), [(Kind::Typing, "full stop")]);
    }

    #[test]
    fn echo_off_and_words_say_nothing_for_a_character() {
        use cv_core::TypedKey;
        let mut echo = TypingEcho::new();
        for mode in [TypingEchoMode::Off, TypingEchoMode::Words] {
            let items = event_utterances(&mut echo, &typed(TypedKey::Char("a".into())), mode, &settings());
            assert!(items.is_empty(), "{mode:?}");
        }
    }

    #[test]
    fn words_says_the_finished_word_once_as_typing() {
        use cv_core::{Kind, TypedKey};
        let mode = TypingEchoMode::Words;
        let mut echo = TypingEcho::new();
        for c in ["o", "k"] {
            assert!(event_utterances(&mut echo, &typed(TypedKey::Char(c.into())), mode, &settings()).is_empty());
        }
        let items = event_utterances(&mut echo, &typed(TypedKey::Char(" ".into())), mode, &settings());
        assert_eq!(texts(&items), [(Kind::Typing, "ok")]);
    }

    #[test]
    fn a_caret_move_with_no_key_reaches_the_echo_and_clears_the_word() {
        use cv_core::{Kind, TypedKey};
        let mode = TypingEchoMode::Words;
        let mut echo = TypingEcho::new();
        let app = cv_core::AppId { pid: 1, exe: "notepad.exe".into() };
        let base = Instant::now();
        let at = |n: u64| base + ms(n);
        let key = |t: Instant, c: &str| CoreEvent::KeyTyped { at: t, app: app.clone(), key: TypedKey::Char(c.into()) };
        event_utterances(&mut echo, &key(at(0), "a"), mode, &settings());
        let caret = CoreEvent::CaretMoved {
            at: at(1000),
            rect: cv_core::ScreenRect { left: 0, top: 0, width: 1, height: 20 },
            source: cv_core::CaretSource::Msaa,
            app: app.clone(),
        };
        assert!(event_utterances(&mut echo, &caret, mode, &settings()).is_empty());
        event_utterances(&mut echo, &key(at(2000), "b"), mode, &settings());
        let items = event_utterances(&mut echo, &key(at(2100), " "), mode, &settings());
        assert_eq!(texts(&items), [(Kind::Typing, "b")]);
    }

    #[test]
    fn a_focus_change_reaches_the_echo_and_clears_the_word() {
        use cv_core::{TypedKey, WindowInfo};
        let mode = TypingEchoMode::Characters;
        let mut echo = TypingEcho::new();
        event_utterances(&mut echo, &typed(TypedKey::Char("a".into())), mode, &settings());
        let focus = CoreEvent::FocusChanged {
            at: Instant::now(),
            app: cv_core::AppId { pid: 1, exe: "notepad.exe".into() },
            window: WindowInfo::new("Untitled"),
            window_changed: false,
            dialog_changed: false,
            control: None,
        };
        event_utterances(&mut echo, &focus, mode, &settings());
        let items = event_utterances(&mut echo, &typed(TypedKey::Backspace), mode, &settings());
        assert_eq!(texts(&items), [(cv_core::Kind::Typing, "backspace")]);
    }

    #[test]
    fn an_idle_thread_sleeps_until_signalled() {
        assert_eq!(wait_timeout(Instant::now(), None, None, false), None);
    }

    #[test]
    fn a_speaking_thread_wakes_at_the_poll_interval() {
        assert_eq!(wait_timeout(Instant::now(), None, None, true), Some(PLAY_POLL));
    }

    #[test]
    fn the_earliest_of_the_queue_deadline_and_the_synthesis_timeout_wins() {
        let now = Instant::now();
        assert_eq!(wait_timeout(now, Some(now + ms(30)), None, true), Some(ms(30)));
        assert_eq!(wait_timeout(now, Some(now + ms(300)), None, true), Some(PLAY_POLL));
        // Started 4.9 s ago: 100 ms left of the 5 s.
        let started = now - ms(4900);
        assert_eq!(wait_timeout(now, None, Some(started), false), Some(ms(100)));
        assert_eq!(wait_timeout(now, Some(now + ms(10)), Some(started), true), Some(ms(10)));
    }

    #[test]
    fn a_deadline_that_has_passed_does_not_wait() {
        let now = Instant::now();
        assert_eq!(wait_timeout(now, Some(now - ms(5)), None, false), Some(Duration::ZERO));
        assert_eq!(wait_timeout(now, None, Some(now - ms(6000)), false), Some(Duration::ZERO));
    }

    fn handle_without_thread() -> (SpeechHandle, Receiver<Command>, Arc<Event>) {
        let (tx, rx) = mpsc::channel();
        let event = Arc::new(Event::new().unwrap());
        let inner = Inner {
            tx,
            command_event: event.clone(),
            status: Arc::default(),
            thread: Mutex::new(None),
        };
        (SpeechHandle { inner: Some(Arc::new(inner)) }, rx, event)
    }

    #[test]
    fn requests_are_queued_in_order_and_signal_the_thread() {
        use cv_core::Kind;
        use windows::Win32::System::Threading::WaitForSingleObject;
        let (handle, rx, event) = handle_without_thread();
        handle.say(Utterance::new(Kind::Test, "one"));
        handle.silence();
        handle.read(ReadCommand::Title);
        handle.wake();
        handle.refresh_voices();
        assert_eq!(unsafe { WaitForSingleObject(event.handle(), 0) }.0, 0, "the event is signalled");
        let got: Vec<Command> = rx.try_iter().collect();
        assert!(matches!(got.as_slice(), [Command::Say(items), Command::Silence(_), Command::Read(ReadCommand::Title), Command::Wake, Command::RefreshVoices] if items.len() == 1));
    }

    #[test]
    fn a_publisher_calls_back_only_when_the_status_changes() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let calls = Arc::new(AtomicU32::new(0));
        let status = Arc::new(Mutex::new(SpeechStatus::default()));
        let publisher = {
            let calls = calls.clone();
            Publisher {
                status: status.clone(),
                on_change: Box::new(move || {
                    calls.fetch_add(1, Ordering::Relaxed);
                }),
            }
        };
        publisher.publish(SpeechStatus::default());
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        let failed = SpeechStatus { state: SpeechState::Failed, ..SpeechStatus::default() };
        publisher.publish(failed.clone());
        publisher.publish(failed.clone());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(*status.lock().unwrap(), failed);
        assert_eq!(publisher.state(), SpeechState::Failed);
    }

    #[test]
    fn the_handle_reports_the_published_status() {
        let (handle, _rx, _event) = handle_without_thread();
        assert_eq!(handle.status().state, SpeechState::Off);
        let inner = handle.inner.as_ref().unwrap();
        inner.status.lock().unwrap().state = SpeechState::NoVoices;
        assert_eq!(handle.status().state, SpeechState::NoVoices);
        assert_eq!(SpeechHandle { inner: None }.status().state, SpeechState::Failed);
    }

    #[test]
    fn an_inert_handle_and_a_clone_after_shutdown_do_nothing() {
        let inert = SpeechHandle { inner: None };
        inert.silence();
        inert.wake();
        inert.refresh_voices();
        inert.shutdown();
        let (handle, rx, _event) = handle_without_thread();
        handle.shutdown();
        assert!(matches!(rx.try_recv(), Ok(Command::Shutdown)));
        handle.clone().shutdown();
    }
}

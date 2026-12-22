//! The OneCore engine (`Windows.Media.SpeechSynthesis`, ADR 0012) with our own WASAPI playback.
//!
//! `speak` starts a synthesis at once. The WinRT completion callback runs on a thread-pool thread,
//! reads the finished stream into plain bytes without blocking, hands them over and signals
//! [`OneCoreBackend::wake_handle`]; no WinRT object reaches the owner thread except the ones it
//! created. The owner thread then calls `take_finished`, which moves the results in, plays the
//! front utterance and reports the ones that ended. Playback is event driven: the owner also waits
//! on [`OneCoreBackend::audio_handle`]. Utterances play in the order `speak` was called.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use cv_core::WordSpan;
use cv_core::voice::{Engine, ONECORE_RATE_MAX, VoiceId, VoiceInfo, onecore_rate, onecore_volume};
use windows::{
    Media::Core::SpeechCue,
    Media::SpeechSynthesis::{
        SpeechAppendedSilence, SpeechPunctuationSilence, SpeechSynthesisStream, SpeechSynthesizer,
        VoiceInformation,
    },
    Storage::Streams::DataReader,
    Win32::Foundation::HANDLE,
    core::{HSTRING, Interface},
};
use windows_future::IAsyncOperation;

use crate::SpeechBackend;
use crate::event::Event;
use crate::wasapi::Player;
use crate::wav::parse_wav;

/// A finished synthesis: the WAV bytes and the words in it.
type Output = Result<(Vec<u8>, Vec<WordCue>), String>;

/// The label of the metadata track that holds the words (the `SpeechCue` docs).
const WORD_TRACK: &str = "SpeechWord";

/// A word OneCore marked in the audio (ADR 0030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WordCue {
    /// When it starts, in 100 ns units from the start of the audio.
    time: i64,
    span: WordSpan,
}

/// The cue for the word from `start` to `end`, the offset of its *last* character. None when a
/// position is missing or they make no sense.
fn word_cue(time: i64, start: Option<i32>, end: Option<i32>) -> Option<WordCue> {
    let (start, end) = (u32::try_from(start?).ok()?, u32::try_from(end?).ok()?);
    let len = end.checked_sub(start)?.checked_add(1)?;
    Some(WordCue { time, span: WordSpan { start, len } })
}

/// The words of a finished synthesis, by time. Empty unless the option was on when it was asked
/// for. Plain values only, so nothing of WinRT leaves the callback.
fn read_cues(stream: &SpeechSynthesisStream) -> windows::core::Result<Vec<WordCue>> {
    let mut words = Vec::new();
    for track in stream.TimedMetadataTracks()? {
        if track.Label()? != WORD_TRACK {
            continue;
        }
        for cue in track.Cues()? {
            let cue: SpeechCue = cue.cast()?;
            // A position that is not there comes back as an error (a null reference).
            let start = cue.StartPositionInInput().and_then(|p| p.Value()).ok();
            let end = cue.EndPositionInInput().and_then(|p| p.Value()).ok();
            words.extend(word_cue(cue.StartTime()?.Duration, start, end));
        }
    }
    words.sort_by_key(|w| w.time);
    Ok(words)
}

/// Takes the words that have started once `played` (100 ns units) of the audio has played.
fn take_due(cues: &mut VecDeque<WordCue>, played: i64) -> Vec<WordSpan> {
    let due = cues.iter().take_while(|c| c.time <= played).count();
    cues.drain(..due).map(|c| c.span).collect()
}

/// Reads all of `stream` into bytes, and its words when `words` was asked for, and calls `done` once, on whatever thread finishes the read.
/// Nothing here blocks.
fn read_stream(stream: SpeechSynthesisStream, words: bool, done: Arc<dyn Fn(Output) + Send + Sync>) {
    let cues = if words {
        // Without its words the sentence is still spoken.
        read_cues(&stream).unwrap_or_else(|e| {
            eprintln!("[tts] reading the word cues failed: {e}");
            Vec::new()
        })
    } else {
        Vec::new()
    };
    let start = || -> windows::core::Result<()> {
        let size = stream.Size()? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        let load = reader.LoadAsync(size)?;
        let done = done.clone();
        load.when(move |loaded| {
            let bytes = loaded.and_then(|got| {
                let mut bytes = vec![0u8; got as usize];
                reader.ReadBytes(&mut bytes)?;
                Ok(bytes)
            });
            let _ = stream.Close();
            done(bytes.map(|b| (b, cues.clone())).map_err(|e| format!("reading the synthesis stream failed: {e}")));
        })
    };
    if let Err(e) = start() {
        done(Err(format!("reading the synthesis stream failed: {e}")));
    }
}

enum State {
    Synthesizing(IAsyncOperation<SpeechSynthesisStream>),
    Ready(Vec<u8>, Vec<WordCue>),
    Failed(String),
}

struct Entry {
    id: u32,
    state: State,
    started: Instant,
}

struct Synthesized {
    id: u32,
    output: Output,
}

struct Playing {
    id: u32,
    player: Player,
    /// The words not reached yet, by time.
    cues: VecDeque<WordCue>,
}

pub struct OneCoreBackend {
    synth: SpeechSynthesizer,
    /// Signalled when a synthesis completes.
    wake: Arc<Event>,
    /// Signalled by WASAPI when the output buffer wants data.
    audio: Event,
    results: Arc<Mutex<Vec<Synthesized>>>,
    queue: VecDeque<Entry>,
    playing: Option<Playing>,
    finished: Vec<u32>,
    /// The words playback has reached, not taken yet.
    words: Vec<(u32, WordSpan)>,
}

fn voice_info(v: &VoiceInformation) -> Option<VoiceInfo> {
    Some(VoiceInfo {
        id: VoiceId { engine: Engine::OneCore, id: v.Id().ok()?.to_string() },
        name: v.DisplayName().ok()?.to_string(),
        language: v.Language().map(|l| l.to_string()).unwrap_or_default(),
    })
}

impl OneCoreBackend {
    /// Creates the synthesizer. COM must already be initialised (multithreaded).
    pub fn new() -> Result<Self, String> {
        let synth = SpeechSynthesizer::new().map_err(|e| format!("SpeechSynthesizer failed: {e}"))?;
        // The shortest silences, for echo (ADR 0012).
        if let Ok(options) = synth.Options() {
            let _ = options.SetAppendedSilence(SpeechAppendedSilence::Min);
            let _ = options.SetPunctuationSilence(SpeechPunctuationSilence::Min);
        }
        Ok(Self {
            synth,
            wake: Arc::new(Event::new()?),
            audio: Event::new()?,
            results: Arc::default(),
            queue: VecDeque::new(),
            playing: None,
            finished: Vec::new(),
            words: Vec::new(),
        })
    }

    /// OneCore's default voice, if there is one.
    pub fn default_voice(&self) -> Option<VoiceId> {
        let v = SpeechSynthesizer::DefaultVoice().ok()?;
        Some(VoiceId { engine: Engine::OneCore, id: v.Id().ok()?.to_string() })
    }

    /// Signalled when a synthesis completes. Wait on it and call `take_finished`.
    pub fn wake_handle(&self) -> HANDLE {
        self.wake.handle()
    }

    /// Signalled while audio plays, each time the device wants data. Wait on it and call
    /// `take_finished`.
    pub fn audio_handle(&self) -> HANDLE {
        self.audio.handle()
    }

    /// When the oldest synthesis still running began, for the engine timeout (ADR 0013).
    pub fn oldest_synthesis(&self) -> Option<Instant> {
        self.queue
            .iter()
            .find(|e| matches!(e.state, State::Synthesizing(_)))
            .map(|e| e.started)
    }

    fn all_voices(&self) -> Vec<VoiceInformation> {
        let Ok(list) = SpeechSynthesizer::AllVoices() else { return Vec::new() };
        let count = list.Size().unwrap_or(0);
        (0..count).filter_map(|i| list.GetAt(i).ok()).collect()
    }

    /// Moves finished syntheses in, then plays and reports until nothing more can move.
    fn advance(&mut self) {
        let results = std::mem::take(&mut *self.results.lock().unwrap_or_else(|e| e.into_inner()));
        for r in results {
            // An id that is no longer queued was stopped; drop its result.
            if let Some(entry) = self.queue.iter_mut().find(|e| e.id == r.id) {
                entry.state = match r.output {
                    Ok((bytes, cues)) => State::Ready(bytes, cues),
                    Err(message) => State::Failed(message),
                };
            }
        }
        loop {
            if let Some(Playing { id, player, cues }) = &mut self.playing {
                let pumped = player.pump();
                if !cues.is_empty()
                    && let Ok(played) = player.played()
                {
                    self.words.extend(take_due(cues, played).into_iter().map(|span| (*id, span)));
                }
                match pumped {
                    Ok(false) => return,
                    Ok(true) => {}
                    Err(e) => eprintln!("[tts] playback of utterance {id} failed: {e}"),
                }
                self.finished.push(*id);
                self.playing = None;
            }
            match self.queue.front().map(|e| &e.state) {
                Some(State::Ready(..)) => {
                    let Some(Entry { id, state: State::Ready(bytes, cues), .. }) = self.queue.pop_front() else {
                        return;
                    };
                    match self.play(&bytes) {
                        Ok(Some(player)) => self.playing = Some(Playing { id, player, cues: cues.into() }),
                        Ok(None) => self.finished.push(id),
                        Err(e) => {
                            eprintln!("[tts] utterance {id} dropped: {e}");
                            self.finished.push(id);
                        }
                    }
                }
                Some(State::Failed(_)) => {
                    if let Some(Entry { id, state: State::Failed(message), .. }) = self.queue.pop_front() {
                        eprintln!("[tts] utterance {id} dropped: {message}");
                        self.finished.push(id);
                    }
                }
                _ => return,
            }
        }
    }

    /// A player for the audio in `wav_bytes`, or None when it holds no samples.
    fn play(&self, wav_bytes: &[u8]) -> Result<Option<Player>, String> {
        let wav = parse_wav(wav_bytes)?;
        if wav.data.is_empty() {
            return Ok(None);
        }
        Player::start(&wav, wav_bytes[wav.data.clone()].to_vec(), &self.audio).map(Some)
    }
}

impl SpeechBackend for OneCoreBackend {
    fn voices(&self) -> Vec<VoiceInfo> {
        self.all_voices().iter().filter_map(voice_info).collect()
    }

    fn set_voice(&mut self, voice: &VoiceId) -> bool {
        if voice.engine != Engine::OneCore {
            return false;
        }
        let found = self.all_voices().into_iter().find(|v| v.Id().is_ok_and(|id| id == voice.id.as_str()));
        match found.map(|v| self.synth.SetVoice(&v)) {
            Some(Ok(())) => true,
            Some(Err(e)) => {
                eprintln!("[tts] set voice {} failed: {e}", voice.id);
                false
            }
            None => false,
        }
    }

    fn set_rate(&mut self, neutral: u32) {
        let rate = onecore_rate(neutral, ONECORE_RATE_MAX);
        if let Err(e) = self.synth.Options().and_then(|o| o.SetSpeakingRate(rate)) {
            eprintln!("[tts] SetSpeakingRate({rate}) failed: {e}");
        }
    }

    fn set_volume(&mut self, neutral: u32) {
        if let Err(e) = self.synth.Options().and_then(|o| o.SetAudioVolume(onecore_volume(neutral))) {
            eprintln!("[tts] SetAudioVolume failed: {e}");
        }
    }

    fn speak(&mut self, id: u32, text: &str, words: bool) -> bool {
        if text.is_empty() {
            return false;
        }
        // Read when the synthesis starts, so it is set for each one. Failing leaves speech as it is.
        if let Err(e) = self.synth.Options().and_then(|o| o.SetIncludeWordBoundaryMetadata(words)) {
            eprintln!("[tts] SetIncludeWordBoundaryMetadata({words}) failed: {e}");
        }
        let op = match self.synth.SynthesizeTextToStreamAsync(&HSTRING::from(text)) {
            Ok(op) => op,
            Err(e) => {
                eprintln!("[tts] SynthesizeTextToStreamAsync failed: {e}");
                return false;
            }
        };
        let results = self.results.clone();
        let wake = self.wake.clone();
        let deliver: Arc<dyn Fn(Output) + Send + Sync> = Arc::new(move |output| {
            results.lock().unwrap_or_else(|e| e.into_inner()).push(Synthesized { id, output });
            wake.set();
        });
        let on_done = deliver.clone();
        let started = op.when(move |stream| match stream {
            Ok(stream) => read_stream(stream, words, on_done),
            Err(e) => on_done(Err(format!("synthesis failed: {e}"))),
        });
        if let Err(e) = started {
            eprintln!("[tts] watching the synthesis failed: {e}");
            return false;
        }
        self.queue.push_back(Entry { id, state: State::Synthesizing(op), started: Instant::now() });
        true
    }

    fn stop(&mut self) {
        for entry in self.queue.drain(..) {
            if let State::Synthesizing(op) = entry.state {
                let _ = op.Cancel();
            }
        }
        if let Some(playing) = self.playing.take() {
            playing.player.stop();
        }
        self.results.lock().unwrap_or_else(|e| e.into_inner()).clear();
        // Stopped utterances are never reported.
        self.finished.clear();
        self.words.clear();
    }

    fn take_finished(&mut self) -> Vec<u32> {
        self.advance();
        std::mem::take(&mut self.finished)
    }

    fn take_words(&mut self) -> Vec<(u32, WordSpan)> {
        self.advance();
        std::mem::take(&mut self.words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Threading::WaitForSingleObject;

    fn cue(time: i64, start: u32, len: u32) -> WordCue {
        WordCue { time, span: WordSpan { start, len } }
    }

    #[test]
    fn a_cue_becomes_a_span() {
        // The end is the offset of the last character.
        assert_eq!(word_cue(7, Some(3), Some(6)), Some(cue(7, 3, 4)));
        assert_eq!(word_cue(0, Some(0), Some(0)), Some(cue(0, 0, 1)));
    }

    #[test]
    fn a_cue_with_no_or_reversed_positions_is_dropped() {
        assert_eq!(word_cue(0, None, Some(3)), None);
        assert_eq!(word_cue(0, Some(3), None), None);
        assert_eq!(word_cue(0, Some(3), Some(2)), None);
        assert_eq!(word_cue(0, Some(-1), Some(2)), None);
    }

    #[test]
    fn cues_are_due_once_their_time_has_played() {
        let mut cues = VecDeque::from([cue(100, 0, 1), cue(200, 2, 1), cue(300, 4, 1)]);
        assert!(take_due(&mut cues, 99).is_empty());
        assert_eq!(take_due(&mut cues, 200), [WordSpan { start: 0, len: 1 }, WordSpan { start: 2, len: 1 }]);
        assert!(take_due(&mut cues, 200).is_empty(), "each is given once");
        assert_eq!(take_due(&mut cues, 1000), [WordSpan { start: 4, len: 1 }]);
    }

    /// ADR 0030's stop condition: the default voice marks words, and their offsets are UTF-16
    /// positions past an "é" and an emoji. Needs OneCore voices; plays nothing:
    /// `cargo test -p cv-tts onecore_word -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn onecore_word_cues_match_utf16_positions() {
        const TEXT: &str = "The café is open 😀 until late, says René today.";
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        {
            let mut backend = OneCoreBackend::new().unwrap();
            let default = backend.default_voice().expect("a default voice");
            println!("default voice {}", default.id);
            let units: Vec<u16> = TEXT.encode_utf16().collect();
            for voice in backend.voices() {
                assert!(backend.set_voice(&voice.id));
                assert!(backend.speak(1, TEXT, true));
                unsafe { WaitForSingleObject(backend.wake_handle(), 10_000) };
                let result = backend.results.lock().unwrap().pop().expect("a result");
                backend.stop();
                let (_, cues) = result.output.expect("synthesis succeeded");
                println!("{} ({}): {} cues", voice.name, voice.language, cues.len());
                let words: Vec<String> = cues
                    .iter()
                    .map(|c| {
                        let (start, len) = (c.span.start as usize, c.span.len as usize);
                        let word = units.get(start..start + len).map(String::from_utf16_lossy);
                        println!("  {:>6} ms {start:>3}+{len:<2} {word:?}", c.time / 10_000);
                        word.unwrap_or_default()
                    })
                    .collect();
                if voice.id == default {
                    for word in ["The", "café", "is", "open", "until", "late", "says", "René", "today"] {
                        assert!(words.iter().any(|w| w == word), "{word} is not among {words:?}");
                    }
                }
            }
        }
        unsafe { CoUninitialize() };
    }

    /// Needs OneCore voices installed; plays nothing: `cargo test -p cv-tts -- --ignored`.
    #[test]
    #[ignore]
    fn onecore_lists_voices_and_synthesizes_without_playing() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        {
            let mut backend = OneCoreBackend::new().unwrap();
            let voices = backend.voices();
            assert!(!voices.is_empty());
            assert!(voices.iter().all(|v| v.id.engine == Engine::OneCore && !v.name.is_empty()));
            assert!(backend.default_voice().is_some_and(|d| voices.iter().any(|v| v.id == d)));
            assert!(backend.set_voice(&voices[0].id));
            assert!(!backend.speak(1, "", false));
            assert!(backend.speak(2, "Hello.", false));
            assert!(backend.oldest_synthesis().is_some());
            // Wait for the synthesis (no playback: take_finished is not called).
            unsafe { WaitForSingleObject(backend.wake_handle(), 10_000) };
            let results = backend.results.lock().unwrap();
            let done = results.iter().find(|r| r.id == 2).expect("a result for id 2");
            let (bytes, cues) = done.output.as_ref().expect("synthesis succeeded");
            assert!(cues.is_empty(), "no words were asked for");
            let wav = parse_wav(bytes).expect("a 16-bit PCM WAV");
            assert!(!wav.data.is_empty());
        }
        unsafe { CoUninitialize() };
    }
}

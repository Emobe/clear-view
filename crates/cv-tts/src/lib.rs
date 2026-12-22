//! Speech engines (ADR 0012) and the speech thread (ADR 0013). Two backends behind one interface,
//! [`SpeechBackend`]: the SAPI 5 backend (8.7b) and the OneCore backend with WASAPI playback
//! (8.7c), and [`Engines`], which puts them behind one voice list. A backend lists voices, picks
//! one, sets rate and volume, speaks one string at a time and stops. None of them owns a thread:
//! the speech thread ([`spawn_speech`], 8.8b) owns the backends and waits on their handles.
//!
//! The interface uses cv-core voice types and no Windows types, so a Linux backend can implement
//! it later. The caller initialises COM (multithreaded) on the thread that uses a backend.

mod engines;
mod event;
mod onecore;
mod speech;
mod wasapi;
mod wav;

pub use engines::{Engines, display_language};
pub use onecore::OneCoreBackend;
pub use speech::{SpeechHandle, spawn_speech};

use cv_core::WordSpan;
use cv_core::voice::{Engine, VoiceId, VoiceInfo, sapi_rate, sapi_volume};
use windows::{
    Win32::Foundation::HANDLE,
    Win32::Globalization::LCIDToLocaleName,
    Win32::Media::Speech::{
        ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SPCAT_VOICES, SPEI_END_INPUT_STREAM,
        SPEI_START_INPUT_STREAM, SPEI_WORD_BOUNDARY, SPEVENT, SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK,
        SpObjectToken, SpObjectTokenCategory, SpVoice,
    },
    Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
    core::{HSTRING, IUnknown, PCWSTR, PWSTR},
};

/// What the speech thread needs from an engine (ADR 0012, ADR 0013).
///
/// Utterance ids are the caller's: `speak` is given one, and `take_finished` reports it back. The
/// caller keeps them unique. `take_finished` and `take_words` do not block, but they are also what
/// moves OneCore along (collecting synthesis, feeding the audio device), so call them each time a wait handle of
/// the backend is signalled and at least every few tens of milliseconds while audio plays.
pub trait SpeechBackend {
    /// Every installed voice of this engine.
    fn voices(&self) -> Vec<VoiceInfo>;
    /// Speaks with `voice` from the next utterance. False if it is not this engine's voice or the
    /// engine refuses it.
    fn set_voice(&mut self, voice: &VoiceId) -> bool;
    /// Neutral rate 0 to 100 (cv-core `voice`), applied from the next utterance.
    fn set_rate(&mut self, neutral: u32);
    /// Neutral volume 0 to 100 (cv-core `voice`), applied from the next utterance.
    fn set_volume(&mut self, neutral: u32);
    /// Queues `text` as utterance `id`; several calls play in order. `words` asks for its words in
    /// [`take_words`](Self::take_words); an engine may report them unasked. False for empty text or
    /// if the engine refuses it.
    fn speak(&mut self, id: u32, text: &str, words: bool) -> bool;
    /// Stops what is speaking and discards what is queued. Discarded ids are never reported, nor
    /// their words.
    fn stop(&mut self);
    /// The ids whose speech has ended since the last call.
    fn take_finished(&mut self) -> Vec<u32>;
    /// The words speech has reached since the last call, oldest first, each with its utterance's id
    /// (ADR 0030). Call it before `take_finished`: a word is only of use while its utterance is
    /// still the one speaking.
    fn take_words(&mut self) -> Vec<(u32, WordSpan)>;
}

/// One utterance given to SAPI and not yet reported finished.
struct Stream {
    number: u32,
    id: u32,
    started: bool,
}

/// Maps SAPI's stream numbers to the caller's ids.
///
/// SAPI uses a number again once nothing is queued, so the first utterance after a stop usually
/// has the stopped one's number, and the stopped one's end event can still arrive. An end counts
/// only after the start of the same stream, so that late end is not taken for the new utterance's
/// (B-010).
#[derive(Default)]
struct Streams(Vec<Stream>);

impl Streams {
    fn insert(&mut self, number: u32, id: u32) {
        self.0.push(Stream { number, id, started: false });
    }

    fn start(&mut self, number: u32) {
        if let Some(stream) = self.0.iter_mut().find(|s| s.number == number) {
            stream.started = true;
        }
    }

    /// The caller's id for a started stream. None as for [`end`](Self::end), so a stopped
    /// utterance's late words are not taken for the new one's.
    fn started(&self, number: u32) -> Option<u32> {
        self.0.iter().find(|s| s.number == number && s.started).map(|s| s.id)
    }

    /// The caller's id for a started stream, forgetting it. None if the stream is not known, for
    /// example after `clear`, or has not started.
    fn end(&mut self, number: u32) -> Option<u32> {
        let at = self.0.iter().position(|s| s.number == number && s.started)?;
        Some(self.0.remove(at).id)
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

/// `SPFEI_FLAGCHECK`: SAPI wants these two reserved bits set in every interest mask.
const SPFEI_FLAGCHECK: u64 = (1 << 30) | (1 << 33);
const LOCALE_NAME_MAX_LENGTH: usize = 85;

/// Interest mask for the given `SPEVENTENUM` ids (the `SPFEI` macro).
fn event_interest(ids: &[i32]) -> u64 {
    ids.iter().fold(SPFEI_FLAGCHECK, |mask, id| mask | (1u64 << id))
}

/// The event id in an `SPEVENT`: the low 16 bits of its first bitfield word.
fn event_id(bitfield: i32) -> i32 {
    bitfield & 0xFFFF
}

/// The word in a `SPEI_WORD_BOUNDARY` event: its length is in `wParam` and its position in
/// `lParam` (SPEVENTENUM). None if they make no sense.
fn word_span(wparam: usize, lparam: isize) -> Option<WordSpan> {
    Some(WordSpan { start: u32::try_from(lparam).ok()?, len: u32::try_from(wparam).ok()? })
}

/// One event from SAPI's queue.
struct SapiEvent {
    id: i32,
    stream: u32,
    wparam: usize,
    lparam: isize,
}

/// The LCIDs in a voice token's `Language` attribute: hex numbers separated by `;`, for example
/// "409;9". Entries that are not hex are skipped.
fn parse_lcids(value: &str) -> Vec<u32> {
    value.split(';').filter_map(|part| u32::from_str_radix(part.trim(), 16).ok()).collect()
}

/// The last part of a token id, used as the name when a token has none:
/// `HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices\Tokens\TTS_MS_EN-US_ZIRA_11.0` gives
/// `TTS_MS_EN-US_ZIRA_11.0`.
fn name_from_id(id: &str) -> &str {
    id.rsplit('\\').next().unwrap_or(id)
}

pub(crate) fn lcid_to_tag(lcid: u32) -> Option<String> {
    let mut buf = [0u16; LOCALE_NAME_MAX_LENGTH];
    let len = unsafe { LCIDToLocaleName(lcid, Some(&mut buf), 0) };
    // The length includes the terminating zero; zero means the LCID is unknown.
    (len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
}

/// Takes the text of a COM-allocated string and frees it.
fn take_pwstr(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let text = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    text
}

fn token_string(token: &ISpObjectToken, value_name: PCWSTR) -> Option<String> {
    take_pwstr(unsafe { token.GetStringValue(value_name) }.ok()?)
}

fn token_language(token: &ISpObjectToken) -> String {
    let language = unsafe { token.OpenKey(windows::core::w!("Attributes")) }
        .ok()
        .and_then(|key| take_pwstr(unsafe { key.GetStringValue(windows::core::w!("Language")) }.ok()?));
    language
        .and_then(|value| parse_lcids(&value).into_iter().find_map(lcid_to_tag))
        .unwrap_or_default()
}

fn voice_info(token: &ISpObjectToken) -> Option<VoiceInfo> {
    let id = take_pwstr(unsafe { token.GetId() }.ok()?)?;
    let name = token_string(token, PCWSTR::null()).unwrap_or_else(|| name_from_id(&id).to_string());
    Some(VoiceInfo {
        language: token_language(token),
        id: VoiceId { engine: Engine::Sapi, id },
        name,
    })
}

/// The SAPI 5 engine (`ISpVoice`). Speech is asynchronous: `speak` returns at once, and
/// `take_finished` reports the ids whose speech has ended.
pub struct SapiBackend {
    voice: ISpVoice,
    streams: Streams,
    /// Reports not taken yet.
    finished: Vec<u32>,
    words: Vec<(u32, WordSpan)>,
}

impl SapiBackend {
    /// Creates the voice on the default audio output. COM must already be initialised.
    pub fn new() -> Result<Self, String> {
        let voice: ISpVoice = unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL) }
            .map_err(|e| format!("CoCreateInstance ISpVoice failed: {e}"))?;
        unsafe {
            // The default audio device (ADR 0012).
            voice
                .SetOutput(None::<&IUnknown>, true)
                .map_err(|e| format!("SetOutput failed: {e}"))?;
            let interest =
                event_interest(&[SPEI_START_INPUT_STREAM.0, SPEI_END_INPUT_STREAM.0, SPEI_WORD_BOUNDARY.0]);
            voice.SetInterest(interest, interest).map_err(|e| format!("SetInterest failed: {e}"))?;
            voice.SetNotifyWin32Event().map_err(|e| format!("SetNotifyWin32Event failed: {e}"))?;
        }
        Ok(Self { voice, streams: Streams::default(), finished: Vec::new(), words: Vec::new() })
    }

    /// Signalled when SAPI has an event to report. Wait on it and call `take_finished`.
    pub fn wait_handle(&self) -> HANDLE {
        unsafe { self.voice.GetNotifyEventHandle() }
    }

    /// Takes every event SAPI has queued, oldest first.
    fn take_events(&self) -> Vec<SapiEvent> {
        let mut out = Vec::new();
        loop {
            let mut events = [SPEVENT::default(); 8];
            let mut fetched = 0u32;
            let got = unsafe { self.voice.GetEvents(events.len() as u32, events.as_mut_ptr(), &mut fetched) };
            if got.is_err() || fetched == 0 {
                return out;
            }
            out.extend(events[..fetched as usize].iter().map(|e| SapiEvent {
                id: event_id(e._bitfield),
                stream: e.ulStreamNum,
                wparam: e.wParam.0,
                lparam: e.lParam.0,
            }));
        }
    }

    /// Sorts SAPI's queued events into `finished` and `words`.
    fn drain(&mut self) {
        for event in self.take_events() {
            if event.id == SPEI_START_INPUT_STREAM.0 {
                self.streams.start(event.stream);
            } else if event.id == SPEI_END_INPUT_STREAM.0 {
                self.finished.extend(self.streams.end(event.stream));
            } else if event.id == SPEI_WORD_BOUNDARY.0
                && let Some(id) = self.streams.started(event.stream)
                && let Some(span) = word_span(event.wparam, event.lparam)
            {
                self.words.push((id, span));
            }
        }
    }
}

impl SpeechBackend for SapiBackend {
    /// In the order SAPI lists them.
    fn voices(&self) -> Vec<VoiceInfo> {
        let mut out = Vec::new();
        let category: ISpObjectTokenCategory =
            match unsafe { CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL) } {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("[tts] voice category failed: {e}");
                    return out;
                }
            };
        let tokens = unsafe {
            category
                .SetId(SPCAT_VOICES, false)
                .and_then(|()| category.EnumTokens(PCWSTR::null(), PCWSTR::null()))
        };
        let tokens = match tokens {
            Ok(t) => t,
            Err(e) => {
                eprintln!("[tts] voice list failed: {e}");
                return out;
            }
        };
        loop {
            let mut token: Option<ISpObjectToken> = None;
            let mut fetched = 0u32;
            if unsafe { tokens.Next(1, &mut token, Some(&mut fetched)) }.is_err() || fetched == 0 {
                break;
            }
            if let Some(info) = token.as_ref().and_then(voice_info) {
                out.push(info);
            }
        }
        out
    }

    fn set_voice(&mut self, voice: &VoiceId) -> bool {
        if voice.engine != Engine::Sapi {
            return false;
        }
        let result = (|| -> windows::core::Result<()> {
            let token: ISpObjectToken = unsafe { CoCreateInstance(&SpObjectToken, None, CLSCTX_ALL) }?;
            unsafe {
                token.SetId(SPCAT_VOICES, &HSTRING::from(voice.id.as_str()), false)?;
                self.voice.SetVoice(&token)
            }
        })();
        if let Err(e) = &result {
            eprintln!("[tts] set voice {} failed: {e}", voice.id);
        }
        result.is_ok()
    }

    fn set_rate(&mut self, neutral: u32) {
        if let Err(e) = unsafe { self.voice.SetRate(sapi_rate(neutral)) } {
            eprintln!("[tts] SetRate failed: {e}");
        }
    }

    fn set_volume(&mut self, neutral: u32) {
        if let Err(e) = unsafe { self.voice.SetVolume(sapi_volume(neutral)) } {
            eprintln!("[tts] SetVolume failed: {e}");
        }
    }

    /// Several calls queue in order; stopping first is the caller's rule (ADR 0013). SAPI reports
    /// words for every utterance, asked for or not.
    fn speak(&mut self, id: u32, text: &str, _words: bool) -> bool {
        if text.is_empty() {
            return false;
        }
        let mut stream = 0u32;
        // Never markup: text that starts with `<` is spoken as it is (ADR 0028).
        let flags = SPF_ASYNC.0 | SPF_IS_NOT_XML.0;
        let result =
            unsafe { self.voice.Speak(&HSTRING::from(text), flags as u32, Some(&mut stream)) };
        match result {
            Ok(()) => {
                self.streams.insert(stream, id);
                true
            }
            Err(e) => {
                eprintln!("[tts] Speak failed: {e}");
                false
            }
        }
    }

    fn stop(&mut self) {
        let result = unsafe {
            self.voice.Speak(PCWSTR::null(), SPF_PURGEBEFORESPEAK.0 as u32, None)
        };
        if let Err(e) = result {
            eprintln!("[tts] stop failed: {e}");
        }
        // What SAPI has queued by now is about the purged streams, whose numbers the next `speak`
        // uses again. An end that arrives later still is refused by `Streams`.
        self.take_events();
        self.streams.clear();
        self.finished.clear();
        self.words.clear();
    }

    fn take_finished(&mut self) -> Vec<u32> {
        self.drain();
        std::mem::take(&mut self.finished)
    }

    fn take_words(&mut self) -> Vec<(u32, WordSpan)> {
        self.drain();
        std::mem::take(&mut self.words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

    #[test]
    fn interest_sets_the_flag_check_bits_and_the_events() {
        let mask = event_interest(&[SPEI_START_INPUT_STREAM.0, SPEI_END_INPUT_STREAM.0, SPEI_WORD_BOUNDARY.0]);
        assert_eq!(mask, (1 << 1) | (1 << 2) | (1 << 5) | (1 << 30) | (1 << 33));
        assert_eq!(event_interest(&[]), SPFEI_FLAGCHECK);
    }

    #[test]
    fn an_end_after_its_start_gives_the_id_once() {
        let mut streams = Streams::default();
        streams.insert(1, 100);
        streams.start(1);
        assert_eq!(streams.end(1), Some(100));
        assert_eq!(streams.end(1), None);
        assert_eq!(streams.end(9), None, "never given out");
    }

    /// B-010: a stopped utterance and the next one, both stream 1.
    #[test]
    fn an_end_without_a_start_is_ignored() {
        let mut streams = Streams::default();
        streams.insert(1, 100);
        streams.start(1);
        streams.clear();
        streams.insert(1, 101);
        assert_eq!(streams.end(1), None, "the stopped utterance's end, arriving late");
    }

    #[test]
    fn the_real_end_still_counts_after_a_stale_one() {
        let mut streams = Streams::default();
        streams.insert(1, 101);
        assert_eq!(streams.end(1), None);
        streams.start(1);
        assert_eq!(streams.end(1), Some(101));
    }

    #[test]
    fn queued_streams_finish_in_order() {
        let mut streams = Streams::default();
        streams.insert(1, 100);
        streams.insert(2, 101);
        streams.start(1);
        assert_eq!(streams.end(2), None, "not started yet");
        assert_eq!(streams.end(1), Some(100));
        streams.start(2);
        assert_eq!(streams.end(2), Some(101));
    }

    #[test]
    fn cleared_streams_map_to_nothing() {
        let mut streams = Streams::default();
        streams.insert(1, 100);
        streams.clear();
        streams.start(1);
        assert_eq!(streams.end(1), None);
    }

    #[test]
    fn a_sapi_word_event_becomes_a_span() {
        assert_eq!(word_span(4, 10), Some(WordSpan { start: 10, len: 4 }));
        assert_eq!(word_span(4, -1), None);
    }

    /// As B-010: the stopped utterance's words must not count for the next one, also stream 1.
    #[test]
    fn a_word_before_its_streams_start_is_ignored() {
        let mut streams = Streams::default();
        streams.insert(1, 101);
        assert_eq!(streams.started(1), None);
        streams.start(1);
        assert_eq!(streams.started(1), Some(101));
        assert_eq!(streams.end(1), Some(101));
        assert_eq!(streams.started(1), None, "over");
    }

    #[test]
    fn event_id_is_the_low_sixteen_bits() {
        assert_eq!(event_id(0x0001_0002), 2);
        assert_eq!(event_id(2), 2);
    }

    #[test]
    fn lcids_are_hex_and_semicolon_separated() {
        assert_eq!(parse_lcids("409"), vec![0x409]);
        assert_eq!(parse_lcids("809;9"), vec![0x809, 0x9]);
        assert_eq!(parse_lcids(" 409 ; x ;;"), vec![0x409]);
        assert!(parse_lcids("").is_empty());
    }

    #[test]
    fn a_name_falls_back_to_the_last_part_of_the_id() {
        assert_eq!(
            name_from_id(r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices\Tokens\TTS_MS_EN-US_ZIRA_11.0"),
            "TTS_MS_EN-US_ZIRA_11.0"
        );
        assert_eq!(name_from_id("plain"), "plain");
    }

    #[test]
    fn lcids_become_language_tags() {
        assert_eq!(lcid_to_tag(0x809).as_deref(), Some("en-GB"));
        assert_eq!(lcid_to_tag(0x409).as_deref(), Some("en-US"));
    }

    /// Needs SAPI voices installed: `cargo test -p cv-tts -- --ignored`.
    #[test]
    #[ignore]
    fn sapi_lists_voices() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        {
            let mut backend = SapiBackend::new().unwrap();
            let voices = backend.voices();
            assert!(!voices.is_empty());
            assert!(voices.iter().all(|v| v.id.engine == Engine::Sapi && !v.name.is_empty()));
            assert!(backend.set_voice(&voices[0].id));
            assert!(!backend.speak(1, "", false));
        }
        unsafe { CoUninitialize() };
    }
}

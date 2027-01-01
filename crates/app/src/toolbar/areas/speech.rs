//! Speech settings: the voice, how loud, how fast and how much it says.

use cv_core::Verbosity;
use cv_core::voice::{SpeechState, VoiceId, voice_list_label, voice_note};
use egui::{Ui, vec2};

use crate::toolbar::{Frame, Request, look, widgets};
use crate::toolbar::widgets::Number;

/// The button that shows the other voices, and then their group.
const MORE: &str = "More voices";

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    voices(ui, frame);
    ui.add_enabled_ui(frame.s.tts_enabled, |ui| {
        let s = &mut *frame.s;
        for (name, value) in [("Volume", &mut s.tts_volume), ("Speed", &mut s.tts_rate_neutral)] {
            widgets::slider(ui, value, 0..=100, &Number::new(name, 5.0, 20.0, ""));
        }
        widgets::choices(ui, "How much it says", &mut s.tts_verbosity, &Verbosity::ALL.map(|v| (v, v.label())));
        ui.horizontal_wrapped(|ui| {
            for (name, request) in [("Test voice", Request::TestVoice), ("Stop", Request::StopSpeech)] {
                let size = vec2(150.0, look::STEP.y);
                if widgets::first(widgets::text_button(ui, name, size, name, name, false)).clicked() {
                    frame.asked.push(request);
                }
            }
        });
    });
}

/// The installed voices and a note about them (ADR 0012). They can be chosen only while speech is on,
/// because the engines, and so the list, exist only then. The toolbar asks for a new list when the
/// area opens. Those of other languages wait behind a button (ADR 0078), and are a group of their own
/// then, so that the keyboard can come to one without choosing it.
fn voices(ui: &mut Ui, frame: &mut Frame) {
    let status = frame.around.speech;
    let place = |id: &Option<VoiceId>| status.voices.iter().position(|v| Some(&v.id) == id.as_ref());
    // The chosen one, also before the speech thread has changed to it.
    let now = place(&frame.s.tts_voice).or_else(|| place(&status.speaking_with));
    let (first, rest) = frame.voice_list.parts(status, frame.s.tts_voice.as_ref());
    if !status.voices.is_empty() {
        ui.add_enabled_ui(frame.s.tts_enabled && status.state == SpeechState::On, |ui| {
            let mut voice = now;
            let mut group = |ui: &mut Ui, name, part: &[usize]| {
                let labels: Vec<_> = part.iter().map(|at| voice_list_label(&status.voices[*at], status)).collect();
                let all: Vec<_> = part.iter().zip(&labels).map(|(at, label)| (Some(*at), label.as_str())).collect();
                widgets::choices(ui, name, &mut voice, &all)
            };
            let mut picked = group(ui, "Voice", &first);
            if !rest.is_empty() && frame.voice_list.more {
                // The button that was pressed is gone, and had the focus.
                if ui.memory(|m| m.has_focus(widgets::id(MORE))) {
                    widgets::focus_the_first(ui.ctx());
                }
                picked |= group(ui, MORE, &rest);
            } else if !rest.is_empty() {
                let name = format!("{MORE}, {}", rest.len());
                let size = vec2(180.0, look::STEP.y);
                if widgets::first(widgets::text_button(ui, MORE, size, &name, &name, false)).clicked() {
                    frame.voice_list.more = true;
                }
            }
            // Also the one that is used already: it may stand in for a saved voice that is gone.
            if let (true, Some(at)) = (picked, voice) {
                frame.s.tts_voice = Some(status.voices[at].id.clone());
            }
        });
    }
    // With speech switched off the thread publishes Off, whose note says to turn it on.
    if let Some(note) = voice_note(status).filter(|_| failure(frame).is_none()) {
        ui.label(note);
    }
}

/// Why nothing is heard although speech is on. It shows with the settings closed too.
pub fn failure(frame: &Frame) -> Option<String> {
    use SpeechState::{Failed, NoUsableVoice, NoVoices};
    let status = frame.around.speech;
    let failed = frame.s.tts_enabled && matches!(status.state, NoVoices | NoUsableVoice | Failed);
    voice_note(status).filter(|_| failed)
}

//! Settings persistence: JSON in the user config dir.
//!
//! `cv-core` owns the shape of the data (serde derives, `sanitize`); this module owns the file.
//! `enabled` is never written (see `AppState`): the magnifier starts off, or on when `start_magnified`
//! says so (ADR 0082).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::thread::JoinHandle;
use std::time::Duration;

use cv_core::voice::neutral_rate_from_legacy;
use cv_core::{AppState, SharedState};
use serde_json::{Map, Value};

/// Settings by their name in the file.
pub type Settings = Map<String, Value>;

/// Names of older versions that mean nothing any more: dropped, where any other name we don't know is
/// kept. `tts_rate`: see `parse`. `enabled` was never written, and must not be kept if someone did.
const DROPPED: [&str; 3] = ["tts_rate", "tts_hover_enabled", "enabled"];

const DIR_NAME: &str = "clear-view";
const FILE_NAME: &str = "settings.json";
const POLL: Duration = Duration::from_millis(250);

/// `%APPDATA%\clear-view\settings.json` on Windows. `None` if the config dir cannot be found.
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(DIR_NAME).join(FILE_NAME))
}

/// What `load` found (ADR 0039).
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub state: AppState,
    /// Defaults were used for the whole state: no config dir, no file, a file that could not be
    /// read, or an invalid file. False whenever a file was parsed. app says the first-launch line
    /// from it.
    pub fresh: bool,
    /// Settings in the file that this version does not know, from a newer one. `spawn_saver` writes
    /// them back, so that going back a version loses nothing.
    pub unknown: Settings,
}

impl Loaded {
    fn fresh() -> Self {
        Self { state: AppState::default(), fresh: true, unknown: Settings::new() }
    }
}

/// Load settings, falling back to defaults. Never fails: problems are logged to stderr.
pub fn load() -> Loaded {
    match config_path() {
        Some(path) => load_from(&path),
        None => {
            eprintln!("[settings] no config dir; settings will not be saved");
            Loaded::fresh()
        }
    }
}

fn load_from(path: &Path) -> Loaded {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::fresh(),
        Err(e) => {
            eprintln!("[settings] cannot read {}: {e}; using defaults", path.display());
            return Loaded::fresh();
        }
    };

    match parse(&text) {
        Ok((mut state, unknown)) => {
            state.sanitize();
            state.enabled = state.start_magnified;
            Loaded { state, fresh: false, unknown }
        }
        Err(e) => {
            // Keep the unreadable file instead of overwriting it with defaults.
            let bad = path.with_extension("json.bad");
            match std::fs::rename(path, &bad) {
                Ok(()) => eprintln!(
                    "[settings] {} is invalid ({e}); moved to {}, using defaults",
                    path.display(),
                    bad.display()
                ),
                Err(re) => eprintln!(
                    "[settings] {} is invalid ({e}) and could not be moved ({re}); using defaults",
                    path.display()
                ),
            }
            Loaded::fresh()
        }
    }
}

/// Reads a settings file. One that is no JSON object is an error. Within one, a value that can't be
/// read, such as a choice of a newer version, resets that one setting and nothing else. Its name is
/// logged, never its value. Returns the settings with unknown names apart.
///
/// Values written by older versions are moved to where they live now: before roadmap 8.9 the speech
/// rate was `tts_rate`, SAPI's -10 to 10. It is now the neutral `tts_rate_neutral`, 0 to 100 (ADR 0012): the old value becomes `(old + 10) × 5`. A file that
/// already has the new key keeps it. The old key is dropped either way, so it is never written
/// again. A `tts_rate` that is not a whole number is ignored and the default applies.
fn parse(text: &str) -> serde_json::Result<(AppState, Settings)> {
    let Value::Object(mut read) = serde_json::from_str(text)? else {
        return Err(serde::de::Error::custom("not a list of settings"));
    };
    if let Some(old) = read.get("tts_rate").and_then(Value::as_i64)
        && !read.contains_key("tts_rate_neutral")
    {
        let old = old.clamp(-10, 10) as i32;
        read.insert("tts_rate_neutral".into(), neutral_rate_from_legacy(old).into());
    }
    // Every name this version writes.
    let known = serde_json::to_value(AppState::default())?;
    let (mut good, mut unknown) = (Settings::new(), Settings::new());
    for (name, value) in read {
        if known.get(&name).is_none() {
            if !DROPPED.contains(&name.as_str()) {
                unknown.insert(name, value);
            }
            continue;
        }
        let alone = Settings::from_iter([(name.clone(), value.clone())]);
        if serde_json::from_value::<AppState>(alone.into()).is_ok() {
            good.insert(name, value);
        } else {
            eprintln!("[settings] the value of {name} can't be read; it goes back to its default");
        }
    }
    if !unknown.is_empty() {
        let names: Vec<_> = unknown.keys().map(String::as_str).collect();
        eprintln!("[settings] not known to this version, and kept: {}", names.join(", "));
    }
    Ok((serde_json::from_value(good.into())?, unknown))
}

/// The file as it is written.
#[derive(serde::Serialize)]
struct File<'a> {
    #[serde(flatten)]
    state: &'a AppState,
    #[serde(flatten)]
    unknown: &'a Settings,
}

/// Write via a temp file and rename, so a kill mid-write cannot leave a half-written file.
fn save_to(path: &Path, state: &AppState, unknown: &Settings) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(&File { state, unknown }).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

/// The state as it would be saved: `enabled` is not persisted, so ignore it when comparing.
fn persisted_view(state: &SharedState) -> AppState {
    let mut s = state.read().clone();
    s.enabled = false;
    s
}

/// Saver thread: every `POLL`, writes the state if it differs from what was last written,
/// and once more after `shutdown` is set. `unknown`: [`Loaded::unknown`]. Join it from `main` after the UI returns.
pub fn spawn_saver(state: SharedState, unknown: Settings, shutdown: Arc<AtomicBool>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let Some(path) = config_path() else { return };

        // If there is no file yet, the first pass creates it. Otherwise the state we hold is
        // what was just loaded, so there is nothing to write until it changes.
        let mut last: Option<AppState> = path.exists().then(|| persisted_view(&state));

        loop {
            let stop = shutdown.load(Ordering::Relaxed);
            let now = persisted_view(&state);
            if last.as_ref() != Some(&now) {
                if let Err(e) = save_to(&path, &now, &unknown) {
                    eprintln!("[settings] cannot save {}: {e}", path.display());
                }
                // Recorded even on failure, so a persistent error logs once per change, not per tick.
                last = Some(now);
            }
            if stop {
                break;
            }
            std::thread::sleep(POLL);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_core::{ColorFilter, DisplayMode, Edge};

    /// A fresh empty directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("clear-view-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join(FILE_NAME)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn save(path: &Path, state: &AppState) -> io::Result<()> {
        save_to(path, state, &Settings::new())
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = TempDir::new("missing");
        assert_eq!(load_from(&dir.file()).state, AppState::default());
    }

    /// ADR 0039: `fresh` when defaults were used for the whole state.
    #[test]
    fn a_missing_file_is_fresh() {
        let dir = TempDir::new("fresh-missing");
        assert_eq!(load_from(&dir.file()), Loaded::fresh());
    }

    #[test]
    fn an_invalid_file_is_fresh() {
        let dir = TempDir::new("fresh-invalid");
        std::fs::write(dir.file(), "{ not json").unwrap();
        assert_eq!(load_from(&dir.file()), Loaded::fresh());
    }

    /// A path that exists but cannot be read as a file (here a directory) also gives defaults.
    #[test]
    fn an_unreadable_file_is_fresh() {
        let dir = TempDir::new("fresh-unreadable");
        std::fs::create_dir_all(dir.file()).unwrap();
        assert_eq!(load_from(&dir.file()), Loaded::fresh());
    }

    #[test]
    fn a_valid_file_is_not_fresh() {
        let dir = TempDir::new("fresh-valid");
        for text in ["{}", r#"{"zoom": 3.0}"#, r#"{"tts_enabled": true}"#] {
            std::fs::write(dir.file(), text).unwrap();
            assert!(!load_from(&dir.file()).fresh, "{text}");
        }
        save(&dir.file(), &AppState::default()).unwrap();
        assert!(!load_from(&dir.file()).fresh, "a file the saver wrote");
    }

    /// Invariant 6 (ADR 0039): a saved choice is kept, and a file without the key loads speech on.
    #[test]
    fn it_starts_magnified_only_when_asked_to() {
        assert!(!load_text("start-old", r#"{"zoom": 3.0}"#).enabled);
        assert!(!load_text("start-off", r#"{"start_magnified": false, "enabled": true}"#).enabled);
        assert!(load_text("start-on", r#"{"start_magnified": true}"#).enabled);

        // Switched off later, it still starts magnified the next time.
        let dir = TempDir::new("start-saved");
        let state = AppState { start_magnified: true, enabled: false, ..AppState::default() };
        save_to(&dir.file(), &state, &Settings::new()).unwrap();
        assert!(load_from(&dir.file()).state.enabled);
    }

    #[test]
    fn saved_speech_off_stays_off() {
        let dir = TempDir::new("speech-off");
        std::fs::write(dir.file(), r#"{"tts_enabled": false}"#).unwrap();
        let loaded = load_from(&dir.file());
        assert!(!loaded.state.tts_enabled);
        assert!(!loaded.fresh);
        // As the saver writes it, with every field.
        save(&dir.file(), &AppState { tts_enabled: false, ..AppState::default() }).unwrap();
        assert!(!load_from(&dir.file()).state.tts_enabled);
        std::fs::write(dir.file(), r#"{"zoom": 3.0}"#).unwrap();
        assert!(load_from(&dir.file()).state.tts_enabled, "no key: the default");
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = TempDir::new("roundtrip");
        let state = AppState {
            zoom: 3.5,
            color_filter: ColorFilter::Greyscale,
            display_mode: DisplayMode::Docked(Edge::Bottom),
            panel_follows_monitor: true,
            tts_rate_neutral: 70,
            tts_volume: 30,
            last_edge: Edge::Bottom,
            last_filter: ColorFilter::Greyscale,
            ..AppState::default()
        };
        save(&dir.file(), &state).unwrap();
        assert_eq!(load_from(&dir.file()).state, state);
        assert!(!dir.0.join("settings.json.tmp").exists());
    }

    #[test]
    fn save_creates_missing_directory() {
        let dir = TempDir::new("mkdir");
        let path = dir.0.join("nested").join(FILE_NAME);
        save(&path, &AppState::default()).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn corrupt_file_is_kept_as_bad_and_defaults_used() {
        let dir = TempDir::new("corrupt");
        std::fs::write(dir.file(), "{ this is not json").unwrap();
        assert_eq!(load_from(&dir.file()).state, AppState::default());
        assert!(!dir.file().exists());
        assert_eq!(
            std::fs::read_to_string(dir.0.join("settings.json.bad")).unwrap(),
            "{ this is not json"
        );
    }

    #[test]
    fn out_of_range_values_are_clamped_on_load() {
        let dir = TempDir::new("clamp");
        std::fs::write(dir.file(), r#"{"zoom": 99, "panel_size": 0}"#).unwrap();
        let s = load_from(&dir.file()).state;
        assert_eq!(s.zoom, 20.0);
        assert_eq!(s.panel_size, 10);
    }

    #[test]
    fn pointer_settings_are_kept_across_a_save_and_load() {
        let dir = TempDir::new("pointer");
        let state = AppState {
            pointer_shape: false,
            pointer_size: 4.5,
            pointer_outline: 0.0,
            pointer_fill: [200, 10, 30],
            pointer_outline_colour: [0, 0, 0],
            ..AppState::default()
        };
        save(&dir.file(), &state).unwrap();
        assert_eq!(load_from(&dir.file()).state, state);
    }

    #[test]
    fn a_file_from_before_the_pointer_settings_loads_with_their_defaults() {
        let dir = TempDir::new("oldpointer");
        std::fs::write(dir.file(), r#"{"zoom": 6.0}"#).unwrap();
        let s = load_from(&dir.file()).state;
        assert_eq!(s, AppState { zoom: 6.0, ..AppState::default() });
        assert!(s.pointer_shape);
    }

    #[test]
    fn out_of_range_pointer_values_are_clamped_on_load() {
        let dir = TempDir::new("pointerclamp");
        std::fs::write(dir.file(), r#"{"pointer_size": 99, "pointer_outline": -4}"#).unwrap();
        let s = load_from(&dir.file()).state;
        assert_eq!(s.pointer_size, cv_core::POINTER_SIZE_MAX);
        assert_eq!(s.pointer_outline, 0.0);
    }

    fn load_text(name: &str, text: &str) -> AppState {
        let dir = TempDir::new(name);
        std::fs::write(dir.file(), text).unwrap();
        load_from(&dir.file()).state
    }

    #[test]
    fn an_old_rate_is_moved_to_the_neutral_scale() {
        // ADR 0012: (old + 10) x 5.
        for (old, neutral) in [(-10, 0), (0, 50), (4, 70), (10, 100)] {
            let s = load_text("oldrate", &format!(r#"{{"tts_rate": {old}}}"#));
            assert_eq!(s.tts_rate_neutral, neutral, "old rate {old}");
        }
    }

    #[test]
    fn an_out_of_range_or_odd_old_rate_does_not_stop_the_file_loading() {
        assert_eq!(load_text("rate-hi", r#"{"tts_rate": 99}"#).tts_rate_neutral, 100);
        assert_eq!(load_text("rate-lo", r#"{"tts_rate": -99}"#).tts_rate_neutral, 0);
        let default = AppState::default().tts_rate_neutral;
        assert_eq!(load_text("rate-text", r#"{"tts_rate": "fast"}"#).tts_rate_neutral, default);
        assert_eq!(load_text("rate-float", r#"{"tts_rate": 2.5}"#).tts_rate_neutral, default);
        assert_eq!(load_text("rate-null", r#"{"tts_rate": null}"#).tts_rate_neutral, default);
    }

    #[test]
    fn a_new_rate_wins_over_an_old_one() {
        let s = load_text("bothrates", r#"{"tts_rate": 10, "tts_rate_neutral": 20}"#);
        assert_eq!(s.tts_rate_neutral, 20);
    }

    #[test]
    fn a_new_rate_above_the_range_is_clamped_on_load() {
        assert_eq!(load_text("rate-new-hi", r#"{"tts_rate_neutral": 500}"#).tts_rate_neutral, 100);
    }

    #[test]
    fn a_file_without_a_rate_gets_the_normal_rate() {
        assert_eq!(load_text("norate", r#"{"zoom": 3.0}"#).tts_rate_neutral, 50);
    }

    #[test]
    fn a_file_with_the_removed_hover_setting_still_loads() {
        let s = load_text("hover", r#"{"zoom": 3.0, "tts_hover_enabled": false, "tts_enabled": true}"#);
        assert_eq!(s, AppState { zoom: 3.0, tts_enabled: true, ..AppState::default() });
    }

    #[test]
    fn the_old_keys_are_not_written_back() {
        let dir = TempDir::new("oldkeys");
        std::fs::write(dir.file(), r#"{"tts_rate": 4, "tts_hover_enabled": true}"#).unwrap();
        let state = load_from(&dir.file()).state;
        save(&dir.file(), &state).unwrap();
        let text = std::fs::read_to_string(dir.file()).unwrap();
        assert!(!text.contains("\"tts_rate\""), "{text}");
        assert!(!text.contains("tts_hover_enabled"), "{text}");
        assert_eq!(load_from(&dir.file()).state.tts_rate_neutral, 70);
    }

    #[test]
    fn the_speech_settings_are_kept_across_a_save_and_load() {
        let dir = TempDir::new("speech");
        let state = AppState {
            tts_enabled: true,
            tts_volume: 35,
            tts_rate_neutral: 85,
            tts_voice: Some(cv_core::VoiceId { engine: cv_core::Engine::OneCore, id: "v".into() }),
            tts_verbosity: cv_core::Verbosity::Full,
            tts_typing_echo: cv_core::TypingEchoMode::Words,
            last_typing_echo: cv_core::TypingEchoMode::Words,
            ..AppState::default()
        };
        save(&dir.file(), &state).unwrap();
        assert_eq!(load_from(&dir.file()).state, state);
    }

    #[test]
    fn following_keyboard_focus_is_kept_across_a_save_and_load() {
        let dir = TempDir::new("follow-focus");
        let state = AppState { follow_focus: true, ..AppState::default() };
        save(&dir.file(), &state).unwrap();
        assert!(load_from(&dir.file()).state.follow_focus);
        assert!(!load_text("nofollow", r#"{"zoom": 3.0}"#).follow_focus);
    }

    #[test]
    fn a_file_without_the_speech_detail_loads_the_default() {
        let s = load_text("noverbosity", r#"{"zoom": 3.0, "tts_enabled": true}"#);
        assert_eq!(s.tts_verbosity, cv_core::Verbosity::Normal);
        assert_eq!(s.tts_typing_echo, cv_core::TypingEchoMode::Characters);
        assert_eq!(s.zoom, 3.0);
    }

    /// Roadmap 15.3: what the toolbar's buttons go back to is kept while it is switched off.
    #[test]
    fn the_remembered_toolbar_values_are_kept_across_a_save_and_load() {
        let dir = TempDir::new("toolbar");
        let state = AppState {
            zoom: 1.0,
            tts_typing_echo: cv_core::TypingEchoMode::Off,
            tts_mouse_echo: cv_core::MouseEchoMode::Off,
            last_edge: Edge::Right,
            last_filter: ColorFilter::GreyscaleInverted,
            last_typing_echo: cv_core::TypingEchoMode::Both,
            last_mouse_echo: cv_core::MouseEchoMode::Line,
            last_zoom: 9.5,
            toolbar_size: cv_core::ToolbarSize::Largest,
            toolbar_contrast: cv_core::ToolbarContrast::Off,
            ..AppState::default()
        };
        save(&dir.file(), &state).unwrap();
        assert_eq!(load_from(&dir.file()).state, state);
    }

    /// Roadmap 21.3: the file of a newer version.
    #[test]
    fn a_value_we_do_not_know_resets_that_setting_only() {
        let s = load_text(
            "newer",
            r#"{"zoom": 7.0, "color_filter": "Sepia", "display_mode": {"Lens": 300}, "tts_volume": "loud",
                "pointer_fill": [1, 2], "tts_enabled": false, "pointer_size": 3.0}"#,
        );
        let want = AppState { zoom: 7.0, tts_enabled: false, pointer_size: 3.0, ..AppState::default() };
        assert_eq!(s, want);
    }

    #[test]
    fn a_bad_value_neither_moves_the_file_nor_counts_as_a_first_start() {
        let dir = TempDir::new("bad-value");
        std::fs::write(dir.file(), r#"{"zoom": "big", "tts_enabled": false}"#).unwrap();
        let loaded = load_from(&dir.file());
        assert!(!loaded.fresh && !loaded.state.tts_enabled);
        assert!(dir.file().exists() && !dir.0.join("settings.json.bad").exists());
    }

    #[test]
    fn every_setting_can_be_bad_by_itself() {
        let Value::Object(all) = serde_json::to_value(AppState::default()).unwrap() else { panic!() };
        for name in all.keys() {
            let (good, want) = match name.as_str() {
                "zoom" => ("panel_size", AppState { panel_size: 9, ..AppState::default() }),
                _ => ("zoom", AppState { zoom: 9.0, ..AppState::default() }),
            };
            let text = format!(r#"{{"{name}": {{"no": "such"}}, "{good}": {}}}"#, if good == "zoom" { "9.0" } else { "9" });
            let (state, unknown) = parse(&text).unwrap();
            assert_eq!(state, want, "{name}");
            assert!(unknown.is_empty(), "{name}");
        }
    }

    #[test]
    fn settings_we_do_not_know_are_written_back() {
        let dir = TempDir::new("unknown");
        std::fs::write(dir.file(), r#"{"zoom": 3.0, "lens_width": 300, "a_new_one": {"x": [1, null]}}"#).unwrap();
        let loaded = load_from(&dir.file());
        assert_eq!(loaded.unknown.len(), 2);
        let state = AppState { zoom: 4.0, ..loaded.state };
        save_to(&dir.file(), &state, &loaded.unknown).unwrap();
        let again = load_from(&dir.file());
        assert_eq!((again.state.zoom, &again.unknown), (4.0, &loaded.unknown));
        assert_eq!(again.unknown["a_new_one"], serde_json::json!({"x": [1, null]}));
    }

    #[test]
    fn a_file_that_is_no_list_of_settings_is_put_aside() {
        for (i, text) in ["[1, 2]", "3", "null", ""].into_iter().enumerate() {
            let dir = TempDir::new(&format!("no-object-{i}"));
            std::fs::write(dir.file(), text).unwrap();
            assert!(load_from(&dir.file()).fresh, "{text}");
            assert!(dir.0.join("settings.json.bad").exists(), "{text}");
        }
    }

    #[test]
    fn enabled_is_not_saved_or_loaded() {
        let dir = TempDir::new("enabled");
        save(&dir.file(), &AppState { enabled: true, ..AppState::default() }).unwrap();
        // Exact key: "tts_enabled" legitimately appears in the file.
        assert!(!std::fs::read_to_string(dir.file()).unwrap().contains("\"enabled\""));
        assert!(!load_from(&dir.file()).state.enabled);
        // Written by hand it is not taken for a setting of a newer version either.
        std::fs::write(dir.file(), r#"{"enabled": true}"#).unwrap();
        let loaded = load_from(&dir.file());
        assert!(!loaded.state.enabled && loaded.unknown.is_empty());
    }
}

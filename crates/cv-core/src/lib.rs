pub mod events;
pub mod focus;
pub mod geometry;
pub mod hotkeys;
pub mod picture;
pub mod read_again;
pub mod reading;
pub mod screen_text;
pub mod speech;
pub mod text_check;
pub mod text_walk;
pub mod toolbar;
pub mod tracking;
pub mod typing;
pub mod voice;
pub mod wording;

pub use events::{
    AppId, CaretSource, CoreEvent, EventHub, HiddenText, PointerTarget, PointerUnit, ReadNote, ReadProgress,
    WordSpan,
};
pub use focus::{
    Checked, Control, DialogNode, FocusFilter, FocusSource, Password, Position, ReadOutcome,
    Reading, Role, States, Value, WindowInfo,
};
pub use reading::ReadUnit;
pub use speech::{
    FocusMemory, Kind, Level, MouseEchoMode, PointerEcho, ReadCommand, SpeechOp, SpeechQueue, SpeechSettings, Utterance, utterances_for,
};
pub use tracking::{Following, Tracker};
pub use typing::{
    CaretRead, CaretUnit, GateReading, GateStep, KeyStroke, NavKey, NavKeyName, StrokeKey, TypedKey, TypingEcho,
    TypingEchoMode, TypingGate,
};
pub use voice::{Engine, SpeechState, SpeechStatus, VoiceChoice, VoiceId, VoiceInfo};
pub use wording::Verbosity;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

use voice::{NEUTRAL_MAX, NEUTRAL_RATE_NORMAL};

pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Raw BGRA8 pixel data, row-major, top-down.
    pub data: Vec<u8>,
    /// The monitor it shows: the captured output's `OutputInfo::idx` (ADR 0067).
    pub output: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum ColorFilter {
    #[default]
    None,
    Inverted,
    Greyscale,
    GreyscaleInverted,
}

impl ColorFilter {
    pub fn as_u32(self) -> u32 {
        match self {
            Self::None              => 0,
            Self::Inverted          => 1,
            Self::Greyscale         => 2,
            Self::GreyscaleInverted => 3,
        }
    }

    /// The toolbar's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::None              => "None",
            Self::Inverted          => "Inverted",
            Self::Greyscale         => "Greyscale",
            Self::GreyscaleInverted => "Greyscale inverted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Interpolation {
    Bilinear,
    /// Default: chosen by you after comparing the three modes at 10x and 20x (1.5).
    #[default]
    Bicubic,
    /// Sharp bilinear: texels drawn as flat blocks, edges blended over about 1 output pixel (ADR 0006).
    Sharp,
    /// cleanEdge edge smoothing: texels drawn as blocks with diagonal edges cut in (ADR 0006, 1.9).
    CleanEdge,
}

impl Interpolation {
    pub fn as_u32(self) -> u32 {
        match self {
            Self::Bilinear  => 0,
            Self::Bicubic   => 1,
            Self::Sharp     => 2,
            Self::CleanEdge => 3,
        }
    }

    /// Whether `AppState::sharpen_text` does anything in this mode (ADR 0058): it works on the
    /// blended picture, which Sharp and Smooth edges don't make.
    pub fn can_sharpen(self) -> bool {
        matches!(self, Self::Bilinear | Self::Bicubic)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum DisplayMode {
    #[default]
    Fullscreen,
    Docked(Edge),
}

impl DisplayMode {
    /// The toolbar's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Fullscreen           => "Full screen",
            Self::Docked(Edge::Top)    => "Docked top",
            Self::Docked(Edge::Bottom) => "Docked bottom",
            Self::Docked(Edge::Left)   => "Docked left",
            Self::Docked(Edge::Right)  => "Docked right",
        }
    }
}

pub const ZOOM_MIN: f32 = 1.0;
pub const ZOOM_MAX: f32 = 20.0;
/// Hotkey zoom step below `ZOOM_COARSE_FROM`.
pub const ZOOM_STEP_FINE: f32 = 0.5;
/// Hotkey zoom step from `ZOOM_COARSE_FROM` up.
pub const ZOOM_STEP_COARSE: f32 = 1.0;
/// Zoom at which the hotkey step changes from fine to coarse.
pub const ZOOM_COARSE_FROM: f32 = 4.0;

/// Docked panel size limits, as a percentage of the monitor dimension the panel spans
/// (ADR 0007).
pub const PANEL_SIZE_MIN: u32 = 10;
pub const PANEL_SIZE_MAX: u32 = 90;

/// Pointer size limits: output pixels per pixel of the cursor Windows draws (ADR 0010).
pub const POINTER_SIZE_MIN: f32 = 1.0;
pub const POINTER_SIZE_MAX: f32 = 6.0;
/// Widest pointer outline in output pixels. The shader's `MAX_OUTLINE` is the same number
/// (a test in cv-magnifier checks).
pub const POINTER_OUTLINE_MAX: f32 = 8.0;
/// The shortest and longest pointer rest before mouse echo reads, in ms (ADR 0022).
pub const MOUSE_ECHO_DELAY_MIN: u32 = 100;
pub const MOUSE_ECHO_DELAY_MAX: u32 = 2000;

/// Thinnest and thickest line of the spoken word's mark, in output pixels (ADR 0030).
pub const HIGHLIGHT_THICKNESS_MIN: u32 = 1;
pub const HIGHLIGHT_THICKNESS_MAX: u32 = 12;

/// How the word being read aloud is marked in the magnified view (ADR 0030). Saved as
/// `tts_read_highlight`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HighlightStyle {
    Off,
    /// A frame around the word, outside its rectangle, so it covers none of its letters.
    #[default]
    Frame,
    /// A line just below the word's rectangle.
    Underline,
    /// The colour over the word, see-through.
    Block,
}

impl HighlightStyle {
    pub const ALL: [HighlightStyle; 4] = [Self::Off, Self::Frame, Self::Underline, Self::Block];

    /// The panel's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Frame => "Frame",
            Self::Underline => "Underline",
            Self::Block => "Block",
        }
    }

    /// Whether the mark is made of lines, which have a thickness.
    pub fn has_thickness(self) -> bool {
        matches!(self, Self::Frame | Self::Underline)
    }

    /// The shader's `mark_style`; 0 draws nothing.
    pub fn as_u32(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Frame => 1,
            Self::Underline => 2,
            Self::Block => 3,
        }
    }
}

/// How big the toolbar is drawn (ADR 0075): its text, icons, settings and gaps together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolbarSize {
    #[default]
    Normal,
    Large,
    Largest,
}

impl ToolbarSize {
    pub const ALL: [ToolbarSize; 3] = [Self::Normal, Self::Large, Self::Largest];

    /// The toolbar's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Large => "Large",
            Self::Largest => "Largest",
        }
    }

    /// How many times larger than Normal everything is.
    pub fn scale(self) -> f32 {
        match self {
            Self::Normal => 1.0,
            Self::Large => 1.5,
            Self::Largest => 2.0,
        }
    }
}

/// When the toolbar has its high contrast colours (ADR 0075).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolbarContrast {
    /// While a Windows contrast theme is on.
    #[default]
    Automatic,
    On,
    Off,
}

impl ToolbarContrast {
    pub const ALL: [ToolbarContrast; 3] = [Self::Automatic, Self::On, Self::Off];

    /// The toolbar's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::On => "On",
            Self::Off => "Off",
        }
    }

    /// Whether the high contrast colours show. `windows`: a Windows contrast theme is on.
    pub fn is_on(self, windows: bool) -> bool {
        match self {
            Self::Automatic => windows,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// Persisted to settings.json except `enabled`, which starts as `start_magnified` says.
/// `#[serde(default)]` lets a file written by an older version load: missing fields take defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    /// Not persisted: the magnifier starts off, or on with `start_magnified`.
    #[serde(skip)]
    pub enabled: bool,
    /// Magnification factor (`ZOOM_MIN`–`ZOOM_MAX`).
    pub zoom: f32,
    /// Lerp speed per logical 60 Hz tick (0.01–1.0).
    pub smooth_speed: f32,
    pub interpolation: Interpolation,
    /// cleanEdge colour similarity threshold (0–1): RGB distance at or below which two texels
    /// count as the same shape. Only used by `Interpolation::CleanEdge`.
    pub edge_threshold: f32,
    /// Sharpen text edges from their grey pixels (ADR 0058). Only affects `Interpolation::Bilinear`
    /// and `Interpolation::Bicubic`. Old files load it off.
    pub sharpen_text: bool,
    /// How much of the sharpened picture is used (0–1), while `sharpen_text` is on.
    pub sharpen_strength: f32,
    /// Take the coloured edges ClearType gives text out of the magnified view (ADR 0059), in every
    /// interpolation mode. Old files load it off.
    pub remove_fringes: bool,
    /// Draw text again from its own font instead of enlarging its pixels (ADR 0061, 0063). Nothing
    /// uses it yet (roadmap 14.4). Old files load it off.
    pub redraw_text: bool,
    pub display_mode: DisplayMode,
    /// Panel size as a percentage of the relevant screen dimension
    /// (`PANEL_SIZE_MIN`–`PANEL_SIZE_MAX`). Ignored in Fullscreen mode.
    pub panel_size: u32,
    /// Docked with more than one monitor (roadmap 5.1, 5.2). Off: the panel stays on the
    /// primary monitor and shows whichever monitor the target is on. On: the panel moves to
    /// the target's monitor, same edge, `panel_size` percent of that monitor.
    pub panel_follows_monitor: bool,
    pub color_filter: ColorFilter,
    /// The magnified view's pointer (ADR 0010, roadmap 6.2c3). On: the real cursor shape. Off:
    /// the circle for every look except a hidden pointer. The other `pointer_*` fields only
    /// affect the shape.
    pub pointer_shape: bool,
    /// Output pixels per pixel of the cursor Windows draws
    /// (`POINTER_SIZE_MIN`–`POINTER_SIZE_MAX`).
    pub pointer_size: f32,
    /// Outline width in output pixels (0–`POINTER_OUTLINE_MAX`).
    pub pointer_outline: f32,
    /// Fill colour, sRGB bytes (what the shader writes to the surface).
    pub pointer_fill: [u8; 3],
    /// Outline colour, sRGB bytes.
    pub pointer_outline_colour: [u8; 3],
    /// Speech on or off. On by default since roadmap 13.1a (ADR 0039); a settings file that says
    /// `false` keeps speech off.
    pub tts_enabled: bool,
    /// Speech volume 0–100 (ADR 0012).
    pub tts_volume: u32,
    /// Speech rate, the neutral 0–`NEUTRAL_MAX` (ADR 0012): 50 is the voice's normal rate. Each
    /// engine maps it onto its own range. A file from before 8.9 had the SAPI scale -10 to 10
    /// under the key `tts_rate`; the app's settings loader migrates it into this field.
    pub tts_rate_neutral: u32,
    /// The voice the user picked (roadmap 8.7d, ADR 0012): engine and the engine's own id. None
    /// until one is picked; a voice that is no longer installed stays saved so it comes back.
    pub tts_voice: Option<VoiceId>,
    /// How much is said about a focused control (roadmap 9.5). Old files load the default.
    pub tts_verbosity: Verbosity,
    /// The view follows keyboard focus (roadmap 9.9): when focus moves to a control, the view
    /// goes to it, by the same rules as a focus rectangle from the caret thread (ADR 0015). Off
    /// by default, so the magnifier behaves as before until it is switched on. Needs the `tts`
    /// build, whose focus thread reads focus, but not speech: it also reads while this is on.
    pub follow_focus: bool,
    /// The magnifier is on when the program starts (ADR 0082). Off by default.
    pub start_magnified: bool,
    /// Which typing echo is on when speech is on (ADR 0020). Old files load `Characters`.
    pub tts_typing_echo: TypingEchoMode,
    /// Moving the caret with a navigation key speaks the character, word or line at it, when speech
    /// is on (ADR 0021). On by default, a placeholder until 8.3.
    /// Old files load it on.
    pub tts_caret_echo: bool,
    /// Which mouse echo is on when speech is on (ADR 0022). Old files load `Word`, a placeholder
    /// until 8.3.
    pub tts_mouse_echo: MouseEchoMode,
    /// How long the pointer rests before mouse echo reads, in ms
    /// (`MOUSE_ECHO_DELAY_MIN`–`MOUSE_ECHO_DELAY_MAX`; ADR 0022). Old files load 300.
    pub tts_mouse_echo_delay_ms: u32,
    /// What the reading step keys move by (ADR 0029). Old files load `Sentence`, a placeholder
    /// until 8.3.
    pub tts_read_unit: ReadUnit,
    /// While a document is read aloud, the view follows the word being spoken (ADR 0030). The
    /// reader thread scrolls the document to it while this or the highlight is on (ADR 0032). Old
    /// files load it on.
    pub tts_read_follow: bool,
    /// How the word being spoken is marked in the magnified view (ADR 0030). Old files load
    /// `Frame`.
    pub tts_read_highlight: HighlightStyle,
    /// The mark's colour, sRGB bytes. The colour filter leaves it alone.
    pub tts_read_highlight_colour: [u8; 3],
    /// Width of the frame's or underline's line, in output pixels
    /// (`HIGHLIGHT_THICKNESS_MIN`–`HIGHLIGHT_THICKNESS_MAX`).
    pub tts_read_highlight_thickness: u32,
    /// The edge the toolbar's Window button docks at: the last one used (roadmap 15.3). Kept right,
    /// like the other `last_*` modes, by [`note_last_used`](Self::note_last_used), also in an old
    /// file. Top until an edge was used.
    pub last_edge: Edge,
    /// The filter the Colour button switches on: the last one used, never `None`. `Inverted` until
    /// one was used.
    pub last_filter: ColorFilter,
    /// The mode the Typing echo button switches on: the last one used, never `Off`.
    pub last_typing_echo: TypingEchoMode,
    /// The mode the Mouse echo button switches on: the last one used, never `Off`.
    pub last_mouse_echo: MouseEchoMode,
    /// The zoom the 1x button goes back to: the one it replaced, always above 1x. Saved because
    /// `zoom` is: a restart at 1x would otherwise lose it. 2x until the button was used.
    pub last_zoom: f32,
    /// How big the toolbar is (ADR 0075). Old files load `Normal`.
    pub toolbar_size: ToolbarSize,
    /// When the toolbar has its high contrast colours (ADR 0075). Old files load `Automatic`.
    pub toolbar_contrast: ToolbarContrast,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            enabled: false,
            zoom: 2.0,
            smooth_speed: 0.15,
            interpolation: Interpolation::default(),
            edge_threshold: 0.1,
            sharpen_text: false,
            sharpen_strength: 1.0,
            remove_fringes: false,
            redraw_text: false,
            display_mode: DisplayMode::Fullscreen,
            panel_size: 50,
            panel_follows_monitor: false,
            color_filter: ColorFilter::None,
            pointer_shape: true,
            pointer_size: 2.0,
            pointer_outline: 2.0,
            pointer_fill: [26, 102, 255],
            pointer_outline_colour: [255, 255, 255],
            tts_enabled: true,
            tts_volume: 80,
            tts_rate_neutral: NEUTRAL_RATE_NORMAL,
            tts_voice: None,
            tts_verbosity: Verbosity::default(),
            follow_focus: false,
            start_magnified: false,
            tts_typing_echo: TypingEchoMode::default(),
            tts_caret_echo: true,
            tts_mouse_echo: MouseEchoMode::default(),
            tts_mouse_echo_delay_ms: 300,
            tts_read_unit: ReadUnit::default(),
            tts_read_follow: true,
            tts_read_highlight: HighlightStyle::default(),
            tts_read_highlight_colour: [255, 200, 0],
            tts_read_highlight_thickness: 4,
            last_edge: toolbar::FIRST_EDGE,
            last_filter: toolbar::FIRST_FILTER,
            last_typing_echo: TypingEchoMode::default(),
            last_mouse_echo: MouseEchoMode::default(),
            last_zoom: toolbar::FIRST_ZOOM,
            toolbar_size: ToolbarSize::default(),
            toolbar_contrast: ToolbarContrast::default(),
        }
    }
}

impl AppState {
    /// How strongly the magnified view sharpens text edges (ADR 0058): `sharpen_strength` while
    /// `sharpen_text` is on and the interpolation is one the filter works on, else 0.
    pub fn sharpening(&self) -> f32 {
        if self.sharpen_text && self.interpolation.can_sharpen() { self.sharpen_strength } else { 0.0 }
    }

    /// Whether text is read and redrawn from its font (ADR 0061): the magnifier and `redraw_text`
    /// on, and at least `screen_text::REDRAW_ZOOM_MIN`.
    pub fn redraw_wanted(&self) -> bool {
        self.enabled && self.redraw_text && self.zoom >= screen_text::REDRAW_ZOOM_MIN
    }

    /// Whether keystrokes are translated and run through the typing gate (ADR 0020): speech on and
    /// an echo mode other than Off. The hotkey thread's `wanted()` and the focus thread both use it.
    pub fn typing_echo_on(&self) -> bool {
        self.tts_enabled && self.tts_typing_echo != TypingEchoMode::Off
    }

    /// Whether caret moves are read and spoken (ADR 0021): speech on and `tts_caret_echo`.
    pub fn caret_echo_on(&self) -> bool {
        self.tts_enabled && self.tts_caret_echo
    }

    /// Whether navigation keys are run through the typing gate (ADR 0021): for caret speech, and for
    /// typing echo, which clears the word on them. Characters are translated only while
    /// [`typing_echo_on`](Self::typing_echo_on).
    pub fn nav_keys_wanted(&self) -> bool {
        self.caret_echo_on() || self.typing_echo_on()
    }

    /// Whether the pointer is read when it rests and what is under it spoken (ADR 0022): speech
    /// on and a mouse echo mode other than Off.
    pub fn mouse_echo_on(&self) -> bool {
        self.tts_enabled && self.tts_mouse_echo != MouseEchoMode::Off
    }

    /// Whether the reader thread looks up where the word being spoken is, and scrolls to it (ADR
    /// 0030): the magnifier is on, and the view follows the word or marks it.
    pub fn spoken_word_wanted(&self) -> bool {
        self.enabled && (self.tts_read_follow || self.tts_read_highlight != HighlightStyle::Off)
    }

    /// Repair values loaded from disk: clamp to the documented ranges and
    /// replace non-finite floats with the default.
    pub fn sanitize(&mut self) {
        let d = Self::default();
        if !self.zoom.is_finite() { self.zoom = d.zoom; }
        if !self.smooth_speed.is_finite() { self.smooth_speed = d.smooth_speed; }
        if !self.edge_threshold.is_finite() { self.edge_threshold = d.edge_threshold; }
        if !self.sharpen_strength.is_finite() { self.sharpen_strength = d.sharpen_strength; }
        if !self.pointer_size.is_finite() { self.pointer_size = d.pointer_size; }
        if !self.pointer_outline.is_finite() { self.pointer_outline = d.pointer_outline; }
        self.zoom = self.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        self.smooth_speed = self.smooth_speed.clamp(0.01, 1.0);
        self.edge_threshold = self.edge_threshold.clamp(0.0, 1.0);
        self.sharpen_strength = self.sharpen_strength.clamp(0.0, 1.0);
        self.panel_size = self.panel_size.clamp(PANEL_SIZE_MIN, PANEL_SIZE_MAX);
        self.pointer_size = self.pointer_size.clamp(POINTER_SIZE_MIN, POINTER_SIZE_MAX);
        self.pointer_outline = self.pointer_outline.clamp(0.0, POINTER_OUTLINE_MAX);
        self.tts_volume = self.tts_volume.min(100);
        self.tts_rate_neutral = self.tts_rate_neutral.min(NEUTRAL_MAX);
        self.tts_mouse_echo_delay_ms =
            self.tts_mouse_echo_delay_ms.clamp(MOUSE_ECHO_DELAY_MIN, MOUSE_ECHO_DELAY_MAX);
        self.tts_read_highlight_thickness =
            self.tts_read_highlight_thickness.clamp(HIGHLIGHT_THICKNESS_MIN, HIGHLIGHT_THICKNESS_MAX);
        self.note_last_used();
    }

    /// Moves zoom one step in (`direction` > 0) or out (< 0), clamped to the zoom range
    /// and rounded to the slider's 0.1 grid so repeated presses do not drift.
    ///
    /// The step is `ZOOM_STEP_FINE` below `ZOOM_COARSE_FROM` and `ZOOM_STEP_COARSE` from there
    /// up. Stepping out from exactly `ZOOM_COARSE_FROM` uses the fine step, so in and out
    /// presses retrace the same values.
    pub fn step_zoom(&mut self, direction: i32) {
        let dir = direction.signum() as f32;
        let coarse = if dir > 0.0 { self.zoom >= ZOOM_COARSE_FROM } else { self.zoom > ZOOM_COARSE_FROM };
        let step = if coarse { ZOOM_STEP_COARSE } else { ZOOM_STEP_FINE };
        let z = self.zoom + step * dir;
        self.zoom = ((z * 10.0).round() / 10.0).clamp(ZOOM_MIN, ZOOM_MAX);
    }
}

/// What a hotkey asks for. The platform backend maps keys to these; `AppState::apply` does them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Toggle,
    ZoomIn,
    ZoomOut,
    /// Bring the toolbar window to the front, restored if it was minimised (roadmap 15.5, ADR
    /// 0074: Ctrl+Alt+Shift+C). Changes no `AppState` field: the caller asks the backend.
    ShowToolbar,
    /// Stop speaking and clear the speech queue (ADR 0013). Changes no `AppState` field: the
    /// caller sends it to the speech thread. Bound to a lone Ctrl (`hotkeys::SilenceKey`, ADR
    /// 0014); nothing reads the key before roadmap 8.6b.
    Silence,
    /// Speech on or off (`tts_enabled`). In `hotkeys::DEFAULT_BINDINGS` as a speech binding;
    /// not registered before roadmap 8.6b.
    ToggleSpeech,
    /// Speak the title of the window that has focus (roadmap 9.8a, ADR 0014: Ctrl+Alt+Shift+T).
    /// Changes no `AppState` field: the caller sends it to the speech thread.
    ReadTitle,
    /// Speak the focused item again (roadmap 9.8a, ADR 0014: Ctrl+Alt+Shift+F). Changes no
    /// `AppState` field: the caller sends it to the speech thread.
    RepeatFocus,
    /// Read the whole active window or dialog (roadmap 9.8b2, ADR 0019: Ctrl+Alt+Shift+W).
    /// Changes no `AppState` field: the caller asks the focus thread for the read, and the
    /// answer reaches the speech thread as a `CoreEvent::WindowRead`.
    ReadWindow,
    /// The next typing echo mode: Off, Characters, Words, Both (roadmap 10.3, ADR 0014 and 0020:
    /// Ctrl+Alt+Shift+K). The caller announces the new mode.
    CycleTypingEcho,
    /// The next mouse echo mode: Off, Word, Line (ADR 0014 and 0022: Ctrl+Alt+Shift+M, bound in
    /// roadmap 11.4b). The caller announces the new mode.
    CycleMouseEcho,
    /// Start, pause or resume reading the document (ADR 0014 and 0028: Ctrl+Alt+Shift+R). Changes no `AppState` field: the caller sends it to the reader thread.
    ReadToggle,
    /// Speak the next word, line, sentence or paragraph of the document (ADR 0029:
    /// Ctrl+Alt+Shift+Right). Changes no `AppState` field: it is for the reader thread, which
    /// answers it from roadmap 12.3b on.
    ReadNext,
    /// The one before (ADR 0029: Ctrl+Alt+Shift+Left). As [`ReadNext`](Self::ReadNext).
    ReadPrevious,
    /// The next reading step unit: Word, Line, Sentence, Paragraph (ADR 0029: Ctrl+Alt+Shift+U).
    CycleReadUnit,
}

impl Action {
    /// The reading command this action asks the speech thread for, if it is one.
    pub fn read_command(self) -> Option<ReadCommand> {
        match self {
            Action::ReadTitle => Some(ReadCommand::Title),
            Action::RepeatFocus => Some(ReadCommand::Item),
            _ => None,
        }
    }
}

impl AppState {
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::Toggle => self.enabled = !self.enabled,
            Action::ZoomIn => self.step_zoom(1),
            Action::ZoomOut => self.step_zoom(-1),
            Action::ShowToolbar | Action::Silence => {}
            Action::ToggleSpeech => self.tts_enabled = !self.tts_enabled,
            Action::ReadTitle
            | Action::RepeatFocus
            | Action::ReadWindow
            | Action::ReadToggle
            | Action::ReadNext
            | Action::ReadPrevious => {}
            Action::CycleTypingEcho => self.tts_typing_echo = self.tts_typing_echo.next(),
            Action::CycleMouseEcho => self.tts_mouse_echo = self.tts_mouse_echo.next(),
            Action::CycleReadUnit => self.tts_read_unit = self.tts_read_unit.next(),
        }
        self.note_last_used();
    }
}

pub type SharedState = Arc<RwLock<AppState>>;
pub type FrameState = Arc<Mutex<Option<Arc<Frame>>>>;

pub fn new_shared() -> SharedState {
    shared_from(AppState::default())
}

pub fn shared_from(state: AppState) -> SharedState {
    Arc::new(RwLock::new(state))
}

/// A point in physical pixels on the virtual screen (all monitors, primary at the origin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenPoint {
    pub x: i32,
    pub y: i32,
}

/// A rectangle in physical pixels on the virtual screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

impl ScreenRect {
    /// Whether `p` lies inside. Left and top edges are inclusive, right and bottom exclusive,
    /// as in `geometry::output_at`.
    pub fn contains(&self, p: ScreenPoint) -> bool {
        let (x, y) = (i64::from(p.x), i64::from(p.y));
        let (left, top) = (i64::from(self.left), i64::from(self.top));
        x >= left
            && x < left + i64::from(self.width)
            && y >= top
            && y < top + i64::from(self.height)
    }

    /// Right and bottom edges, both outside.
    fn ends(&self) -> (i64, i64) {
        (i64::from(self.left) + i64::from(self.width), i64::from(self.top) + i64::from(self.height))
    }

    /// The part both have; `None` when that is empty, also when they only touch.
    pub fn intersection(&self, other: &ScreenRect) -> Option<ScreenRect> {
        let (left, top) = (self.left.max(other.left), self.top.max(other.top));
        let ((right, bottom), (other_right, other_bottom)) = (self.ends(), other.ends());
        let (width, height) =
            (right.min(other_right) - i64::from(left), bottom.min(other_bottom) - i64::from(top));
        (width > 0 && height > 0).then_some(ScreenRect { left, top, width: width as u32, height: height as u32 })
    }

    /// Whether they have a part in common.
    pub fn intersects(&self, other: &ScreenRect) -> bool {
        self.intersection(other).is_some()
    }

    /// Whether all of `other` lies inside.
    pub fn contains_rect(&self, other: &ScreenRect) -> bool {
        let ((right, bottom), (other_right, other_bottom)) = (self.ends(), other.ends());
        self.left <= other.left && self.top <= other.top && other_right <= right && other_bottom <= bottom
    }
}

/// For logs: `(x, y)`.
impl std::fmt::Display for ScreenPoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

/// For logs: `(left, top) WxH`.
impl std::fmt::Display for ScreenRect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({}, {}) {}x{}", self.left, self.top, self.width, self.height)
    }
}

/// The pointer's shape as a coverage mask (ADR 0010): which pixels the pointer draws, with the
/// platform's AND/XOR/alpha rules already resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointerShape {
    pub width: u32,
    pub height: u32,
    /// The pixel that sits on the pointer position, from the top-left of the mask.
    pub hotspot: (u32, u32),
    /// `width * height` bytes, row-major, top-down: 255 where the pointer is drawn, 0 elsewhere.
    pub mask: Vec<u8>,
}

/// What the pointer looks like right now (ADR 0010).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PointerLook {
    /// The system says there is no pointer to show (hidden, or suppressed by touch or pen).
    Hidden,
    /// The platform cannot say, for example a failed call. Callers fall back to a marker.
    Unknown,
    /// The same `Arc` comes back while the shape is unchanged, so callers compare with
    /// `Arc::ptr_eq` to skip re-uploads.
    Shape(Arc<PointerShape>),
}

/// Where the pointer is and what it looks like (ADR 0004, ADR 0010). Sampled when needed, not
/// sent as events.
pub trait PointerSource {
    /// `None` when the platform cannot say, for example while another desktop has input.
    fn position(&self) -> Option<ScreenPoint>;

    /// The pointer's shape, also while the system cursor is hidden. A backend with no way to
    /// read it answers `Unknown`.
    fn look(&mut self) -> PointerLook;
}

/// Information about a single DXGI output (monitor).
#[derive(Debug, Clone, PartialEq)]
pub struct OutputInfo {
    /// Zero-based DXGI output index on the primary adapter.
    pub idx: u32,
    /// Left edge in virtual screen coordinates.
    pub left: i32,
    /// Top edge in virtual screen coordinates.
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn non_default() -> AppState {
        AppState {
            enabled: true,
            zoom: 4.5,
            smooth_speed: 0.4,
            interpolation: Interpolation::CleanEdge,
            edge_threshold: 0.25,
            sharpen_text: true,
            sharpen_strength: 0.6,
            remove_fringes: true,
            redraw_text: true,
            display_mode: DisplayMode::Docked(Edge::Left),
            panel_size: 30,
            panel_follows_monitor: true,
            color_filter: ColorFilter::GreyscaleInverted,
            pointer_shape: false,
            pointer_size: 3.5,
            pointer_outline: 4.0,
            pointer_fill: [200, 30, 10],
            pointer_outline_colour: [0, 0, 0],
            tts_enabled: true,
            tts_volume: 55,
            tts_rate_neutral: 35,
            tts_voice: Some(VoiceId { engine: Engine::Sapi, id: "token".into() }),
            tts_verbosity: Verbosity::Full,
            follow_focus: true,
            start_magnified: true,
            tts_typing_echo: TypingEchoMode::Both,
            tts_caret_echo: false,
            tts_mouse_echo: MouseEchoMode::Off,
            tts_mouse_echo_delay_ms: 900,
            tts_read_unit: ReadUnit::Line,
            tts_read_follow: false,
            tts_read_highlight: HighlightStyle::Underline,
            tts_read_highlight_colour: [10, 20, 30],
            tts_read_highlight_thickness: 9,
            last_edge: Edge::Left,
            last_filter: ColorFilter::GreyscaleInverted,
            last_typing_echo: TypingEchoMode::Both,
            last_mouse_echo: MouseEchoMode::Line,
            last_zoom: 6.5,
            toolbar_size: ToolbarSize::Large,
            toolbar_contrast: ToolbarContrast::On,
        }
    }

    #[test]
    fn typing_echo_defaults_to_characters_and_old_files_load_it() {
        assert_eq!(AppState::default().tts_typing_echo, TypingEchoMode::Characters);
        let s: AppState = serde_json::from_str(r#"{"tts_enabled": true}"#).unwrap();
        assert_eq!(s.tts_typing_echo, TypingEchoMode::Characters);
        let s: AppState = serde_json::from_str(r#"{"tts_typing_echo": "Off"}"#).unwrap();
        assert_eq!(s.tts_typing_echo, TypingEchoMode::Off);
    }

    #[test]
    fn caret_echo_defaults_on_and_old_files_load_it() {
        assert!(AppState::default().tts_caret_echo);
        let s: AppState = serde_json::from_str(r#"{"tts_enabled": true}"#).unwrap();
        assert!(s.tts_caret_echo);
        let s: AppState = serde_json::from_str(r#"{"tts_caret_echo": false}"#).unwrap();
        assert!(!s.tts_caret_echo);
    }

    /// ADR 0058: off, at full strength, also for a file from before the setting.
    #[test]
    fn sharpening_defaults_off_and_old_files_load_it() {
        let old: AppState = serde_json::from_str(r#"{"interpolation": "Bicubic"}"#).unwrap();
        for s in [AppState::default(), old] {
            assert!(!s.sharpen_text);
            assert_eq!(s.sharpen_strength, 1.0);
            assert_eq!(s.sharpening(), 0.0);
        }
    }

    /// ADR 0063: off, also for a file from before the setting, and saved.
    #[test]
    fn redrawn_text_defaults_off_and_old_files_load_it() {
        assert!(!AppState::default().redraw_text);
        let s: AppState = serde_json::from_str(r#"{"sharpen_text": true}"#).unwrap();
        assert!(!s.redraw_text);
        let s: AppState = serde_json::from_str(r#"{"redraw_text": true}"#).unwrap();
        assert!(s.redraw_text);
    }

    /// ADR 0061: the magnifier on, the setting on, and at least 2x.
    #[test]
    fn redrawn_text_is_wanted_only_when_magnified() {
        let on = AppState { enabled: true, redraw_text: true, zoom: 2.0, ..AppState::default() };
        assert!(on.redraw_wanted());
        assert!(!AppState { enabled: false, ..on.clone() }.redraw_wanted());
        assert!(!AppState { redraw_text: false, ..on.clone() }.redraw_wanted());
        assert!(!AppState { zoom: 1.9, ..on }.redraw_wanted());
        assert!(!AppState { enabled: true, ..AppState::default() }.redraw_wanted());
    }

    #[test]
    fn rectangles_that_touch_have_nothing_in_common() {
        let rect = |left, top, width, height| ScreenRect { left, top, width, height };
        let a = rect(-50, 0, 100, 100);
        assert_eq!(a.intersection(&rect(0, 50, 500, 500)), Some(rect(0, 50, 50, 50)));
        for other in [rect(50, 0, 10, 10), rect(-60, 0, 10, 10), rect(0, 100, 10, 10), rect(0, -10, 10, 10), rect(0, 10, 0, 5)] {
            assert_eq!(a.intersection(&other), None, "{other}");
            assert!(!a.intersects(&other) && !other.intersects(&a), "{other}");
        }
        // Up to the edges of what a coordinate can be.
        let all = rect(i32::MIN, i32::MIN, u32::MAX, u32::MAX);
        assert_eq!(all.intersection(&a), Some(a));
        assert!(all.contains_rect(&a) && a.contains_rect(&a) && !a.contains_rect(&all));
        assert!(!a.contains_rect(&rect(-50, 0, 101, 100)) && !a.contains_rect(&rect(-51, 0, 100, 100)));
    }

    /// ADR 0059: off, also for a file from before the setting.
    #[test]
    fn fringe_removal_defaults_off_and_old_files_load_it() {
        assert!(!AppState::default().remove_fringes);
        let s: AppState = serde_json::from_str(r#"{"sharpen_text": true}"#).unwrap();
        assert!(!s.remove_fringes);
        let s: AppState = serde_json::from_str(r#"{"remove_fringes": true}"#).unwrap();
        assert!(s.remove_fringes);
    }

    #[test]
    fn sharpening_works_in_bilinear_and_bicubic_only() {
        let on = AppState { sharpen_text: true, sharpen_strength: 0.6, ..AppState::default() };
        let at = |interpolation| AppState { interpolation, ..on.clone() }.sharpening();
        assert_eq!(at(Interpolation::Bilinear), 0.6);
        assert_eq!(at(Interpolation::Bicubic), 0.6);
        assert_eq!(at(Interpolation::Sharp), 0.0);
        assert_eq!(at(Interpolation::CleanEdge), 0.0);
        assert_eq!(AppState { sharpen_text: false, ..on }.sharpening(), 0.0);
    }

    /// ADR 0039: speech is on by default.
    #[test]
    fn default_has_speech_on() {
        assert!(AppState::default().tts_enabled);
    }

    /// ADR 0039: a file without the key loads the default, and a saved `false` is kept.
    #[test]
    fn an_empty_file_loads_speech_on() {
        let s: AppState = serde_json::from_str("{}").unwrap();
        assert!(s.tts_enabled);
        let s: AppState = serde_json::from_str(r#"{"tts_enabled": false}"#).unwrap();
        assert!(!s.tts_enabled);
    }

    #[test]
    fn caret_echo_on_and_nav_keys_wanted() {
        let mut s = AppState { tts_enabled: false, ..AppState::default() };
        assert!(!s.caret_echo_on() && !s.nav_keys_wanted(), "speech off");
        s.tts_enabled = true;
        assert!(s.caret_echo_on() && s.nav_keys_wanted());
        // Caret speech alone: navigation keys wanted, characters not.
        s.tts_typing_echo = TypingEchoMode::Off;
        assert!(s.nav_keys_wanted() && !s.typing_echo_on());
        // Typing echo alone still wants navigation keys, to clear the word.
        s.tts_caret_echo = false;
        s.tts_typing_echo = TypingEchoMode::Words;
        assert!(!s.caret_echo_on() && s.nav_keys_wanted());
        s.tts_typing_echo = TypingEchoMode::Off;
        assert!(!s.nav_keys_wanted());
        s.tts_caret_echo = true;
        s.tts_enabled = false;
        assert!(!s.nav_keys_wanted());
    }

    #[test]
    fn typing_echo_is_on_only_with_speech_on_and_a_mode() {
        let mut s = AppState { tts_enabled: false, ..AppState::default() };
        assert!(!s.typing_echo_on(), "speech off");
        s.tts_enabled = true;
        assert!(s.typing_echo_on());
        s.tts_typing_echo = TypingEchoMode::Off;
        assert!(!s.typing_echo_on());
        s.tts_typing_echo = TypingEchoMode::Words;
        assert!(s.typing_echo_on());
    }

    #[test]
    fn following_keyboard_focus_is_off_by_default_and_old_files_load_it_off() {
        assert!(!AppState::default().follow_focus);
        let s: AppState = serde_json::from_str(r#"{"zoom": 3.0}"#).unwrap();
        assert!(!s.follow_focus);
        let s: AppState = serde_json::from_str(r#"{"follow_focus": true}"#).unwrap();
        assert!(s.follow_focus);
    }

    #[test]
    fn a_file_without_a_voice_loads_none() {
        // Every settings file written before 8.7d.
        let s: AppState = serde_json::from_str(r#"{"tts_enabled": true}"#).unwrap();
        assert_eq!(s.tts_voice, None);
        assert!(s.tts_enabled);
    }

    #[test]
    fn round_trip_keeps_everything_but_enabled() {
        let before = non_default();
        let json = serde_json::to_string(&before).unwrap();
        let after: AppState = serde_json::from_str(&json).unwrap();
        assert!(!after.enabled);
        assert_eq!(after, AppState { enabled: false, ..before });
    }

    #[test]
    fn enabled_is_never_written() {
        let json = serde_json::to_string(&non_default()).unwrap();
        // Match the exact key: "tts_enabled" legitimately appears in the file.
        assert!(!json.contains("\"enabled\""), "{json}");
    }

    #[test]
    fn enabled_in_file_is_ignored() {
        let s: AppState = serde_json::from_str(r#"{"enabled": true}"#).unwrap();
        assert!(!s.enabled);
    }

    #[test]
    fn empty_object_gives_defaults() {
        let s: AppState = serde_json::from_str("{}").unwrap();
        assert_eq!(s, AppState::default());
    }

    #[test]
    fn partial_file_keeps_given_fields() {
        let s: AppState = serde_json::from_str(r#"{"zoom": 3.0, "tts_rate_neutral": 20}"#).unwrap();
        assert_eq!(s.zoom, 3.0);
        assert_eq!(s.tts_rate_neutral, 20);
        assert_eq!(s.panel_size, AppState::default().panel_size);
    }

    #[test]
    fn a_file_without_panel_follows_monitor_loads_it_off() {
        // Every settings file written before 5.2.
        let s: AppState = serde_json::from_str(r#"{"display_mode": {"Docked": "Top"}}"#).unwrap();
        assert!(!s.panel_follows_monitor);
        assert_eq!(s.display_mode, DisplayMode::Docked(Edge::Top));
    }

    #[test]
    fn a_file_without_pointer_settings_loads_the_defaults() {
        // Every settings file written before 6.2c3.
        let s: AppState = serde_json::from_str(r#"{"zoom": 3.0}"#).unwrap();
        let d = AppState::default();
        assert!(s.pointer_shape);
        assert_eq!(s.pointer_size, d.pointer_size);
        assert_eq!(s.pointer_outline, d.pointer_outline);
        assert_eq!(s.pointer_fill, d.pointer_fill);
        assert_eq!(s.pointer_outline_colour, d.pointer_outline_colour);
    }

    #[test]
    fn pointer_defaults_are_inside_their_ranges() {
        let d = AppState::default();
        assert!((POINTER_SIZE_MIN..=POINTER_SIZE_MAX).contains(&d.pointer_size));
        assert!((0.0..=POINTER_OUTLINE_MAX).contains(&d.pointer_outline));
        let mut s = d.clone();
        s.sanitize();
        assert_eq!(s, d);
    }

    #[test]
    fn sanitize_clamps_the_pointer_settings() {
        let mut s = AppState { pointer_size: 0.1, pointer_outline: -3.0, ..AppState::default() };
        s.sanitize();
        assert_eq!(s.pointer_size, POINTER_SIZE_MIN);
        assert_eq!(s.pointer_outline, 0.0);

        s.pointer_size = 50.0;
        s.pointer_outline = 50.0;
        s.sanitize();
        assert_eq!(s.pointer_size, POINTER_SIZE_MAX);
        assert_eq!(s.pointer_outline, POINTER_OUTLINE_MAX);

        let d = AppState::default();
        let mut s = AppState { pointer_size: f32::NAN, pointer_outline: f32::INFINITY, ..d.clone() };
        s.sanitize();
        assert_eq!(s.pointer_size, d.pointer_size);
        assert_eq!(s.pointer_outline, d.pointer_outline);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(serde_json::from_str::<AppState>("not json").is_err());
        assert!(serde_json::from_str::<AppState>(r#"{"zoom": "big"}"#).is_err());
        assert!(serde_json::from_str::<AppState>(r#"{"color_filter": "Sepia"}"#).is_err());
    }

    #[test]
    fn every_enum_variant_round_trips() {
        for t in ToolbarSize::ALL {
            let j = serde_json::to_string(&t).unwrap();
            assert_eq!(serde_json::from_str::<ToolbarSize>(&j).unwrap(), t);
        }
        for c in ToolbarContrast::ALL {
            let j = serde_json::to_string(&c).unwrap();
            assert_eq!(serde_json::from_str::<ToolbarContrast>(&j).unwrap(), c);
        }
        for f in [ColorFilter::None, ColorFilter::Inverted, ColorFilter::Greyscale, ColorFilter::GreyscaleInverted] {
            let j = serde_json::to_string(&f).unwrap();
            assert_eq!(serde_json::from_str::<ColorFilter>(&j).unwrap(), f);
        }
        for i in [Interpolation::Bilinear, Interpolation::Bicubic, Interpolation::Sharp, Interpolation::CleanEdge] {
            let j = serde_json::to_string(&i).unwrap();
            assert_eq!(serde_json::from_str::<Interpolation>(&j).unwrap(), i);
        }
        for m in [
            DisplayMode::Fullscreen,
            DisplayMode::Docked(Edge::Top),
            DisplayMode::Docked(Edge::Bottom),
            DisplayMode::Docked(Edge::Left),
            DisplayMode::Docked(Edge::Right),
        ] {
            let j = serde_json::to_string(&m).unwrap();
            assert_eq!(serde_json::from_str::<DisplayMode>(&j).unwrap(), m);
        }
    }

    #[test]
    fn sanitize_clamps_out_of_range() {
        let mut s = AppState {
            zoom: 99.0,
            smooth_speed: 0.0,
            panel_size: 0,
            edge_threshold: -0.5,
            sharpen_strength: -0.5,
            tts_volume: 500,
            tts_rate_neutral: 500,
            ..AppState::default()
        };
        s.sanitize();
        assert_eq!(s.zoom, 20.0);
        assert_eq!(s.smooth_speed, 0.01);
        assert_eq!(s.panel_size, PANEL_SIZE_MIN);
        assert_eq!(s.edge_threshold, 0.0);
        assert_eq!(s.sharpen_strength, 0.0);
        assert_eq!(s.tts_volume, 100);
        assert_eq!(s.tts_rate_neutral, 100);

        s.panel_size = 400;
        s.zoom = 0.2;
        s.edge_threshold = 3.0;
        s.sharpen_strength = 3.0;
        s.sanitize();
        assert_eq!(s.panel_size, PANEL_SIZE_MAX);
        assert_eq!(s.zoom, 1.0);
        assert_eq!(s.edge_threshold, 1.0);
        assert_eq!(s.sharpen_strength, 1.0);
    }

    #[test]
    fn step_zoom_moves_one_step() {
        let mut s = AppState { zoom: 2.0, ..AppState::default() };
        s.step_zoom(1);
        assert_eq!(s.zoom, 2.0 + ZOOM_STEP_FINE);
        s.step_zoom(-1);
        assert_eq!(s.zoom, 2.0);

        s.zoom = 10.0;
        s.step_zoom(1);
        assert_eq!(s.zoom, 10.0 + ZOOM_STEP_COARSE);
        s.step_zoom(-1);
        assert_eq!(s.zoom, 10.0);
    }

    #[test]
    fn step_zoom_changes_size_at_the_boundary_and_retraces() {
        let mut s = AppState { zoom: ZOOM_MIN, ..AppState::default() };
        let mut up = vec![s.zoom];
        while s.zoom < ZOOM_MAX {
            s.step_zoom(1);
            up.push(s.zoom);
        }
        // 1.0, 1.5 ... 4.0 (fine), then 5.0 ... 20.0 (coarse).
        assert_eq!(up.len(), 1 + 6 + 16);
        assert_eq!(up[6], ZOOM_COARSE_FROM);
        assert_eq!(up[7], ZOOM_COARSE_FROM + ZOOM_STEP_COARSE);

        let mut down = vec![s.zoom];
        while s.zoom > ZOOM_MIN {
            s.step_zoom(-1);
            down.push(s.zoom);
        }
        down.reverse();
        assert_eq!(up, down);
    }

    #[test]
    fn step_zoom_off_whole_number_above_the_boundary_stays_on_grid() {
        let mut s = AppState { zoom: 4.3, ..AppState::default() };
        s.step_zoom(1);
        assert_eq!(s.zoom, 5.3);
        s.zoom = 4.3;
        s.step_zoom(-1);
        assert_eq!(s.zoom, 3.3);
    }

    #[test]
    fn step_zoom_clamps_at_both_ends() {
        let mut s = AppState { zoom: ZOOM_MAX - 0.1, ..AppState::default() };
        s.step_zoom(1);
        assert_eq!(s.zoom, ZOOM_MAX);
        s.step_zoom(1);
        assert_eq!(s.zoom, ZOOM_MAX);

        s.zoom = ZOOM_MIN + 0.1;
        s.step_zoom(-1);
        assert_eq!(s.zoom, ZOOM_MIN);
        s.step_zoom(-1);
        assert_eq!(s.zoom, ZOOM_MIN);
    }

    #[test]
    fn step_zoom_stays_on_the_slider_grid() {
        // An off-grid value (hand-edited file) is snapped to 0.1 by the first step.
        let mut s = AppState { zoom: 2.04, ..AppState::default() };
        s.step_zoom(1);
        assert_eq!(s.zoom, 2.5);
        for _ in 0..40 {
            s.step_zoom(1);
            s.step_zoom(-1);
        }
        assert_eq!(s.zoom, 2.5);
    }

    #[test]
    fn step_zoom_zero_direction_does_not_move() {
        let mut s = AppState { zoom: 3.0, ..AppState::default() };
        s.step_zoom(0);
        assert_eq!(s.zoom, 3.0);
    }

    #[test]
    fn apply_toggle_flips_enabled_and_back() {
        let mut s = AppState::default();
        assert!(!s.enabled);
        s.apply(Action::Toggle);
        assert!(s.enabled);
        s.apply(Action::Toggle);
        assert!(!s.enabled);
    }

    #[test]
    fn apply_cycle_typing_echo_moves_to_the_next_mode_and_nothing_else() {
        let before = AppState::default();
        let mut s = before.clone();
        s.apply(Action::CycleTypingEcho);
        // And the mode the toolbar's button goes back to (roadmap 15.3).
        let words = TypingEchoMode::Words;
        assert_eq!(s, AppState { tts_typing_echo: words, last_typing_echo: words, ..before.clone() });
        // Three more presses go round to where it started.
        for _ in 0..3 {
            s.apply(Action::CycleTypingEcho);
        }
        assert_eq!(s.tts_typing_echo, TypingEchoMode::Characters);
    }

    #[test]
    fn cycle_mouse_echo_action() {
        let before = AppState::default();
        let mut s = before.clone();
        s.apply(Action::CycleMouseEcho);
        // And the mode the toolbar's button goes back to (roadmap 15.3).
        let line = MouseEchoMode::Line;
        assert_eq!(s, AppState { tts_mouse_echo: line, last_mouse_echo: line, ..before.clone() });
        s.apply(Action::CycleMouseEcho);
        assert_eq!(s.tts_mouse_echo, MouseEchoMode::Off);
        s.apply(Action::CycleMouseEcho);
        assert_eq!(s.tts_mouse_echo, MouseEchoMode::Word);
    }

    #[test]
    fn mouse_echo_defaults_and_old_files_load() {
        let d = AppState::default();
        assert_eq!(d.tts_mouse_echo, MouseEchoMode::Word);
        assert_eq!(d.tts_mouse_echo_delay_ms, 300);
        let s: AppState = serde_json::from_str(r#"{"zoom": 3.0}"#).unwrap();
        assert_eq!(s.tts_mouse_echo, MouseEchoMode::Word);
        assert_eq!(s.tts_mouse_echo_delay_ms, 300);
        let s: AppState =
            serde_json::from_str(r#"{"tts_mouse_echo": "Line", "tts_mouse_echo_delay_ms": 800}"#).unwrap();
        assert_eq!(s.tts_mouse_echo, MouseEchoMode::Line);
        assert_eq!(s.tts_mouse_echo_delay_ms, 800);
        for mode in MouseEchoMode::ALL {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(serde_json::from_str::<MouseEchoMode>(&json).unwrap(), mode);
        }
    }

    #[test]
    fn mouse_echo_on_needs_speech_and_a_mode() {
        let mut s = AppState { tts_enabled: false, ..AppState::default() };
        assert!(!s.mouse_echo_on(), "speech off");
        s.tts_enabled = true;
        assert!(s.mouse_echo_on());
        s.tts_mouse_echo = MouseEchoMode::Line;
        assert!(s.mouse_echo_on());
        s.tts_mouse_echo = MouseEchoMode::Off;
        assert!(!s.mouse_echo_on());
        s.tts_enabled = false;
        s.tts_mouse_echo = MouseEchoMode::Word;
        assert!(!s.mouse_echo_on());
    }

    #[test]
    fn sanitize_clamps_the_mouse_echo_delay() {
        let mut s = AppState { tts_mouse_echo_delay_ms: 50, ..AppState::default() };
        s.sanitize();
        assert_eq!(s.tts_mouse_echo_delay_ms, MOUSE_ECHO_DELAY_MIN);
        s.tts_mouse_echo_delay_ms = 10_000;
        s.sanitize();
        assert_eq!(s.tts_mouse_echo_delay_ms, MOUSE_ECHO_DELAY_MAX);
        s.tts_mouse_echo_delay_ms = 750;
        s.sanitize();
        assert_eq!(s.tts_mouse_echo_delay_ms, 750);
    }

    #[test]
    fn apply_zoom_matches_step_zoom() {
        for z in [ZOOM_MIN, 2.0, ZOOM_COARSE_FROM, 4.3, 10.0, ZOOM_MAX] {
            let mut by_action = AppState { zoom: z, ..AppState::default() };
            let mut by_step = by_action.clone();
            by_action.apply(Action::ZoomIn);
            by_step.step_zoom(1);
            assert_eq!(by_action.zoom, by_step.zoom, "in from {z}");

            let mut by_action = AppState { zoom: z, ..AppState::default() };
            let mut by_step = by_action.clone();
            by_action.apply(Action::ZoomOut);
            by_step.step_zoom(-1);
            assert_eq!(by_action.zoom, by_step.zoom, "out from {z}");
        }
    }

    #[test]
    fn apply_zoom_clamps_at_both_ends() {
        let mut s = AppState { zoom: ZOOM_MAX, ..AppState::default() };
        s.apply(Action::ZoomIn);
        assert_eq!(s.zoom, ZOOM_MAX);
        s.zoom = ZOOM_MIN;
        s.apply(Action::ZoomOut);
        assert_eq!(s.zoom, ZOOM_MIN);
    }

    #[test]
    fn apply_touches_only_its_own_field() {
        let before = AppState { enabled: false, zoom: 4.5, ..non_default() };

        let mut s = before.clone();
        s.apply(Action::Toggle);
        assert_eq!(s, AppState { enabled: true, ..before.clone() });

        for a in [Action::ZoomIn, Action::ZoomOut] {
            let mut s = before.clone();
            s.apply(a);
            assert_ne!(s.zoom, before.zoom, "{a:?}");
            assert_eq!(s, AppState { zoom: s.zoom, ..before.clone() }, "{a:?}");
        }
    }

    #[test]
    fn apply_toggle_speech_flips_only_tts_enabled() {
        let before = non_default();
        let mut s = before.clone();
        s.apply(Action::ToggleSpeech);
        assert_eq!(s, AppState { tts_enabled: !before.tts_enabled, ..before.clone() });
        s.apply(Action::ToggleSpeech);
        assert_eq!(s, before);
    }

    #[test]
    fn read_toggle_changes_no_state() {
        let before = non_default();
        let mut s = before.clone();
        s.apply(Action::ReadToggle);
        assert_eq!(s, before);
    }

    #[test]
    fn read_steps_change_no_state() {
        let before = non_default();
        for action in [Action::ReadNext, Action::ReadPrevious] {
            let mut s = before.clone();
            s.apply(action);
            assert_eq!(s, before, "{action:?}");
        }
    }

    #[test]
    fn cycle_read_unit_changes_only_its_field() {
        let before = AppState { tts_read_unit: ReadUnit::Sentence, ..non_default() };
        let mut s = before.clone();
        for unit in [ReadUnit::Paragraph, ReadUnit::Word, ReadUnit::Line, ReadUnit::Sentence] {
            s.apply(Action::CycleReadUnit);
            assert_eq!(s, AppState { tts_read_unit: unit, ..before.clone() });
        }
    }

    #[test]
    fn read_follow_is_on_by_default_and_saved() {
        assert!(AppState::default().tts_read_follow);
        let s: AppState = serde_json::from_str(r#"{"zoom": 3.0}"#).unwrap();
        assert!(s.tts_read_follow, "an old file");
        let json = serde_json::to_string(&AppState { tts_read_follow: false, ..AppState::default() }).unwrap();
        assert!(!serde_json::from_str::<AppState>(&json).unwrap().tts_read_follow);
    }

    #[test]
    fn toolbar_look_defaults_and_old_files() {
        let old: AppState = serde_json::from_str(r#"{"zoom": 3.0}"#).unwrap();
        for s in [AppState::default(), old] {
            assert_eq!((s.toolbar_size, s.toolbar_contrast), (ToolbarSize::Normal, ToolbarContrast::Automatic));
        }
        let s: AppState = serde_json::from_str(r#"{"toolbar_size": "Largest", "toolbar_contrast": "Off"}"#).unwrap();
        assert_eq!((s.toolbar_size, s.toolbar_contrast), (ToolbarSize::Largest, ToolbarContrast::Off));
        // An unknown one is an invalid file, as with the other choices.
        assert!(serde_json::from_str::<AppState>(r#"{"toolbar_size": "Huge"}"#).is_err());
        assert!(serde_json::from_str::<AppState>(r#"{"toolbar_contrast": "Sometimes"}"#).is_err());
    }

    #[test]
    fn toolbar_sizes_and_high_contrast() {
        assert_eq!(ToolbarSize::ALL.map(ToolbarSize::scale), [1.0, 1.5, 2.0]);
        assert_eq!(ToolbarContrast::ALL.map(|c| c.is_on(true)), [true, true, false]);
        assert_eq!(ToolbarContrast::ALL.map(|c| c.is_on(false)), [false, true, false]);
    }

    #[test]
    fn highlight_defaults_and_old_files() {
        let old: AppState = serde_json::from_str(r#"{"zoom": 3.0}"#).unwrap();
        for s in [AppState::default(), old] {
            assert_eq!(s.tts_read_highlight, HighlightStyle::Frame);
            assert_eq!(s.tts_read_highlight_colour, [255, 200, 0]);
            assert_eq!(s.tts_read_highlight_thickness, 4);
        }
        let s: AppState = serde_json::from_str(r#"{"tts_read_highlight": "Off"}"#).unwrap();
        assert_eq!(s.tts_read_highlight, HighlightStyle::Off);
    }

    #[test]
    fn highlight_thickness_is_clamped() {
        for (loaded, want) in [(0, 1), (1, 1), (12, 12), (500, 12)] {
            let mut s = AppState { tts_read_highlight_thickness: loaded, ..AppState::default() };
            s.sanitize();
            assert_eq!(s.tts_read_highlight_thickness, want);
        }
    }

    #[test]
    fn word_is_followed_for_the_view_or_the_mark() {
        let wanted = |enabled, tts_read_follow, tts_read_highlight| {
            AppState { enabled, tts_read_follow, tts_read_highlight, ..AppState::default() }.spoken_word_wanted()
        };
        assert!(wanted(true, true, HighlightStyle::Off));
        assert!(wanted(true, false, HighlightStyle::Block));
        assert!(!wanted(true, false, HighlightStyle::Off));
        assert!(!wanted(false, true, HighlightStyle::Frame), "magnifier off");
    }

    #[test]
    fn read_unit_defaults_and_old_files_load() {
        assert_eq!(AppState::default().tts_read_unit, ReadUnit::Sentence);
        let s: AppState = serde_json::from_str(r#"{"zoom": 3.0}"#).unwrap();
        assert_eq!(s.tts_read_unit, ReadUnit::Sentence);
        let s: AppState = serde_json::from_str(r#"{"tts_read_unit": "Word"}"#).unwrap();
        assert_eq!(s.tts_read_unit, ReadUnit::Word);
        for unit in ReadUnit::ALL {
            let json = serde_json::to_string(&unit).unwrap();
            assert_eq!(serde_json::from_str::<ReadUnit>(&json).unwrap(), unit);
        }
    }

    #[test]
    fn show_toolbar_changes_no_state() {
        let before = non_default();
        let mut s = before.clone();
        s.apply(Action::ShowToolbar);
        assert_eq!(s, before);
    }

    #[test]
    fn apply_silence_changes_nothing() {
        let before = non_default();
        let mut s = before.clone();
        s.apply(Action::Silence);
        assert_eq!(s, before);
    }

    #[test]
    fn screen_rect_contains_is_inclusive_left_top_exclusive_right_bottom() {
        let r = ScreenRect { left: -100, top: 50, width: 200, height: 10 };
        let p = |x, y| ScreenPoint { x, y };
        assert!(r.contains(p(-100, 50)));
        assert!(r.contains(p(99, 59)));
        assert!(r.contains(p(0, 55)));
        assert!(!r.contains(p(100, 55)));
        assert!(!r.contains(p(0, 60)));
        assert!(!r.contains(p(-101, 55)));
        assert!(!r.contains(p(0, 49)));
    }

    #[test]
    fn empty_screen_rect_contains_nothing() {
        let r = ScreenRect { left: 0, top: 0, width: 0, height: 0 };
        assert!(!r.contains(ScreenPoint { x: 0, y: 0 }));
    }

    #[test]
    fn screen_point_and_rect_display_for_logs() {
        assert_eq!(ScreenPoint { x: -5, y: 7 }.to_string(), "(-5, 7)");
        let r = ScreenRect { left: 812, top: -64, width: 1240, height: 32 };
        assert_eq!(r.to_string(), "(812, -64) 1240x32");
    }

    #[test]
    fn sanitize_replaces_non_finite_floats() {
        let mut s = AppState {
            zoom: f32::NAN,
            smooth_speed: f32::INFINITY,
            edge_threshold: f32::NAN,
            sharpen_strength: f32::NAN,
            ..AppState::default()
        };
        s.sanitize();
        assert_eq!(s.zoom, AppState::default().zoom);
        assert_eq!(s.smooth_speed, AppState::default().smooth_speed);
        assert_eq!(s.edge_threshold, AppState::default().edge_threshold);
        assert_eq!(s.sharpen_strength, AppState::default().sharpen_strength);
    }

    #[test]
    fn sanitize_keeps_zoom_between_old_and_new_maximum() {
        for z in [1.0, 6.0, 10.0, 10.5, 15.0, 20.0] {
            let mut s = AppState { zoom: z, ..AppState::default() };
            s.sanitize();
            assert_eq!(s.zoom, z);
        }
    }

    #[test]
    fn sanitize_leaves_valid_state_alone() {
        let mut s = non_default();
        let before = s.clone();
        s.sanitize();
        assert_eq!(s, before);
    }

    #[test]
    fn pointer_look_compares_by_shape_and_by_arc() {
        let shape = PointerShape { width: 2, height: 1, hotspot: (0, 0), mask: vec![255, 0] };
        let a = Arc::new(shape.clone());
        let b = Arc::new(shape);
        assert_eq!(PointerLook::Shape(a.clone()), PointerLook::Shape(b.clone()));
        assert!(Arc::ptr_eq(&a, &a.clone()));
        assert!(!Arc::ptr_eq(&a, &b));
        assert_ne!(PointerLook::Hidden, PointerLook::Unknown);
    }
}

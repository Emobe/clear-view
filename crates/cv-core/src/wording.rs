//! What is spoken for the control that has focus (roadmap 9.5, ADR 0015). Pure logic with no
//! Windows types: [`describe_control`] turns a [`Control`] into one phrase at a [`Verbosity`],
//! [`describe_window`] does the same for a window title (roadmap 9.6a), and [`focus_utterances`]
//! wraps both for the speech queue.
//!
//! - The phrase is name, role, state, value, joined by commas (the voice pauses at each).
//! - A name that is really the control's text (Notepad's document, the Save As file name box) is
//!   not read: only the role is (STATUS Finding 27(b)).
//! - A value is spoken only when the control is known not to be a password. "Can't tell" and
//!   `Value::Withheld` say nothing, not even that a value exists.
//! - A control with no name, no value and a role that says nothing is not spoken (the Alt+Tab pane,
//!   Finding 27(c)).
//! - Reading commands (roadmap 9.8a) speak the same title and control phrase from the last focus
//!   event, as `Kind::Command`: [`read_command_utterances`].
//! - Roadmap 9.7: a list item, menu item, tab, tree item or radio button says its place among its
//!   siblings ("3 of 7") at Normal and Full, when UI Automation gave it. A radio button with no
//!   toggle state says "checked" or "not checked" from its selection, and a tab says "selected" or
//!   "not selected" at every level. Checked and expanded states were already spoken (9.5).
//! - When the foreground window changed, the title is spoken first, at every verbosity level, then
//!   the dialog's text (roadmap 9.6b1, ADR 0016) as one utterance, then the control. A title or a
//!   piece of dialog text equal to the control's name is said once, by the control. A window with
//!   no title says nothing.
//! - Typing echo (roadmap 10.2a, ADR 0020) names space, punctuation and symbols with
//!   [`character_name`]; `typing::TypingEcho` decides when.
//!
//! The numbers ([`NAME_MAX`], [`VALUE_SPOKEN_MAX`], [`TITLE_MAX`], [`DIALOG_SPOKEN_MAX`]) are
//! starting values.

use serde::{Deserialize, Serialize};

use crate::events::AppId;
use crate::focus::{
    Checked, Control, DialogNode, FocusSource, Password, ReadOutcome, Role, Value, WINDOW_UTTERANCES,
    WindowInfo, clean_name, flat_key, is_label,
};
use crate::speech::{Kind, ReadCommand, Utterance};

/// A name longer than this is cut at a word (or, for a text box or document, taken to be the text
/// itself and not read).
pub const NAME_MAX: usize = 80;
/// A value is cut at a word near this many characters before it is spoken.
pub const VALUE_SPOKEN_MAX: usize = 100;
/// A window title is cut at a word near this many characters (browser tabs run long).
pub const TITLE_MAX: usize = 80;
/// A dialog's text is cut at a word near this many characters (ADR 0016). Starting value.
pub const DIALOG_SPOKEN_MAX: usize = 300;

/// How much is said about a focused control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Verbosity {
    /// The name, whether it is checked or unavailable, and the value. The role only when there
    /// is no name. A tab also says whether it is selected.
    Brief,
    /// Adds the role (not for labels or list items that have a name), expanded or collapsed, and
    /// the position ("3 of 7") of items that have one.
    #[default]
    Normal,
    /// Adds every role and "selected".
    Full,
}

impl Verbosity {
    pub const ALL: [Verbosity; 3] = [Self::Brief, Self::Normal, Self::Full];

    /// The panel's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Brief => "Brief",
            Self::Normal => "Normal",
            Self::Full => "Full",
        }
    }
}

/// The utterances for a focus event, in the order they are spoken: when the foreground window
/// changed, the window title, the inner dialog's name and the dialog's text; when only the inner
/// dialog changed, its name and the dialog's text; then the control. All are `Kind::Focus`, so the
/// queue speaks them as one batch and the control does not cut the title off (ADR 0013, ADR 0015,
/// ADR 0016, ADR 0018). Any may be missing; the list is empty when there is nothing to say.
pub fn focus_utterances(
    window: &WindowInfo,
    window_changed: bool,
    dialog_changed: bool,
    control: Option<&Control>,
    verbosity: Verbosity,
) -> Vec<Utterance> {
    let phrase = control.map(|c| describe_control(c, verbosity)).unwrap_or_default();
    let mut title = if window_changed { describe_window(&window.title) } else { String::new() };
    // The name the control speaks, if any. A name that is not spoken (a document's text) is none.
    let control_name = control
        .and_then(|c| spoken_name(&c.name, is_text_role(c.role)).0)
        .map(|name| name.to_lowercase());
    // A title that is the name the control speaks is said once, by the control, whose phrase has
    // the role ("Save As, dialog").
    if !title.is_empty() && control_name.as_deref() == Some(title.to_lowercase().as_str()) {
        title.clear();
    }
    let (dialog_name, dialog) = if window_changed || dialog_changed {
        (
            describe_dialog_name(&window.dialog_name, &window.title, control_name.as_deref()),
            describe_dialog_text(&window.dialog_text, control_name.as_deref()),
        )
    } else {
        (String::new(), String::new())
    };
    [title, dialog_name, dialog, phrase]
        .into_iter()
        .filter(|text| !text.is_empty())
        .map(|text| Utterance::new(Kind::Focus, text))
        .collect()
}

/// What a reading command says (roadmap 9.8a): one `Kind::Command` utterance, so it cuts off
/// whatever is speaking. `window` and `control` are the last focus event's, `None` when none was
/// seen. [`ReadCommand::Title`] says the window title as a focus announcement does;
/// [`ReadCommand::Item`] says the control as a focus announcement does, at `verbosity`. The
/// control's value is spoken only as [`describe_control`] allows, so a password field says nothing
/// about its value. When there is nothing to say, a short phrase says so, because a key press
/// should always be answered.
pub fn read_command_utterances(
    command: ReadCommand,
    window: Option<&WindowInfo>,
    control: Option<&Control>,
    verbosity: Verbosity,
) -> Vec<Utterance> {
    let (text, nothing) = match command {
        ReadCommand::Title => match window {
            None => (String::new(), "No window"),
            Some(w) => (describe_window(&w.title), "No window title"),
        },
        ReadCommand::Item => {
            (control.map(|c| describe_control(c, verbosity)).unwrap_or_default(), NOTHING_IN_FOCUS)
        }
    };
    let text = if text.is_empty() { nothing.to_string() } else { text };
    vec![Utterance::new(Kind::Command, text)]
}

/// What the window read says (roadmap 9.8b1, ADR 0019): the title, the inner dialog's name, then
/// each node in tree order, packed into `Kind::Command` utterances of at most
/// [`DIALOG_SPOKEN_MAX`] characters, at most [`WINDOW_UTTERANCES`] of them. A key press is always
/// answered: no program says "No window", nothing to read says so, a read that hung says the title,
/// the dialog's cached text and that the window can't be read.
///
/// A node says:
/// - a text that is not focusable: its text, unless it labels the next focusable sibling (ADR
///   0016's label rule), equals the title or repeats an earlier text;
/// - a password node, or one where the source can't tell: its role only, never its name;
/// - any other node with a name: [`describe_control`] at `verbosity`, with no value (a document,
///   a text box or a Terminal says its name and role, a name that long being the text itself);
/// - nothing when it is offscreen (with its children), a pane, or has no name.
pub fn window_read_utterances(
    app: Option<&AppId>,
    window: &WindowInfo,
    nodes: &[DialogNode],
    outcome: ReadOutcome,
    verbosity: Verbosity,
) -> Vec<Utterance> {
    let say = |text: &str| Utterance::new(Kind::Command, text.to_string());
    if app.is_none() {
        return vec![say(NO_WINDOW)];
    }
    let mut pieces: Vec<String> = vec![
        describe_window(&window.title),
        describe_dialog_name(&window.dialog_name, &window.title, None),
    ];
    let mut more = false;
    match outcome {
        ReadOutcome::Unreadable => {
            pieces.push(describe_dialog_text(&window.dialog_text, None));
            pieces.push(WINDOW_UNREADABLE.to_string());
        }
        ReadOutcome::Complete | ReadOutcome::Cut => {
            pieces.extend(window_node_pieces(nodes, &window.title, verbosity));
            more = outcome == ReadOutcome::Cut;
        }
    }
    pieces.retain(|p| !p.is_empty());
    if pieces.is_empty() {
        // A budget that ran out before anything speakable is not an empty window.
        return vec![say(if more { MORE_NOT_READ } else { NOTHING_TO_READ })];
    }
    let mut packed = pack(pieces);
    // The cap leaves room for the closing phrase, so the start of the batch is never dropped.
    if more || packed.len() > WINDOW_UTTERANCES {
        packed.truncate(WINDOW_UTTERANCES - 1);
        packed.push(MORE_NOT_READ.to_string());
    }
    packed.iter().map(|text| say(text)).collect()
}

/// Said by [`window_read_utterances`] when there is no window to read.
const NO_WINDOW: &str = "No window";
/// Said when the window has no title and nothing worth saying in it.
const NOTHING_TO_READ: &str = "Nothing to read";
/// Said after the title when the read hung or no source answered.
const WINDOW_UNREADABLE: &str = "Window can't be read";
/// Said last when a budget ran out or the utterance cap was reached.
const MORE_NOT_READ: &str = "More not read";

/// What each node of a window read says, in tree order (see [`window_read_utterances`]).
fn window_node_pieces(nodes: &[DialogNode], title: &str, verbosity: Verbosity) -> Vec<String> {
    let title_key = flat_key(title);
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    // Below this depth, nodes belong to an offscreen node.
    let mut hidden: Option<usize> = None;
    for (i, node) in nodes.iter().enumerate() {
        if let Some(depth) = hidden {
            if node.depth > depth {
                continue;
            }
            hidden = None;
        }
        if node.offscreen {
            hidden = Some(node.depth);
            continue;
        }
        if node.states.password != Password::No {
            // The role only: the name is never used (the platform emptied it, and "can't tell"
            // counts as a password).
            let mut c = Control::new("", node.role, FocusSource::Uia);
            c.states.password = Password::Yes;
            out.push(describe_control(&c, verbosity));
            continue;
        }
        let name = flatten(&node.name);
        if name.is_empty() || node.role == Role::Pane {
            continue;
        }
        if node.role == Role::Text && !node.focusable {
            let key = flat_key(&name);
            if key == title_key || seen.contains(&key) || is_label(nodes, i) {
                continue;
            }
            seen.push(key);
            out.push(cut_at_word(&name, DIALOG_SPOKEN_MAX));
            continue;
        }
        // No value, no position: a window read says what a node is, not what is in it.
        let mut c = Control::new(node.name.clone(), node.role, FocusSource::Uia);
        c.states = node.states;
        out.push(describe_control(&c, verbosity));
    }
    out
}

/// Joins pieces with ". " (a plain space after one that already ends in a stop) into utterances
/// of at most [`DIALOG_SPOKEN_MAX`] characters; a piece longer than that is cut at a word.
fn pack(pieces: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for piece in pieces {
        let piece = cut_at_word(&piece, DIALOG_SPOKEN_MAX);
        if piece.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            let sep = if last.ends_with(['.', '!', '?', ':']) { " " } else { ". " };
            if last.chars().count() + sep.len() + piece.chars().count() <= DIALOG_SPOKEN_MAX {
                last.push_str(sep);
                last.push_str(&piece);
                continue;
            }
        }
        out.push(piece);
    }
    out
}

/// Said by [`ReadCommand::Item`] when the last focus event had no control worth saying.
const NOTHING_IN_FOCUS: &str = "Nothing in focus";

/// The window title as it is spoken, or an empty string for a window with no title. Said at every
/// verbosity level. A title is not cleaned of `&` as a control name is: it is not a Win32 label.
pub fn describe_window(title: &str) -> String {
    cut_at_word(&flatten(title), TITLE_MAX)
}

/// An inner dialog's name as it is spoken (ADR 0018), or an empty string: flattened and cut at a
/// word near [`TITLE_MAX`]. Dropped when the window title contains it, ignoring case (Notepad's
/// prompt is named "Notepad" inside "Untitled - Notepad"), and when it is the name the control
/// speaks (`control_name`, lowercase): the control says it. Said at every verbosity level.
pub fn describe_dialog_name(name: &str, title: &str, control_name: Option<&str>) -> String {
    let name = flatten(name);
    let lower = name.to_lowercase();
    if name.is_empty()
        || flatten(title).to_lowercase().contains(&lower)
        || control_name == Some(lower.as_str())
    {
        return String::new();
    }
    cut_at_word(&name, TITLE_MAX)
}

/// A dialog's text as one utterance, or an empty string. The pieces are joined with ". " (a plain
/// space after one that already ends in a stop), flattened, and cut at a word near
/// [`DIALOG_SPOKEN_MAX`]. A piece equal to the name the control speaks (`control_name`, lowercase)
/// is left out: the control says it. Said at every verbosity level, like the title (ADR 0016).
pub fn describe_dialog_text(pieces: &[String], control_name: Option<&str>) -> String {
    let mut out = String::new();
    for piece in pieces {
        let piece = flatten(piece);
        if piece.is_empty() || control_name == Some(piece.to_lowercase().as_str()) {
            continue;
        }
        if !out.is_empty() {
            out.push_str(if out.ends_with(['.', '!', '?', ':']) { " " } else { ". " });
        }
        out.push_str(&piece);
    }
    cut_at_word(&out, DIALOG_SPOKEN_MAX)
}

/// What Clearview says about its own toolbar (ADR 0077). `title`: its window came to the front.
/// `entered`: the groups the keyboard came into, the outermost first. `before`: the same control as it
/// was last said; then only what changed is said.
pub fn toolbar_utterances(
    title: Option<&str>,
    entered: &[String],
    control: &Control,
    before: Option<&Control>,
    verbosity: Verbosity,
) -> Vec<Utterance> {
    let texts = match before {
        Some(before) => vec![describe_change(before, control, verbosity)],
        None => {
            // A group often has the name of the group or the control in it.
            let mut parts: Vec<String> = Vec::new();
            for group in entered.iter().map(|g| flatten(g)) {
                if !group.is_empty() && !parts.last().is_some_and(|last| *last == group) {
                    parts.push(group);
                }
            }
            if parts.last().is_some_and(|last| *last == flatten(&control.name)) {
                parts.pop();
            }
            parts.push(describe_control(control, verbosity));
            parts.retain(|part| !part.is_empty());
            vec![title.map(describe_window).unwrap_or_default(), parts.join(", ")]
        }
    };
    texts.into_iter().filter(|text| !text.is_empty()).map(|text| Utterance::new(Kind::Focus, text)).collect()
}

/// What is new about a control that still has the focus: its name, state or value.
fn describe_change(before: &Control, now: &Control, verbosity: Verbosity) -> String {
    let mut parts = Vec::new();
    if before.name != now.name {
        parts.extend(spoken_name(&now.name, false).0);
    }
    let (was, is) = (check_and_selected_words(before, verbosity), check_and_selected_words(now, verbosity));
    if was != is {
        parts.extend([is.0, is.1].into_iter().flatten().map(str::to_owned));
    }
    if before.value != now.value {
        parts.extend(spoken_value(now));
    }
    parts.join(", ")
}

/// One phrase for a control, or an empty string when there is nothing worth saying.
pub fn describe_control(c: &Control, verbosity: Verbosity) -> String {
    let password = c.states.password == Password::Yes;
    let value = spoken_value(c);
    let (name, name_was_text) = spoken_name(&c.name, is_text_role(c.role));
    // A name equal to the value is said once.
    let value = match (&name, value) {
        (Some(n), Some(v)) if *n == v => None,
        (_, v) => v,
    };

    let role = role_word(c.role, password, verbosity, name.is_some())
        // A long name that was dropped as text still tells you where you are.
        .or(if name_was_text && c.role.is_empty() { Some("text") } else { None });

    if name.is_none() && role.is_none() && value.is_none() {
        return String::new();
    }

    let mut parts: Vec<&str> = Vec::new();
    if let Some(n) = &name {
        parts.push(n);
    }
    if let Some(r) = role {
        parts.push(r);
    }
    let (check_word, selected_word) = check_and_selected_words(c, verbosity);
    if let Some(w) = check_word {
        parts.push(w);
    }
    if verbosity != Verbosity::Brief {
        match c.states.expanded {
            Some(true) => parts.push("expanded"),
            Some(false) => parts.push("collapsed"),
            None => {}
        }
    }
    if let Some(w) = selected_word {
        parts.push(w);
    }
    let position = spoken_position(c, verbosity);
    if let Some(p) = &position {
        parts.push(p);
    }
    if c.states.enabled == Some(false) {
        parts.push("unavailable");
    }
    if let Some(v) = &value {
        parts.push(v);
    }
    parts.join(", ")
}

/// The words for "checked" and for "selected". A radio button with no toggle state is checked when
/// it is selected (UI Automation gives radio buttons the SelectionItem pattern, not Toggle), and
/// then says nothing more about selection. A tab says whether it is the selected one at every
/// level. Any other control says "selected" at Full.
fn check_and_selected_words(
    c: &Control,
    verbosity: Verbosity,
) -> (Option<&'static str>, Option<&'static str>) {
    let check = match c.states.checked {
        Some(Checked::On) => Some("checked"),
        Some(Checked::Off) => Some("not checked"),
        Some(Checked::Mixed) => Some("partially checked"),
        None => None,
    };
    match c.role {
        Role::RadioButton if check.is_none() => {
            let from_selection = c.states.selected.map(|on| if on { "checked" } else { "not checked" });
            (from_selection, None)
        }
        Role::RadioButton => (check, None),
        Role::TabItem => {
            let word = c.states.selected.map(|on| if on { "selected" } else { "not selected" });
            (check, word)
        }
        _ => {
            let word = (verbosity == Verbosity::Full && c.states.selected == Some(true))
                .then_some("selected");
            (check, word)
        }
    }
}

/// "3 of 7", for the roles where a place in a set means something, at Normal and Full.
fn spoken_position(c: &Control, verbosity: Verbosity) -> Option<String> {
    if verbosity == Verbosity::Brief {
        return None;
    }
    if !matches!(
        c.role,
        Role::ListItem | Role::MenuItem | Role::TabItem | Role::TreeItem | Role::RadioButton
    ) {
        return None;
    }
    c.position.map(|p| format!("{} of {}", p.index, p.size))
}

/// Roles whose name may be the control's own text, not a label (Finding 27(b)).
fn is_text_role(role: Role) -> bool {
    matches!(role, Role::Edit | Role::Document) || role.is_empty()
}

/// The name to say, and whether a long name was dropped because it is the control's text.
fn spoken_name(raw: &str, text_role: bool) -> (Option<String>, bool) {
    let cleaned = clean_name(raw);
    let mut lines = cleaned.lines().map(flatten).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return (None, false);
    };
    let more_lines = lines.next().is_some();
    if text_role {
        if more_lines || first.chars().count() > NAME_MAX {
            return (None, true);
        }
        return (Some(first), false);
    }
    (Some(cut_at_word(&first, NAME_MAX)), false)
}

/// The value to say: only text, only when the control is known not to be a password.
fn spoken_value(c: &Control) -> Option<String> {
    if c.states.password != Password::No {
        return None;
    }
    let Value::Text(text) = &c.value else {
        return None;
    };
    let flat = flatten(text);
    if flat.is_empty() { None } else { Some(cut_at_word(&flat, VALUE_SPOKEN_MAX)) }
}

/// The role as a spoken word, if this level says it.
fn role_word(role: Role, password: bool, verbosity: Verbosity, named: bool) -> Option<&'static str> {
    // A password field is always marked; the word says nothing about what is typed in it.
    if role == Role::Edit && password {
        return Some("password edit");
    }
    let word = word_for(role)?;
    let say = match verbosity {
        Verbosity::Brief => !named,
        Verbosity::Normal => !named || !matches!(role, Role::Text | Role::ListItem),
        Verbosity::Full => true,
    };
    say.then_some(word)
}

/// `None` for the roles that say nothing.
fn word_for(role: Role) -> Option<&'static str> {
    Some(match role {
        Role::Unknown | Role::Pane | Role::Custom => return None,
        Role::Window => "window",
        Role::Dialog => "dialog",
        Role::Button => "button",
        Role::SplitButton => "split button",
        Role::CheckBox => "check box",
        Role::RadioButton => "radio button",
        Role::Edit => "edit",
        Role::ComboBox => "combo box",
        Role::List => "list",
        Role::ListItem => "list item",
        Role::Menu => "menu",
        Role::MenuBar => "menu bar",
        Role::MenuItem => "menu item",
        Role::Tab => "tab control",
        Role::TabItem => "tab",
        Role::Tree => "tree",
        Role::TreeItem => "tree item",
        Role::Table => "table",
        Role::Header => "header",
        Role::HeaderItem => "column header",
        Role::Slider => "slider",
        Role::Spinner => "spin box",
        Role::ScrollBar => "scroll bar",
        Role::Thumb => "thumb",
        Role::ProgressBar => "progress bar",
        Role::Text => "text",
        Role::Link => "link",
        Role::Image => "image",
        Role::Document => "document",
        Role::Group => "group",
        Role::ToolBar => "tool bar",
        Role::StatusBar => "status bar",
        Role::TitleBar => "title bar",
        Role::ToolTip => "tool tip",
        Role::Separator => "separator",
        Role::Calendar => "calendar",
        Role::AppBar => "app bar",
    })
}

/// Whitespace runs (including line breaks) become single spaces.
fn flatten(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `max` characters, ending at the last whole word when the cut falls inside one.
fn cut_at_word(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    end_at_word(s, s.char_indices().nth(max).map_or(s.len(), |(i, _)| i))
}

/// `s` up to the byte `end`, or up to the last whole word when that falls inside one.
fn end_at_word(s: &str, end: usize) -> String {
    let head = &s[..end];
    let cut = if s[end..].starts_with(char::is_whitespace) {
        head
    } else {
        head.rsplit_once(char::is_whitespace).map_or(head, |(words, _)| words)
    };
    cut.trim_end().to_string()
}

// ── Typing echo (roadmap 10.2a, ADR 0020) ────────────────────────────────────────────────────

/// Said for Backspace when it did not remove a character of the current word.
pub const BACKSPACE: &str = "backspace";
/// Said for Delete.
pub const DELETE: &str = "delete";
/// Said for Enter.
pub const ENTER: &str = "enter";

/// Said when Ctrl+Alt+Shift+K picks a typing echo mode (roadmap 10.3), for example
/// "Typing echo, words".
pub fn typing_echo_mode_spoken(mode: crate::TypingEchoMode) -> String {
    format!("Typing echo, {}", mode.label().to_lowercase())
}

/// Said once on a first launch, when speech is on and no settings were loaded (ADR 0039, roadmap
/// 13.1a). The key named here is `Action::ToggleSpeech`'s binding; a test in `hotkeys` fails if
/// that binding changes.
pub fn first_launch_spoken() -> &'static str {
    "Clearview speech is on. Control, Alt, Shift, S switches speech off."
}

/// Said once at every start with speech on (ADR 0043, roadmap 13.1c): the first-launch line when
/// defaults were used for the whole state (`fresh`), else a short line that says Clearview runs.
pub fn launch_spoken(fresh: bool) -> &'static str {
    if fresh { first_launch_spoken() } else { "Clearview on." }
}

/// In a message box, when Clearview is started while another copy of it is stuck (ADR 0082).
pub fn not_answering() -> &'static str {
    "Clearview is already running, but it does not answer.\n\nTo end it, press Control, Shift and Escape, choose \
     clear-view.exe in the list, and press Delete. Then start Clearview again."
}

/// Said when the magnifier steps aside and when it is back (ADR 0080). `None`: the user switched it
/// off, and knows.
pub fn picture_spoken(news: crate::picture::News) -> Option<&'static str> {
    use crate::picture::{News, Trouble};
    match news {
        News::Gone(Trouble::Capture) => {
            Some("No picture of the screen. The magnifier will be back when there is one.")
        }
        News::Gone(why) => Some(picture_shown(why)),
        News::Back => Some("The magnifier is back."),
        News::Off => None,
    }
}

/// The line on the toolbar while the magnifier is away (ADR 0080).
pub fn picture_shown(why: crate::picture::Trouble) -> &'static str {
    use crate::picture::Trouble;
    match why {
        Trouble::Capture => {
            "No picture of the screen from Windows. The magnifier will be back when there is one."
        }
        Trouble::Graphics => "The graphics card stopped. Starting the magnifier again.",
        Trouble::GraphicsGone => {
            "The graphics card does not work. Switch the magnifier off and on to try again."
        }
        Trouble::Stopped => "The magnifier has stopped. Exit Clearview and start it again.",
    }
}

/// Said when Ctrl+Alt+Shift+M picks a mouse echo mode (ADR 0022), for example "Mouse echo, line".
pub fn mouse_echo_mode_spoken(mode: crate::speech::MouseEchoMode) -> String {
    format!("Mouse echo, {}", mode.label().to_lowercase())
}

/// The UK English name a typed character is spoken by: space, punctuation, symbols and the spacing
/// accents a dead key writes. `None` for letters, digits and anything else, which are spoken as
/// typed.
pub fn character_name(c: char) -> Option<&'static str> {
    Some(match c {
        ' ' => "space",
        '\u{A0}' => "non-breaking space",
        '.' => "full stop",
        ',' => "comma",
        '!' => "exclamation mark",
        '?' => "question mark",
        '\'' => "apostrophe",
        '"' => "quote",
        ':' => "colon",
        ';' => "semicolon",
        '-' => "hyphen",
        '_' => "underscore",
        '(' => "left bracket",
        ')' => "right bracket",
        '[' => "left square bracket",
        ']' => "right square bracket",
        '{' => "left brace",
        '}' => "right brace",
        '<' => "less than",
        '>' => "greater than",
        '/' => "slash",
        '\\' => "backslash",
        '|' => "vertical bar",
        '¦' => "broken bar",
        '@' => "at",
        '#' => "hash",
        '£' => "pound",
        '$' => "dollar",
        '€' => "euro",
        '%' => "percent",
        '&' => "ampersand",
        '*' => "star",
        '+' => "plus",
        '=' => "equals",
        '¬' => "not sign",
        '^' => "caret",
        '~' | '\u{2DC}' => "tilde",
        '`' => "grave",
        '\u{B4}' => "acute",
        '\u{A8}' => "diaeresis",
        '\u{2C6}' => "circumflex",
        '\u{B8}' => "cedilla",
        _ => return None,
    })
}

/// The longest line a caret move speaks, in characters (ADR 0021). The reader asks for one more,
/// so a cut can be told.
pub const CARET_LINE_MAX: usize = 300;
/// What a caret move says where there is no text: a line break, the end of the text, an empty or
/// all-space line, or an embedded object (U+FFFC) with no text of its own.
pub const BLANK: &str = "blank";

/// Characters that end a line or stand for an object: spoken as [`BLANK`], never by themselves.
fn is_blank_char(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{B}' | '\u{C}' | '\u{85}' | '\u{2028}' | '\u{2029}' | '\u{FFFC}')
}

/// What the text at the caret says after a navigation key (ADR 0021):
///
/// - Character: the character named as in typing echo ("space", "full stop"); a tab says "tab";
///   a line break, the end of the text (empty) or an object says [`BLANK`].
/// - Word: the word with trailing spaces and line breaks trimmed; if that leaves nothing, the
///   character rule for its first character. A word of one character is named ("full stop").
/// - Line: the line with trailing spaces and line breaks trimmed, cut at [`CARET_LINE_MAX`]
///   characters; an empty or all-space line says [`BLANK`].
pub fn caret_text(unit: crate::typing::CaretUnit, text: &str) -> String {
    use crate::typing::CaretUnit;
    let trimmed = text.trim_end_matches(|c: char| c.is_whitespace() || is_blank_char(c));
    match unit {
        CaretUnit::Character => caret_character(text),
        // The character at the caret: the first one.
        CaretUnit::Word if trimmed.is_empty() => {
            caret_character(text.chars().next().map_or("", |c| &text[..c.len_utf8()]))
        }
        CaretUnit::Word => caret_character(trimmed),
        CaretUnit::Line if trimmed.chars().all(|c| c.is_whitespace() || is_blank_char(c)) => BLANK.to_string(),
        CaretUnit::Line => trimmed.chars().take(CARET_LINE_MAX).collect(),
    }
}

/// The character rule: one character by name, more as written, none or only line breaks blank.
fn caret_character(text: &str) -> String {
    let text = text.trim_end_matches(is_blank_char);
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (None, _) => BLANK.to_string(),
        (Some('\t'), None) => "tab".to_string(),
        (Some(c), None) => character_name(c).map_or_else(|| c.to_string(), str::to_string),
        _ => text.to_string(),
    }
}

// ── Mouse echo (ADR 0022) ────────────────────────────────────────────────────────────────────

/// What resting the pointer says (ADR 0022). Blank text, or an element with no name, gives `""`,
/// never [`BLANK`]: mouse echo is silent over nothing.
///
/// - Word: trimmed of spaces, line breaks and objects at both ends; one character is named as in
///   typing echo ("full stop").
/// - Line: trimmed the same way and cut at a word near [`CARET_LINE_MAX`] characters.
/// - Element: its name and role as a focused control with no states, value or position says them.
///   One marked password says "<name>, password edit" as focus speech does, and "password edit"
///   with no name (ADR 0023). Never a value.
pub fn pointer_text(target: &crate::events::PointerTarget, verbosity: Verbosity) -> String {
    use crate::events::{PointerTarget, PointerUnit};
    match target {
        PointerTarget::Text { unit, text } => {
            let trimmed = pointer_trim(text.as_str());
            match unit {
                PointerUnit::Word => {
                    let mut chars = trimmed.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => character_name(c).map_or_else(|| c.to_string(), str::to_string),
                        _ => trimmed.to_string(),
                    }
                }
                PointerUnit::Line => cut_at_word(trimmed, CARET_LINE_MAX),
            }
        }
        // An unnamed element says nothing, except a password Edit, which says "password edit"
        // (ADR 0023).
        PointerTarget::Element { name, role, password }
            if name.trim().is_empty() && !(*password && *role == Role::Edit) =>
        {
            String::new()
        }
        PointerTarget::Element { name, role, password } => {
            let mut control = Control::new(name.clone(), *role, crate::focus::FocusSource::Uia);
            if *password {
                control.states.password = Password::Yes;
            }
            describe_control(&control, verbosity)
        }
    }
}

/// Whether text read under the pointer says nothing once trimmed as [`pointer_text`] trims it:
/// only spaces, line breaks and object characters (U+FFFC). The hover thread then falls back to
/// the element (ADR 0022 step 4), so an image in a page says its name.
pub fn pointer_text_is_blank(text: &str) -> bool {
    pointer_trim(text).is_empty()
}

fn pointer_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || is_blank_char(c))
}

// ── Reading documents (ADR 0028) ─────────────────────────────────────────────────────────────

/// What reading says about itself.
pub fn reading_note(note: crate::events::ReadNote) -> &'static str {
    use crate::events::ReadNote;
    match note {
        ReadNote::Nothing | ReadNote::OwnWindow => "Nothing to read here",
        ReadNote::Password => "Password field",
        ReadNote::Hung => "Program not responding",
        ReadNote::Skipped | ReadNote::StepSkipped => "Part not read",
        ReadNote::End | ReadNote::StepEnd => "End of text",
        ReadNote::Top => "Top of text",
    }
}

/// Said when Ctrl+Alt+Shift+U picks what a step moves by (ADR 0029), for example
/// "Step by sentence".
pub fn read_unit_spoken(unit: crate::reading::ReadUnit) -> String {
    format!("Step by {}", unit.label().to_lowercase())
}

/// What a step says (ADR 0029): the unit's clean text without the space around it, `""` for a blank
/// one. A Word of one character is named as in typing echo ("full stop"). Over
/// [`READ_CHUNK_MAX`](crate::reading::READ_CHUNK_MAX) UTF-16 units it is cut at a word.
pub fn step_text(unit: crate::reading::ReadUnit, text: &str) -> String {
    use crate::reading::{READ_CHUNK_MAX, ReadUnit, clean};
    let cleaned = clean(text);
    let text = cleaned.trim();
    let mut chars = text.chars();
    if unit == ReadUnit::Word
        && let (Some(c), None) = (chars.next(), chars.next())
    {
        return character_name(c).map_or_else(|| c.to_string(), str::to_string);
    }
    let mut units = 0;
    let over = text.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > READ_CHUNK_MAX
    });
    over.map_or_else(|| text.to_string(), |(end, _)| end_at_word(text, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focus::{FocusSource, Position, States};

    fn own(name: &str, role: Role, value: &str) -> Control {
        let mut c = Control::new(name, role, FocusSource::Toolbar);
        c.states.password = Password::No;
        if !value.is_empty() {
            c.value = Value::Text(value.into());
        }
        c
    }

    fn toolbar(title: Option<&str>, entered: &[&str], c: &Control, before: Option<&Control>) -> Vec<String> {
        let entered: Vec<String> = entered.iter().map(|g| g.to_string()).collect();
        let said = toolbar_utterances(title, &entered, c, before, Verbosity::Normal);
        assert!(said.iter().all(|u| u.kind == Kind::Focus));
        said.into_iter().map(|u| u.text).collect()
    }

    #[test]
    fn the_toolbar_says_its_title_the_group_and_the_control() {
        let c = own("Magnifier", Role::Button, "On");
        assert_eq!(toolbar(Some("Clearview"), &[], &c, None), ["Clearview", "Magnifier, button, On"]);
        let mut c = own("Off", Role::RadioButton, "");
        c.states.checked = Some(Checked::On);
        c.position = Position::from_raw(1, 3);
        let said = ["Mouse echo, Say, Off, radio button, checked, 1 of 3"];
        assert_eq!(toolbar(None, &["Mouse echo", "Say"], &c, None), said);
    }

    #[test]
    fn a_group_with_the_name_of_what_is_in_it_is_said_once() {
        let c = own("Black", Role::RadioButton, "");
        assert_eq!(toolbar(None, &["Fill colour", "Fill colour"], &c, None), ["Fill colour, Black, radio button"]);
        let c = own("Reading step", Role::Edit, "");
        assert_eq!(toolbar(None, &["Reading", "Reading step"], &c, None), ["Reading, Reading step, edit"]);
    }

    #[test]
    fn a_change_on_the_toolbar_says_only_what_is_new() {
        let off = own("Magnifier", Role::Button, "Off");
        assert_eq!(toolbar(None, &[], &own("Magnifier", Role::Button, "On"), Some(&off)), ["On"]);
        let docked = own("Window, docked top", Role::Button, "");
        assert_eq!(toolbar(None, &[], &docked, Some(&own("Window, full screen", Role::Button, ""))), ["Window, docked top"]);
        let mut ticked = own("Sharpen text edges", Role::CheckBox, "");
        ticked.states.checked = Some(Checked::Off);
        let before = ticked.clone();
        ticked.states.checked = Some(Checked::On);
        assert_eq!(toolbar(None, &[], &ticked, Some(&before)), ["checked"]);
        assert!(toolbar(None, &[], &ticked, Some(&ticked)).is_empty());
        // "Can't tell" counts as a password.
        let mut secret = own("Key", Role::Edit, "abc");
        secret.states.password = Password::CantTell;
        assert!(toolbar(None, &[], &secret, Some(&own("Key", Role::Edit, "ab"))).is_empty());
    }

    #[test]
    fn first_launch_spoken_gives_the_line() {
        assert_eq!(first_launch_spoken(), "Clearview speech is on. Control, Alt, Shift, S switches speech off.");
    }

    #[test]
    fn launch_spoken_is_the_first_launch_line_when_fresh() {
        assert_eq!(launch_spoken(true), first_launch_spoken());
    }

    #[test]
    fn launch_spoken_is_short_otherwise() {
        assert_eq!(launch_spoken(false), "Clearview on.");
    }

    #[test]
    fn picture_wording() {
        use crate::picture::{News, Trouble};
        assert_eq!(
            picture_spoken(News::Gone(Trouble::Capture)),
            Some("No picture of the screen. The magnifier will be back when there is one.")
        );
        assert_eq!(picture_spoken(News::Back), Some("The magnifier is back."));
        assert_eq!(picture_spoken(News::Off), None);
        for why in [Trouble::Graphics, Trouble::GraphicsGone, Trouble::Stopped] {
            assert_eq!(picture_spoken(News::Gone(why)), Some(picture_shown(why)));
        }
        assert!(picture_shown(Trouble::Capture).starts_with("No picture of the screen"));
    }

    #[test]
    fn reading_note_wording() {
        use crate::events::ReadNote;
        assert_eq!(reading_note(ReadNote::Nothing), "Nothing to read here");
        assert_eq!(reading_note(ReadNote::OwnWindow), "Nothing to read here");
        assert_eq!(reading_note(ReadNote::Password), "Password field");
        assert_eq!(reading_note(ReadNote::Hung), "Program not responding");
        assert_eq!(reading_note(ReadNote::Skipped), "Part not read");
        assert_eq!(reading_note(ReadNote::End), "End of text");
        assert_eq!(reading_note(ReadNote::Top), "Top of text");
        assert_eq!(reading_note(ReadNote::StepEnd), "End of text");
        assert_eq!(reading_note(ReadNote::StepSkipped), "Part not read");
    }

    #[test]
    fn read_unit_spoken_names_the_unit() {
        use crate::reading::ReadUnit;
        assert_eq!(
            ReadUnit::ALL.map(read_unit_spoken),
            ["Step by word", "Step by line", "Step by sentence", "Step by paragraph"]
        );
    }

    #[test]
    fn step_text_per_unit() {
        use crate::reading::ReadUnit::{Line, Paragraph, Sentence, Word};
        assert_eq!(step_text(Word, "hello "), "hello");
        assert_eq!(step_text(Word, "don't"), "don't");
        assert_eq!(step_text(Word, ". "), "full stop");
        assert_eq!(step_text(Word, "a\r"), "a");
        for unit in [Line, Sentence, Paragraph] {
            assert_eq!(step_text(unit, " One\ttwo.\r\n"), "One two.", "{unit:?}");
            // Only a word is named.
            assert_eq!(step_text(unit, "."), ".", "{unit:?}");
        }
        for unit in crate::reading::ReadUnit::ALL {
            assert_eq!(step_text(unit, " \r\n\u{FFFC}"), "", "{unit:?}");
        }
    }

    #[test]
    fn step_text_is_cut_at_the_cap() {
        use crate::reading::{READ_CHUNK_MAX, ReadUnit};
        let line = |text: &str| step_text(ReadUnit::Line, text);
        let full = "x".repeat(READ_CHUNK_MAX);
        assert_eq!(line(&full), full);
        assert_eq!(line(&format!("{full}y")), full, "no space: at the cap");
        // Between words: 400 of five units with their space fill the cap, the last one without it.
        assert_eq!(line(&"word ".repeat(401)), "word ".repeat(400).trim_end());
        assert_eq!(line(&format!("a {}", "word ".repeat(401))), format!("a {}", "word ".repeat(399)).trim_end());
        // UTF-16 units, and never half a pair.
        assert_eq!(line(&format!("x{}", "💣".repeat(READ_CHUNK_MAX))), format!("x{}", "💣".repeat(999)));
    }

    // ── Mouse echo (ADR 0022) ──

    use crate::events::{HiddenText, PointerTarget, PointerUnit};

    fn pointer(unit: PointerUnit, text: &str) -> String {
        pointer_text(&PointerTarget::Text { unit, text: HiddenText(text.into()) }, Verbosity::Normal)
    }

    fn element(name: &str, role: Role, v: Verbosity) -> String {
        pointer_text(&PointerTarget::Element { name: name.into(), role, password: false }, v)
    }

    fn password_element(name: &str, role: Role, v: Verbosity) -> String {
        pointer_text(&PointerTarget::Element { name: name.into(), role, password: true }, v)
    }

    #[test]
    fn a_password_edit_says_its_name_and_password_edit_at_every_verbosity() {
        for v in Verbosity::ALL {
            assert_eq!(password_element("PIN", Role::Edit, v), "PIN, password edit", "{v:?}");
        }
    }

    #[test]
    fn an_unnamed_password_edit_says_password_edit() {
        for v in Verbosity::ALL {
            assert_eq!(password_element("", Role::Edit, v), "password edit", "{v:?}");
            assert_eq!(password_element("  ", Role::Edit, v), "password edit", "{v:?}");
        }
    }

    #[test]
    fn an_unnamed_password_element_that_is_not_an_edit_says_nothing() {
        for v in Verbosity::ALL {
            assert_eq!(password_element("", Role::Button, v), "", "{v:?}");
            assert_eq!(password_element("", Role::Document, v), "", "{v:?}");
        }
    }

    #[test]
    fn a_named_element_not_marked_password_is_unchanged() {
        for v in Verbosity::ALL {
            let c = Control::new("PIN", Role::Edit, FocusSource::Uia);
            assert_eq!(element("PIN", Role::Edit, v), describe_control(&c, v), "{v:?}");
            assert!(!element("PIN", Role::Edit, v).contains("password"), "{v:?}");
        }
    }

    #[test]
    fn pointer_text_is_blank_matches_pointer_text() {
        for text in ["", " ", "\r", "\r\n", "\u{FFFC}", " \t \u{FFFC}\n", "a", " word ", "\u{FFFC}x"] {
            for unit in [PointerUnit::Word, PointerUnit::Line] {
                assert_eq!(pointer_text_is_blank(text), pointer(unit, text).is_empty(), "{unit:?} {text:?}");
            }
        }
        assert!(pointer_text_is_blank("\r\n"));
        assert!(!pointer_text_is_blank(" word "));
    }

    #[test]
    fn pointer_word_is_trimmed() {
        assert_eq!(pointer(PointerUnit::Word, "hello "), "hello");
        assert_eq!(pointer(PointerUnit::Word, " hello\r\n"), "hello");
        assert_eq!(pointer(PointerUnit::Word, "\u{FFFC}world\t"), "world");
        assert_eq!(pointer(PointerUnit::Word, "it's"), "it's");
    }

    #[test]
    fn pointer_word_single_character_is_named() {
        assert_eq!(pointer(PointerUnit::Word, ". "), "full stop");
        assert_eq!(pointer(PointerUnit::Word, "-"), "hyphen");
        assert_eq!(pointer(PointerUnit::Word, "a "), "a");
        assert_eq!(pointer(PointerUnit::Word, "é"), "é");
    }

    #[test]
    fn pointer_blank_is_empty_not_blank() {
        for unit in [PointerUnit::Word, PointerUnit::Line] {
            for blank in ["", " ", "\r", "\r\n", "\u{FFFC}", " \t \u{FFFC}\n"] {
                assert_eq!(pointer(unit, blank), "", "{unit:?} {blank:?}");
            }
        }
    }

    #[test]
    fn pointer_line_is_cut_at_a_word() {
        assert_eq!(pointer(PointerUnit::Line, "  The quick brown fox.\r\n"), "The quick brown fox.");
        // A line of one character is spoken as written: naming is for words.
        assert_eq!(pointer(PointerUnit::Line, ".\r"), ".");
        let long = "word ".repeat(100);
        let spoken = pointer(PointerUnit::Line, &long);
        assert!(spoken.chars().count() <= CARET_LINE_MAX, "{}", spoken.len());
        assert!(spoken.ends_with("word"), "{spoken}");
        assert_eq!(spoken, cut_at_word(long.trim(), CARET_LINE_MAX));
    }

    #[test]
    fn pointer_element_per_verbosity() {
        for v in Verbosity::ALL {
            let c = Control::new("Save", Role::Button, FocusSource::Uia);
            assert_eq!(element("Save", Role::Button, v), describe_control(&c, v), "{v:?}");
        }
        assert_eq!(element("Save", Role::Button, Verbosity::Normal), "Save, button");
        assert_eq!(element("Recycle Bin", Role::ListItem, Verbosity::Normal), "Recycle Bin");
    }

    #[test]
    fn mouse_echo_mode_spoken_names_the_mode() {
        use crate::speech::MouseEchoMode;
        assert_eq!(mouse_echo_mode_spoken(MouseEchoMode::Off), "Mouse echo, off");
        assert_eq!(mouse_echo_mode_spoken(MouseEchoMode::Word), "Mouse echo, word");
        assert_eq!(mouse_echo_mode_spoken(MouseEchoMode::Line), "Mouse echo, line");
    }

    #[test]
    fn pointer_element_empty_name_says_nothing() {
        for v in Verbosity::ALL {
            assert_eq!(element("", Role::Button, v), "", "{v:?}");
            assert_eq!(element("  ", Role::Edit, v), "", "{v:?}");
        }
    }

    // ── Caret moves (ADR 0021) ──

    use crate::typing::CaretUnit::{Character as Ch, Line, Word};

    #[test]
    fn caret_char_names_and_blank() {
        assert_eq!(caret_text(Ch, "a"), "a");
        assert_eq!(caret_text(Ch, "Z"), "Z");
        assert_eq!(caret_text(Ch, " "), "space");
        assert_eq!(caret_text(Ch, "."), "full stop");
        assert_eq!(caret_text(Ch, "\t"), "tab");
        for blank in ["\r", "\n", "\r\n", "\u{FFFC}"] {
            assert_eq!(caret_text(Ch, blank), BLANK, "{blank:?}");
        }
        // A character UIA gives as more than one code point (a letter and its accent).
        assert_eq!(caret_text(Ch, "e\u{301}"), "e\u{301}");
    }

    #[test]
    fn caret_char_end_of_text_is_blank() {
        assert_eq!(caret_text(Ch, ""), BLANK);
    }

    #[test]
    fn caret_word_trims_and_falls_back() {
        assert_eq!(caret_text(Word, "hello "), "hello");
        assert_eq!(caret_text(Word, "hello\r"), "hello");
        assert_eq!(caret_text(Word, "don't  "), "don't");
        // Only spaces or a line break: the character rule.
        assert_eq!(caret_text(Word, "   "), "space");
        assert_eq!(caret_text(Word, "\r"), BLANK);
        assert_eq!(caret_text(Word, ""), BLANK);
        // A word of one character is named.
        assert_eq!(caret_text(Word, ". "), "full stop");
        assert_eq!(caret_text(Word, "a "), "a");
    }

    #[test]
    fn caret_line_blank_and_trim() {
        assert_eq!(caret_text(Line, "The cat sat.\r"), "The cat sat.");
        assert_eq!(caret_text(Line, "  indented  \r\n"), "  indented");
        for blank in ["", "\r", "\r\n", "   \r", "\t\n", "\u{FFFC}"] {
            assert_eq!(caret_text(Line, blank), BLANK, "{blank:?}");
        }
    }

    #[test]
    fn caret_line_cut_at_max() {
        let long: String = "é".repeat(CARET_LINE_MAX + 1);
        let said = caret_text(Line, &long);
        assert_eq!(said.chars().count(), CARET_LINE_MAX);
        let exact: String = "x".repeat(CARET_LINE_MAX);
        assert_eq!(caret_text(Line, &exact), exact);
    }


    fn control(name: &str, role: Role) -> Control {
        let mut c = Control::new(name, role, FocusSource::Uia);
        c.states.password = Password::No;
        c
    }

    fn say(c: &Control) -> String {
        describe_control(c, Verbosity::Normal)
    }

    fn at(c: &Control, v: Verbosity) -> String {
        describe_control(c, v)
    }

    #[test]
    fn a_button_is_name_then_role() {
        assert_eq!(say(&control("Save", Role::Button)), "Save, button");
    }

    #[test]
    fn the_accelerator_marker_is_dropped() {
        assert_eq!(say(&control("&Save", Role::Button)), "Save, button");
        assert_eq!(say(&control("Fish && Chips", Role::Button)), "Fish & Chips, button");
    }

    #[test]
    fn check_states_are_spoken_at_every_level() {
        for (state, word) in [
            (Checked::On, "checked"),
            (Checked::Off, "not checked"),
            (Checked::Mixed, "partially checked"),
        ] {
            let mut c = control("Remember me", Role::CheckBox);
            c.states.checked = Some(state);
            assert_eq!(at(&c, Verbosity::Normal), format!("Remember me, check box, {word}"));
            assert_eq!(at(&c, Verbosity::Brief), format!("Remember me, {word}"));
            assert_eq!(at(&c, Verbosity::Full), format!("Remember me, check box, {word}"));
        }
    }

    #[test]
    fn an_edit_says_its_value_after_its_role() {
        let mut c = control("Search", Role::Edit);
        c.value = Value::Text("hello world".into());
        assert_eq!(say(&c), "Search, edit, hello world");
        assert_eq!(at(&c, Verbosity::Brief), "Search, hello world");
    }

    #[test]
    fn the_levels_differ_on_the_same_control() {
        let mut c = control("Appearance", Role::TreeItem);
        c.states.expanded = Some(false);
        c.states.selected = Some(true);
        assert_eq!(at(&c, Verbosity::Brief), "Appearance");
        assert_eq!(at(&c, Verbosity::Normal), "Appearance, tree item, collapsed");
        assert_eq!(at(&c, Verbosity::Full), "Appearance, tree item, collapsed, selected");
    }

    #[test]
    fn labels_and_list_items_with_a_name_skip_the_role_at_normal() {
        assert_eq!(say(&control("Downloads", Role::ListItem)), "Downloads");
        assert_eq!(say(&control("Total", Role::Text)), "Total");
        assert_eq!(at(&control("Downloads", Role::ListItem), Verbosity::Full), "Downloads, list item");
    }

    #[test]
    fn a_control_with_no_name_gives_its_role_at_every_level() {
        for v in Verbosity::ALL {
            assert_eq!(at(&control("", Role::ListItem), v), "list item", "{v:?}");
            assert_eq!(at(&control("  ", Role::Button), v), "button", "{v:?}");
        }
    }

    #[test]
    fn unavailable_is_spoken_at_every_level() {
        let mut c = control("Save", Role::Button);
        c.states.enabled = Some(false);
        assert_eq!(at(&c, Verbosity::Brief), "Save, unavailable");
        assert_eq!(at(&c, Verbosity::Normal), "Save, button, unavailable");
        c.states.enabled = Some(true);
        assert_eq!(at(&c, Verbosity::Normal), "Save, button");
    }

    #[test]
    fn a_nameless_pane_is_not_spoken() {
        // The Alt+Tab switcher (Finding 27(c)).
        for role in [Role::Pane, Role::Custom, Role::Unknown] {
            for v in Verbosity::ALL {
                assert_eq!(at(&control("", role), v), "", "{role:?} {v:?}");
            }
        }
    }

    #[test]
    fn a_nameless_pane_with_only_a_state_is_not_spoken() {
        let mut c = control("", Role::Pane);
        c.states.checked = Some(Checked::On);
        assert_eq!(say(&c), "");
    }

    #[test]
    fn a_named_pane_says_its_name_and_no_role() {
        assert_eq!(say(&control("Taskbar", Role::Pane)), "Taskbar");
    }

    fn window(title: &str) -> WindowInfo {
        WindowInfo::new(title)
    }

    fn focus(title: &str, changed: bool, c: Option<&Control>, v: Verbosity) -> Vec<Utterance> {
        focus_utterances(&window(title), changed, false, c, v)
    }

    fn said(items: &[Utterance]) -> Vec<&str> {
        items.iter().map(|u| u.text.as_str()).collect()
    }

    #[test]
    fn no_control_and_no_window_change_says_nothing() {
        assert!(focus("Notepad", false, None, Verbosity::Normal).is_empty());
    }

    #[test]
    fn an_utterance_is_a_focus_kind() {
        let c = control("OK", Role::Button);
        assert_eq!(
            focus("Notepad", false, Some(&c), Verbosity::Normal),
            vec![Utterance::new(Kind::Focus, "OK, button")]
        );
        assert!(focus("Notepad", false, Some(&control("", Role::Pane)), Verbosity::Normal).is_empty());
    }

    // ── The window title (9.6a) ──

    #[test]
    fn a_new_window_says_its_title_then_the_control() {
        let c = control("Save", Role::Button);
        let items = focus("Untitled - Notepad", true, Some(&c), Verbosity::Normal);
        assert_eq!(said(&items), ["Untitled - Notepad", "Save, button"]);
        assert!(items.iter().all(|u| u.kind == Kind::Focus));
    }

    #[test]
    fn a_new_window_with_no_control_says_its_title_alone() {
        let items = focus("Task Manager", true, None, Verbosity::Normal);
        assert_eq!(said(&items), ["Task Manager"]);
    }

    #[test]
    fn the_title_is_not_repeated_when_the_window_did_not_change() {
        let c = control("Save", Role::Button);
        let items = focus("Untitled - Notepad", false, Some(&c), Verbosity::Normal);
        assert_eq!(said(&items), ["Save, button"]);
    }

    #[test]
    fn the_title_is_spoken_at_every_verbosity_level() {
        let c = control("Save", Role::Button);
        for v in Verbosity::ALL {
            assert_eq!(focus("Notepad", true, Some(&c), v)[0].text, "Notepad", "{v:?}");
            assert_eq!(said(&focus("Notepad", true, None, v)), ["Notepad"], "{v:?}");
        }
    }

    #[test]
    fn a_nameless_pane_after_a_title_leaves_the_title_alone() {
        // The Alt+Tab pane (Finding 27(c)).
        let pane = control("", Role::Pane);
        assert_eq!(said(&focus("Notepad", true, Some(&pane), Verbosity::Normal)), ["Notepad"]);
    }

    #[test]
    fn a_window_with_no_title_says_nothing_for_it() {
        let c = control("Save", Role::Button);
        for title in ["", "  ", "\n\t"] {
            assert_eq!(said(&focus(title, true, Some(&c), Verbosity::Normal)), ["Save, button"]);
            assert!(focus(title, true, None, Verbosity::Normal).is_empty(), "{title:?}");
        }
    }

    #[test]
    fn a_title_equal_to_the_control_name_is_said_once_by_the_control() {
        let c = control("Save As", Role::Dialog);
        let items = focus("Save As", true, Some(&c), Verbosity::Normal);
        assert_eq!(said(&items), ["Save As, dialog"]);
        // Accelerators, case and spacing do not make a difference.
        let c = control("&Save  as", Role::Dialog);
        assert_eq!(said(&focus("SAVE AS", true, Some(&c), Verbosity::Normal)), ["Save as, dialog"]);
    }

    #[test]
    fn a_title_that_only_overlaps_the_control_name_is_kept() {
        let c = control("Save", Role::Button);
        assert_eq!(said(&focus("Save As", true, Some(&c), Verbosity::Normal)), ["Save As", "Save, button"]);
    }

    #[test]
    fn a_title_equal_to_a_name_the_control_does_not_speak_is_kept() {
        // A pane whose long name is dropped as text: nothing but "text" is said, so the title stays.
        let name = "x ".repeat(100);
        let c = control(&name, Role::Pane);
        let items = focus(name.trim(), true, Some(&c), Verbosity::Normal);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].text, "text");
        // And when the control says nothing at all, the title is not dropped for matching it.
        let c = control("", Role::Pane);
        assert_eq!(said(&focus("", true, Some(&c), Verbosity::Normal)), Vec::<&str>::new());
    }

    #[test]
    fn a_title_is_flattened_and_cut_at_a_word() {
        assert_eq!(describe_window("Report\n  final\tdraft"), "Report final draft");
        let title = "alpha beta ".repeat(20);
        let spoken = describe_window(&title);
        assert!(spoken.chars().count() <= TITLE_MAX, "{spoken}");
        assert!(spoken.ends_with("beta") || spoken.ends_with("alpha"), "{spoken}");
        assert!(title.starts_with(&spoken));
        assert_eq!(describe_window(&"a".repeat(300)).len(), TITLE_MAX);
    }

    #[test]
    fn a_title_keeps_its_ampersands() {
        assert_eq!(describe_window("Fish & Chips - Brave"), "Fish & Chips - Brave");
    }

    #[test]
    fn a_hung_window_title_is_spoken_whole() {
        let items = focus("Steam (Not Responding)", true, None, Verbosity::Normal);
        assert_eq!(said(&items), ["Steam (Not Responding)"]);
    }

    #[test]
    fn a_password_control_after_a_title_is_still_never_read() {
        let mut c = control("Password", Role::Edit);
        c.states.password = Password::Yes;
        c.value = Value::Text("hunter2".into());
        let items = focus("Sign in", true, Some(&c), Verbosity::Full);
        assert_eq!(said(&items), ["Sign in", "Password, password edit"]);
    }

    // ── The dialog text (9.6b1, ADR 0016) ──

    fn dialog(title: &str, pieces: &[&str]) -> WindowInfo {
        let mut w = WindowInfo::new(title);
        w.dialog_text = pieces.iter().map(|p| p.to_string()).collect();
        w
    }

    fn focus_in(
        w: &WindowInfo,
        changed: bool,
        c: Option<&Control>,
        v: Verbosity,
    ) -> Vec<Utterance> {
        focus_utterances(w, changed, false, c, v)
    }

    #[test]
    fn a_new_dialog_says_title_then_text_then_control() {
        let w = dialog("Notepad", &["Do you want to save changes to Untitled?"]);
        let c = control("Save", Role::Button);
        let items = focus_in(&w, true, Some(&c), Verbosity::Normal);
        assert_eq!(said(&items), ["Notepad", "Do you want to save changes to Untitled?", "Save, button"]);
        assert!(items.iter().all(|u| u.kind == Kind::Focus));
    }

    #[test]
    fn the_dialog_text_is_spoken_at_every_verbosity_level() {
        let w = dialog("Notepad", &["Save changes?"]);
        let c = control("Save", Role::Button);
        for v in Verbosity::ALL {
            assert_eq!(said(&focus_in(&w, true, Some(&c), v))[1], "Save changes?", "{v:?}");
        }
    }

    #[test]
    fn the_dialog_text_is_not_repeated_when_the_window_did_not_change() {
        let w = dialog("Notepad", &["Save changes?"]);
        let c = control("Cancel", Role::Button);
        assert_eq!(said(&focus_in(&w, false, Some(&c), Verbosity::Normal)), ["Cancel, button"]);
        assert!(focus_in(&w, false, None, Verbosity::Normal).is_empty());
    }

    #[test]
    fn the_dialog_text_is_spoken_alone_when_there_is_no_control() {
        let w = dialog("", &["Save changes?"]);
        assert_eq!(said(&focus_in(&w, true, None, Verbosity::Normal)), ["Save changes?"]);
    }

    #[test]
    fn the_dialog_text_is_one_utterance_joined_with_stops() {
        let w = dialog("", &["Replace file?", "It already exists", "Really"]);
        assert_eq!(
            said(&focus_in(&w, true, None, Verbosity::Normal)),
            ["Replace file? It already exists. Really"]
        );
    }

    #[test]
    fn a_piece_equal_to_the_control_name_is_said_once_by_the_control() {
        let w = dialog("Notepad", &["Save", "Save changes?"]);
        let c = control("&SAVE", Role::Button);
        assert_eq!(
            said(&focus_in(&w, true, Some(&c), Verbosity::Normal)),
            ["Notepad", "Save changes?", "SAVE, button"]
        );
        // A name the control does not speak (a document's text) does not remove a piece.
        let name = "x ".repeat(100);
        let c = control(&name, Role::Pane);
        let w = dialog("", &[name.trim()]);
        assert_eq!(focus_in(&w, true, Some(&c), Verbosity::Normal).len(), 2);
    }

    #[test]
    fn the_dialog_text_is_flattened_and_cut_at_a_word() {
        assert_eq!(describe_dialog_text(&["Line one\r\n line   two".into()], None), "Line one line two");
        let long = "alpha beta ".repeat(60);
        let spoken = describe_dialog_text(std::slice::from_ref(&long), None);
        assert!(spoken.chars().count() <= DIALOG_SPOKEN_MAX, "{}", spoken.len());
        assert!(spoken.ends_with("beta") || spoken.ends_with("alpha"), "{spoken}");
        assert!(long.starts_with(&spoken));
        assert!(spoken.chars().count() > DIALOG_SPOKEN_MAX - 12);
    }

    #[test]
    fn empty_dialog_text_says_nothing() {
        assert_eq!(describe_dialog_text(&[], None), "");
        assert_eq!(describe_dialog_text(&["  ".into(), "".into()], None), "");
        let w = dialog("Notepad", &[" "]);
        assert_eq!(said(&focus_in(&w, true, None, Verbosity::Normal)), ["Notepad"]);
    }

    #[test]
    fn a_password_control_after_dialog_text_is_still_never_read() {
        let mut c = control("Password", Role::Edit);
        c.states.password = Password::Yes;
        c.value = Value::Text("hunter2".into());
        let w = dialog("Sign in", &["Enter your password"]);
        let items = focus_in(&w, true, Some(&c), Verbosity::Full);
        assert_eq!(said(&items), ["Sign in", "Enter your password", "Password, password edit"]);
    }

    // ── The inner dialog (9.6c2, ADR 0018) ──

    fn inner(title: &str, name: &str, pieces: &[&str]) -> WindowInfo {
        let mut w = dialog(title, pieces);
        w.dialog_name = name.into();
        w
    }

    fn focus_flags(
        w: &WindowInfo,
        window_changed: bool,
        dialog_changed: bool,
        c: Option<&Control>,
    ) -> Vec<Utterance> {
        focus_utterances(w, window_changed, dialog_changed, c, Verbosity::Normal)
    }

    #[test]
    fn a_new_window_says_title_dialog_name_text_then_control() {
        let w = inner("CLAUDE.md Properties", "General", &["Type of file:", "Markdown Source File"]);
        let c = control("OK", Role::Button);
        let items = focus_flags(&w, true, false, Some(&c));
        assert_eq!(
            said(&items),
            ["CLAUDE.md Properties", "General", "Type of file: Markdown Source File", "OK, button"]
        );
        assert!(items.iter().all(|u| u.kind == Kind::Focus));
    }

    #[test]
    fn a_new_dialog_in_the_same_window_says_name_text_then_control() {
        let w = inner("CLAUDE.md Properties", "Security", &["Object name:", "D:\\CLAUDE.md"]);
        let c = control("Edit", Role::Button);
        assert_eq!(
            said(&focus_flags(&w, false, true, Some(&c))),
            ["Security", "Object name: D:\\CLAUDE.md", "Edit, button"]
        );
    }

    #[test]
    fn no_change_says_only_the_control() {
        let w = inner("CLAUDE.md Properties", "General", &["Type of file:"]);
        let c = control("OK", Role::Button);
        assert_eq!(said(&focus_flags(&w, false, false, Some(&c))), ["OK, button"]);
    }

    #[test]
    fn the_dialog_name_and_text_are_spoken_at_every_verbosity_level() {
        let w = inner("a Properties", "General", &["Location:"]);
        let c = control("OK", Role::Button);
        for v in Verbosity::ALL {
            let items = focus_utterances(&w, false, true, Some(&c), v);
            assert_eq!(said(&items)[..2], ["General", "Location:"], "{v:?}");
        }
    }

    #[test]
    fn a_dialog_name_the_title_contains_is_dropped() {
        let w = inner("Untitled - Notepad", "NOTEPAD", &["Do you want to save changes to Untitled?"]);
        let c = control("Save", Role::Button);
        assert_eq!(
            said(&focus_flags(&w, false, true, Some(&c))),
            ["Do you want to save changes to Untitled?", "Save, button"]
        );
        assert_eq!(describe_dialog_name("Notepad", "Untitled - Notepad", None), "");
        assert_eq!(describe_dialog_name("General", "CLAUDE.md Properties", None), "General");
    }

    #[test]
    fn a_dialog_name_equal_to_the_control_name_is_said_once_by_the_control() {
        let w = inner("a Properties", "Details", &[]);
        let c = control("Details", Role::TabItem);
        let items = focus_flags(&w, false, true, Some(&c));
        assert_eq!(items.len(), 1);
        assert!(items[0].text.starts_with("Details"), "{}", items[0].text);
    }

    #[test]
    fn an_empty_dialog_name_says_nothing() {
        assert_eq!(describe_dialog_name("", "a Properties", None), "");
        assert_eq!(describe_dialog_name(" \r\n ", "a Properties", None), "");
        let w = inner("a Properties", "", &[]);
        let c = control("OK", Role::Button);
        assert_eq!(said(&focus_flags(&w, false, true, Some(&c))), ["OK, button"]);
    }

    #[test]
    fn a_dialog_name_is_flattened_and_cut_at_a_word() {
        assert_eq!(describe_dialog_name("Line\r\none", "", None), "Line one");
        let long = "alpha beta ".repeat(20);
        let spoken = describe_dialog_name(&long, "", None);
        assert!(spoken.chars().count() <= TITLE_MAX, "{}", spoken.len());
        assert!(long.starts_with(&spoken));
    }

    #[test]
    fn a_piece_ending_in_a_colon_is_joined_to_the_next_by_a_space() {
        let pieces =
            ["Type of file:".to_string(), "Text Document".into(), "Opens with:".into(), "Notepad".into()];
        assert_eq!(describe_dialog_text(&pieces, None), "Type of file: Text Document. Opens with: Notepad");
    }

    #[test]
    fn a_password_control_in_an_inner_dialog_is_still_never_read() {
        let mut c = control("Password", Role::Edit);
        c.states.password = Password::Yes;
        c.value = Value::Text("hunter2".into());
        let w = inner("Settings", "Sign in", &["Enter your password"]);
        let items = focus_utterances(&w, false, true, Some(&c), Verbosity::Full);
        assert_eq!(said(&items), ["Sign in", "Enter your password", "Password, password edit"]);
        assert!(items.iter().all(|u| !u.text.contains("hunter2")));
    }

    // ── Names that are the control's text (Finding 27(b)) ──

    #[test]
    fn a_long_name_on_an_edit_is_the_text_and_not_read() {
        let doc = "word ".repeat(40);
        let c = control(&doc, Role::Edit);
        assert_eq!(say(&c), "edit");
        let c = control(&doc, Role::Document);
        assert_eq!(say(&c), "document");
    }

    #[test]
    fn a_multi_line_name_on_an_edit_is_the_text_and_not_read() {
        let c = control("first line\nsecond line", Role::Edit);
        assert_eq!(say(&c), "edit");
    }

    #[test]
    fn a_long_name_on_a_pane_says_only_text() {
        // Notepad's document read as a pane.
        let c = control(&"x ".repeat(100), Role::Pane);
        assert_eq!(say(&c), "text");
        assert_eq!(at(&c, Verbosity::Brief), "text");
    }

    #[test]
    fn a_short_name_on_an_edit_is_read() {
        assert_eq!(say(&control("File name:", Role::Edit)), "File name:, edit");
    }

    #[test]
    fn a_long_name_on_other_roles_is_cut_at_a_word() {
        let name = "alpha beta ".repeat(20);
        let said = say(&control(&name, Role::ListItem));
        assert!(said.chars().count() <= NAME_MAX, "{said}");
        assert!(said.ends_with("beta") || said.ends_with("alpha"), "{said}");
        assert!(name.starts_with(&said));
    }

    #[test]
    fn a_multi_line_name_on_a_button_uses_the_first_line() {
        assert_eq!(say(&control("Inbox\n3 unread", Role::Button)), "Inbox, button");
    }

    #[test]
    fn a_name_equal_to_the_value_is_said_once() {
        let mut c = control("hello", Role::Edit);
        c.value = Value::Text("hello".into());
        assert_eq!(say(&c), "hello, edit");
    }

    // ── Values and passwords ──

    #[test]
    fn a_long_value_is_cut_at_a_word() {
        let mut c = control("Address", Role::Edit);
        c.value = Value::Text("https://example.com/ ".repeat(20));
        let said = say(&c);
        let value = said.strip_prefix("Address, edit, ").unwrap();
        assert!(value.chars().count() <= VALUE_SPOKEN_MAX, "{value}");
        assert!(value.ends_with("example.com/"), "{value}");
    }

    #[test]
    fn a_value_with_no_break_is_cut_hard() {
        let mut c = control("Address", Role::Edit);
        c.value = Value::Text("a".repeat(300));
        let said = say(&c);
        assert_eq!(said.len(), "Address, edit, ".len() + VALUE_SPOKEN_MAX);
    }

    #[test]
    fn a_value_is_flattened_to_one_line() {
        let mut c = control("Notes", Role::Edit);
        c.value = Value::Text("one\n\ntwo\tthree".into());
        assert_eq!(say(&c), "Notes, edit, one two three");
    }

    #[test]
    fn an_empty_value_says_nothing() {
        let mut c = control("Search", Role::Edit);
        c.value = Value::Text("  ".into());
        assert_eq!(say(&c), "Search, edit");
    }

    #[test]
    fn a_password_field_is_marked_and_never_read() {
        let mut c = control("Password", Role::Edit);
        c.states.password = Password::Yes;
        c.value = Value::Text("hunter2".into());
        for v in Verbosity::ALL {
            let said = at(&c, v);
            assert_eq!(said, "Password, password edit", "{v:?}");
            assert!(!said.contains("hunter2"));
        }
        c.value = Value::Withheld;
        assert_eq!(say(&c), "Password, password edit");
    }

    #[test]
    fn a_value_is_never_read_when_the_sources_cannot_tell() {
        let mut c = control("File name:", Role::Edit);
        c.states = States::default();
        assert_eq!(c.states.password, Password::CantTell);
        c.value = Value::Text("secret.txt".into());
        assert_eq!(say(&c), "File name:, edit");
    }

    #[test]
    fn a_withheld_value_says_nothing_about_a_value() {
        let mut c = control("Save", Role::Button);
        c.value = Value::Withheld;
        assert_eq!(say(&c), "Save, button");
    }

    #[test]
    fn a_nameless_password_field_is_still_marked() {
        let mut c = control("", Role::Edit);
        c.states.password = Password::Yes;
        assert_eq!(say(&c), "password edit");
    }

    // ── Helpers ──

    #[test]
    fn cut_at_word_keeps_short_text_whole() {
        assert_eq!(cut_at_word("one two", 7), "one two");
        assert_eq!(cut_at_word("one two three", 7), "one two");
        assert_eq!(cut_at_word("one two three", 8), "one two");
        assert_eq!(cut_at_word("onetwothree", 5), "onetw");
    }

    #[test]
    fn cut_at_word_counts_characters_not_bytes() {
        assert_eq!(cut_at_word("ééééé éé", 5), "ééééé");
        assert_eq!(cut_at_word("ééééé ééé", 7), "ééééé");
    }

    #[test]
    fn every_role_has_a_word_or_is_one_that_says_nothing() {
        for role in [Role::Unknown, Role::Pane, Role::Custom] {
            assert!(word_for(role).is_none());
        }
        assert_eq!(word_for(Role::Button), Some("button"));
    }

    #[test]
    fn verbosity_defaults_to_normal_and_round_trips() {
        assert_eq!(Verbosity::default(), Verbosity::Normal);
        for v in Verbosity::ALL {
            let json = serde_json::to_string(&v).unwrap();
            assert_eq!(serde_json::from_str::<Verbosity>(&json).unwrap(), v);
        }
    }

    // ── 9.7: position, checked and expanded state ──

    fn at_place(name: &str, role: Role, index: i32, size: i32) -> Control {
        let mut c = control(name, role);
        c.position = crate::focus::Position::from_raw(index, size);
        c
    }

    #[test]
    fn items_say_their_place_at_normal_and_full_but_not_brief() {
        for role in [Role::MenuItem, Role::TabItem, Role::TreeItem, Role::RadioButton] {
            let c = at_place("Open", role, 3, 7);
            assert!(at(&c, Verbosity::Normal).ends_with("3 of 7"), "{role:?}");
            assert!(at(&c, Verbosity::Full).ends_with("3 of 7"), "{role:?}");
            assert!(!at(&c, Verbosity::Brief).contains("3 of 7"), "{role:?}");
        }
    }

    #[test]
    fn a_list_item_with_a_name_says_the_name_then_its_place() {
        let c = at_place("Downloads", Role::ListItem, 3, 7);
        assert_eq!(at(&c, Verbosity::Normal), "Downloads, 3 of 7");
        assert_eq!(at(&c, Verbosity::Full), "Downloads, list item, 3 of 7");
        assert_eq!(at(&c, Verbosity::Brief), "Downloads");
    }

    #[test]
    fn a_menu_item_says_name_role_then_place() {
        let c = at_place("Save As", Role::MenuItem, 4, 12);
        assert_eq!(say(&c), "Save As, menu item, 4 of 12");
    }

    #[test]
    fn place_comes_after_the_states_and_before_unavailable() {
        let mut c = at_place("Appearance", Role::TreeItem, 2, 9);
        c.states.expanded = Some(true);
        c.states.selected = Some(true);
        c.states.enabled = Some(false);
        assert_eq!(
            at(&c, Verbosity::Full),
            "Appearance, tree item, expanded, selected, 2 of 9, unavailable"
        );
        assert_eq!(at(&c, Verbosity::Normal), "Appearance, tree item, expanded, 2 of 9, unavailable");
    }

    #[test]
    fn roles_where_a_place_means_nothing_do_not_say_it() {
        for role in [Role::Button, Role::CheckBox, Role::Edit, Role::Text, Role::Group, Role::Link] {
            let c = at_place("Thing", role, 1, 2);
            assert!(!say(&c).contains("of 2"), "{role:?}");
        }
    }

    #[test]
    fn a_control_with_no_position_says_none() {
        assert_eq!(say(&control("Open", Role::MenuItem)), "Open, menu item");
    }

    #[test]
    fn a_nameless_item_with_a_place_still_says_role_and_place() {
        let c = at_place("", Role::ListItem, 1, 4);
        assert_eq!(say(&c), "list item, 1 of 4");
    }

    #[test]
    fn a_checked_menu_item_says_checked_and_its_place() {
        let mut c = at_place("Word wrap", Role::MenuItem, 2, 5);
        c.states.checked = Some(Checked::On);
        assert_eq!(say(&c), "Word wrap, menu item, checked, 2 of 5");
    }

    #[test]
    fn a_radio_button_with_a_toggle_state_says_it() {
        let mut c = at_place("Large", Role::RadioButton, 2, 3);
        c.states.checked = Some(Checked::Off);
        assert_eq!(say(&c), "Large, radio button, not checked, 2 of 3");
    }

    #[test]
    fn a_radio_button_with_only_a_selection_says_checked_or_not_checked() {
        let mut on = control("Medium", Role::RadioButton);
        on.states.selected = Some(true);
        let mut off = control("Large", Role::RadioButton);
        off.states.selected = Some(false);
        for v in Verbosity::ALL {
            assert!(at(&on, v).ends_with("checked") && !at(&on, v).ends_with("not checked"), "{v:?}");
            assert!(at(&off, v).ends_with("not checked"), "{v:?}");
        }
        assert_eq!(at(&on, Verbosity::Full), "Medium, radio button, checked");
        assert_eq!(at(&off, Verbosity::Brief), "Large, not checked");
    }

    #[test]
    fn a_selected_uia_radio_button_merged_with_msaa_is_checked_not_unchecked() {
        // UIA gives a radio button SelectionItem but no Toggle, and MSAA never says unchecked
        // (ADR 0015), so the merged control has selected = true and checked = None.
        use crate::ScreenRect;
        use crate::focus::{FocusSource, merge};
        let area = Some(ScreenRect { left: 0, top: 0, width: 10, height: 10 });
        let mut u = control("Medium", Role::RadioButton);
        u.states.selected = Some(true);
        u.rect = area;
        let mut m = Control::new("Medium", Role::RadioButton, FocusSource::Msaa);
        m.states.password = Password::No;
        m.rect = area;
        let merged = merge(Some(u), Some(m)).unwrap();
        assert_eq!(merged.states.checked, None);
        for v in Verbosity::ALL {
            let said = at(&merged, v);
            assert!(said.ends_with("checked") && !said.contains("not checked"), "{v:?}: {said}");
        }
    }

    #[test]
    fn a_radio_button_with_both_says_the_toggle_state_once_and_no_selected() {
        let mut c = control("Medium", Role::RadioButton);
        c.states.checked = Some(Checked::On);
        c.states.selected = Some(true);
        assert_eq!(at(&c, Verbosity::Full), "Medium, radio button, checked");
    }

    #[test]
    fn a_radio_button_that_says_neither_says_neither() {
        assert_eq!(say(&control("Medium", Role::RadioButton)), "Medium, radio button");
    }

    #[test]
    fn a_tab_says_whether_it_is_selected_at_every_level() {
        let mut on = control("Settings", Role::TabItem);
        on.states.selected = Some(true);
        let mut off = control("History", Role::TabItem);
        off.states.selected = Some(false);
        assert_eq!(at(&on, Verbosity::Brief), "Settings, selected");
        assert_eq!(at(&on, Verbosity::Normal), "Settings, tab, selected");
        assert_eq!(at(&on, Verbosity::Full), "Settings, tab, selected");
        assert_eq!(at(&off, Verbosity::Normal), "History, tab, not selected");
    }

    #[test]
    fn a_tab_with_a_place_says_selected_then_place() {
        let mut c = at_place("Settings", Role::TabItem, 2, 5);
        c.states.selected = Some(true);
        assert_eq!(say(&c), "Settings, tab, selected, 2 of 5");
    }

    #[test]
    fn selected_stays_a_full_only_word_for_other_roles() {
        let mut c = control("Downloads", Role::ListItem);
        c.states.selected = Some(true);
        assert_eq!(at(&c, Verbosity::Normal), "Downloads");
        assert_eq!(at(&c, Verbosity::Full), "Downloads, list item, selected");
    }

    #[test]
    fn a_tree_item_says_expanded_or_collapsed_at_normal_and_full() {
        let mut c = control("Documents", Role::TreeItem);
        c.states.expanded = Some(true);
        assert_eq!(at(&c, Verbosity::Normal), "Documents, tree item, expanded");
        c.states.expanded = Some(false);
        assert_eq!(at(&c, Verbosity::Full), "Documents, tree item, collapsed");
        assert_eq!(at(&c, Verbosity::Brief), "Documents");
    }

    #[test]
    fn a_password_item_still_hides_its_value() {
        let mut c = at_place("Secret", Role::ListItem, 1, 2);
        c.states.password = Password::Yes;
        c.value = Value::Text("hunter2".into());
        assert!(!say(&c).contains("hunter2"));
    }

    // --- Reading commands (roadmap 9.8a) ---

    fn read(command: ReadCommand, window: Option<&WindowInfo>, c: Option<&Control>, v: Verbosity) -> Vec<String> {
        read_command_utterances(command, window, c, v)
            .into_iter()
            .map(|u| {
                assert_eq!(u.kind, Kind::Command);
                u.text
            })
            .collect()
    }

    #[test]
    fn the_title_command_says_the_title_flattened_and_cut() {
        let w = WindowInfo::new("Inbox\n- Mail");
        assert_eq!(read(ReadCommand::Title, Some(&w), None, Verbosity::Brief), ["Inbox - Mail"]);
        let long = WindowInfo::new("word ".repeat(40));
        let said = &read(ReadCommand::Title, Some(&long), None, Verbosity::Normal)[0];
        assert!(said.chars().count() <= TITLE_MAX, "{said}");
    }

    #[test]
    fn the_title_command_says_so_when_there_is_no_window_or_no_title() {
        assert_eq!(read(ReadCommand::Title, None, None, Verbosity::Normal), ["No window"]);
        let w = WindowInfo::new("  ");
        assert_eq!(read(ReadCommand::Title, Some(&w), None, Verbosity::Normal), ["No window title"]);
    }

    #[test]
    fn the_item_command_repeats_the_control_phrase_at_each_level() {
        let c = control("Save", Role::Button);
        assert_eq!(read(ReadCommand::Item, None, Some(&c), Verbosity::Normal), ["Save, button"]);
        assert_eq!(read(ReadCommand::Item, None, Some(&c), Verbosity::Brief), ["Save"]);
        assert_eq!(read(ReadCommand::Item, None, Some(&c), Verbosity::Normal), [describe_control(&c, Verbosity::Normal)]);
    }

    #[test]
    fn the_item_command_does_not_say_the_title_even_when_the_control_is_the_title() {
        let w = WindowInfo::new("Save As");
        let c = control("Save As", Role::Dialog);
        assert_eq!(read(ReadCommand::Item, Some(&w), Some(&c), Verbosity::Normal), ["Save As, dialog"]);
    }

    #[test]
    fn the_item_command_says_so_when_there_is_nothing_to_repeat() {
        assert_eq!(read(ReadCommand::Item, None, None, Verbosity::Normal), ["Nothing in focus"]);
        let pane = Control::new("", Role::Pane, FocusSource::Msaa);
        assert_eq!(read(ReadCommand::Item, None, Some(&pane), Verbosity::Full), ["Nothing in focus"]);
    }

    #[test]
    fn the_item_command_never_says_a_password_value() {
        let mut c = Control::new("Password", Role::Edit, FocusSource::Uia);
        c.states.password = Password::Yes;
        c.value = Value::Text("hunter2".into());
        let said = read(ReadCommand::Item, None, Some(&c), Verbosity::Full).join(" ");
        assert!(!said.contains("hunter2"), "{said}");
        let mut cant_tell = Control::new("Field", Role::Edit, FocusSource::Msaa);
        cant_tell.value = Value::Text("secret".into());
        let said = read(ReadCommand::Item, None, Some(&cant_tell), Verbosity::Full).join(" ");
        assert!(!said.contains("secret"), "{said}");
    }
}

#[cfg(test)]
mod window_read_tests {
    use super::*;
    use crate::focus::WINDOW_NODES;
    use crate::speech::QUEUE_MAX;

    // ADR 0019: the cap leaves the queue room, so it never drops the start of the batch.
    const _: () = assert!(WINDOW_UTTERANCES < QUEUE_MAX);

    fn app() -> AppId {
        AppId { pid: 1, exe: "notepad.exe".into() }
    }

    fn node(name: &str, role: Role, depth: usize) -> DialogNode {
        DialogNode::new(name, role, depth)
    }

    fn focusable(name: &str, role: Role, depth: usize) -> DialogNode {
        let mut n = node(name, role, depth);
        n.focusable = true;
        n
    }

    fn read(title: &str, nodes: &[DialogNode], outcome: ReadOutcome, v: Verbosity) -> Vec<String> {
        let out = window_read_utterances(Some(&app()), &WindowInfo::new(title), nodes, outcome, v);
        assert!(out.iter().all(|u| u.kind == Kind::Command));
        out.into_iter().map(|u| u.text).collect()
    }

    fn complete(title: &str, nodes: &[DialogNode]) -> Vec<String> {
        read(title, nodes, ReadOutcome::Complete, Verbosity::Normal)
    }

    #[test]
    fn the_title_comes_first_then_each_node_in_tree_order() {
        let nodes = [
            focusable("File", Role::MenuItem, 0),
            focusable("Edit", Role::MenuItem, 0),
            node("Ln 1, Col 1", Role::Text, 1),
        ];
        assert_eq!(complete("Untitled - Notepad", &nodes), ["Untitled - Notepad. File, menu item. Edit, menu item. Ln 1, Col 1"]);
    }

    #[test]
    fn no_program_says_no_window() {
        let out = window_read_utterances(None, &WindowInfo::new("x"), &[], ReadOutcome::Complete, Verbosity::Normal);
        assert_eq!(out, [Utterance::new(Kind::Command, "No window")]);
    }

    #[test]
    fn a_window_with_nothing_to_say_still_answers() {
        assert_eq!(complete("", &[node("", Role::Pane, 0), node("", Role::Button, 0)]), ["Nothing to read"]);
    }

    #[test]
    fn the_inner_dialog_name_follows_the_title_unless_the_title_contains_it() {
        let mut w = WindowInfo::new("CLAUDE.md Properties");
        w.dialog_name = "General".into();
        let say = |w: &WindowInfo| {
            window_read_utterances(Some(&app()), w, &[], ReadOutcome::Complete, Verbosity::Normal)[0].text.clone()
        };
        assert_eq!(say(&w), "CLAUDE.md Properties. General");
        w.dialog_name = "properties".into();
        assert_eq!(say(&w), "CLAUDE.md Properties");
    }

    #[test]
    fn a_label_is_dropped_but_a_message_is_kept_and_a_repeat_is_said_once() {
        let nodes = [
            node("Do you want to save?", Role::Text, 0),
            node("Do you want to save?", Role::Text, 0),
            node("File name:", Role::Text, 0),
            focusable("File name:", Role::Edit, 0),
            node("Window title", Role::Text, 0),
        ];
        assert_eq!(
            complete("Window title", &nodes),
            ["Window title. Do you want to save? File name:, edit"]
        );
    }

    #[test]
    fn panes_unnamed_nodes_and_offscreen_nodes_with_their_children_say_nothing() {
        let mut hidden = focusable("Hidden", Role::Group, 0);
        hidden.offscreen = true;
        let nodes = [
            node("Navigation", Role::Pane, 0),
            node("", Role::Button, 1),
            hidden,
            focusable("Inside hidden", Role::Button, 1),
            focusable("Shown", Role::Button, 0),
        ];
        assert_eq!(complete("T", &nodes), ["T. Shown, button"]);
    }

    #[test]
    fn a_password_node_says_its_role_only_and_never_its_name() {
        let mut pw = focusable("hunter2 secret", Role::Edit, 0);
        pw.states.password = Password::Yes;
        let mut unsure = focusable("also secret", Role::Edit, 0);
        unsure.states.password = Password::CantTell;
        let mut emptied = focusable("", Role::Edit, 0);
        emptied.states.password = Password::CantTell;
        for v in Verbosity::ALL {
            let out = read("Login", &[pw.clone(), unsure.clone(), emptied.clone()], ReadOutcome::Complete, v);
            assert_eq!(out, ["Login. password edit. password edit. password edit"], "{v:?}");
        }
    }

    #[test]
    fn a_document_a_text_box_and_a_terminal_say_name_and_role_never_their_text() {
        let long = "word ".repeat(40);
        let mut term = focusable("Command Prompt", Role::Text, 0);
        term.states.password = Password::No;
        let nodes = [
            focusable(&long, Role::Document, 0),
            focusable(&long, Role::Edit, 0),
            focusable("Subject", Role::Edit, 0),
            term,
        ];
        let out = complete("T", &nodes);
        assert_eq!(out, ["T. document. edit. Subject, edit. Command Prompt"]);
        assert!(!out[0].contains("word"));
    }

    #[test]
    fn states_are_spoken_and_a_value_never_is() {
        let mut check = focusable("Word wrap", Role::CheckBox, 0);
        check.states.checked = Some(Checked::On);
        let mut item = focusable("Folder", Role::TreeItem, 0);
        item.states.expanded = Some(false);
        let mut off = focusable("Save", Role::Button, 0);
        off.states.enabled = Some(false);
        let nodes = [check, item, off];
        assert_eq!(
            read("T", &nodes, ReadOutcome::Complete, Verbosity::Normal),
            ["T. Word wrap, check box, checked. Folder, tree item, collapsed. Save, button, unavailable"]
        );
        assert_eq!(
            read("T", &nodes, ReadOutcome::Complete, Verbosity::Brief),
            ["T. Word wrap, checked. Folder. Save, unavailable"]
        );
    }

    #[test]
    fn a_cut_read_ends_with_more_not_read() {
        let out = read("T", &[focusable("OK", Role::Button, 0)], ReadOutcome::Cut, Verbosity::Normal);
        assert_eq!(out, ["T. OK, button", "More not read"]);
    }

    #[test]
    fn a_cut_read_with_nothing_speakable_says_more_not_read_not_nothing_to_read() {
        let out = read("", &[node("", Role::Pane, 0)], ReadOutcome::Cut, Verbosity::Normal);
        assert_eq!(out, ["More not read"]);
    }

    #[test]
    fn an_unreadable_window_says_the_title_the_cached_dialog_text_and_that_it_cannot_be_read() {
        let mut w = WindowInfo::new("Replace file? (Not Responding)");
        w.dialog_text = vec!["A file with this name exists.".into()];
        let out = window_read_utterances(Some(&app()), &w, &[], ReadOutcome::Unreadable, Verbosity::Normal);
        assert_eq!(
            out,
            [Utterance::new(
                Kind::Command,
                "Replace file? (Not Responding). A file with this name exists. Window can't be read"
            )]
        );
        let bare = window_read_utterances(
            Some(&app()),
            &WindowInfo::new(""),
            &[],
            ReadOutcome::Unreadable,
            Verbosity::Normal,
        );
        assert_eq!(bare, [Utterance::new(Kind::Command, "Window can't be read")]);
    }

    #[test]
    fn utterances_are_short_and_a_big_window_is_capped_below_the_queue() {
        let nodes: Vec<_> = (0..WINDOW_NODES)
            .map(|i| focusable(&format!("Control number {i} with a longer name"), Role::Button, 0))
            .collect();
        let out = complete("Big window", &nodes);
        assert_eq!(out.len(), WINDOW_UTTERANCES);
        assert_eq!(out.last().unwrap(), "More not read");
        assert!(out.iter().all(|t| t.chars().count() <= DIALOG_SPOKEN_MAX));
        assert!(out[0].starts_with("Big window. Control number 0"));
    }

    #[test]
    fn a_cut_read_that_fills_the_cap_still_ends_with_more_not_read_within_the_cap() {
        let nodes: Vec<_> = (0..WINDOW_NODES)
            .map(|i| focusable(&format!("Control number {i} with a longer name"), Role::Button, 0))
            .collect();
        let out = read("T", &nodes, ReadOutcome::Cut, Verbosity::Normal);
        assert_eq!(out.len(), WINDOW_UTTERANCES);
        assert_eq!(out.iter().filter(|t| *t == "More not read").count(), 1);
    }

    #[test]
    fn utterances_for_speaks_a_window_read_only_while_speech_is_on() {
        use crate::events::CoreEvent;
        use crate::speech::{SpeechSettings, utterances_for};
        let e = CoreEvent::WindowRead {
            at: std::time::Instant::now(),
            app: Some(app()),
            window: WindowInfo::new("Notepad"),
            nodes: vec![focusable("OK", Role::Button, 0)],
            outcome: ReadOutcome::Complete,
        };
        let on = SpeechSettings { enabled: true, verbosity: Verbosity::Normal, caret_echo: false };
        let off = SpeechSettings { enabled: false, verbosity: Verbosity::Normal, caret_echo: false };
        assert_eq!(utterances_for(&e, &on), [Utterance::new(Kind::Command, "Notepad. OK, button")]);
        assert!(utterances_for(&e, &off).is_empty());
    }
}

#[cfg(test)]
mod typing_tests {
    use super::*;

    #[test]
    fn punctuation_and_symbols_have_uk_names() {
        assert_eq!(character_name('.'), Some("full stop"));
        assert_eq!(character_name('£'), Some("pound"));
        assert_eq!(character_name('#'), Some("hash"));
        assert_eq!(character_name('\u{B4}'), Some("acute"));
        assert_eq!(character_name('\\'), Some("backslash"));
    }

    #[test]
    fn letters_and_digits_have_no_name() {
        for c in ['a', 'Z', '7', 'é', 'ж'] {
            assert_eq!(character_name(c), None, "{c}");
        }
    }

    #[test]
    fn the_typing_echo_mode_is_announced_by_its_label() {
        use crate::TypingEchoMode;
        assert_eq!(typing_echo_mode_spoken(TypingEchoMode::Off), "Typing echo, off");
        assert_eq!(typing_echo_mode_spoken(TypingEchoMode::Words), "Typing echo, words");
        assert_eq!(typing_echo_mode_spoken(TypingEchoMode::Both), "Typing echo, characters and words");
    }
}

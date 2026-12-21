//! Keystrokes for typing echo (ADR 0020, roadmap 10.2b1) and caret speech (ADR 0021, roadmap
//! 10.4c). The hotkey thread keeps a [`KeyState`] from every raw keyboard report and, while
//! [`WantedKeys`] says so, turns each key down into a cv-core `StrokeKey` with [`classify`] and, only
//! while characters are wanted, one [`translate`] call.
//!
//! Observe only: nothing here can swallow, delay or change a key. `ToUnicodeEx` is only ever called
//! with bit 2 set, so the foreground app's dead keys and Alt+numpad entry are not disturbed.
//! Nothing here logs a character.

use cv_core::{NavKey, NavKeyName, StrokeKey};
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyState, GetKeyboardLayout, HKL, ToUnicodeEx, VIRTUAL_KEY, VK_BACK,
        VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LCONTROL,
        VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_PRIOR, VK_RCONTROL,
        VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT, VK_TAB, VK_UP,
    },
};

use crate::caret::foreground;

// RAWKEYBOARD.Flags and MakeCode values; the windows crate does not define them.
pub(crate) const RI_KEY_BREAK: u16 = 1;
pub(crate) const RI_KEY_E0: u16 = 2;
pub(crate) const KEYBOARD_OVERRUN_MAKE_CODE: u16 = 0xFF;
/// The right Shift key's make code. Both Shift keys arrive as `VK_SHIFT`; this tells them apart.
const RIGHT_SHIFT_MAKE: u16 = 0x36;

const DOWN: u8 = 0x80;
const TOGGLED: u8 = 0x01;

const fn vk(key: VIRTUAL_KEY) -> u16 {
    key.0
}

/// Which keystrokes the hotkey thread passes on (ADR 0021). app keeps `chars` equal to
/// `AppState::typing_echo_on` and `nav` to `AppState::nav_keys_wanted`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WantedKeys {
    /// Characters for typing echo: only then is a key translated with `ToUnicodeEx`.
    pub chars: bool,
    /// Navigation keys, for caret speech and for typing echo, which clears the word on them.
    pub nav: bool,
}

impl WantedKeys {
    pub fn any(self) -> bool {
        self.chars || self.nav
    }
}

/// The modifiers that decide whether a key is a shortcut (ADR 0020), and Shift, which a
/// navigation key keeps (ADR 0021).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Mods {
    pub win: bool,
    pub left_alt: bool,
    pub right_alt: bool,
    pub ctrl: bool,
    pub shift: bool,
}

/// Our own key-down state, rebuilt from raw reports, in the 256-byte form `ToUnicodeEx` takes:
/// the high bit for down, the low bit for Caps Lock's toggle.
pub(crate) struct KeyState {
    keys: [u8; 256],
    /// Caps Lock is held: its repeats don't toggle it again.
    caps_held: bool,
}

impl KeyState {
    pub fn new(caps_on: bool) -> Self {
        let mut state = Self { keys: [0; 256], caps_held: false };
        state.set_caps(caps_on);
        state
    }

    /// Takes one raw report. Returns the key it is for, with left and right told apart (Shift by
    /// make code, Ctrl and Alt by E0), and whether it went down; `None` for a report to ignore: an
    /// overrun, an unmapped key, or a fake Shift (an E0 Shift that some keyboards send around the
    /// navigation keys).
    pub fn feed(&mut self, vkey: u16, make_code: u16, flags: u16) -> Option<(u16, bool)> {
        if make_code == KEYBOARD_OVERRUN_MAKE_CODE || vkey == 0 || vkey >= 0xFF {
            return None;
        }
        let down = flags & RI_KEY_BREAK == 0;
        let e0 = flags & RI_KEY_E0 != 0;
        let key = match vkey {
            v if v == vk(VK_SHIFT) && e0 => return None,
            v if v == vk(VK_SHIFT) => {
                if make_code == RIGHT_SHIFT_MAKE { vk(VK_RSHIFT) } else { vk(VK_LSHIFT) }
            }
            v if v == vk(VK_CONTROL) => if e0 { vk(VK_RCONTROL) } else { vk(VK_LCONTROL) },
            v if v == vk(VK_MENU) => if e0 { vk(VK_RMENU) } else { vk(VK_LMENU) },
            v => v,
        };
        if key == vk(VK_CAPITAL) {
            if down && !self.caps_held {
                let on = !self.caps_on();
                self.set_caps(on);
            }
            self.caps_held = down;
        }
        self.set_down(key, down);
        self.update_generic();
        Some((key, down))
    }

    /// Forgets every key and reads the modifiers and Caps Lock again (after the raw input
    /// registration was lost, when key-ups may have been missed; STATUS Finding 24).
    pub fn resync(&mut self, is_down: impl Fn(u16) -> bool, caps_on: bool) {
        self.keys = [0; 256];
        self.caps_held = false;
        for key in [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN] {
            self.set_down(vk(key), is_down(vk(key)));
        }
        self.update_generic();
        self.set_caps(caps_on);
    }

    pub fn bytes(&self) -> &[u8; 256] {
        &self.keys
    }

    pub fn caps_on(&self) -> bool {
        self.keys[vk(VK_CAPITAL) as usize] & TOGGLED != 0
    }

    pub fn mods(&self) -> Mods {
        Mods {
            win: self.is_down(vk(VK_LWIN)) || self.is_down(vk(VK_RWIN)),
            left_alt: self.is_down(vk(VK_LMENU)),
            right_alt: self.is_down(vk(VK_RMENU)),
            ctrl: self.is_down(vk(VK_CONTROL)),
            shift: self.is_down(vk(VK_SHIFT)),
        }
    }

    fn is_down(&self, key: u16) -> bool {
        self.keys[key as usize] & DOWN != 0
    }

    fn set_down(&mut self, key: u16, down: bool) {
        let byte = &mut self.keys[key as usize];
        *byte = (*byte & !DOWN) | if down { DOWN } else { 0 };
    }

    fn set_caps(&mut self, on: bool) {
        let byte = &mut self.keys[vk(VK_CAPITAL) as usize];
        *byte = (*byte & !TOGGLED) | if on { TOGGLED } else { 0 };
    }

    /// `VK_SHIFT`, `VK_CONTROL` and `VK_MENU` are down while either side is.
    fn update_generic(&mut self) {
        for (generic, left, right) in [
            (VK_SHIFT, VK_LSHIFT, VK_RSHIFT),
            (VK_CONTROL, VK_LCONTROL, VK_RCONTROL),
            (VK_MENU, VK_LMENU, VK_RMENU),
        ] {
            let down = self.is_down(vk(left)) || self.is_down(vk(right));
            self.set_down(vk(generic), down);
        }
    }
}

/// What `ToUnicodeEx` gave for a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Translation {
    Chars(String),
    /// A dead key, with the spacing accent the layout wrote for it.
    Dead(char),
    Nothing,
}

/// Keys that make no stroke when pressed alone: modifiers and locking keys.
fn is_modifier_or_lock(key: u16) -> bool {
    [
        VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU,
        VK_RMENU, VK_LWIN, VK_RWIN, VK_CAPITAL, VK_NUMLOCK, VK_SCROLL,
    ]
    .iter()
    .any(|k| vk(*k) == key)
}

/// The stroke for a key down, or `None` for a key that makes none or that `wanted` leaves out.
/// `translate` is called only for a key that may type something and only while `wanted.chars`, so
/// no `ToUnicodeEx` call is made for shortcuts, named keys or navigation keys, or at all while only
/// caret speech is on.
///
/// A navigation key with any mix of Ctrl and Shift, and no Alt or Windows key, is `Navigation` with
/// both kept (ADR 0021); it is passed on only while `wanted.nav`. Otherwise a shortcut is any key
/// with a Windows key down, or left Alt, or right Alt without Ctrl, or Ctrl without right Alt.
/// AltGr arrives as left Ctrl plus right Alt (ADR 0014): its keys are translated, and one that types
/// nothing is a shortcut too; AltGr with a navigation key is a shortcut.
///
/// With characters not wanted, every stroke that needs no translation (shortcuts, named keys,
/// navigation keys) is still passed on, so the gate keeps the barriers they open (ADR 0021).
pub(crate) fn classify(
    key: u16,
    mods: Mods,
    wanted: WantedKeys,
    translate: impl FnOnce() -> Translation,
) -> Option<StrokeKey> {
    if is_modifier_or_lock(key) || !wanted.any() {
        return None;
    }
    if let Some(name) = nav_key(key)
        && !mods.win
        && !mods.left_alt
        && !mods.right_alt
    {
        let nav = NavKey { key: name, ctrl: mods.ctrl, shift: mods.shift };
        return wanted.nav.then_some(StrokeKey::Navigation(nav));
    }
    let alt_gr = mods.ctrl && mods.right_alt;
    if mods.win || mods.left_alt || (mods.right_alt && !mods.ctrl) || (mods.ctrl && !mods.right_alt) {
        return Some(StrokeKey::Shortcut);
    }
    let named = match key {
        k if k == vk(VK_BACK) => Some(StrokeKey::Backspace),
        k if k == vk(VK_DELETE) => Some(StrokeKey::Delete),
        k if k == vk(VK_RETURN) => Some(StrokeKey::Enter),
        k if k == vk(VK_TAB) => Some(StrokeKey::Tab),
        k if k == vk(VK_ESCAPE) => Some(StrokeKey::Escape),
        // AltGr with a navigation key.
        k if nav_key(k).is_some() => Some(StrokeKey::Shortcut),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if !wanted.chars {
        return None;
    }
    Some(match translate() {
        Translation::Chars(s) if !s.is_empty() && !s.chars().any(char::is_control) => StrokeKey::Char(s),
        Translation::Dead(c) => StrokeKey::Dead(c),
        _ if alt_gr => StrokeKey::Shortcut,
        _ => StrokeKey::Other,
    })
}

/// The navigation key a virtual key is, if any.
fn nav_key(key: u16) -> Option<NavKeyName> {
    [
        (VK_LEFT, NavKeyName::Left),
        (VK_RIGHT, NavKeyName::Right),
        (VK_UP, NavKeyName::Up),
        (VK_DOWN, NavKeyName::Down),
        (VK_HOME, NavKeyName::Home),
        (VK_END, NavKeyName::End),
        (VK_PRIOR, NavKeyName::PageUp),
        (VK_NEXT, NavKeyName::PageDown),
    ]
    .into_iter()
    .find_map(|(v, name)| (vk(v) == key).then_some(name))
}

/// `ToUnicodeEx` bit 2: "keyboard state is not changed" (Windows 10 1607 and later). Never called
/// without it (ADR 0020).
const KEEP_KEYBOARD_STATE: u32 = 1 << 2;

/// One `ToUnicodeEx` call for a key down, in the foreground thread's layout.
pub(crate) fn translate(key: u16, make_code: u16, state: &[u8; 256]) -> Translation {
    // The foreground thread's layout; ours if no window is in front.
    let tid = foreground().map_or(0, |f| f.tid);
    let layout: HKL = unsafe { GetKeyboardLayout(tid) };
    let mut buf = [0u16; 8];
    let n = unsafe { ToUnicodeEx(key as u32, make_code as u32, state, &mut buf, KEEP_KEYBOARD_STATE, Some(layout)) };
    translation_of(n, &buf)
}

/// What a `ToUnicodeEx` return value and buffer mean.
fn translation_of(n: i32, buf: &[u16]) -> Translation {
    if n < 0 {
        return char::decode_utf16(buf.iter().copied())
            .next()
            .and_then(Result::ok)
            .map_or(Translation::Nothing, Translation::Dead);
    }
    let n = (n as usize).min(buf.len());
    if n == 0 {
        return Translation::Nothing;
    }
    Translation::Chars(String::from_utf16_lossy(&buf[..n]))
}

/// Caps Lock's toggle as Windows reports it to this thread. `GetKeyState` follows the calling
/// thread's own queue, so on the hotkey thread it may lag; `CV_KEYS_LOG` prints it beside ours.
pub(crate) fn caps_lock_reported() -> bool {
    let state = unsafe { GetKeyState(vk(VK_CAPITAL) as i32) };
    state & 1 != 0
}

/// Whether a key is down now. 0 (up) when UIPI stops the call, for example with an elevated
/// window in front: a modifier then counts as up.
pub(crate) fn key_down_now(key: u16) -> bool {
    let state = unsafe { GetAsyncKeyState(key as i32) };
    state < 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u16 = 0x41;

    fn down(state: &mut KeyState, vkey: VIRTUAL_KEY, make: u16, flags: u16) -> Option<(u16, bool)> {
        state.feed(vk(vkey), make, flags)
    }

    #[test]
    fn the_two_shift_keys_are_told_apart_by_make_code() {
        let mut s = KeyState::new(false);
        assert_eq!(down(&mut s, VK_SHIFT, 0x2A, 0), Some((vk(VK_LSHIFT), true)));
        assert_eq!(down(&mut s, VK_SHIFT, 0x36, 0), Some((vk(VK_RSHIFT), true)));
        assert!(s.bytes()[vk(VK_SHIFT) as usize] & DOWN != 0);
        down(&mut s, VK_SHIFT, 0x2A, RI_KEY_BREAK);
        assert!(s.bytes()[vk(VK_SHIFT) as usize] & DOWN != 0, "right Shift is still down");
        down(&mut s, VK_SHIFT, 0x36, RI_KEY_BREAK);
        assert!(s.bytes()[vk(VK_SHIFT) as usize] & DOWN == 0);
    }

    #[test]
    fn a_fake_shift_is_ignored() {
        let mut s = KeyState::new(false);
        assert_eq!(down(&mut s, VK_SHIFT, 0x2A, RI_KEY_E0), None);
        assert!(s.bytes()[vk(VK_SHIFT) as usize] & DOWN == 0);
        assert!(s.bytes()[vk(VK_LSHIFT) as usize] & DOWN == 0);
        // A real Shift held while a fake one's break comes stays down.
        down(&mut s, VK_SHIFT, 0x2A, 0);
        assert_eq!(down(&mut s, VK_SHIFT, 0x2A, RI_KEY_E0 | RI_KEY_BREAK), None);
        assert!(s.bytes()[vk(VK_SHIFT) as usize] & DOWN != 0);
    }

    #[test]
    fn right_ctrl_and_right_alt_are_told_by_e0() {
        let mut s = KeyState::new(false);
        assert_eq!(down(&mut s, VK_CONTROL, 0x1D, RI_KEY_E0), Some((vk(VK_RCONTROL), true)));
        assert_eq!(down(&mut s, VK_MENU, 0x38, RI_KEY_E0), Some((vk(VK_RMENU), true)));
        assert_eq!(s.mods(), Mods { win: false, left_alt: false, right_alt: true, ctrl: true, shift: false });
        assert_eq!(down(&mut s, VK_MENU, 0x38, 0), Some((vk(VK_LMENU), true)));
        assert!(s.mods().left_alt);
    }

    #[test]
    fn caps_lock_toggles_on_a_press_not_on_repeats() {
        let mut s = KeyState::new(false);
        for _ in 0..3 {
            down(&mut s, VK_CAPITAL, 0x3A, 0); // a press and two repeats
        }
        assert!(s.caps_on());
        down(&mut s, VK_CAPITAL, 0x3A, RI_KEY_BREAK);
        assert!(s.caps_on());
        down(&mut s, VK_CAPITAL, 0x3A, 0);
        down(&mut s, VK_CAPITAL, 0x3A, RI_KEY_BREAK);
        assert!(!s.caps_on());
    }

    #[test]
    fn the_start_state_of_caps_lock_is_taken() {
        assert!(KeyState::new(true).caps_on());
        assert!(!KeyState::new(false).caps_on());
    }

    #[test]
    fn resync_clears_stuck_keys_and_reads_modifiers_again() {
        let mut s = KeyState::new(false);
        down(&mut s, VK_SHIFT, 0x2A, 0);
        s.feed(A, 0x1E, 0);
        s.resync(|k| k == vk(VK_RCONTROL), true);
        assert!(s.bytes()[A as usize] & DOWN == 0);
        assert!(s.bytes()[vk(VK_SHIFT) as usize] & DOWN == 0);
        assert!(s.mods().ctrl);
        assert!(s.caps_on());
    }

    #[test]
    fn overruns_and_unmapped_keys_are_ignored() {
        let mut s = KeyState::new(false);
        assert_eq!(s.feed(A, KEYBOARD_OVERRUN_MAKE_CODE, 0), None);
        assert_eq!(s.feed(0xFF, 0, 0), None);
        assert_eq!(s.feed(0, 0, 0), None);
    }

    fn chars(s: &str) -> impl FnOnce() -> Translation {
        let s = s.to_string();
        move || Translation::Chars(s)
    }

    fn untranslated() -> Translation {
        panic!("no translation expected")
    }

    const NONE: Mods = Mods { win: false, left_alt: false, right_alt: false, ctrl: false, shift: false };
    const ALT_GR: Mods = Mods { win: false, left_alt: false, right_alt: true, ctrl: true, shift: false };
    const ALL: WantedKeys = WantedKeys { chars: true, nav: true };
    const NAV_ONLY: WantedKeys = WantedKeys { chars: false, nav: true };

    /// Every key wanted, as with typing echo on.
    fn classify_all(key: u16, mods: Mods, translate: impl FnOnce() -> Translation) -> Option<StrokeKey> {
        classify(key, mods, ALL, translate)
    }

    #[test]
    fn a_letter_is_its_character() {
        assert_eq!(classify_all(A, NONE, chars("a")), Some(StrokeKey::Char("a".into())));
    }

    #[test]
    fn mods_report_shift() {
        let mut s = KeyState::new(false);
        assert!(!s.mods().shift);
        down(&mut s, VK_SHIFT, 0x36, 0);
        assert!(s.mods().shift);
        down(&mut s, VK_SHIFT, 0x36, RI_KEY_BREAK);
        assert!(!s.mods().shift);
    }

    const NAV_KEYS: [(VIRTUAL_KEY, NavKeyName); 8] = [
        (VK_LEFT, NavKeyName::Left),
        (VK_RIGHT, NavKeyName::Right),
        (VK_UP, NavKeyName::Up),
        (VK_DOWN, NavKeyName::Down),
        (VK_HOME, NavKeyName::Home),
        (VK_END, NavKeyName::End),
        (VK_PRIOR, NavKeyName::PageUp),
        (VK_NEXT, NavKeyName::PageDown),
    ];

    #[test]
    fn ctrl_and_shift_are_kept_on_navigation_keys() {
        for (key, name) in NAV_KEYS {
            for (ctrl, shift) in [(false, false), (true, false), (false, true), (true, true)] {
                let mods = Mods { ctrl, shift, ..NONE };
                let want = Some(StrokeKey::Navigation(NavKey { key: name, ctrl, shift }));
                assert_eq!(classify_all(vk(key), mods, untranslated), want, "{key:?} ctrl {ctrl} shift {shift}");
            }
        }
    }

    #[test]
    fn alt_the_windows_key_and_alt_gr_with_navigation_are_shortcuts() {
        let left_alt = Mods { left_alt: true, ..NONE };
        let right_alt = Mods { right_alt: true, ..NONE };
        let win = Mods { win: true, ..NONE };
        let ctrl_win = Mods { win: true, ctrl: true, shift: true, ..NONE };
        for (key, _) in NAV_KEYS {
            for mods in [left_alt, right_alt, win, ctrl_win, ALT_GR, Mods { shift: true, ..ALT_GR }] {
                assert_eq!(classify_all(vk(key), mods, untranslated), Some(StrokeKey::Shortcut), "{key:?} {mods:?}");
            }
        }
    }

    #[test]
    fn with_only_navigation_wanted_no_key_is_translated() {
        // `untranslated` panics if called.
        assert_eq!(classify(A, NONE, NAV_ONLY, untranslated), None);
        assert_eq!(classify(0x20, NONE, NAV_ONLY, untranslated), None, "space");
        assert_eq!(classify(0x70, NONE, NAV_ONLY, untranslated), None, "F1");
        assert_eq!(classify(A, ALT_GR, NAV_ONLY, untranslated), None, "AltGr needs translating");
        // What needs no translation still passes, so the gate keeps its barriers.
        let ctrl = Mods { ctrl: true, ..NONE };
        assert_eq!(classify(A, ctrl, NAV_ONLY, untranslated), Some(StrokeKey::Shortcut));
        assert_eq!(classify(vk(VK_TAB), NONE, NAV_ONLY, untranslated), Some(StrokeKey::Tab));
        assert_eq!(classify(vk(VK_RETURN), NONE, NAV_ONLY, untranslated), Some(StrokeKey::Enter));
        assert_eq!(classify(vk(VK_BACK), NONE, NAV_ONLY, untranslated), Some(StrokeKey::Backspace));
        let down = Some(StrokeKey::Navigation(NavKey::new(NavKeyName::Down)));
        assert_eq!(classify(vk(VK_DOWN), NONE, NAV_ONLY, untranslated), down);
    }

    #[test]
    fn navigation_keys_are_not_forwarded_unless_wanted() {
        let chars_only = WantedKeys { chars: true, nav: false };
        assert_eq!(classify(vk(VK_DOWN), NONE, chars_only, untranslated), None);
        assert_eq!(classify(A, NONE, chars_only, chars("a")), Some(StrokeKey::Char("a".into())));
        let nothing = WantedKeys::default();
        assert_eq!(classify(vk(VK_DOWN), NONE, nothing, untranslated), None);
        assert_eq!(classify(vk(VK_TAB), NONE, nothing, untranslated), None);
        assert_eq!(classify(A, NONE, nothing, untranslated), None);
    }

    #[test]
    fn modifiers_and_locking_keys_alone_make_no_stroke() {
        for key in [VK_SHIFT, VK_LSHIFT, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_CAPITAL, VK_NUMLOCK, VK_SCROLL] {
            assert_eq!(classify_all(vk(key), ALT_GR, untranslated), None, "{key:?}");
        }
    }

    #[test]
    fn shortcuts_are_not_translated() {
        let ctrl = Mods { ctrl: true, ..NONE };
        let left_alt = Mods { left_alt: true, ..NONE };
        let right_alt = Mods { right_alt: true, ..NONE };
        let win = Mods { win: true, ..NONE };
        for mods in [ctrl, left_alt, right_alt, win, Mods { left_alt: true, ..ALT_GR }] {
            assert_eq!(classify_all(A, mods, untranslated), Some(StrokeKey::Shortcut), "{mods:?}");
        }
        assert_eq!(classify_all(vk(VK_TAB), left_alt, untranslated), Some(StrokeKey::Shortcut), "Alt+Tab");
        assert_eq!(classify_all(vk(VK_BACK), ctrl, untranslated), Some(StrokeKey::Shortcut));
    }

    #[test]
    fn alt_gr_is_translated_and_a_key_that_types_nothing_is_a_shortcut() {
        assert_eq!(classify_all(0x34, ALT_GR, chars("€")), Some(StrokeKey::Char("€".into())));
        assert_eq!(classify_all(A, ALT_GR, || Translation::Nothing), Some(StrokeKey::Shortcut));
    }

    #[test]
    fn named_keys_and_navigation() {
        let shift = Mods { shift: true, ..NONE }; // Shift is not a shortcut modifier: Shift+Tab is a Tab.
        assert_eq!(classify_all(vk(VK_BACK), shift, untranslated), Some(StrokeKey::Backspace));
        assert_eq!(classify_all(vk(VK_DELETE), shift, untranslated), Some(StrokeKey::Delete));
        assert_eq!(classify_all(vk(VK_RETURN), shift, untranslated), Some(StrokeKey::Enter));
        assert_eq!(classify_all(vk(VK_TAB), shift, untranslated), Some(StrokeKey::Tab));
        assert_eq!(classify_all(vk(VK_ESCAPE), shift, untranslated), Some(StrokeKey::Escape));
        for (key, name) in NAV_KEYS {
            let want = Some(StrokeKey::Navigation(NavKey::new(name)));
            assert_eq!(classify_all(vk(key), NONE, untranslated), want, "{key:?}");
        }
    }

    #[test]
    fn a_dead_key_keeps_its_accent() {
        assert_eq!(classify_all(0xDE, NONE, || Translation::Dead('\u{B4}')), Some(StrokeKey::Dead('\u{B4}')));
    }

    #[test]
    fn keys_that_type_nothing_or_a_control_character_are_other() {
        assert_eq!(classify_all(0x70, NONE, || Translation::Nothing), Some(StrokeKey::Other), "F1");
        assert_eq!(classify_all(0x43, NONE, chars("\u{3}")), Some(StrokeKey::Other));
        assert_eq!(classify_all(0x43, NONE, chars("")), Some(StrokeKey::Other));
    }

    #[test]
    fn a_space_is_a_character() {
        assert_eq!(classify_all(0x20, NONE, chars(" ")), Some(StrokeKey::Char(" ".into())));
    }

    #[test]
    fn return_values_of_to_unicode_ex() {
        let buf = [0x00E9u16, 0, 0, 0];
        assert_eq!(translation_of(1, &buf), Translation::Chars("é".into()));
        assert_eq!(translation_of(-1, &[0x00B4, 0]), Translation::Dead('\u{B4}'));
        assert_eq!(translation_of(0, &buf), Translation::Nothing);
        // A surrogate pair is two units.
        let pair = [0xD83D, 0xDE00];
        assert_eq!(translation_of(2, &pair), Translation::Chars("😀".into()));
        // More units than the buffer holds is cut to the buffer.
        assert_eq!(translation_of(9, &[0x61, 0x62]), Translation::Chars("ab".into()));
        // A dead key whose buffer is not a character gives nothing.
        assert_eq!(translation_of(-1, &[0xDC00]), Translation::Nothing);
    }
}

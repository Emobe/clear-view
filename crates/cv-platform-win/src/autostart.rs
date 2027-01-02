//! Starting with Windows (ADR 0082): a value under the `Run` key of the user who is signed in. What the
//! registry says is the setting; nothing is kept elsewhere.

use std::path::Path;

use cv_core::toolbar::Autostart;
use windows::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
};
use windows::core::HSTRING;

const CURRENT_VERSION: &str = r"Software\Microsoft\Windows\CurrentVersion";
const VALUE: &str = "Clearview";
/// The longest command Windows takes from the `Run` key, in UTF-16 units.
const MAX_COMMAND: usize = 260;

/// Whether Windows starts this exe when the user signs in.
pub fn autostart() -> Autostart {
    match std::env::current_exe() {
        Ok(exe) => read(CURRENT_VERSION, &exe),
        Err(_) => Autostart::Off,
    }
}

/// Switches it, and returns what it is then.
pub fn set_autostart(on: bool) -> Autostart {
    let now = match std::env::current_exe() {
        Ok(exe) => write(CURRENT_VERSION, &exe, on),
        Err(_) => Autostart::Refused,
    };
    eprintln!("[system] start with Windows: asked for {}, now {now:?}", if on { "on" } else { "off" });
    now
}

fn command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// `root`: what stands for `CurrentVersion`, so that tests have a place of their own.
fn read(root: &str, exe: &Path) -> Autostart {
    // A value that names another exe, or has something else in it, does not start this one.
    let ours = text(&format!(r"{root}\Run")).is_some_and(|c| c.to_lowercase() == command(exe).to_lowercase());
    match ours {
        false => Autostart::Off,
        true if switched_off(root) => Autostart::SwitchedOffInWindows,
        true => Autostart::On,
    }
}

fn write(root: &str, exe: &Path, on: bool) -> Autostart {
    let (run, value) = (HSTRING::from(format!(r"{root}\Run")), HSTRING::from(VALUE));
    let done = if on {
        let command = command(exe);
        if command.encode_utf16().count() > MAX_COMMAND {
            return Autostart::PathTooLong;
        }
        let data: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let bytes = size_of_val(data.as_slice()) as u32;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &run, &value, REG_SZ.0, Some(data.as_ptr().cast()), bytes) }.ok()
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &run, &value) } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            code => code.ok(),
        }
    };
    match done {
        Ok(()) => read(root, exe),
        Err(e) => {
            eprintln!("[system] start with Windows can't be changed: {e}");
            Autostart::Refused
        }
    }
}

/// The command under `key`, or `None` when there is none, or none that could be ours.
fn text(key: &str) -> Option<String> {
    // One more for the end of the string, which `RegGetValueW` always puts there.
    let mut data = [0u16; MAX_COMMAND + 1];
    let mut bytes = size_of_val(&data) as u32;
    let (key, value, to) = (HSTRING::from(key), HSTRING::from(VALUE), Some(data.as_mut_ptr().cast()));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &value, RRF_RT_REG_SZ, None, to, Some(&mut bytes)) }.ok().ok()?;
    let end = data.iter().position(|c| *c == 0)?;
    String::from_utf16(&data[..end]).ok()
}

/// Windows' own list of startup apps has it off (Settings, Apps, Startup). The list is not documented:
/// in practice the lowest bit of the first byte is set then. So it is only read, and anything
/// unexpected counts as not off.
fn switched_off(root: &str) -> bool {
    let key = HSTRING::from(format!(r"{root}\Explorer\StartupApproved\Run"));
    let mut data = [0u8; 64];
    let mut bytes = data.len() as u32;
    let to = Some(data.as_mut_ptr().cast());
    let read =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(VALUE), RRF_RT_REG_BINARY, None, to, Some(&mut bytes)) };
    read.is_ok() && bytes > 0 && data[0] & 1 == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{REG_BINARY, RegDeleteTreeW};

    /// A key that only the test uses, gone when it ends. The real `Run` key is never touched.
    struct Root(String);

    impl Root {
        fn new(test: &str) -> Self {
            Self(format!(r"Software\clear-view-test-{}-{test}", std::process::id()))
        }

        fn put(&self, key: &str, kind: u32, data: &[u8]) {
            let key = HSTRING::from(format!(r"{}\{key}", self.0));
            let (value, bytes) = (HSTRING::from(VALUE), data.len() as u32);
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &value, kind, Some(data.as_ptr().cast()), bytes) }.ok().unwrap();
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&self.0)) };
        }
    }

    const EXE: &str = r"D:\Some where\clear-view.exe";

    #[test]
    fn it_is_switched_on_and_off_for_this_exe() {
        let root = Root::new("switch");
        let exe = Path::new(EXE);
        assert_eq!(read(&root.0, exe), Autostart::Off);
        assert_eq!(write(&root.0, exe, false), Autostart::Off, "off when it is off");
        assert_eq!(write(&root.0, exe, true), Autostart::On);
        assert_eq!(text(&format!(r"{}\Run", root.0)).as_deref(), Some(r#""D:\Some where\clear-view.exe""#));
        assert_eq!(read(&root.0, Path::new(&EXE.to_uppercase())), Autostart::On);
        assert_eq!(read(&root.0, Path::new(r"D:\moved\clear-view.exe")), Autostart::Off);
        // From its new place it takes the value over.
        assert_eq!(write(&root.0, Path::new(r"D:\moved\clear-view.exe"), true), Autostart::On);
        assert_eq!(read(&root.0, exe), Autostart::Off);
        assert_eq!(write(&root.0, exe, false), Autostart::Off);
        assert_eq!(text(&format!(r"{}\Run", root.0)), None);
    }

    #[test]
    fn windows_own_list_is_read() {
        let root = Root::new("list");
        let exe = Path::new(EXE);
        write(&root.0, exe, true);
        for (first, want) in [(2, Autostart::On), (3, Autostart::SwitchedOffInWindows), (6, Autostart::On)] {
            let mut data = [0u8; 12];
            data[0] = first;
            root.put(r"Explorer\StartupApproved\Run", REG_BINARY.0, &data);
            assert_eq!(read(&root.0, exe), want, "{first}");
        }
    }

    #[test]
    fn a_path_windows_would_not_take_is_refused() {
        let root = Root::new("long");
        // With its quotes exactly as long as it may be, and one longer.
        let exe = |length: usize| format!(r"D:\{}.exe", "x".repeat(length - 7));
        let (fits, too_long) = (exe(MAX_COMMAND - 2), exe(MAX_COMMAND - 1));
        assert_eq!(write(&root.0, Path::new(&fits), true), Autostart::On);
        assert_eq!(write(&root.0, Path::new(&too_long), true), Autostart::PathTooLong);
        assert_eq!(read(&root.0, Path::new(&fits)), Autostart::On, "nothing was written");
    }

    #[test]
    fn a_value_of_another_kind_is_not_ours() {
        let root = Root::new("kind");
        root.put("Run", REG_BINARY.0, &[1, 2, 3]);
        assert_eq!(read(&root.0, Path::new(EXE)), Autostart::Off);
    }
}

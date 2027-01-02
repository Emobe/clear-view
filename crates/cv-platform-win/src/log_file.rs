//! The log file (ADR 0082). Every log line is an `eprintln!`, which asks Windows for the standard
//! error handle at each write. A release build has no console, so that handle is pointed at a file,
//! unless whoever started the program redirected it.

use std::{
    fs::File,
    io::{self, Write},
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    time::Duration,
};

use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
    System::{
        Console::{CONSOLE_MODE, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, SetStdHandle},
        SystemInformation::GetLocalTime,
    },
};

const NAME: &str = "clear-view.log";
const OLD_NAME: &str = "clear-view.old.log";
/// A longer file is put aside, so the two never take much more than twice this.
const MAX_BYTES: u64 = 5_000_000;
const CHECK_EVERY: Duration = Duration::from_secs(30);

/// Sends the log lines to a file in `dir` from now on, when they would go nowhere else. The file of
/// the last run is kept beside it. `about` goes on its first line, with the date and time.
pub fn log_to(dir: &Path, about: &str) {
    let handle = unsafe { GetStdHandle(STD_ERROR_HANDLE) }.unwrap_or_default();
    if goes_somewhere(handle) {
        return;
    }
    // Without a file there is nowhere to say so.
    let Ok(mut log) = Log::start(dir) else { return };
    if log.direct().is_err() {
        return;
    }
    eprintln!("{about}, started {}", now());
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(CHECK_EVERY);
            if log.turn(MAX_BYTES).unwrap_or(false) {
                let _ = log.direct();
            }
        }
    });
}

/// A console, a file or a pipe. Not nothing, and not the null device.
fn goes_somewhere(handle: HANDLE) -> bool {
    if handle.is_invalid() {
        return false;
    }
    let kind = unsafe { GetFileType(handle) };
    let mut mode = CONSOLE_MODE::default();
    kind == FILE_TYPE_DISK || kind == FILE_TYPE_PIPE || unsafe { GetConsoleMode(handle, &mut mode) }.is_ok()
}

fn now() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

struct Log {
    dir: PathBuf,
    file: File,
    /// The file before this one. Another thread may be writing to it at the moment it is replaced, so
    /// it is closed only at the next turn.
    last: Option<File>,
}

impl Log {
    fn start(dir: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        Ok(Self { dir: dir.to_owned(), file: Self::begin(dir)?, last: None })
    }

    /// Puts the file that is there aside and makes a new one. One that can't be put aside, because
    /// another program has it open, is overwritten.
    fn begin(dir: &Path) -> io::Result<File> {
        let path = dir.join(NAME);
        let _ = std::fs::rename(&path, dir.join(OLD_NAME));
        File::create(path)
    }

    /// Begins a new file when this one is longer than `max`. Whether it did.
    fn turn(&mut self, max: u64) -> io::Result<bool> {
        if self.file.metadata()?.len() <= max {
            return Ok(false);
        }
        let _ = writeln!(self.file, "[log] goes on in {NAME}");
        let new = Self::begin(&self.dir)?;
        self.last = Some(std::mem::replace(&mut self.file, new));
        Ok(true)
    }

    fn direct(&self) -> windows::core::Result<()> {
        unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(self.file.as_raw_handle())) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("clear-view-log-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name)).unwrap_or_default()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_redirect_is_kept_and_the_null_device_is_not_one() {
        let dir = TempDir::new("kinds");
        std::fs::create_dir_all(&dir.0).unwrap();
        let goes = |file: &File| goes_somewhere(HANDLE(file.as_raw_handle()));
        assert!(goes(&File::create(dir.0.join("redirect.txt")).unwrap()));
        assert!(!goes(&File::options().write(true).open("NUL").unwrap()));
        assert!(!goes_somewhere(HANDLE::default()));
        let (_read, write) = io::pipe().unwrap();
        assert!(goes_somewhere(HANDLE(write.as_raw_handle())));
    }

    #[test]
    fn the_last_run_is_kept_once() {
        let dir = TempDir::new("runs");
        for run in ["one", "two", "three"] {
            let mut log = Log::start(&dir.0).unwrap();
            log.file.write_all(run.as_bytes()).unwrap();
        }
        assert_eq!((dir.read(OLD_NAME), dir.read(NAME)), ("two".into(), "three".into()));
    }

    #[test]
    fn a_long_file_is_put_aside_while_it_is_written_to() {
        let dir = TempDir::new("long");
        let mut log = Log::start(&dir.0).unwrap();
        log.file.write_all(b"0123456789").unwrap();
        assert!(!log.turn(10).unwrap());
        log.file.write_all(b"x").unwrap();
        // Twice, so that the file put aside is replaced while it is open too.
        for n in ["first", "second"] {
            assert!(log.turn(10).unwrap(), "{n}");
            log.file.write_all(b"new and longer").unwrap();
            // A line on its way to the old file still gets there.
            log.last.as_ref().unwrap().write_all(b"late").unwrap();
        }
        assert_eq!(dir.read(NAME), "new and longer");
        assert!(dir.read(OLD_NAME).starts_with("new and longer[log] goes on"), "{}", dir.read(OLD_NAME));
        assert!(dir.read(OLD_NAME).ends_with("late"));
    }

    const CHILD: &str = "CV_TEST_LOG_DIR";

    /// What [`lines_reach_the_file`] runs, as a process of its own. Does nothing by itself.
    #[test]
    fn child() {
        if let Some(dir) = std::env::var_os(CHILD) {
            log_to(Path::new(&dir), "a test");
            eprintln!("[test] a line");
            std::thread::spawn(|| eprintln!("[test] from a thread")).join().unwrap();
        }
    }

    #[test]
    fn lines_reach_the_file() {
        let dir = TempDir::new("child");
        let run = |stderr: Stdio| {
            let mut child = Command::new(std::env::current_exe().unwrap());
            child.args(["--exact", "log_file::tests::child", "--nocapture"]).env(CHILD, &dir.0);
            child.stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr).output().unwrap()
        };
        run(Stdio::null());
        let text = dir.read(NAME);
        assert!(text.starts_with("a test, started 2"), "{text}");
        assert!(text.ends_with("[test] a line\n[test] from a thread\n"), "{text}");

        // Redirected, the lines go there, and the file stays as it is.
        let redirected = String::from_utf8(run(Stdio::piped()).stderr).unwrap();
        assert!(redirected.contains("[test] a line"), "{redirected}");
        assert_eq!(dir.read(NAME), text);
    }
}

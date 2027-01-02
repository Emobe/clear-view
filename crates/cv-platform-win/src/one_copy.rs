//! One running copy (ADR 0082): a second start brings up the toolbar of the first and ends.

use std::time::Duration;

use windows::{
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HANDLE, SetLastError,
            WAIT_ABANDONED_0, WAIT_EVENT, WAIT_OBJECT_0,
        },
        System::Threading::{
            CreateEventW, CreateMutexW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
        },
        UI::WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
        },
    },
    core::HSTRING,
};

/// The mutex the first copy owns until its process ends. The installer looks for it (ADR 0057).
/// Without a prefix a name belongs to the session, so each signed-in user has a copy of their own.
const RUNNING: &str = "ClearviewRunning";
/// How long a second start waits for the first copy to answer or to end.
const PATIENCE: Duration = Duration::from_secs(5);

/// What a start found.
#[derive(Debug)]
pub enum Start {
    /// This is the one that runs.
    First(FirstCopy),
    /// Another one runs and has shown its toolbar: end now.
    Shown,
    /// Another one runs, and neither answers nor ends.
    NoAnswer,
    /// Windows did not say, for this reason. Run: a second copy is better than none.
    Unknown(String),
}

/// The copy that runs. Its handles stay open until the process ends, also after a crash.
#[derive(Debug)]
pub struct FirstCopy {
    show: HANDLE,
    shown: HANDLE,
}

// SAFETY: event handles may be used from any thread.
unsafe impl Send for FirstCopy {}

/// Finds out whether Clearview runs already, and if so has it show its toolbar. Call it on the main
/// thread, which owns the mutex from then on, before anything else is started.
pub fn claim() -> Start {
    claim_as(RUNNING, PATIENCE)
}

fn claim_as(name: &str, patience: Duration) -> Start {
    match unsafe { try_claim(name, patience) } {
        Ok(start) => start,
        // Made by a copy with more rights than this one, for example "as administrator".
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => Start::NoAnswer,
        Err(e) => Start::Unknown(e.to_string()),
    }
}

unsafe fn try_claim(name: &str, patience: Duration) -> windows::core::Result<Start> {
    unsafe {
        // Before the mutex, so that they are there as soon as someone finds it. Each wakes one waiter
        // and resets itself.
        let event = |what: &str| CreateEventW(None, false, false, &HSTRING::from(format!("{name}{what}")));
        let (show, shown) = (event("ShowToolbar")?, event("Shown")?);
        SetLastError(ERROR_SUCCESS);
        let mutex = CreateMutexW(None, true, &HSTRING::from(name))?;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Ok(Start::First(FirstCopy { show, shown }));
        }

        // An answer nobody took any more is not for us.
        ResetEvent(shown)?;
        // The user has just started this process, so it may come to the front. It gives that on.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        SetEvent(show)?;
        let either = WaitForMultipleObjects(&[shown, mutex], false, patience.as_millis() as u32);
        const ENDED: WAIT_EVENT = WAIT_EVENT(WAIT_OBJECT_0.0 + 1);
        const DIED: WAIT_EVENT = WAIT_EVENT(WAIT_ABANDONED_0.0 + 1);
        Ok(match either {
            WAIT_OBJECT_0 => Start::Shown,
            // The first has ended, and this thread owns the mutex now.
            ENDED | DIED => {
                ResetEvent(show)?;
                Start::First(FirstCopy { show, shown })
            }
            _ => Start::NoAnswer,
        })
    }
}

impl FirstCopy {
    /// Starts a thread that calls `show` for every further start. True from it means that the toolbar
    /// was shown; false, that this copy is closing or does not respond, and the other start waits on.
    pub fn answer(self, show: impl Fn() -> bool + Send + 'static) {
        std::thread::spawn(move || {
            let this = self;
            while unsafe { WaitForSingleObject(this.show, INFINITE) } == WAIT_OBJECT_0 {
                if show() {
                    let _ = unsafe { SetEvent(this.shown) };
                }
            }
        });
    }
}

/// Shows `text` in a message box and waits for OK.
pub fn message(title: &str, text: &str) {
    let style = MB_OK | MB_ICONWARNING | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc::{Sender, channel},
    };
    use std::thread::JoinHandle;

    const SHORT: Duration = Duration::from_millis(300);
    const LONG: Duration = Duration::from_secs(20);

    fn name(test: &str) -> String {
        format!("cv-test-{}-{test}", std::process::id())
    }

    /// A first copy on a thread of its own, as a mutex belongs to a thread. Ends when the sender goes.
    fn first(name: &str, show: impl Fn() -> bool + Send + 'static) -> (Sender<()>, JoinHandle<()>) {
        let (stop, stopped) = channel();
        let (ready, is_ready) = channel();
        let name = name.to_owned();
        let thread = std::thread::spawn(move || {
            let Start::First(copy) = claim_as(&name, SHORT) else { panic!("not the first") };
            copy.answer(show);
            ready.send(()).unwrap();
            let _ = stopped.recv();
        });
        is_ready.recv().unwrap();
        (stop, thread)
    }

    #[test]
    fn a_second_start_shows_the_first_one_and_ends() {
        let name = name("second");
        let shows = Arc::new(AtomicU32::new(0));
        let counted = shows.clone();
        let _first = first(&name, move || {
            counted.fetch_add(1, Ordering::SeqCst);
            true
        });
        for n in 1..=3 {
            assert!(matches!(claim_as(&name, LONG), Start::Shown));
            assert_eq!(shows.load(Ordering::SeqCst), n);
        }
    }

    #[test]
    fn a_start_while_the_first_one_closes_takes_its_place() {
        let name = name("closing");
        // It does not answer: it is closing.
        let (stop, thread) = first(&name, || false);
        let waiting = {
            let name = name.clone();
            std::thread::spawn(move || matches!(claim_as(&name, LONG), Start::First(_)))
        };
        std::thread::sleep(SHORT);
        drop(stop);
        thread.join().unwrap();
        assert!(waiting.join().unwrap());
    }

    #[test]
    fn one_that_does_not_answer_is_reported() {
        let name = name("stuck");
        let _first = first(&name, || false);
        assert!(matches!(claim_as(&name, SHORT), Start::NoAnswer));
    }

    #[test]
    fn a_name_that_is_something_else_does_not_stop_the_start() {
        let name = name("taken");
        // An event of that name: the mutex can't be made.
        let _event = unsafe { CreateEventW(None, false, false, &HSTRING::from(&name)) }.unwrap();
        assert!(matches!(claim_as(&name, SHORT), Start::Unknown(_)));
    }
}

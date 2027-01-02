//! Puts a UIAccess manifest in the exe when the `uiaccess` feature is on (ADR 0055). Without it the
//! exe is linked as before, with no manifest. And tells Menu > About which commit this is (ADR 0079).

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_UIACCESS").is_some() {
        println!("cargo::rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo::rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker' uiAccess='true'");
    }
    let build = git(&["log", "-1", "--abbrev=7", "--format=%cs %h"]).unwrap_or_default();
    println!("cargo::rustc-env=CV_BUILD={build}");
    // Git adds a line to it with every commit and every switch. Named when it is not there, it would
    // build the app anew each time.
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]).filter(|log| Path::new(log).exists()) {
        println!("cargo::rerun-if-changed={log}");
    }
}

/// What git says, or `None` without git or outside a repository.
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok().filter(|out| out.status.success())?;
    Some(String::from_utf8(out.stdout).ok()?.trim().to_owned())
}

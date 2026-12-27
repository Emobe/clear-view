//! Puts a UIAccess manifest in the exe when the `uiaccess` feature is on (ADR 0055). Without it the
//! exe is linked as before, with no manifest.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_UIACCESS").is_some() {
        println!("cargo::rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo::rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker' uiAccess='true'");
    }
}

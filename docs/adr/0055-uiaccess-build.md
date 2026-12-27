# 0055: UIAccess in a separate release build

Status: Accepted
Date: 2026-12-27
Item: 6.3 (built by 6.4)
Supersedes: none (extends 0004; answers the "revisit at 6.3" notes in 0005, 0008, 0014, 0015 and 0020)

## Context

Without UIAccess, Clearview cannot draw above the Start menu (ADR 0007, 0011) and gets no raw keys while an elevated window is in front (STATUS Finding 41). PRODUCT.md M5 includes UIAccess; tester builds do not need it.

**What Windows asks for** ([assistive technologies](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-securityoverview), [policy page](https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-10/security/threat-protection/security-policy-settings/user-account-control-only-elevate-uiaccess-applications-that-are-installed-in-secure-locations)): `uiAccess="true"` in the exe's manifest, a signature that chains to a trusted root on the machine, and a place such as Program Files. The place can be switched off by policy, the signature cannot.

**What the process gets.** High integrity when an administrator account starts it, "medium+" for a standard user, who then still cannot reach apps run as administrator. Never the UAC secure desktop or the sign-in screen (same page). It may be topmost at any time.

**Measured on 2026-12-27** (rustc 1.99, a throwaway crate):
- A Rust exe has no manifest today. `/MANIFEST:EMBED` with `/MANIFESTUAC:level='asInvoker' uiAccess='true'` from build.rs embeds the right one, with no new crate.
- Such an exe does not start from `cargo run` or a shell: error 740, "requires elevation".
- `cargo::rustc-link-arg-bins` also reaches the bin's unit tests, so `cargo test` fails with 740 too.

**This machine is not a fair test.** `EnableSecureUIAPaths` is 0 here; the Windows default is 1. A run here proves nothing about the install folder.

**It can fail quietly.** Freedom Scientific shows Windows 11 24H2 starting a signed exe without UIAccess when its path is a short name such as `C:\PROGRA~1` ([demo](https://github.com/FreedomScientific/uiaccess-demo)).

## Options

1. **A cargo feature `uiaccess`, off by default, read by a build.rs in app.** Small; no dependency; `cargo run`, the gate and tester builds stay as they are. Two kinds of release exe exist, so the script must check which one it has. Backing out: delete the feature.
2. **Always in the manifest.** One kind of exe. Breaks `cargo run`, `cargo test` and the tester's copied folder.
3. **A small UIAccess starter exe beside a plain one.** UIAccess belongs to the process that has the manifest, so the main exe needs it anyway. More parts, no gain.
4. **Run as administrator.** No signature needed, but a UAC prompt at every start, and it still does not draw above the Start menu (ADR 0007).
5. **Add the manifest after the build with `mt.exe`.** Works; a second place that changes the exe, for nothing option 1 lacks.

No option breaks an Invariant.

## Decision

Recommendation: **option 1.**

- crates/app/Cargo.toml: `uiaccess = []`, never in `default`. New crates/app/build.rs: `cargo::rerun-if-changed=build.rs`, and when `CARGO_FEATURE_UIACCESS` is set, two `cargo::rustc-link-arg-bins` lines with the flags above. `level` stays `asInvoker`. DPI awareness stays in code.
- `log_system_info` prints one more line: `[system] uiaccess yes, integrity high` (or `no`; `medium`, `medium+`, `high`, or `0x....` for anything else). From `GetTokenInformation` with `TokenUIAccess` and `TokenIntegrityLevel` on the process token; on an error `[system] uiaccess unknown: <error>`, and the app goes on. Needs the `Win32_Security` feature of `windows`. The integrity name is a pure function: 0x2000 is medium, above it and below 0x3000 is medium+, 0x3000 is high.
- New `scripts/build-release.ps1`. It stops if `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS` is set, runs `cargo build --release --features uiaccess`, copies the exe to `target\dist\clear-view.exe`, reads the manifest back with the newest SDK `mt.exe`, and stops unless it holds `uiAccess="true"`. It stops at the first failed command. 0056 and 0057 add steps to it.
- The tester build stays plain `cargo build --release`. The gate never uses the feature.
- 6.4 adds an Invariant to CLAUDE.md: `uiaccess` is not a default feature.
- Password rules do not change. Keys typed in elevated windows now reach the same `TypingGate`.

**Tests.** Unit test for the integrity names (0x1000, 0x2000, 0x2010, 0x3000). The script's manifest check. The gate, unchanged.

**Verify (you), with a self-signed certificate** (0056, "Before the real one"), exe copied into Program Files:
1. The log says `uiaccess yes, integrity high`.
2. The Start menu is magnified, not on top of the overlay, fullscreen and docked, and the settings window is still reachable.
3. With an admin Notepad in front: hotkeys work, a lone Ctrl silences speech, the caret is followed.

**Stop condition.** If the overlay or the pan window appears in its own capture with UIAccess, stop: ADR 0007 and 0011 rest on that exclusion.

## Consequences

- Easier: elevated windows and the Start menu work, for administrator accounts.
- Harder: this exe cannot be run from the build folder. Checking UIAccess means signing and installing.
- An administrator's Clearview runs at high integrity while it reads `settings.json` from a folder any of their programs can write. It must stay plain data: no path, command or library name may ever be loaded from it.
- Not known: how the console window behaves for a UIAccess process under Windows Terminal; whether Administrator Protection changes anything. 6.7 looks.
- Revisit: at 13.2.

# 0056: Signing with a certificate in the owner's name

Status: Proposed
Date: 2026-12-27
Item: 6.3 (built by 6.5a and 6.5b)
Supersedes: none

## Context

UIAccess needs a signature that chains to a root the machine trusts (ADR 0055). Users also see the signer's name in the UAC and SmartScreen prompts. Nothing is signed today.

- **The repository is public and has no licence.** PRODUCT.md says "free and open". Options 1 and 2 below need an open source project, so this blocks them.
- Certificates issued since 2026-03-01 last at most 460 days ([CSC-31](https://cabforum.org/2025/11/17/ballot-csc-31-maximum-validity-reduction)). A timestamp keeps a signature good after that.
- SmartScreen warns about new files whatever the certificate, EV included, until enough people have downloaded them; the same signer across releases helps ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)).
- Microsoft: "Don't let an AI agent create, export, or commit release certificates or signing credentials"; a development certificate is fine ([options page](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)).
- `signtool.exe` is on this machine (SDK 10.0.26100).

## Options

Prices as seen on 2026-12-27.

1. **Certum Open Source Code Signing in the Cloud**, [€49](https://shop.certum.eu/open-source-code-signing-on-simplysign.html), renewed about yearly. For a private person; no card or reader. Signing is by hand: a phone app gives a code, SimplySign Desktop makes the key available to signtool. **The certificate shows "Open Source Developer" and your legal name to every user.** Lock-in low.
2. **SignPath Foundation**, [free](https://signpath.org/terms). The signer shown is SignPath Foundation, not you. Needs an OSI licence, a build in CI, a version resource in the exe, a published signing policy, two-factor sign-in, approval of each release, and a project "already released in the form that should be signed". They check the project's reputation; this one has no stars and no releases, so a yes is doubtful. Most work; lock-in medium (their pipeline).
3. **Azure Artifact Signing**, about $9.99 a month. Individuals in the USA and Canada only; organisations also in the EU and UK (options page). Works from scripts and CI. Lock-in low.
4. **An ordinary OV certificate**, about $150 to $300 a year (options page), on a token or cloud key. No open source condition. Same result as option 1 for more money.
5. **Self-signed.** Free. Every user would have to add our root certificate to their machine, which is unsafe to ask of the public. Fine for our own tests.

The Microsoft Store does not avoid this: it does not re-sign EXE or MSI installers, and whether an MSIX package can have UIAccess was not found in the docs.

No option breaks an Invariant.

## Decision

Recommendation: **option 1**, or option 3 instead if you live in the USA or Canada. If your legal name must not be public, apply for option 2 and wait for its answer before 6.5b.

**6.5a (you).** Choose an OSI-approved licence and add `LICENSE` to the repo root. Buy the certificate. The agent does neither, and never handles the account, codes or key.

**6.5b, in `scripts/build-release.ps1`.** It knows nothing about the provider:
- Parameters `-Thumbprint` and `-TimestampUrl`, no defaults. Neither is kept in the repo. Without `-Thumbprint` it builds unsigned, prints `NOT SIGNED: UIAccess will not work`, and names its output `...-unsigned`.
- Sign the exe after 0055's manifest check: `signtool sign /sha1 <thumbprint> /fd sha256 /tr <url> /td sha256 /d "Clearview" <file>`. `/td` comes after `/tr`, or the timestamp is SHA-1 ([signtool](https://learn.microsoft.com/en-us/dotnet/framework/tools/signtool-exe)). For Certum the URL in its manual is `http://time.certum.pl`.
- Then `signtool verify /pa /tw <file>`. Any failure, or no timestamp, stops the script. Nothing touches the exe after signing.
- Signing is run by you. No signing in CI, no secrets in GitHub.

**Before the real one.** For 6.4 and 6.5b's checks: a self-signed code signing certificate with a key that cannot be exported, its public part added to the machine's Trusted Root store. You run those commands, on a test machine if you have one, and remove it from both stores afterwards. The step writes both sets of commands into its Verify list.

**Tests.** No unit tests (a script). Checked by running it: `RUSTFLAGS` set stops it; no thumbprint gives the `-unsigned` name; a wrong thumbprint stops it; the development certificate passes `verify`.

## Consequences

- Easier: changing provider means a new thumbprint and URL.
- Harder: each release needs you, your phone and this machine. A renewal is due about every 15 months or sooner. If you change signer, SmartScreen starts again.
- The first users see a SmartScreen warning even though it is signed. TESTER.md or the download page has to say so.
- Not verified: how long Certum takes to check your identity and which papers it wants; whether a clean, offline Windows already holds its root (6.7 tests online).
- Revisit: when releases become frequent (options 2 or 3 in CI).

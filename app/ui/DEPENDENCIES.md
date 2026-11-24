# Dependencies

whystack-ui uses Rust std, the crates below, and the outside programs below. Each new crate needs the owner's approval before it goes in `Cargo.toml`. Add its row here first, and ask. Update this sheet when you update `Cargo.lock`, or when the app starts to call a new program.

Data from crates.io, `cargo tree`, `cargo deny check advisories`, and the source in the cargo registry, on 2026-11-21. The ureq rows are from 2026-11-23.

## Crates

The owner approved serde_json and toml on 2026-11-21, and ureq on 2026-11-23. The other crates come with them. ureq has default features off, with `rustls` and `platform-verifier` on, so the computer's own certificate store checks each server. 42 crates are built on macOS and 40 on Linux (`cargo tree -e normal --target <target>`). The rest are in `Cargo.lock` but turned off by the features in use or the target.

| Crate | Role | Locked | Latest | License | First release | Last release | Downloads | Dependents | Owners | Unsafe code |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| base64 | ureq: Base64 for proxy logins | 0.23.1 | same | MIT OR Apache-2.0 | 2015-12-04 | 2026-08-04 | 2,049,110,513 | 21,737 | alicemaz, marshallpierce | 63 unsafe uses |
| bitflags | security-framework: flag sets | 2.13.2 | same | MIT OR Apache-2.0 | 2015-01-15 | 2026-09-10 | 2,352,120,426 | 5,586 | KodrAus | 3 unsafe uses |
| bytes | http: byte buffers | 1.12.2 | same | MIT | 2015-01-30 | 2026-11-17 | 1,324,426,359 | 18,862 | carllerche, Darksonn, github:tokio-rs:core | 154 unsafe uses |
| cfg-if | ring: platform switches | 1.0.5 | same | MIT OR Apache-2.0 | 2015-07-08 | 2026-10-13 | 1,828,740,426 | 2,769 | rust-lang-owner | no unsafe |
| core-foundation | rustls-platform-verifier: macOS system types (macOS only) | 0.10.1 | same | MIT OR Apache-2.0 | 2015-02-12 | 2025-05-26 | 578,967,921 | 579 | larsbergstrom, metajack, mbrubeck, pcwalton, github:servo:cargo-publish | 204 unsafe uses |
| core-foundation-sys | core-foundation: macOS bindings (macOS only) | 0.8.7 | same | MIT OR Apache-2.0 | 2015-10-17 | 2024-08-11 | 524,777,832 | 180 | larsbergstrom, github:servo:cargo-publish | 13 unsafe uses |
| getrandom | ring: random numbers from the system | 0.2.17 | 0.4.3 | MIT OR Apache-2.0 | 2019-01-19 | 2026-06-17 | 2,723,942,377 | 6,649 | dhardy, github:rust-random:maintainers | 58 unsafe uses |
| http | ureq-proto: HTTP types | 1.5.0 | same | MIT OR Apache-2.0 | 2014-11-20 | 2026-07-29 | 1,301,776,655 | 9,349 | carllerche, seanmonstar | 65 unsafe uses |
| httparse | ureq-proto: response parser | 1.10.1 | same | MIT OR Apache-2.0 | 2015-02-20 | 2025-03-03 | 929,677,710 | 673 | seanmonstar | 78 unsafe uses |
| itoa | serde_json: integers | 1.0.19 | same | MIT OR Apache-2.0 | 2016-06-25 | 2026-11-09 | 1,698,306,982 | 837 | dtolnay | 16 unsafe uses |
| libc | ring, getrandom: system calls | 0.2.191 | same | MIT OR Apache-2.0 | 2015-01-15 | 2026-10-16 | 2,046,333,427 | 19,452 | rust-lang-owner | 810 unsafe uses |
| log | ureq, rustls: log calls, no logger set | 0.4.35 | same | MIT OR Apache-2.0 | 2014-12-13 | 2026-10-30 | 1,588,915,404 | 33,004 | rust-lang-owner | 8 unsafe uses |
| memchr | serde_json: fast search | 2.8.3 | same | Unlicense OR MIT | 2015-06-11 | 2026-07-08 | 1,795,928,589 | 2,623 | BurntSushi | 333 unsafe uses |
| once_cell | rustls: one-time setup | 1.21.4 | same | MIT OR Apache-2.0 | 2018-08-02 | 2026-03-12 | 1,586,219,546 | 8,688 | matklad, vorner | 51 unsafe uses |
| openssl-probe | rustls-native-certs: find the certificate files (Linux only) | 0.2.2 | same | MIT OR Apache-2.0 | 2016-11-06 | 2026-10-26 | 774,749,184 | 79 | alexcrichton, djc, github:rustls:publishers | 5 unsafe uses |
| percent-encoding | ureq: URL encoding | 2.3.2 | same | MIT OR Apache-2.0 | 2017-06-13 | 2025-08-21 | 1,145,286,787 | 3,164 | SimonSapin, github:servo:cargo-publish, github:servo:rust-url | 5 unsafe uses |
| ring | rustls: crypto | 0.17.14 | same | Apache-2.0 AND ISC | 2016-08-15 | 2025-03-11 | 938,403,896 | 2,204 | briansmith | 230 unsafe uses |
| rustls | ureq: TLS | 0.23.46 | same | Apache-2.0 OR ISC OR MIT | 2016-08-27 | 2026-11-12 | 1,161,403,548 | 6,338 | ctz, djc, github:rustls:publishers | 5 unsafe uses |
| rustls-native-certs | rustls-platform-verifier: system certificates (Linux only) | 0.8.5 | same | Apache-2.0 OR ISC OR MIT | 2019-11-04 | 2026-10-13 | 713,358,682 | 931 | ctz, djc, github:rustls:publishers | no unsafe |
| rustls-pki-types | rustls: certificate types | 1.16.0 | same | MIT OR Apache-2.0 | 2023-08-31 | 2026-11-10 | 716,503,112 | 1,064 | djc, github:rustls:publishers | 2 unsafe uses |
| rustls-platform-verifier | ureq: check certificates with the system store | 0.7.1 | same | MIT OR Apache-2.0 | 2024-01-03 | 2026-09-24 | 243,808,611 | 362 | djc, complexspaces, github:rustls:publishers | 31 unsafe uses |
| rustls-webpki | rustls: certificate checks | 0.103.17 | same | ISC | 2023-01-09 | 2026-11-12 | 1,017,842,986 | 339 | ctz, djc, github:rustls:publishers | no unsafe |
| security-framework | rustls-platform-verifier: macOS trust checks (macOS only) | 3.7.0 | same | MIT OR Apache-2.0 | 2015-11-27 | 2026-02-20 | 466,617,271 | 220 | kornelski, djc | 405 unsafe uses |
| security-framework-sys | security-framework: macOS bindings (macOS only) | 2.17.0 | same | MIT OR Apache-2.0 | 2015-11-27 | 2026-02-20 | 387,974,458 | 63 | kornelski, djc | 4 unsafe uses |
| serde_core | serde_json, toml: data traits | 1.0.229 | same | MIT OR Apache-2.0 | 2025-09-13 | 2026-07-18 | 905,667,330 | 250 | dtolnay, github:serde-rs:publish | 2 unsafe uses |
| serde_json | Direct: JSON | 1.0.154 | same | MIT OR Apache-2.0 | 2015-08-07 | 2026-10-11 | 1,665,218,904 | 124,243 | dtolnay, github:serde-rs:publish | 14 unsafe uses |
| serde_spanned | toml: positions | 1.1.3 | same | MIT OR Apache-2.0 | 2023-01-20 | 2026-11-06 | 785,471,445 | 17 | epage, github:toml-rs:maintainers | forbids unsafe |
| subtle | rustls: constant-time compare | 2.6.1 | same | BSD-3-Clause | 2017-05-31 | 2024-06-24 | 909,719,920 | 2,689 | isislovecruft, github:dalek-cryptography:subtle-maintainers | 2 unsafe uses |
| toml | Direct: TOML | 1.2.1+spec-1.1.0 | 1.2.2+spec-1.1.0 | MIT OR Apache-2.0 | 2014-11-11 | 2026-11-21 | 1,176,806,279 | 22,556 | epage, github:toml-rs:maintainers | forbids unsafe |
| toml_datetime | toml: dates | 1.1.3+spec-1.1.0 | same | MIT OR Apache-2.0 | 2022-10-21 | 2026-11-06 | 1,081,446,382 | 31 | epage, github:toml-rs:maintainers | forbids unsafe |
| toml_parser | toml: parser | 1.1.5+spec-1.1.0 | 1.1.6+spec-1.1.0 | MIT OR Apache-2.0 | 2025-07-08 | 2026-11-21 | 456,490,951 | 34 | epage, github:toml-rs:maintainers | forbids unsafe |
| untrusted | ring: safe input reads | 0.9.0 | same | ISC | 2016-06-05 | 2021-07-13 | 1,005,490,271 | 84 | briansmith | no unsafe |
| ureq | Direct: HTTPS calls | 3.5.2 | same | MIT OR Apache-2.0 | 2018-06-22 | 2026-11-12 | 279,475,796 | 5,289 | algesten, jsha | forbids unsafe |
| ureq-proto | ureq: HTTP/1.1 protocol | 0.7.1 | same | MIT OR Apache-2.0 | 2024-11-06 | 2026-11-02 | 143,923,546 | 4 | algesten, jsha | forbids unsafe |
| utf8-zero | ureq: UTF-8 reads | 0.8.1 | same | MIT OR Apache-2.0 | 2026-02-28 | 2026-02-28 | 87,326,327 | 2 | algesten | 3 unsafe uses |
| webpki-roots | ureq: Mozilla root list, not used with the system store | 1.0.12 | same | CDLA-Permissive-2.0 | 2016-08-28 | 2026-11-10 | 963,755,504 | 1,747 | ctz, djc, github:rustls:publishers | no unsafe |
| winnow | toml_parser: parser kit | 1.0.5 | same | MIT | 2023-02-22 | 2026-11-05 | 1,219,215,788 | 474 | epage | 44 unsafe uses |
| zeroize | rustls-pki-types: wipe secrets from memory | 1.9.2 | same | Apache-2.0 OR MIT | 2018-10-03 | 2026-11-17 | 922,622,562 | 6,020 | tarcieri, github:rustcrypto:utils | 21 unsafe uses |
| zmij | serde_json: floats | 1.0.23 | same | MIT | 2025-12-18 | 2026-07-13 | 731,477,941 | 123 | dtolnay | 70 unsafe uses |
| equivalent | In Cargo.lock, not built | 1.0.3 | same | Apache-2.0 OR MIT | 2023-02-05 | 2026-10-13 | 1,101,031,575 | 46 | cuviper | no unsafe |
| hashbrown | In Cargo.lock, not built | 0.17.1 | same | MIT OR Apache-2.0 | 2018-10-29 | 2026-10-13 | 3,200,603,608 | 2,653 | rust-lang-owner | 469 unsafe uses |
| indexmap | In Cargo.lock, not built | 2.14.2 | same | Apache-2.0 OR MIT | 2018-01-30 | 2026-09-05 | 1,944,274,309 | 6,933 | bluss, cuviper | 12 unsafe uses |
| proc-macro2 | In Cargo.lock, not built | 1.0.107 | same | MIT OR Apache-2.0 | 2017-07-06 | 2026-07-19 | 2,010,133,635 | 17,063 | dtolnay | 6 unsafe uses |
| quote | In Cargo.lock, not built | 1.0.47 | same | MIT OR Apache-2.0 | 2016-09-03 | 2026-07-19 | 2,020,321,891 | 18,874 | dtolnay | no unsafe |
| serde | In Cargo.lock, not built | 1.0.229 | same | MIT OR Apache-2.0 | 2014-12-05 | 2026-07-18 | 1,757,899,460 | 143,078 | dtolnay, github:serde-rs:publish | 2 unsafe uses |
| serde_derive | In Cargo.lock, not built | 1.0.229 | same | MIT OR Apache-2.0 | 2016-08-29 | 2026-07-18 | 1,671,653,517 | 6,494 | dtolnay, github:serde-rs:publish | no unsafe |
| syn | In Cargo.lock, not built | 3.0.10 | same | MIT OR Apache-2.0 | 2016-09-07 | 2026-11-09 | 3,151,453,157 | 19,610 | dtolnay | 42 unsafe uses |
| toml_writer | In Cargo.lock, not built | 1.2.0+spec-1.1.0 | same | MIT OR Apache-2.0 | 2025-07-08 | 2026-11-04 | 310,821,038 | 16 | epage, github:toml-rs:maintainers | forbids unsafe |
| unicode-ident | In Cargo.lock, not built | 1.0.27 | same | (MIT OR Apache-2.0) AND Unicode-3.0 | 2021-10-02 | 2026-10-12 | 1,763,131,533 | 261 | dtolnay | 2 unsafe uses |

`deny.toml` allows Apache-2.0, BSD-3-Clause, CDLA-Permissive-2.0, ISC, MIT, Unicode-3.0, and Zlib, and each crate has one of them. memchr qualifies through MIT. ring, rustls-webpki, and untrusted need ISC, subtle needs BSD-3-Clause, and webpki-roots needs CDLA-Permissive-2.0. `cargo deny check advisories` finds no open RustSec advisory.

Watch:
- zmij is new: its first release is 2025-12-18. dtolnay, the owner of serde_json, maintains it.
- toml 1.2.2 and toml_parser 1.1.6 are out. Update with `cargo update -p toml`.
- memchr and hashbrown use much unsafe code for speed. Both are widely used, and hashbrown is the hash map of Rust std.
- ring has one owner, briansmith. It is the crypto of most Rust TLS. untrusted, by the same owner, has had no release since 2021-07-13, because it is small and complete.
- utf8-zero is new: its first release is 2026-02-28. The ureq maintainer owns it.
- getrandom 0.2 is an old line that ring still uses. 0.4 is the latest.
- security-framework, core-foundation, and libc use much unsafe code, because they call the operating system.

## Outside programs

The app runs these programs. It does not ship them. A missing program turns off only the part that needs it.

| Program | Who provides it | What the app does with it | Found by |
| --- | --- | --- | --- |
| git | git project, Xcode tools | Stack and project status, history, file lists | PATH |
| /usr/bin/security | macOS | Keychain: MCP secrets of whystack-ui, and the Claude Code login | Fixed path |
| plutil | macOS | Read the version of an app in /Applications | PATH |
| /bin/bash | macOS, Linux | Run an agent installer line, with pipefail | Fixed path |
| /usr/bin/osascript | macOS | Show the dialog that lets one more browser sign in | Fixed path |
| open | macOS | Open the page in the browser | PATH |
| xdg-open | Linux desktops | Open the page in the browser | PATH |
| claude | Anthropic | MCP list, add, and remove. Plugin list. Version | PATH and known install folders |
| codex | OpenAI | app-server for limits and resets. MCP list. Version | PATH and known install folders |
| agy, copilot, cursor-agent, gemini, opencode, muse | Each agent's vendor | Version, MCP list, and limits where the CLI has them | PATH and known install folders |
| brew | Homebrew | Agent versions and updates | PATH |
| npm | npm | Agent versions and updates | PATH |
| whystack | This repo | Mode, link, and check from the page | The app's own folder, then ~/.local/bin/whystack, then PATH |

## Other files and tools

| Item | Who provides it | Use | License or pin |
| --- | --- | --- | --- |
| Inter font, `web/fonts/inter-latin-wght.woff2` | Rasmus Andersson | Page text | SIL Open Font License, `web/fonts/Inter-LICENSE.txt` |
| Lucide icons 1.70.0, copied into `web/dom.js` and `web/auth.js` | Lucide Icons and Contributors | Page icons | ISC, some icons MIT from Feather. Notices in `web/dom.js`. No package, copied by hand. |
| bacon | crates.io, dev only | Dev server restarts on change | Not shipped |
| cargo-deny | Embark Studios, CI | License, ban, source, and advisory checks | Action pinned to a commit, v2.1.1 |
| actions/checkout, upload-artifact, download-artifact, upload-pages-artifact, deploy-pages | GitHub, CI | Build, release, and the hosted page | Pinned to a major version |
| musl-tools | Ubuntu, CI | Linux builds | apt |

The web page loads no outside script, style, or font. Its CSP is `default-src 'self'`.

## The metrics

Teams commonly check these before they let a library into a product.

- License: permissive, and allowed in `deny.toml`. A new license needs the owner's approval too.
- Age and last release: an old crate with recent releases is kept up. No release for two years is a warning.
- Downloads and dependents: wide use means many people find and report bugs.
- Owners: a known maintainer or a team account, not one unknown account.
- Advisories: no open RustSec advisory.
- Unsafe code: less `unsafe` means less risk of memory bugs.
- Crates it brings in: each one is more code to trust.
- Features: turn off default features that the app does not use.

## How to update the numbers

```bash
cd app/ui && cargo deny check advisories && cargo tree -e normal
```

```bash
for c in $(grep '^name = ' app/ui/Cargo.lock | cut -d '"' -f 2); do curl -s -A dependency-sheet "https://crates.io/api/v1/crates/$c" | jq -c '{name: .crate.name, downloads: .crate.downloads, updated: .crate.updated_at, max: .crate.max_stable_version}'; done
```

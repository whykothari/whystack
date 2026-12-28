# Dependencies

The whystack programs use Rust std, the crates below, and the outside programs below. Each new crate needs the owner's approval before it goes in `Cargo.toml`. Add its row here first, and ask. Update this sheet when you update `Cargo.lock`, or when the app starts to call a new program.

Data from crates.io, `cargo tree`, `cargo deny check advisories`, the RustSec advisory database, and the source in the cargo registry, on 2026-12-27.

## Crates

The owner approved serde_json and toml on 2026-11-21, ureq on 2026-11-23, and ruzstd on 2026-11-24. On 2026-12-02 the owner approved the `preserve_order` feature of serde_json, so whystack keeps the key order of each JSON file it writes, as jq did. It builds indexmap, hashbrown, equivalent, and foldhash. The other crates come with them. ureq has default features off, with `rustls-no-provider` and `platform-verifier` on, so the computer's own certificate store checks each server. Since 3.6.0 the `rustls` feature of ureq uses aws-lc-rs, which adds five crates and a second crypto library in C. whystack gives ureq the `ring` provider instead, so `rustls` is a direct crate with `ring`, `std`, and `tls12` on. ureq also turns on its `logging`. On 2026-12-27 the owner asked for both updates with the packages consolidated. ruzstd has default features off, with only `std` on, so it brings in no other crate. `tests/dependencies.sh` checks that each built crate has a row. The rest are in `Cargo.lock` but turned off by the features in use or the target.

The table lists each crate that a release builds for macOS or Linux, and some crates that are in Cargo.lock but not built. It leaves out the crates that Cargo.lock holds only for Windows, Android, and other targets that whystack does not ship, such as the windows-* crates, jni, schannel, walkdir, and thiserror.

| Crate | Role | Locked | Latest | License | First release | Last release | Downloads | Dependents | Owners | Unsafe code | Past advisories |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| base64 | ureq: Base64 for proxy logins | 0.23.1 | same | MIT OR Apache-2.0 | 2015-12-04 | 2026-08-04 | 2,383,906,640 | 25,295 | alicemaz, marshallpierce | 63 unsafe uses | 1, fixed |
| bitflags | security-framework: flag sets | 2.13.2 | same | MIT OR Apache-2.0 | 2015-01-15 | 2026-09-10 | 2,684,608,987 | 5,868 | KodrAus | 3 unsafe uses | none |
| bytes | http: byte buffers | 1.12.2 | same | MIT | 2015-01-30 | 2026-11-17 | 1,524,823,314 | 21,128 | carllerche, Darksonn, github:tokio-rs:core | 154 unsafe uses | 1, fixed |
| cfg-if | ring: platform switches | 1.0.5 | same | MIT OR Apache-2.0 | 2015-07-08 | 2026-09-16 | 2,100,274,722 | 2,834 | rust-lang-owner | no unsafe | none |
| core-foundation | rustls-platform-verifier: macOS system types (macOS only) | 0.10.1 | same | MIT OR Apache-2.0 | 2015-02-12 | 2025-05-26 | 666,086,774 | 656 | larsbergstrom, metajack, mbrubeck, pcwalton, github:servo:cargo-publish | 204 unsafe uses | none |
| core-foundation-sys | core-foundation: macOS bindings (macOS only) | 0.8.7 | same | MIT OR Apache-2.0 | 2015-10-17 | 2024-08-11 | 599,636,175 | 214 | larsbergstrom, github:servo:cargo-publish | 13 unsafe uses | none |
| equivalent | indexmap: key lookups | 1.0.3 | same | Apache-2.0 OR MIT | 2023-02-05 | 2026-10-13 | 1,318,575,306 | 52 | cuviper | no unsafe | none |
| foldhash | serde_json: keep key order, its hasher is not used with std | 0.2.0 | same | Zlib | 2024-08-12 | 2025-08-23 | 1,101,533,640 | 580 | orlp | 11 unsafe uses | none |
| getrandom | ring: random numbers from the system | 0.2.17 | 0.4.4 | MIT OR Apache-2.0 | 2019-01-19 | 2026-12-07 | 3,221,864,769 | 8,576 | dhardy, github:rust-random:maintainers | 58 unsafe uses | none |
| hashbrown | indexmap: hash table | 0.17.1 | 0.17.2 | MIT OR Apache-2.0 | 2018-10-29 | 2026-11-22 | 3,749,838,362 | 3,076 | rust-lang-owner | 469 unsafe uses | 1, fixed |
| http | ureq-proto: HTTP types | 1.5.0 | 1.6.0 | MIT OR Apache-2.0 | 2014-11-20 | 2026-12-01 | 1,494,941,068 | 10,619 | carllerche, seanmonstar | 65 unsafe uses | 2, fixed |
| httparse | ureq-proto: response parser | 1.10.1 | same | MIT OR Apache-2.0 | 2015-02-20 | 2025-03-03 | 1,081,309,847 | 772 | seanmonstar | 78 unsafe uses | none |
| indexmap | serde_json: keep key order | 2.14.2 | 2.15.0 | Apache-2.0 OR MIT | 2018-01-30 | 2026-12-12 | 2,235,874,003 | 7,692 | bluss, cuviper | 12 unsafe uses | none |
| itoa | serde_json: integers | 1.0.19 | same | MIT OR Apache-2.0 | 2016-06-25 | 2026-11-09 | 1,973,109,939 | 943 | dtolnay | 16 unsafe uses | none |
| libc | ring, getrandom: system calls | 0.2.191 | 0.2.192 | MIT OR Apache-2.0 | 2015-01-15 | 2026-12-20 | 2,331,643,942 | 22,600 | rust-lang-owner | 810 unsafe uses | none |
| log | ureq, rustls: log calls, no logger set | 0.4.35 | same | MIT OR Apache-2.0 | 2014-12-13 | 2026-10-30 | 1,823,228,659 | 34,536 | rust-lang-owner | 8 unsafe uses | none |
| memchr | serde_json: fast search | 2.8.3 | 2.8.4 | Unlicense OR MIT | 2015-06-11 | 2026-12-06 | 2,084,261,279 | 3,345 | BurntSushi | 333 unsafe uses | none |
| once_cell | rustls: one-time setup | 1.21.4 | same | MIT OR Apache-2.0 | 2018-08-02 | 2026-03-12 | 1,817,248,563 | 8,713 | matklad, vorner | 51 unsafe uses | 1, fixed |
| openssl-probe | rustls-native-certs: find the certificate files (Linux only) | 0.2.2 | same | MIT OR Apache-2.0 | 2016-11-06 | 2026-10-26 | 891,599,997 | 82 | alexcrichton, djc, github:rustls:publishers | 5 unsafe uses | none |
| percent-encoding | ureq: URL encoding | 2.3.2 | same | MIT OR Apache-2.0 | 2017-06-13 | 2025-08-21 | 1,320,878,454 | 4,034 | SimonSapin, github:servo:cargo-publish, github:servo:rust-url | 5 unsafe uses | none |
| ring | rustls: crypto | 0.17.14 | same | Apache-2.0 AND ISC | 2016-08-15 | 2025-03-11 | 1,082,872,061 | 2,751 | briansmith | 230 unsafe uses | 1, fixed |
| rustls | Direct: TLS for ureq, with `ring` as its crypto | 0.23.49 | same | Apache-2.0 OR ISC OR MIT | 2016-08-27 | 2026-12-11 | 1,324,914,925 | 8,174 | ctz, djc, github:rustls:publishers | 5 unsafe uses | 7, fixed |
| rustls-native-certs | rustls-platform-verifier: system certificates (Linux only) | 0.8.5 | same | Apache-2.0 OR ISC OR MIT | 2019-11-04 | 2026-10-13 | 822,457,626 | 1,188 | ctz, djc, github:rustls:publishers | no unsafe | none |
| rustls-pki-types | rustls: certificate types | 1.16.0 | same | MIT OR Apache-2.0 | 2023-08-31 | 2026-11-10 | 865,260,535 | 1,382 | djc, github:rustls:publishers | 2 unsafe uses | none |
| rustls-platform-verifier | ureq: check certificates with the system store | 0.7.1 | same | MIT OR Apache-2.0 | 2024-01-03 | 2026-09-24 | 316,655,129 | 520 | djc, complexspaces, github:rustls:publishers | 31 unsafe uses | none |
| rustls-webpki | rustls: certificate checks | 0.103.17 | same | ISC | 2023-01-09 | 2026-11-12 | 1,178,801,650 | 459 | ctz, djc, github:rustls:publishers | no unsafe | 6, fixed |
| ruzstd | Direct: decode the compressed Codex logs (.jsonl.zst) | 0.9.1 | same | MIT | 2019-11-04 | 2026-10-11 | 97,927,995 | 540 | KillingSpark | 39 unsafe uses, all in 2 buffer files | 2, fixed |
| security-framework | rustls-platform-verifier: macOS trust checks (macOS only) | 3.7.0 | same | MIT OR Apache-2.0 | 2015-11-27 | 2026-02-20 | 530,738,199 | 272 | kornelski, djc | 405 unsafe uses | 1, fixed |
| security-framework-sys | security-framework: macOS bindings (macOS only) | 2.17.0 | same | MIT OR Apache-2.0 | 2015-11-27 | 2026-02-20 | 443,145,421 | 75 | kornelski, djc | 4 unsafe uses | none |
| serde_core | serde_json, toml: data traits | 1.0.230 | same | MIT OR Apache-2.0 | 2025-09-13 | 2026-12-08 | 1,162,315,130 | 299 | dtolnay, github:serde-rs:publish | 2 unsafe uses | none |
| serde_json | Direct: JSON | 1.0.157 | same | MIT OR Apache-2.0 | 2015-08-07 | 2026-12-07 | 1,938,281,566 | 142,816 | dtolnay, github:serde-rs:publish | 14 unsafe uses | 3, fixed |
| serde_spanned | toml: positions | 1.1.3 | same | MIT OR Apache-2.0 | 2023-01-20 | 2026-11-06 | 941,813,141 | 17 | epage, github:toml-rs:maintainers | forbids unsafe | none |
| subtle | rustls: constant-time compare | 2.6.1 | same | BSD-3-Clause | 2017-05-31 | 2024-06-24 | 1,064,566,769 | 3,441 | isislovecruft, github:dalek-cryptography:subtle-maintainers | 2 unsafe uses | none |
| toml | Direct: TOML | 1.2.3+spec-1.1.0 | same | MIT OR Apache-2.0 | 2014-11-11 | 2026-11-25 | 1,363,589,509 | 25,239 | epage, github:toml-rs:maintainers | forbids unsafe | none |
| toml_datetime | toml: dates | 1.1.3+spec-1.1.0 | same | MIT OR Apache-2.0 | 2022-10-21 | 2026-11-06 | 1,293,064,170 | 34 | epage, github:toml-rs:maintainers | forbids unsafe | none |
| toml_parser | toml: parser | 1.1.7+spec-1.1.0 | same | MIT OR Apache-2.0 | 2025-07-08 | 2026-11-25 | 591,250,257 | 48 | epage, github:toml-rs:maintainers | forbids unsafe | none |
| untrusted | ring: safe input reads | 0.9.0 | same | ISC | 2016-06-05 | 2021-07-13 | 1,177,972,229 | 85 | briansmith | no unsafe | 1, fixed |
| ureq | Direct: HTTPS calls | 3.6.0 | 3.6.1 | MIT OR Apache-2.0 | 2018-06-22 | 2026-12-26 | 332,112,552 | 6,364 | algesten, jsha | forbids unsafe | none |
| ureq-proto | ureq: HTTP/1.1 protocol | 0.7.2 | 0.7.3 | MIT OR Apache-2.0 | 2024-11-06 | 2026-12-26 | 184,371,973 | 8 | algesten, jsha | forbids unsafe | none |
| utf8-zero | ureq: UTF-8 reads | 0.8.1 | same | MIT OR Apache-2.0 | 2026-02-28 | 2026-02-28 | 121,873,767 | 2 | algesten | 3 unsafe uses | none |
| winnow | toml_parser: parser kit | 1.0.5 | same | MIT | 2023-02-22 | 2026-11-05 | 1,446,531,624 | 521 | epage | 44 unsafe uses | none |
| zeroize | rustls-pki-types: wipe secrets from memory | 1.9.2 | same | Apache-2.0 OR MIT | 2018-10-03 | 2026-11-17 | 1,091,953,499 | 7,640 | tarcieri, github:rustcrypto:utils | 21 unsafe uses | none |
| zmij | serde_json: floats | 1.0.23 | same | MIT | 2025-12-18 | 2026-07-13 | 960,746,534 | 170 | dtolnay | 70 unsafe uses | none |
| proc-macro2 | In Cargo.lock, not built | 1.0.107 | 1.0.113 | MIT OR Apache-2.0 | 2017-07-06 | 2026-12-27 | 2,304,845,139 | 18,201 | dtolnay | 6 unsafe uses | none |
| quote | In Cargo.lock, not built | 1.0.47 | same | MIT OR Apache-2.0 | 2016-09-03 | 2026-07-19 | 2,317,943,974 | 19,904 | dtolnay | no unsafe | none |
| serde | In Cargo.lock, not built | 1.0.230 | same | MIT OR Apache-2.0 | 2014-12-05 | 2026-12-08 | 2,031,472,048 | 159,540 | dtolnay, github:serde-rs:publish | 2 unsafe uses | none |
| serde_derive | In Cargo.lock, not built | 1.0.230 | same | MIT OR Apache-2.0 | 2016-08-29 | 2026-12-08 | 1,937,959,820 | 6,501 | dtolnay, github:serde-rs:publish | no unsafe | none |
| syn | In Cargo.lock, not built | 3.0.10 | 3.0.11 | MIT OR Apache-2.0 | 2016-09-07 | 2026-12-27 | 3,721,735,622 | 20,860 | dtolnay | 42 unsafe uses | none |
| toml_writer | In Cargo.lock, not built | 1.2.0+spec-1.1.0 | same | MIT OR Apache-2.0 | 2025-07-08 | 2026-11-04 | 405,978,680 | 18 | epage, github:toml-rs:maintainers | forbids unsafe | none |
| unicode-ident | In Cargo.lock, not built | 1.0.27 | same | (MIT OR Apache-2.0) AND Unicode-3.0 | 2021-10-02 | 2026-10-12 | 2,056,051,817 | 321 | dtolnay | 2 unsafe uses | none |

`deny.toml` lists the licences that whystack accepts: Apache-2.0, BSD-3-Clause, CDLA-Permissive-2.0, ISC, MIT, Unicode-3.0, and Zlib. Each crate has one of them. No built crate uses CDLA-Permissive-2.0 or Unicode-3.0 today, and `cargo deny` warns about that. memchr qualifies through MIT. ring, rustls-webpki, and untrusted need ISC, and subtle needs BSD-3-Clause. `cargo deny check advisories` finds no open RustSec advisory.

Watch:
- zmij is new: its first release is 2025-12-18. dtolnay, the owner of serde_json, maintains it.
- rustls marks its `ring` provider as deprecated since 0.23.48, because `ring` has no post-quantum key exchange. It works the same today. When rustls drops it, whystack must move to aws-lc-rs, for ureq and for the vault.
- ureq 3.6.1 and ureq-proto 0.7.3 came out on 2026-12-26. Lock them when they are two weeks old.
- memchr and hashbrown use much unsafe code for speed. Both are widely used, and hashbrown is the hash map of Rust std.
- ring has one owner, briansmith. It is the crypto of most Rust TLS. untrusted, by the same owner, has had no release since 2021-07-13, because it is small and complete.
- ruzstd has one main maintainer. Its decoder is about 2 times slower than C zstd, but each compressed log decodes only once, in about 25 ms. RUSTSEC-2026-0344, a decompression bomb, is fixed in 0.9.1, and the app also stops at 512 MiB for each file. ruzstd reads the frame checksum but never compares it, so the `hash` feature stays off.
- utf8-zero is new: its first release is 2026-02-28. The ureq maintainer owns it.
- foldhash has one owner and no release since 2025-08-23. serde_json uses it only in builds without std, so the app compiles it but never runs it.
- getrandom 0.2 is an old line that ring still uses. 0.4 is the latest.
- security-framework, core-foundation, and libc use much unsafe code, because they call the operating system.

## The store and the vault

The owner approved `rusqlite` with `bundled`, `ring` as a direct crate, and `secret-tool` on 2026-12-02. The lock holds `cc` 1.11.2, `find-msvc-tools` 0.1.15, and `smallvec` 1.16.5. Data from crates.io, `cargo tree`, `cargo deny check advisories licenses`, the RustSec advisory database, and the source in the cargo registry, on 2026-12-27.

The owner chose the `bundled` feature on macOS and Linux on 2026-12-01, so every build carries one SQLite that `cargo deny` checks. `rusqlite` with `bundled` brings 9 new crates into the app on both (bitflags is in already), and `cc` compiles SQLite from C source. `cargo deny check advisories` finds no open advisory, and `cargo deny check licenses` passes with today's `deny.toml`. The vault adds no crate: `ring` is in the build already, through `rustls`.

| Crate | Role | Latest | License | First release | Last release | Downloads | Dependents | Owners | Unsafe code | Past advisories |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rusqlite | Direct: the store `whystack.db` | 0.44.0 | MIT | 2014-11-21 | 2026-12-10 | 208,720,116 | 7,375 | thomcc, gwenn | 544 unsafe uses, as it wraps the C API | 2, fixed |
| libsqlite3-sys | rusqlite: SQLite bindings, and the bundled SQLite 3.55.0 | 0.41.0 | MIT | 2015-02-24 | 2026-12-10 | 408,637,654 | 317 | thomcc, gwenn | 5 unsafe uses | 2, fixed |
| fallible-iterator | rusqlite: row iterators | 0.3.0 | MIT OR Apache-2.0 | 2016-05-06 | 2023-05-22 | 434,829,928 | 180 | sfackler, dpc | no unsafe | none |
| fallible-streaming-iterator | rusqlite: row iterators | 0.1.9 | MIT OR Apache-2.0 | 2016-12-17 | 2018-05-02 | 226,544,498 | 54 | sfackler | no unsafe | none |
| smallvec | rusqlite: small statement buffers | 2.0.0 | MIT OR Apache-2.0 | 2015-04-06 | 2026-12-25 | 1,747,214,063 | 5,222 | SimonSapin, Ms2ger, alejandro-vaz, github:servo:cargo-publish | 83 unsafe uses | 5, fixed |
| pkg-config | libsqlite3-sys, build only: system SQLite lookup, not used with `bundled` | 0.3.34 | MIT OR Apache-2.0 | 2014-11-11 | 2026-08-14 | 1,144,154,034 | 1,335 | rust-lang-owner | no unsafe | none |
| vcpkg | libsqlite3-sys, build only: Windows lookup, not used | 0.2.15 | MIT OR Apache-2.0 | 2017-04-20 | 2021-06-19 | 714,150,606 | 141 | kornelski, pkgw, mcgoo, waych, github:rust-bus:maintainers | no unsafe | none |
| cc | libsqlite3-sys, build only: compile SQLite | 1.16.0 | MIT OR Apache-2.0 | 2014-12-16 | 2026-12-25 | 1,810,836,106 | 4,919 | rust-lang-owner | 36 unsafe uses | none |
| find-msvc-tools | cc, build only: Windows compiler lookup, not used | 0.1.18 | MIT OR Apache-2.0 | 2025-08-29 | 2026-12-11 | 947,418,816 | 38 | rust-lang-owner | 66 unsafe uses | none |
| shlex | cc, build only: split compiler flags | 2.0.1 | MIT OR Apache-2.0 | 2015-06-22 | 2026-05-17 | 1,374,238,203 | 941 | comex, fenhl | 7 unsafe uses | 1, fixed |
| ring | Direct: the vault's AES-256-GCM, random key, and nonces. In the build already for rustls | 0.17.14 | Apache-2.0 AND ISC | 2016-08-15 | 2025-03-11 | 1,082,872,061 | 2,751 | briansmith | 230 unsafe uses | 1, fixed |

Watch:
- Why `bundled` on macOS too: an older macOS can ship an SQLite without the fix for CVE-2026-119375 (RUSTSEC-2026-0459, a stale-memory read when a database opens with a `-wal` file that someone else wrote), and `cargo deny` cannot see a system library. The cost is a larger binary.
- Pin `libsqlite3-sys` at 0.39.0 or later, because 0.38.2 and older bundle an affected SQLite. It needs Rust 1.88.
- Lock a release that is at least two weeks old.
- The Linux release builds for musl. `bundled` compiles SQLite with `musl-gcc`, which `musl-tools` in CI gives.
- `ring` has one owner, briansmith. RUSTSEC-2025-0007, which called it unmaintained, was withdrawn two days later.

## Outside programs

The app runs these programs. It does not ship them. A missing program turns off only the part that needs it.

| Program | Who provides it | What the app does with it | Found by |
| --- | --- | --- | --- |
| git | git project, Xcode tools | Stack and project status, history, file lists, and a shallow clone of a GitHub repo when you add a skill from it | PATH |
| /usr/bin/security | macOS | Keychain: the one vault key, and the move of old MCP secret items | Fixed path |
| plutil | macOS | Read the version and the bundle id of an app in /Applications | PATH |
| /bin/ps | macOS, Linux | Read the start time of the first process of an update that whystack-ui started before a restart | Fixed path |
| /bin/kill | macOS, Linux | Stop the process group of a program that runs past its time limit, and check with `-0` that the group of an update job is still alive | Fixed path |
| /bin/bash | macOS, Linux | Run the downloaded whystack install script for a self-update, as a file, with no `-c` string | Fixed path |
| /usr/bin/osascript | macOS | Show the dialog that lets one more browser sign in, and the folder dialog that adds a workspace | Fixed path |
| /usr/bin/sw_vers | macOS | Read the macOS version for the Devices page | Fixed path |
| /usr/sbin/sysctl | macOS | Read the chip, the number of cores, and the memory for the Devices page | Fixed path |
| /usr/sbin/scutil | macOS | Read the computer name for the Devices page | Fixed path |
| /bin/df | macOS | Read the size and the free space of the disk for the Devices page | Fixed path |
| open | macOS | Open the page in the browser | PATH |
| xdg-open | Linux desktops | Open the page in the browser | PATH |
| claude | Anthropic | MCP list, add, and remove. MCP sign-in, in your terminal. Plugin list, and plugin on and off. Plan limits. Version | PATH and known install folders |
| codex | OpenAI | app-server for limits and resets. MCP list. Version | PATH and known install folders |
| agy, copilot, cursor-agent, gemini, grok, opencode, pi, muse | Each agent's vendor | Version, MCP list, and limits where the CLI has them | PATH and known install folders |
| brew | Homebrew | Agent installs, versions, and updates | PATH |
| npm | npm | Agent installs, versions, and updates. Its global folder shows which ACP registry agents are here | PATH |
| uv | Astral, MIT OR Apache-2.0 | Install an ACP registry agent that ships as a Python package | PATH and known install folders |
| whystack | This repo | Mode, link, and check from the page | The app's own folder, then ~/.local/bin/whystack, then PATH |
| secret-tool | GNOME libsecret, LGPL-2.1-or-later. The package is `libsecret-tools` on Debian and Ubuntu, and `libsecret` on Fedora and Arch | Linux only: keep the vault key in Secret Service (GNOME Keyring or KWallet). `store` reads the key on stdin, and `lookup` prints it to stdout. No CVE is filed against libsecret or secret-tool. CVE-2018-19358, which is disputed, says that any program of the user can read an unlocked GNOME Keyring over D-Bus | PATH. With no secret-tool or no unlocked Secret Service, the vault stays off |

## Other files and tools

| Item | Who provides it | Use | License or pin |
| --- | --- | --- | --- |
| Inter font, `web/fonts/inter-latin-wght.woff2` | Rasmus Andersson | Page text | SIL Open Font License, `web/fonts/Inter-LICENSE.txt` |
| Lucide icons 1.70.0, copied into `web/dom.js` and `web/auth.js` | Lucide Icons and Contributors | Page icons | ISC, some icons MIT from Feather. Notices in `web/dom.js`. No package, copied by hand. |
| Ace editor 1.45.2, `web/vendor/ace/` | Ajax.org B.V. and contributors, npm package ace-builds | Code editor of the file editors: ace.js, ace.css, and the TOML, JSON, YAML, Markdown, shell, Python, and JavaScript modes, loaded when an editor opens | BSD-3-Clause, `web/vendor/ace/LICENSE`. Released 2026-10-21, no dependencies, no known advisories on 2026-12-16. Copied by hand from the npm tarball, sha512 checked. The owner approved it on 2026-12-16. |
| bacon | crates.io, dev only | Dev server restarts on change | Not shipped |
| cargo-deny | Embark Studios, CI | License, ban, source, and advisory checks | Action pinned to a commit, v2.1.1 |
| actions/checkout, upload-artifact, download-artifact, upload-pages-artifact, deploy-pages | GitHub, CI | Build, release, and the hosted page | Pinned to a commit |
| musl-tools | Ubuntu, CI | Linux builds | apt |

The web page loads no outside script, style, or font. Its CSP is `default-src 'self'`.

## The metrics

Teams commonly check these before they let a library into a product.

- License: permissive, and allowed in `deny.toml`. A new license needs the owner's approval too.
- Age and last release: an old crate with recent releases is kept up. No release for two years is a warning.
- Downloads and dependents: wide use means many people find and report bugs.
- Owners: a known maintainer or a team account, not one unknown account.
- Advisories: no open RustSec advisory. Past advisories show where a crate had flaws, and how fast its team fixed them.
- Unsafe code: less `unsafe` means less risk of memory bugs.
- Crates it brings in: each one is more code to trust.
- Need: a crate must do a job that Rust std cannot do in a small amount of code.
- Features: turn off default features that the app does not use.

## How to update the numbers

```bash
cargo deny check advisories && cargo tree -e normal
```

```bash
for c in $(grep '^name = ' Cargo.lock | cut -d '"' -f 2); do ls ~/.cargo/advisory-dbs/*/crates/$c 2>/dev/null | sed "s/^/$c /"; done
```

```bash
for c in $(grep '^name = ' Cargo.lock | cut -d '"' -f 2); do curl -s -A dependency-sheet "https://crates.io/api/v1/crates/$c" | jq -c '{name: .crate.name, downloads: .crate.downloads, updated: .crate.updated_at, max: .crate.max_stable_version}'; done
```

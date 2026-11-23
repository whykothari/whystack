# Dependencies

whystack-ui uses Rust std, the crates below, and the outside programs below. Each new crate needs the owner's approval before it goes in `Cargo.toml`. Add its row here first, and ask. Update this sheet when you update `Cargo.lock`, or when the app starts to call a new program.

Data from crates.io, `cargo tree`, `cargo deny check advisories`, and the source in the cargo registry, on 2026-11-21.

## Crates

The owner approved serde_json and toml on 2026-11-21. The other crates come with them. 10 crates are built (`cargo tree -e normal`). The rest are in `Cargo.lock` but turned off by the features in use.

| Crate | Role | Locked | Latest | License | First release | Last release | Downloads | Dependents | Owners | Unsafe code |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| itoa | serde_json: integers | 1.0.19 | same | MIT OR Apache-2.0 | 2016-06-25 | 2026-11-09 | 1,698,306,982 | 837 | dtolnay | 16 unsafe uses |
| memchr | serde_json: fast search | 2.8.3 | same | Unlicense OR MIT | 2015-06-11 | 2026-07-08 | 1,795,928,589 | 2,623 | BurntSushi | 333 unsafe uses |
| serde_core | serde_json, toml: data traits | 1.0.229 | same | MIT OR Apache-2.0 | 2025-09-13 | 2026-07-18 | 905,667,330 | 250 | dtolnay, github:serde-rs:publish | 2 unsafe uses |
| serde_json | Direct: JSON | 1.0.154 | same | MIT OR Apache-2.0 | 2015-08-07 | 2026-10-11 | 1,665,218,904 | 124,243 | dtolnay, github:serde-rs:publish | 14 unsafe uses |
| serde_spanned | toml: positions | 1.1.3 | same | MIT OR Apache-2.0 | 2023-01-20 | 2026-11-06 | 785,471,445 | 17 | epage, github:toml-rs:maintainers | forbids unsafe |
| toml | Direct: TOML | 1.2.1+spec-1.1.0 | 1.2.2+spec-1.1.0 | MIT OR Apache-2.0 | 2014-11-11 | 2026-11-21 | 1,176,806,279 | 22,556 | epage, github:toml-rs:maintainers | forbids unsafe |
| toml_datetime | toml: dates | 1.1.3+spec-1.1.0 | same | MIT OR Apache-2.0 | 2022-10-21 | 2026-11-06 | 1,081,446,382 | 31 | epage, github:toml-rs:maintainers | forbids unsafe |
| toml_parser | toml: parser | 1.1.5+spec-1.1.0 | 1.1.6+spec-1.1.0 | MIT OR Apache-2.0 | 2025-07-08 | 2026-11-21 | 456,490,951 | 34 | epage, github:toml-rs:maintainers | forbids unsafe |
| winnow | toml_parser: parser kit | 1.0.5 | same | MIT | 2023-02-22 | 2026-11-05 | 1,219,215,788 | 474 | epage | 44 unsafe uses |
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

`deny.toml` allows Apache-2.0, MIT, Unicode-3.0, and Zlib, and each crate has one of them. memchr qualifies through MIT. `cargo deny check advisories` finds no open RustSec advisory.

Watch:
- zmij is new: its first release is 2025-12-18. dtolnay, the owner of serde_json, maintains it.
- toml 1.2.2 and toml_parser 1.1.6 are out. Update with `cargo update -p toml`.
- memchr and hashbrown use much unsafe code for speed. Both are widely used, and hashbrown is the hash map of Rust std.

## Outside programs

The app runs these programs. It does not ship them. A missing program turns off only the part that needs it.

| Program | Who provides it | What the app does with it | Found by |
| --- | --- | --- | --- |
| git | git project, Xcode tools | Stack and project status, history, file lists | PATH |
| curl | macOS, Linux | Download the LiteLLM price list and the ACP registry. Call api.anthropic.com for Claude resets | PATH |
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

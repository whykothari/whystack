# Crates

whystack-ui uses Rust std and only the crates in this sheet. Each crate needs the owner's approval before it goes in `Cargo.toml`. Add its row here first, with the metrics below, and update the rows when you update `Cargo.lock`.

## Approved crates

| Metric | serde_json | toml |
| --- | --- | --- |
| Use in whystack-ui | Read and write JSON: agent configs, the API, state files | Read and write TOML: stack, role, and Codex configs |
| Approved | 2026-11-21 | 2026-11-21 |
| Version in use | 1.0.154 (latest stable) | 1.2.1 (latest stable: 1.2.2) |
| License | MIT OR Apache-2.0 | MIT OR Apache-2.0 |
| First release | 2015-08-07 | 2014-11-11 |
| Last release | 2026-10-11 | 2026-11-21 |
| Total downloads | 1,665,218,904 | 1,176,806,279 |
| Downloads, last 90 days | 455,225,084 | 333,667,438 |
| Crates that depend on it | 124,243 | 22,556 |
| Owners on crates.io | dtolnay, team serde-rs:publish | epage, team toml-rs:maintainers |
| Source | https://github.com/serde-rs/json | https://github.com/toml-rs/toml |
| Security advisories (RustSec) | None open | None open |
| Unsafe code | Uses some `unsafe` | `#![forbid(unsafe_code)]` in toml and toml_parser |
| Crates it brings in | itoa, memchr, serde_core, zmij | serde_core, serde_spanned, toml_datetime, toml_parser, winnow |
| Features | Default | `std`, `parse`, `serde` only. No default features |

Data from crates.io and `cargo deny check advisories` on 2026-11-21. The whole runtime tree is 11 crates (`cargo tree -e normal`).

## The metrics

These are the checks that teams commonly use before they let a library into a product.

- License: it must be permissive (MIT, Apache-2.0, BSD, ISC, Unicode-3.0), and `deny.toml` must allow it.
- Age and last release: an old crate with recent releases is kept up. No release for two years is a warning.
- Downloads and dependents: wide use means many people find and report bugs.
- Owners: a known maintainer or a team account, not one unknown account.
- Advisories: no open RustSec advisory. `cargo deny check advisories` must pass.
- Unsafe code: less `unsafe` means less risk of memory bugs.
- Crates it brings in: each one is more code to trust. Fewer is better.
- Features: turn off default features that whystack-ui does not use.

## How to update the numbers

```bash
for c in serde_json toml; do curl -s -A crate-sheet "https://crates.io/api/v1/crates/$c" | jq '{downloads: .crate.downloads, recent: .crate.recent_downloads, updated: .crate.updated_at, max: .crate.max_stable_version}'; done
```

```bash
cd app/ui && cargo deny check advisories && cargo tree -e normal
```

#!/bin/bash
set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
failed=""
step() {
	printf '\n== %s\n' "$*"
	"$@" || failed="$failed
  $*"
}
step cargo fmt --all --check
step bash tests/comments.sh
step bash tests/bash32.sh
step bash tests/lines.sh
step bash tests/arch.sh
step bash tests/public.sh
step bash tests/docs.sh
step bash tests/dependencies.sh
step cargo test --workspace --locked
step bash tests/cli.sh
if command -v cargo-deny >/dev/null; then step cargo deny check; else failed="$failed
  cargo deny check: install cargo-deny"; fi
if [ -n "$failed" ]; then
	printf '\nall: these checks failed:%s\n' "$failed"
	exit 1
fi
printf '\nall: every check passed\n'

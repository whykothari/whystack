#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
fail=0
found() {
	echo "public: $1" >&2
	sed 's/^/public:   /' "$TMPDIR/public.hits" >&2
	fail=1
}
text() { git grep -nIE "$@" -- . ':!Cargo.lock' ':!*.pdf' ':!*.png' ':!*.woff2' >"$TMPDIR/public.hits"; }
me="$(id -un)"
if text "/(Users|home)/$me([/\"' ]|$)"; then found "a path names the home folder of this Mac. Use a made-up path, such as /Users/me."; fi
mail="$(git config user.email || true)"
if [ -n "$mail" ] && git grep -nIF "$mail" -- . >"$TMPDIR/public.hits"; then found "a file names the git email of this Mac."; fi
if text '[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[a-z]{2,}' && grep -vE '@(([a-z0-9-]+\.)*example(\.com)?|github\.com|users\.noreply\.github\.com)\b|@[0-9]x\.png' "$TMPDIR/public.hits" >"$TMPDIR/public.mail" && [ -s "$TMPDIR/public.mail" ]; then
	mv "$TMPDIR/public.mail" "$TMPDIR/public.hits"
	found "a file names an email address. Use an address at example.com."
fi
if text 'ghp_[A-Za-z0-9]{20}|github_pat_[A-Za-z0-9_]{20}|sk-[A-Za-z0-9_-]{20}|sk-ant-[A-Za-z0-9_-]{20}|AKIA[0-9A-Z]{16}|xox[abposr]-[A-Za-z0-9-]{10}|-----BEGIN [A-Z ]*PRIVATE KEY'; then found "a file holds what looks like a secret. Keep secrets in the macOS Keychain."; fi
if text 'whykothari/[A-Za-z0-9._-]+' && grep -vE 'whykothari/whystack(-default)?([^A-Za-z0-9_-]|$)' "$TMPDIR/public.hits" >"$TMPDIR/public.repo" && [ -s "$TMPDIR/public.repo" ]; then
	mv "$TMPDIR/public.repo" "$TMPDIR/public.hits"
	found "a file names a repo other than whystack and whystack-default."
fi
[ "$fail" = 0 ] && echo "public: no home path, git email, other address, secret, or other repo in the tracked files"
exit "$fail"

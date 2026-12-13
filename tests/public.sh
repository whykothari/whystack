#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/public.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
fail=0
found() {
	echo "public: $1" >&2
	cut -d: -f1,2 "$tmp/hits" | sed 's/^/public:   /' >&2
	fail=1
}
scan() {
	local code=0
	git grep "$@" || code=$?
	[ "$code" -le 1 ] || { echo "public: git grep $* failed with $code" >&2; exit 2; }
}
both() {
	scan "$@" >"$tmp/work"
	scan --cached "$@" >"$tmp/index"
	sort -u "$tmp/work" "$tmp/index" >"$tmp/hits"
	[ -s "$tmp/hits" ]
}
text() { both -noIE "$@" -- . ':!Cargo.lock' ':!*.pdf' ':!*.png' ':!*.woff2'; }
keep() { grep -vE "$1" "$tmp/hits" >"$tmp/left" && mv "$tmp/left" "$tmp/hits"; }
me="$(id -un)"
if text "/(Users|home)/$me([/\"' ]|$)"; then found "a path names the home folder of this Mac. Use a made-up path, such as /Users/me."; fi
mail="$(git config user.email || true)"
if [ -n "$mail" ] && both -nIF "$mail" -- .; then found "a file names the git email of this Mac."; fi
if text '[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[a-z]{2,}' && keep '@(([a-z0-9-]+\.)*example(\.com)?|github\.com|users\.noreply\.github\.com)$|@[0-9]x\.png$'; then
	found "a file names an email address. Use an address at example.com."
fi
if text 'ghp_[A-Za-z0-9]{20}|github_pat_[A-Za-z0-9_]{20}|sk-[A-Za-z0-9_-]{20}|sk-ant-[A-Za-z0-9_-]{20}|AKIA[0-9A-Z]{16}|xox[abposr]-[A-Za-z0-9-]{10}|-----BEGIN [A-Z ]*PRIVATE KEY'; then found "a file holds what looks like a secret. Keep secrets in the macOS Keychain."; fi
if text 'whykothari/[A-Za-z0-9._-]+' && keep ':whykothari/whystack(-default)?(\.git)?\.?$'; then
	found "a file names a repo other than whystack and whystack-default."
fi
[ "$fail" = 0 ] && echo "public: no home path, git email, other address, secret, or other repo in the tracked files"
exit "$fail"

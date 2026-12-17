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
base="$(git rev-parse -q --verify origin/main || true)"
if [ -z "$base" ]; then
	echo "public: origin/main is missing, so the commits that a push sends cannot be scanned. Run git fetch origin main." >&2
	exit 2
fi
git log -p -m --no-color --format= "$base..HEAD" -- . ':!*.pdf' ':!*.png' ':!*.woff2' >"$tmp/patch" || { echo "public: git log $base..HEAD failed" >&2; exit 2; }
git log --no-color --format=%B "$base..HEAD" >"$tmp/messages" || { echo "public: git log $base..HEAD failed" >&2; exit 2; }
awk '/^diff --git / { head = 1; next } /^@@/ { head = 0; next } !head && /^\+/' "$tmp/patch" | cat - "$tmp/messages" >"$tmp/outgoing"
both() {
	local flags="$1"
	shift
	scan "$flags" "$@" -- . ':!*.pdf' ':!*.png' ':!*.woff2' >"$tmp/work"
	scan --cached "$flags" "$@" -- . ':!*.pdf' ':!*.png' ':!*.woff2' >"$tmp/index"
	local code=0
	grep -n"${flags#-n}" "$@" "$tmp/outgoing" >"$tmp/found" || code=$?
	[ "$code" -le 1 ] || { echo "public: grep $* on the commits not on origin/main failed with $code" >&2; exit 2; }
	sed 's/^/commits not on origin\/main:/' "$tmp/found" >"$tmp/log"
	sort -u "$tmp/work" "$tmp/index" "$tmp/log" >"$tmp/hits"
	[ -s "$tmp/hits" ]
}
keep() { grep -v"$1" "$2" "$tmp/hits" >"$tmp/left" && mv "$tmp/left" "$tmp/hits"; }
me="$(id -un)"
if both -noIE "/(Users|home)/$me([/\"' ]|$)"; then found "a path names the home folder of this Mac. Use a made-up path, such as /Users/me."; fi
mail="$(git config user.email || true)"
if [ -n "$mail" ] && both -noIiF "$mail"; then found "a file names the git email of this Mac."; fi
if both -noIiE '[a-z0-9._%+-]+@[a-z0-9-]+(\.[a-z0-9-]+)*\.[a-z]{2,}' && keep iE '@(([a-z0-9-]+\.)*example(\.com)?|github\.com|users\.noreply\.github\.com)$|@[0-9]x\.png$'; then
	found "a file names an email address. Use an address at example.com."
fi
if both -noIE 'ghp_[A-Za-z0-9]{20}|github_pat_[A-Za-z0-9_]{20}|sk-[A-Za-z0-9_-]{20}|sk-ant-[A-Za-z0-9_-]{20}|AKIA[0-9A-Z]{16}|xox[abposr]-[A-Za-z0-9-]{10}|-----BEGIN [A-Z ]*PRIVATE KEY'; then found "a file holds what looks like a secret. Keep secrets in the macOS Keychain."; fi
if both -noIiE 'whykothari/[a-z0-9._-]+' && keep iE ':whykothari/whystack(-default)?(\.git)?\.?$'; then
	found "a file names a repo other than whystack and whystack-default."
fi
[ "$fail" = 0 ] && echo "public: no home path, git email, other address, secret, or other repo in the tracked files or the commits not on origin/main"
exit "$fail"

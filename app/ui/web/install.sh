#!/bin/bash
set -euo pipefail

RELEASES="https://github.com/whykothari/whystack/releases/latest/download"
BIN="$HOME/.local/bin"
SHARE="$HOME/.local/share/whystack"

say() { printf 'whystack: %s\n' "$*"; }

stack=""
while [ $# -gt 0 ]; do
	case "$1" in
		--stack) stack="${2:-}"; shift 2 ;;
		*) say "unknown option $1"; exit 2 ;;
	esac
done
case "$stack" in
	"" | https://* | ssh://* | git@*) ;;
	*) say "--stack needs a git URL that starts with https://, ssh://, or git@"; exit 2 ;;
esac

case "$(uname -s)" in
	Darwin) os=apple-darwin git_help="xcode-select --install" ;;
	Linux) os=unknown-linux-musl git_help="your package manager" ;;
	*) say "whystack-ui runs on macOS and Linux only"; exit 1 ;;
esac
command -v git >/dev/null || { say "install git first, with $git_help"; exit 1; }
case "$(uname -m)" in
	arm64 | aarch64) target="aarch64-$os" ;;
	x86_64) target="x86_64-$os" ;;
	*) say "no build for $(uname -m)"; exit 1 ;;
esac
if command -v shasum >/dev/null; then sum="shasum -a 256"; else sum=sha256sum; fi

work="$(mktemp -d "${TMPDIR:-/tmp}/whystack.XXXXXX")"
trap 'rm -rf "$work"' EXIT
curl -fsSL -o "$work/checksums.txt" "$RELEASES/checksums.txt" ||
	{ say "cannot download the release from $RELEASES. While the repo is private, install from a clone: clone it with your GitHub access, then run app/bin/whystack ui"; exit 1; }
fetch() {
	curl -fsSL -o "$work/$1" "$RELEASES/$1"
	(cd "$work" && grep " $1\$" checksums.txt | $sum -c - >/dev/null) || { say "$1 does not match its checksum"; exit 1; }
	tar -xzf "$work/$1" -C "$work"
}

fetch "whystack-ui-$target.tar.gz"
mkdir -p "$BIN"
mv "$work/whystack-ui" "$BIN/whystack-ui"
mv "$work/whystack-cli" "$BIN/whystack-cli"
chmod +x "$BIN/whystack-ui" "$BIN/whystack-cli"
say "installed $BIN/whystack-ui and $BIN/whystack-cli"

fetch whystack-cli.tar.gz
mkdir -p "$(dirname "$SHARE")"
rm -rf "$SHARE.new"
mv "$work/whystack" "$SHARE.new"
rm -rf "$SHARE"
mv "$SHARE.new" "$SHARE"
chmod +x "$SHARE/bin/whystack"
ln -sf "$SHARE/bin/whystack" "$BIN/whystack"
say "installed $BIN/whystack"
missing=""
for tool in jq python3 chezmoi; do command -v "$tool" >/dev/null || missing="$missing $tool"; done
[ -z "$missing" ] || say "the whystack command also needs:$missing. Install them with your package manager."
! command -v python3 >/dev/null || python3 -c 'import tomllib' 2>/dev/null ||
	say "the whystack command needs python3 3.11 or later. Install it with your package manager."

home="${WHYSTACK_HOME:-$HOME/.whystack}"
if [ -n "$stack" ] && [ -d "$home/stack/roles" ]; then
	say "$home has a stack already, so the stack is not cloned"
elif [ -n "$stack" ]; then
	"$BIN/whystack" init --from "$stack"
fi
case ":$PATH:" in
	*":$BIN:"*) say "run: whystack ui" ;;
	*) say "add $BIN to your PATH, then run: whystack ui" ;;
esac

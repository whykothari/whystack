#!/bin/bash
# Installs whystack-ui and the whystack command on macOS or Linux:
#   curl -fsSL https://toolkit.whykothari.com/whystack/install.sh | bash
# With a stack of your own, it also clones it and saves its folder for both commands:
#   curl -fsSL https://toolkit.whykothari.com/whystack/install.sh | bash -s -- --stack https://github.com/you/stack.git [--dir ~/stack]
# With no --stack, whystack-ui asks on first run: the whystack stack, your own stack, or a new one.
# Written for the bash 3.2 that macOS ships.
set -euo pipefail

RELEASES="https://github.com/whykothari/whystack/releases/latest/download"
BIN="$HOME/.local/bin"
SHARE="$HOME/.local/share/whystack"
CONFIG="$HOME/.config/whystack/repo"

say() { printf 'whystack: %s\n' "$*"; }

stack="" dir="$HOME/stack"
while [ $# -gt 0 ]; do
	case "$1" in
		--stack) stack="${2:-}"; shift 2 ;;
		--dir) dir="${2:-}"; shift 2 ;;
		*) say "unknown option $1"; exit 2 ;;
	esac
done
case "$stack" in
	"" | https://* | ssh://* | git@*) ;;
	*) say "--stack needs a git URL that starts with https://, ssh://, or git@"; exit 2 ;;
esac

case "$(uname -s)" in
	Darwin) os=apple-darwin git_help="xcode-select --install" ;;
	# The Linux builds use musl, so they need no special glibc version.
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
curl -fsSL -o "$work/checksums.txt" "$RELEASES/checksums.txt"
fetch() { # fetch <file>: download one release file and check it
	curl -fsSL -o "$work/$1" "$RELEASES/$1"
	# The checksum file comes from the same release, so this finds a broken download, not a changed release.
	(cd "$work" && grep " $1\$" checksums.txt | $sum -c - >/dev/null) || { say "$1 does not match its checksum"; exit 1; }
	tar -xzf "$work/$1" -C "$work"
}

fetch "whystack-ui-$target.tar.gz"
mkdir -p "$BIN"
mv "$work/whystack-ui" "$BIN/whystack-ui"
chmod +x "$BIN/whystack-ui"
say "installed $BIN/whystack-ui"

# The whystack command goes to ~/.local/share/whystack, with the skeleton that whystack init copies
# and default/, the default stack that onboarding offers.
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

if [ -n "$stack" ]; then
	dir="${dir/#\~/$HOME}"
	if [ -e "$dir" ]; then
		say "$dir exists already, so the stack is not cloned"
	else
		GIT_TERMINAL_PROMPT=0 git clone --quiet -- "$stack" "$dir"
		say "cloned $stack into $dir"
	fi
	if [ -f "$CONFIG" ]; then
		say "$CONFIG points to $(head -n 1 "$CONFIG"); put $dir in it to use the new stack"
	else
		mkdir -p "$(dirname "$CONFIG")"
		printf '%s\n' "$dir" >"$CONFIG"
		say "saved $dir in $CONFIG"
	fi
fi
case ":$PATH:" in
	*":$BIN:"*) say "run: whystack ui" ;;
	*) say "add $BIN to your PATH, then run: whystack ui" ;;
esac

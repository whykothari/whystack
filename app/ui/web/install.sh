#!/bin/bash
# Installs whystack-ui on macOS or Linux: curl -fsSL https://toolkit.whykothari.com/whystack/install.sh | bash
# It adds the command only. whystack-ui asks for a folder on first run and clones the whystack repo there.
# Written for the bash 3.2 that macOS ships.
set -euo pipefail

RELEASES="https://github.com/whykothari/whystack/releases/latest/download"
BIN="$HOME/.local/bin"

say() { printf 'whystack: %s\n' "$*"; }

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

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
file="whystack-ui-$target.tar.gz"
curl -fsSL -o "$work/$file" "$RELEASES/$file"
curl -fsSL -o "$work/checksums.txt" "$RELEASES/checksums.txt"
# The checksum file comes from the same release, so this finds a broken download, not a changed release.
(cd "$work" && grep " $file\$" checksums.txt | $sum -c - >/dev/null) || { say "the download does not match its checksum"; exit 1; }
tar -xzf "$work/$file" -C "$work"
mkdir -p "$BIN"
mv "$work/whystack-ui" "$BIN/whystack-ui"
chmod +x "$BIN/whystack-ui"
say "installed $BIN/whystack-ui"
case ":$PATH:" in
	*":$BIN:"*) say "run: whystack-ui" ;;
	*) say "add $BIN to your PATH, then run: whystack-ui" ;;
esac

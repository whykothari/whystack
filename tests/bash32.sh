#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/bash32.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
newer='declare -[aA]*A|local -[aA]*A|declare -n|local -n|\$\{[A-Za-z_][A-Za-z_0-9]*(\[[^]]*\])?(,,?|\^\^?)\}|(^|[^A-Za-z_])(mapfile|readarray|coproc)([^A-Za-z_]|$)|&>>|\|&|\$\{[A-Za-z_][A-Za-z_0-9]*@[QEPAKa]\}|\[\[ -v '
fail=0
for f in bin/whystack $(git ls-files 'tests/*.sh'); do
	if ! /bin/bash -n "$f" 2>"$tmp/err"; then
		echo "bash32: $f does not parse with $(/bin/bash -c 'echo $BASH_VERSION')" >&2
		cat "$tmp/err" >&2
		fail=1
	fi
	[ "$f" = tests/bash32.sh ] && continue
	if grep -nE "$newer" "$f" >"$tmp/hits"; then
		sed "s#^#bash32: $f:#" "$tmp/hits" >&2
		echo "bash32: $f uses a feature that the bash 3.2 of macOS does not have" >&2
		fail=1
	fi
done
[ "$fail" = 0 ] && echo "bash32: bin/whystack and the test scripts use only bash 3.2 features"
exit "$fail"

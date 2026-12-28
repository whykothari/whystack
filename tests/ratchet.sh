ratchet() {
	local name="$1" default="$2" smaller="$3" now row file head n rule allowed
	if [ "${4:-}" = "--update" ]; then
		current >"$baseline"
		echo "$name: baseline updated, $(total)"
		exit 0
	fi
	[ -f "$baseline" ] || : >"$baseline"
	now="$(current)"
	fail=0
	while IFS= read -r row; do
		[ -n "$row" ] || continue
		file="${row##* }"
		head="${row% *}"
		n="${head##* }"
		rule="${head%"$n"}"
		allowed="$(awk -v r="$rule" -v f="$file" '$NF == f && (NF == 3 ? $1 " " : "") == r { print $(NF - 1) }' "$baseline")"
		allowed="${allowed:-$default}"
		if [ "$n" -gt "$allowed" ]; then
			over "$file" "$n" "$allowed" "${rule% }" >&2
			fail=1
		fi
	done <<EOF
$now
EOF
	if [ "$fail" = 0 ] && [ "$now" != "$(cat "$baseline")" ]; then
		echo "$name: $smaller. Run tests/$name.sh --update and commit the new baseline." >&2
		fail=1
	fi
}

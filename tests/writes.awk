BEGIN {
	split("write rename remove_file remove_dir remove_dir_all copy create_dir create_dir_all symlink hard_link set_permissions", w, " ")
	for (i in w) call[w[i]] = 1
	mod["fs"] = 1
	mod["safe_write"] = 1
}
function names(s,   t, n, i, c) {
	n = split(s, t, /[^A-Za-z_]+/)
	for (i = 1; i <= n; i++) if (t[i] in call) c++
	return c
}
function code(s,   t, n, i, p, m, k, c) {
	n = split(s, t, /[^A-Za-z_:]+/)
	for (i = 1; i <= n; i++) {
		if (t[i] ~ /(^|::)File::create(_new)?$/ || t[i] ~ /(^|::)(OpenOptions|DirBuilder)(::|$)/) { c++; continue }
		m = split(t[i], p, "::")
		for (k = 1; k < m; k++) if ((p[k] in mod) && (p[k + 1] in call)) c++
	}
	return c
}
function line(s,   a) {
	if (s !~ /^[ \t]*(pub[^ ]* )?use /) { count += code(s); return }
	if (match(s, /(^|[^A-Za-z_])fs as [A-Za-z_]+/)) { a = substr(s, RSTART, RLENGTH); sub(/.*fs as /, "", a); mod[a] = 1 }
	if (match(s, /(^|[^A-Za-z_])(fs|safe_write)::/)) count += names(substr(s, RSTART + RLENGTH))
}
buf != "" { buf = buf " " $0; if (/;/) { line(buf); buf = "" } next }
/^[ \t]*(pub[^ ]* )?use / && !/;/ { buf = $0; next }
{ line($0) }
END { print count + 0 }

#!/bin/bash
# make install signs the window with the hardened runtime (spec 2026-11-10, the lock of the column
# terminal): argosd reads the window by its program, so no library injected at launch, no debugger
# and no library that is not the system's may run inside it. Nothing is built, copied or signed:
# the commands are read with make -n. Then the check itself: Makefiles that leave the window
# without the runtime, each a copy of this one changed in one way, must all be caught.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0
say() { if [ "$2" = ok ]; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }

# A codesign of the window's bundle, wherever it stands on its line: first, after a separator or a
# space, or by its path.
signing='(^|[;&|[:space:]]|/)codesign[[:space:]].*Argos\.app'
# The runtime among a signature's options: --options runtime, --options=…,runtime or -o runtime.
runtime='(^|[[:space:]])(--options[[:space:]=]|-o[[:space:]])([a-z-]+,)*runtime(,[a-z-]+)*([[:space:]]|$)'

# hardened PLAN: "holds" when every codesign of the window carries the runtime, outside a comment,
# and the last one comes before the one rename over the old window; else why not.
hardened() {
	local plan=$1 signs bare last moves moved
	signs=$(grep -nE "$signing" <<<"$plan" || true)
	if [ -z "$signs" ]; then echo 'no line signs the window'; return; fi
	# Each command of those lines, its line number and any comment cut off.
	bare=$(sed -E 's/^[0-9]+://; s/[[:space:]]#.*$//' <<<"$signs" | tr ';&|' '\n\n\n' |
		grep -E "$signing" | grep -Ev -- "$runtime" || true)
	if [ -n "$bare" ]; then echo "a signature without the runtime:$(tr '\n' ' ' <<<" $bare")"; return; fi
	last=$(tail -1 <<<"$signs" | cut -d: -f1)
	moves=$(grep -c '^mv .*Argos\.app\.new' <<<"$plan" || true)
	if [ "$moves" != 1 ]; then echo "$moves renames of the copy, not one"; return; fi
	moved=$(grep -n '^mv .*Argos\.app\.new' <<<"$plan" | cut -d: -f1)
	if [ "$last" -ge "$moved" ]; then echo "signed at line $last, renamed at $moved"; return; fi
	echo holds
}

plan=$(make -s -n -C "$repo" install)
verdict=$(hardened "$plan") || true
[ "$verdict" = holds ] &&
	say 'make install signs the window, every codesign with the hardened runtime, before the rename' ok ||
	say "make install signs the window, every codesign with the hardened runtime, before the rename (${verdict:-the check broke})" no

# doctored KIND: this Makefile with the window's hardened signing line changed as KIND says.
doctored() {
	awk -v kind="$1" '
		!done && /^\t.*codesign.*Argos\.app/ {
			done = 1
			copy = "\"/Applications/Argos.app.new\""
			if (kind == "second") { print; print "\t/usr/bin/codesign --force --sign - " copy; next }
			if (kind == "chained") { print; print "\ttrue; codesign --force --sign - " copy; next }
			if (kind == "comment") { print "\tcodesign --force --deep --sign - " copy " # --options runtime"; next }
			if (kind == "same-line") { print $0 " && codesign --force --sign - " copy; next }
		}
		{ print }
		END { if (!done) exit 3 }
	' "$repo/Makefile" >"$work/Makefile.$1"
}
for kind in second chained comment same-line; do
	case $kind in
	second) what='a second /usr/bin/codesign without the runtime after the hardened one' ;;
	chained) what='a codesign without the runtime after "true;"' ;;
	comment) what='the runtime only in a trailing comment' ;;
	same-line) what='a codesign without the runtime after the hardened one, on its line' ;;
	esac
	if ! doctored "$kind"; then
		say "caught: $what (the signing line to change was not found)" no
		continue
	fi
	if ! plan=$(make -s -n -C "$repo" -f "$work/Makefile.$kind" install); then
		say "caught: $what (make -n failed on the changed Makefile)" no
		continue
	fi
	verdict=$(hardened "$plan") || true
	[ -n "$verdict" ] && [ "$verdict" != holds ] && say "caught: $what" ok || say "caught: $what (${verdict:-the check broke})" no
done

exit $fail

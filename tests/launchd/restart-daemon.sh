#!/bin/bash
# make restart-daemon against a stand-in launchctl and argosd: bootout, a wait for the old process,
# then bootstrap (never kickstart -k), and the four refusals. The real launchd is never reached:
# the stand-in comes first on PATH, and the label and plist it is given exist nowhere else. Then
# the guard of make uninstall, read with make -n and run alone (uninstall itself never runs here).
# Each run drops both marks of an Argos terminal first, so this passes inside either kind.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin" "$work/home"
: >"$work/x.plist"

# The stand-in launchctl. state: loaded, leaving (answers print `linger` more times), gone. With a
# file `pid`, print names the job's process, as launchctl does for a job that runs.
cat >"$work/bin/launchctl" <<'STUB'
#!/bin/bash
d=$STUB_DIR
echo "$*" >>"$d/calls"
state=$(cat "$d/state")
case "$1" in
print)
	[ "$state" = gone ] && exit 113
	[ -e "$d/pid" ] && echo "	pid = 4242"
	if [ "$state" = leaving ]; then
		n=$(cat "$d/linger")
		if [ "$n" -le 0 ]; then echo gone >"$d/state"; exit 113; fi
		echo $((n - 1)) >"$d/linger"
	fi
	exit 0 ;;
bootout)
	[ "$state" = loaded ] && echo leaving >"$d/state"
	exit 0 ;;
bootstrap)
	[ "$state" = gone ] && [ "$(cat "$d/bootstrap")" = ok ] || { echo "Bootstrap failed: 5: Input/output error" >&2; exit 5; }
	echo loaded >"$d/state" ;;
esac
exit 0
STUB
# The stand-in argosd: `status` exits as the file `status` says, 3 (no argosd answers on the
# socket, nothing open, so nothing is asked) by default. `pending sweep` writes its call where
# launchctl writes, with the launchd state then, and exits as `sweep` says. `drain` writes its
# call there too, and exits as `drain` says (0, the drain done, by default).
cat >"$work/bin/argosd" <<'STUB'
#!/bin/bash
d=$STUB_DIR
if [ "$1" = drain ]; then
	echo "argosd drain with $(cat "$d/state")" >>"$d/calls"
	[ "$(cat "$d/drain")" = 1 ] && echo "As sessões estão pausadas. Retome antes de reiniciar o processo de fundo."
	exit "$(cat "$d/drain")"
fi
if [ "$1" = pending ]; then
	echo "argosd $* with $(cat "$d/state")" >>"$d/calls"
	exit "$(cat "$d/sweep")"
fi
exit "$(cat "$d/status" 2>/dev/null || echo 3)"
STUB
chmod +x "$work/bin/launchctl" "$work/bin/argosd"

fails=0
# run LINGER BOOTSTRAP [VAR=value...]: restart-daemon in a fresh stand-in; sets $out and $code.
run() {
	rm -f "$work/calls"; touch "$work/calls"
	echo loaded >"$work/state"; echo "$1" >"$work/linger"; echo "$2" >"$work/bootstrap"
	echo "${SWEEP_EXIT:-0}" >"$work/sweep"
	echo "${DRAIN_EXIT:-0}" >"$work/drain"
	echo "${STATUS_EXIT:-3}" >"$work/status"
	rm -f "$work/pid"; [ -z "${JOB_PID:-}" ] || : >"$work/pid"
	shift 2
	set +e
	out=$(env -u ARGOS_SESSION -u ARGOS_TERMINAL "$@" PATH="$work/bin:$PATH" STUB_DIR="$work" \
		make -s -C "$repo" restart-daemon ARGOSD="$work/bin/argosd" PLIST="$work/x.plist" \
		ARGOS_DIR="$work/home" LABEL=com.melo.argosd-teste RESTART_WAIT=3 2>&1)
	code=$?
	set -e
}
check() { # check NAME CONDITION...
	local name=$1; shift
	if "$@"; then echo "ok   $name"; else echo "FAIL $name"; echo "     code=$code out=$out"; sed 's/^/     call: /' "$work/calls"; fails=$((fails + 1)); fi
}
called() { grep -q "^$1" "$work/calls"; }
line() { grep -n "^$1" "$work/calls" | head -1 | cut -d: -f1; }

run 2 ok
check "restarts: exit 0" [ "$code" -eq 0 ]
check "restarts: never kickstart" bash -c "! grep -q kickstart '$work/calls'"
check "restarts: bootout before bootstrap" [ "$(line bootout)" -lt "$(line bootstrap)" ]
check "restarts: waits until the old one is gone" [ "$(grep -c '^print' "$work/calls")" -ge 3 ]
check "restarts: bootstrap loads the plist" grep -qx "bootstrap gui/$(id -u) $work/x.plist" "$work/calls"

check "restarts without SWEEP: no sweep" bash -c "! grep -q '^argosd pending' '$work/calls'"
check "restarts: the drain runs with argosd still loaded" grep -qx "argosd drain with loaded" "$work/calls"
check "restarts: the drain before the bootout" [ "$(line 'argosd drain')" -lt "$(line bootout)" ]

# An argosd from before the drain (it does not know the op): the bootout closes everything at
# once, as before, and says so.
DRAIN_EXIT=5 run 2 ok
check "old argosd, no drain: restarts" [ "$code" -eq 0 ]
check "old argosd, no drain: says it closes everything at once" \
	grep -qxF "o argosd de pé não sabe fechar em ondas; fecha tudo de uma vez, como antes." <<<"$out"
check "old argosd, no drain: bootout follows" grep -q "^bootout" "$work/calls"
# A connection lost on the way: the bootout takes what is left.
DRAIN_EXIT=6 run 2 ok
check "drain lost: restarts" [ "$code" -eq 0 ]
check "drain lost: says the bootout closes the rest" grep -q "o bootout fecha o resto" <<<"$out"
# The drain refused (a pause, a drain already running): nothing closed, and nothing restarts.
DRAIN_EXIT=1 run 2 ok
check "drain refused: refused" [ "$code" -ne 0 ]
check "drain refused: says why" grep -q "Retome antes de reiniciar" <<<"$out"
check "drain refused: nothing booted out" bash -c "! grep -q '^bootout' '$work/calls'"

echo '{"note":"n","ids":[]}' >"$work/ids.json"
run 2 ok SWEEP="$work/ids.json"
check "SWEEP: exit 0" [ "$code" -eq 0 ]
check "SWEEP: the sweep reads the file with the old one gone" grep -qx "argosd pending sweep $work/ids.json with gone" "$work/calls"
check "SWEEP: after bootout, before bootstrap" \
	bash -c "[ $(line bootout) -lt $(line 'argosd pending') ] && [ $(line 'argosd pending') -lt $(line bootstrap) ]"

SWEEP_EXIT=1 run 0 ok SWEEP="$work/ids.json"
check "SWEEP fails: argosd comes back anyway" grep -q "^bootstrap" "$work/calls"
check "SWEEP fails: exit 0" [ "$code" -eq 0 ]
check "SWEEP fails: says so" grep -q "limpeza das Pendências do Argos não rodou" <<<"$out"

run 0 ok SWEEP="$work/none.json"
check "SWEEP without its file: refused" [ "$code" -ne 0 ]
check "SWEEP without its file: nothing booted out" bash -c "! grep -q bootout '$work/calls'"

run 0 ok ARGOS_SESSION=k1
check "inside an Argos terminal: refused" [ "$code" -ne 0 ]
check "inside an Argos terminal: says to use iTerm" grep -q iTerm <<<"$out"
check "inside an Argos terminal: nothing booted out" bash -c "! grep -q bootout '$work/calls'"

run 0 ok ARGOS_TERMINAL=k1
check "inside a column terminal: refused" [ "$code" -ne 0 ]
check "inside a column terminal: says to use iTerm" grep -q iTerm <<<"$out"
check "inside a column terminal: nothing booted out" bash -c "! grep -q bootout '$work/calls'"

# A pause on disk with argosd alive: a stopped tree would outlive it with only its hang-up
# pending. Alive is its socket answering (status not 3) or the job's process.
paused_phrase="As sessões estão pausadas. Retome antes de reiniciar o processo de fundo."
echo '{}' >"$work/home/paused.json"
STATUS_EXIT=0 run 0 ok
check "paused, socket answers: refused" [ "$code" -ne 0 ]
check "paused, socket answers: says to resume first" grep -qxF "$paused_phrase" <<<"$out"
check "paused, socket answers: nothing booted out" bash -c "! grep -q bootout '$work/calls'"
# A socket that takes the connection and says nothing (status 1) is an argosd alive.
STATUS_EXIT=1 run 0 ok
check "paused, socket silent: refused" [ "$code" -ne 0 ]
check "paused, socket silent: says to resume first" grep -qxF "$paused_phrase" <<<"$out"
JOB_PID=1 run 0 ok
check "paused, the job runs: refused" [ "$code" -ne 0 ]
check "paused, the job runs: nothing booted out" bash -c "! grep -q bootout '$work/calls'"
# With argosd gone, the restart is the way out: its start continues what the pause stopped.
run 2 ok
check "paused, argosd gone: restarts" [ "$code" -eq 0 ]
check "paused, argosd gone: the file stays for the next start" [ -e "$work/home/paused.json" ]
rm "$work/home/paused.json"
JOB_PID=1 run 2 ok
check "no pause, argosd alive: goes on" grep -q "^bootstrap" "$work/calls"

run 999 ok
check "old one never leaves: refused" [ "$code" -ne 0 ]
check "old one never leaves: nothing bootstrapped" bash -c "! grep -q bootstrap '$work/calls'"

run 0 fail
check "bootstrap fails: refused" [ "$code" -ne 0 ]
check "bootstrap fails: points to install-daemon" grep -q "make install-daemon" <<<"$out"

# make uninstall removes /Applications/Argos.app by a path no stand-in can take, so it never runs
# here. Its first line, read with make -n, must be the guard and nothing else: the check of both
# marks, a plain phrase and exit 1. Only then is that line run, alone.
plan=$(make -s -n -C "$repo" uninstall PLIST="$work/x.plist" LABEL=com.melo.argosd-teste \
	ARGOS_DIR="$work/home" ARGOSD="$work/bin/argosd")
guard=${plan%%$'\n'*}
# Its second, the pause's guard alone: a test of the file, a plain phrase and exit 1. Alive or
# not, nothing restarts after an uninstall to continue what the pause stopped.
rest=${plan#*$'\n'}
pause_guard=${rest%%$'\n'*}
only_the_pause_guard='^\[ ! -e "[^"]*/paused\.json" ] \|\| \{ echo "[^"$`\\]*"; exit 1; \}$'
uninstall_phrase="As sessões estão pausadas: rode make restart-daemon (com o argosd parado ele solta o que a pausa parou) e retome na janela antes de remover."
is_the_pause_guard() { [[ $pause_guard =~ $only_the_pause_guard ]]; }
pause_run() { # pause_run STATUS [pid]: the pause's guard alone; sets $out and $code
	echo loaded >"$work/state"; echo "$1" >"$work/status"
	rm -f "$work/pid"; [ -z "${2:-}" ] || : >"$work/pid"
	set +e
	out=$(PATH="$work/bin:$PATH" STUB_DIR="$work" bash -c "$pause_guard" 2>&1)
	code=$?
	set -e
}
only_the_guard='^\[ -z "\$\{ARGOS_SESSION:-\}\$\{ARGOS_TERMINAL:-\}" ] \|\| \{ echo "[^"$`\\]*"; exit 1; \}$'
is_the_guard() { [[ $guard =~ $only_the_guard ]]; }
code=; out=$guard; : >"$work/calls"
check "uninstall: the guard comes first, and alone" is_the_guard
guard_run() { # guard_run [VAR=value...]: the guard line alone; sets $out and $code
	set +e
	out=$(env -u ARGOS_SESSION -u ARGOS_TERMINAL "$@" PATH="$work/bin:$PATH" bash -c "$guard" 2>&1)
	code=$?
	set -e
}
if is_the_guard; then
	guard_run ARGOS_TERMINAL=k1
	check "uninstall inside a column terminal: refused" [ "$code" -ne 0 ]
	check "uninstall inside a column terminal: says to use iTerm" grep -q iTerm <<<"$out"
	guard_run ARGOS_SESSION=k1
	check "uninstall inside an Argos terminal: refused" [ "$code" -ne 0 ]
	guard_run
	check "uninstall from iTerm: goes on" [ "$code" -eq 0 ]
fi
code=; out=$pause_guard; : >"$work/calls"
check "uninstall: the pause's guard comes second, and alone" is_the_pause_guard
if is_the_pause_guard; then
	echo '{}' >"$work/home/paused.json"
	pause_run 0
	check "uninstall while paused, socket answers: refused" [ "$code" -ne 0 ]
	check "uninstall while paused: says how to get out" grep -qxF "$uninstall_phrase" <<<"$out"
	pause_run 3 pid
	check "uninstall while paused, the job runs: refused" [ "$code" -ne 0 ]
	pause_run 3
	check "uninstall while paused, argosd gone: refused" [ "$code" -ne 0 ]
	check "uninstall while paused, argosd gone: says how to get out" grep -qxF "$uninstall_phrase" <<<"$out"
	rm "$work/home/paused.json"
	pause_run 0 pid
	check "uninstall with no pause: goes on" [ "$code" -eq 0 ]
fi

[ "$fails" -eq 0 ] && echo "restart-daemon: all checks pass" || { echo "restart-daemon: $fails failing"; exit 1; }

#!/bin/bash
# The LaunchAgent make install-daemon writes. Its log is in argosd's own folder (~/.argos, 0700),
# not in /tmp, which macOS empties. It is ProcessType Interactive: argosd hosts his sessions and
# their shells, and a LaunchAgent with no ProcessType gets light limits on CPU and I/O from macOS,
# which every process in it runs under; iTerm, an app, gets none. It carries the phone's RP ID and
# origin (option A) from ~/.argos/make.env, the machine's own file, so an install never depends on
# someone remembering them and the repository names no one's relay. The plist is written with the
# Makefile's own sed, read from make -n, into a scratch home; nothing is built, signed or loaded.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0
say() { if [ "$2" = ok ]; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }

# The plist make install-daemon would write, with the make arguments given, into the scratch home.
written() {
	local plan render
	plan=$(make -s -n -C "$repo" install-daemon HOME="$work" "$@")
	last_plan=$plan
	render=$(grep -F "sed -e 's|@ARGOSD@|" <<<"$plan" || true)
	[ -n "$render" ] || { echo "FAIL make install-daemon writes no plist with sed"; exit 1; }
	mkdir -p "$work/Library/LaunchAgents"
	(cd "$repo" && bash -c "$render")
}
written
plist="$work/Library/LaunchAgents/com.melo.argosd.plist"
env_of() { plutil -extract "EnvironmentVariables.$1" raw -o - "$plist" 2>/dev/null || true; }

if plutil -lint "$plist" >/dev/null; then say "the plist is valid" ok; else say "the plist is valid" no; fi
if grep -qE '@[A-Z_]+@' "$plist"; then say "no placeholder is left" no; else say "no placeholder is left" ok; fi
log=$(plutil -extract StandardErrorPath raw -o - "$plist" 2>/dev/null || true)
if [ "$log" = "$work/.argos/argosd.log" ]; then say "the log is ~/.argos/argosd.log" ok
else say "the log is ~/.argos/argosd.log, not '$log'" no; fi
kind=$(plutil -extract ProcessType raw -o - "$plist" 2>/dev/null || true)
if [ "$kind" = Interactive ]; then say "argosd is ProcessType Interactive" ok
else say "argosd is ProcessType Interactive, not '$kind'" no; fi
off_line() { grep -qF "o celular fica desligado" <<<"$last_plan"; }
# No make.env: both empty, the phone off, and install-daemon says so.
if [ -z "$(env_of ARGOS_REMOTE_RP_ID)" ] && [ -z "$(env_of ARGOS_REMOTE_ORIGIN)" ] && off_line; then
	say "with no make.env the phone is off, and install-daemon says so" ok
else say "with no make.env the phone is off, and install-daemon says so" no; fi
# The machine's make.env carries them into the LaunchAgent.
mkdir -p "$work/.argos"
printf 'REMOTE_RP_ID ?= rp.exemplo.invalid\nREMOTE_ORIGIN ?= https://rp.exemplo.invalid\n' >"$work/.argos/make.env"
written
rp=$(env_of ARGOS_REMOTE_RP_ID)
origin=$(env_of ARGOS_REMOTE_ORIGIN)
if [ "$rp" = rp.exemplo.invalid ] && [ "$origin" = https://rp.exemplo.invalid ] && ! off_line; then
	say "make.env's RP ID and origin are in the LaunchAgent" ok
else say "make.env's RP ID and origin are in the LaunchAgent, not '$rp' '$origin'" no; fi
# A value in the environment wins over make.env's ?=.
export REMOTE_RP_ID=env.exemplo.invalid REMOTE_ORIGIN=https://env.exemplo.invalid
written
unset REMOTE_RP_ID REMOTE_ORIGIN
rp=$(env_of ARGOS_REMOTE_RP_ID)
origin=$(env_of ARGOS_REMOTE_ORIGIN)
if [ "$rp" = env.exemplo.invalid ] && [ "$origin" = https://env.exemplo.invalid ] && ! off_line; then
	say "the environment's RP ID and origin win over make.env" ok
else say "the environment's RP ID and origin win over make.env, not '$rp' '$origin'" no; fi
# Both given empty at install leave the phone off, over make.env: argosd reads a blank as none.
written REMOTE_RP_ID= REMOTE_ORIGIN=
if [ -z "$(env_of ARGOS_REMOTE_RP_ID)" ] && [ -z "$(env_of ARGOS_REMOTE_ORIGIN)" ] && plutil -lint "$plist" >/dev/null && off_line; then
	say "REMOTE_RP_ID= REMOTE_ORIGIN= writes them empty, the phone off" ok
else say "REMOTE_RP_ID= REMOTE_ORIGIN= writes them empty, the phone off" no; fi
exit "$fail"

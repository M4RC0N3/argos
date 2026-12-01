#!/bin/bash
# What Gatekeeper decides about a downloaded copy of the signed package: the .dmg gets
# the quarantine mark a browser gives it, then the same checks the system runs before opening it,
# on the image, the app and the argosd inside. Runs on the runner.
#
#   gatekeeper.sh DIR
set -euo pipefail

dmg=$(ls "${1:?pasta do .dmg assinado}"/*.dmg)
copy=$(mktemp -d)/$(basename "$dmg")
cp "$dmg" "$copy"
xattr -w com.apple.quarantine "0081;$(printf '%x' "$(date +%s)");Safari;" "$copy"

xcrun stapler validate "$copy"
spctl -a -t open --context context:primary-signature -vv "$copy"

mnt=$(mktemp -d)
hdiutil attach "$copy" -nobrowse -readonly -mountpoint "$mnt" >/dev/null
trap 'hdiutil detach "$mnt" >/dev/null || true' EXIT
spctl -a -t exec -vv "$mnt/Argos.app"
codesign --verify --strict --verbose=2 "$mnt/Argos.app"
codesign -dv "$mnt/Argos.app/Contents/MacOS/argosd" 2>&1 | grep -E '^(Identifier|TeamIdentifier|flags)'
grep -q '^Identifier=com.melo.argosd$' <<<"$(codesign -dv "$mnt/Argos.app/Contents/MacOS/argosd" 2>&1)" ||
	{ echo "o argosd não tem o identificador com.melo.argosd"; exit 1; }
echo "o Gatekeeper aceita o pacote, o app e o argosd"

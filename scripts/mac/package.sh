#!/bin/bash
# One Mac package: argosd and the window built at
# one build id, argosd inside the app (bundle.externalBin of src-tauri/tauri.dmg.conf.json, which
# only this build passes), signed from the inside out, and the .dmg copied to OUT.
#
#   package.sh COMMIT OUT    build, then sign and make the image
#   package.sh build COMMIT  only build the app (no secret may be around)
#   package.sh sign OUT      only sign the built app and make the image (Apple tools only)
#
# Unsigned (M0): ad hoc, the hardened runtime on. With ARGOS_SIGN_IDENTITY (the SHA-1 of a
# "Developer ID Application" identity in the keychain the runner made), signed with it and a
# secure timestamp (M1); with ARGOS_NOTARY_KEY (a .p8 file), ARGOS_NOTARY_KEY_ID and
# ARGOS_NOTARY_ISSUER too, notarized and stapled. No secret is ever on a command line here: the
# key is a file, and the identity is a hash.
#
# Runs on the GitHub macOS runner; never on his Mac (a build is heavy load).
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
app=target/release/bundle/macos/Argos.app

# npm, cargo's build scripts and Tauri run here: never with a signing identity or a notary key in
# reach (the signed job builds before it imports either).
build() {
	export ARGOS_COMMIT="$1"
	local target
	target=$(rustc -vV | awk '/^host:/ { print $2 }')
	cargo build --release -p argosd
	mkdir -p src-tauri/binaries
	cp target/release/argosd "src-tauri/binaries/argosd-$target"
	rm -rf target/release/bundle/macos
	npx --yes @tauri-apps/cli@2.12.5 build --bundles app --config src-tauri/tauri.dmg.conf.json
}

# Only Apple's tools: codesign, hdiutil, notarytool, stapler.
sign() {
	local out=$1 identity=${ARGOS_SIGN_IDENTITY:--} timestamp=() version arch dmg stage
	[ "$identity" = - ] || timestamp=(--timestamp)
	version=$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)
	arch=$(uname -m)
	# From the inside out, never --deep: argosd with the identifier its LaunchAgent and the TCC
	# grants know (com.melo.argosd, not the name Tauri gives it), then the app that seals it.
	codesign --force --options runtime ${timestamp[@]+"${timestamp[@]}"} --identifier com.melo.argosd \
		--sign "$identity" "$app/Contents/MacOS/argosd"
	codesign --force --options runtime ${timestamp[@]+"${timestamp[@]}"} --sign "$identity" "$app"
	codesign --verify --strict --verbose=2 "$app"
	codesign -dv "$app/Contents/MacOS/argosd" 2>&1 | grep -E '^(Identifier|Authority|TeamIdentifier|Timestamp|flags)' || true

	# The disk image: the app and a link to /Applications, where he drags it.
	stage=$(mktemp -d)
	ditto "$app" "$stage/Argos.app"
	ln -s /Applications "$stage/Applications"
	mkdir -p "$out"
	dmg="$out/Argos_${version}_${arch}.dmg"
	rm -f "$dmg"
	hdiutil create -volname Argos -srcfolder "$stage" -ov -format UDZO "$dmg" >/dev/null
	rm -rf "$stage"

	if [ "$identity" != - ]; then
		codesign --force --timestamp --sign "$identity" "$dmg"
		if [ -n "${ARGOS_NOTARY_KEY:-}" ]; then
			xcrun notarytool submit "$dmg" --key "$ARGOS_NOTARY_KEY" \
				--key-id "${ARGOS_NOTARY_KEY_ID:?}" --issuer "${ARGOS_NOTARY_ISSUER:?}" --wait
			xcrun stapler staple "$dmg"
			xcrun stapler validate "$dmg"
		fi
	fi
	ls -l "$out"
}

case "${1:?commit, build ou sign}" in
build) build "${2:?commit}" ;;
sign) sign "${2:?pasta de saída}" ;;
*)
	build "$1"
	sign "${2:?pasta de saída}"
	;;
esac

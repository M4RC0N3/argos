#!/bin/bash
# make build's two ways to build the interface: in Docker by default (this Mac), with the host's
# Node on a Mac with no Docker (UI=host), which first asks for Node 22. Nothing is built: the
# commands are read with make -n, and the refusal runs against a stand-in node and npm.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin"
fail=0
say() { if [ "$2" = ok ]; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }

plan=$(make -s -n -C "$repo" build)
grep -q 'docker compose run' <<<"$plan" && ! grep -q 'npm ci' <<<"$plan" &&
	say 'by default the interface builds in Docker' ok || say 'by default the interface builds in Docker' no
# Bundling mermaid needs ~800 MB of Node heap: past the dev server's 1g and Node's default half of it.
grep -q 'FRONT_MEM=2g' <<<"$plan" && grep -q 'max-old-space-size=1536' <<<"$plan" &&
	say 'in Docker the build has room for mermaid' ok || say 'in Docker the build has room for mermaid' no

plan=$(make -s -n -C "$repo" build UI=host)
grep -q 'npm ci' <<<"$plan" && grep -q 'npm run build' <<<"$plan" && ! grep -q 'docker compose' <<<"$plan" &&
	say 'UI=host builds it with the host Node, no Docker' ok || say 'UI=host builds it with the host Node, no Docker' no

# An old Node is refused before npm runs. Nothing real can run here even if the check were gone:
# docker and npm are stand-ins that leave a mark and fail, and CARGO stops the line before cargo.
printf '#!/bin/bash\necho v20.11.0\n' >"$work/bin/node"
for tool in npm docker; do
	printf '#!/bin/bash\necho "$*" >>"%s/calls"\nexit 1\n' "$work" >"$work/bin/$tool"
done
chmod +x "$work/bin/node" "$work/bin/npm" "$work/bin/docker"
if out=$(PATH="$work/bin:$PATH" make -s -C "$repo" build UI=host CARGO='exit 1;' 2>&1); then
	say 'an old Node is refused' no
else
	grep -q 'Node 22' <<<"$out" && [ ! -e "$work/calls" ] &&
		say 'an old Node is refused, before npm runs' ok || say "an old Node is refused, before npm runs ($out)" no
fi

if out=$(PATH="$work/bin:$PATH" make -s -C "$repo" build UI=podman CARGO='exit 1;' 2>&1); then
	say 'another UI is refused' no
else
	grep -q 'UI é docker ou host' <<<"$out" && [ ! -e "$work/calls" ] &&
		say 'another UI is refused, before anything runs' ok || say "another UI is refused, before anything runs ($out)" no
fi

exit $fail

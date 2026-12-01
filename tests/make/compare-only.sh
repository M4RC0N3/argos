#!/bin/bash
# ONLY=<scene> make compare runs that one scene: compare.mjs reads ONLY inside the Playwright
# container, so the Makefile hands it in, from the environment or the make command line. Without it
# the whole compare ran whatever scene was asked (found running #161).
# Read from make -n: nothing is started.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
fail=0
say() { if [ "$2" = ok ]; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }

run_line() { grep -F 'mcr.microsoft.com/playwright' || true; }

line=$(ONLY=company-ask make -s -n -C "$repo" compare | run_line)
if grep -qF -- "-e ONLY='company-ask'" <<<"$line"; then say "ONLY from the environment reaches the container" ok
else say "ONLY from the environment reaches the container" no; fi

line=$(make -s -n -C "$repo" compare ONLY=remote-key | run_line)
if grep -qF -- "-e ONLY='remote-key'" <<<"$line"; then say "ONLY on the make command line reaches the container" ok
else say "ONLY on the make command line reaches the container" no; fi

line=$(env -u ONLY make -s -n -C "$repo" compare | run_line)
if grep -qF -- "-e ONLY=''" <<<"$line"; then say "with no ONLY every scene runs" ok
else say "with no ONLY every scene runs" no; fi
exit "$fail"

SHELL := /bin/bash
CARGO := source $$HOME/.cargo/env &&
# --build: the image's node_modules come from package.json, so a changed package.json rebuilds it.
FRONT := docker compose run --rm --no-deps --build frontend
# Where make build builds the interface: in Docker here; with the host's Node 22 on a Mac with no
# Docker (make build UI=host, make install UI=host), node_modules then in the repo. The container's
# NODE_ENV=development is for the dev server: the app's interface is built for production.
UI ?= docker
NODE_22 = v=$$(node --version 2>/dev/null); m=$$(echo "$$v" | sed 's/^v//; s/[.].*//'); \
	[ -n "$$m" ] && [ "$$m" -ge 22 ] 2>/dev/null || \
	{ echo "A build da interface no host pede o Node 22 ou mais novo; aqui: $${v:-nenhum}." >&2; exit 1; }
ifeq ($(UI),host)
UI_BUILD = $(NODE_22) && npm ci && NODE_ENV=production npm run build
else ifeq ($(UI),docker)
# Bundling mermaid takes ~800 MB of Node heap: the build gets 2g, the dev server keeps its 1g.
UI_BUILD = FRONT_MEM=2g docker compose run --rm --no-deps --build -e NODE_ENV=production \
	-e NODE_OPTIONS=--max-old-space-size=1536 frontend npm run build
else
UI_BUILD = echo "UI é docker ou host, não $(UI)." >&2; exit 1
endif

# The background process as installed: its binary, and the LaunchAgent that keeps it up.
ARGOS_DIR := $(HOME)/.argos
ARGOSD := $(ARGOS_DIR)/bin/argosd
ARGOSD_LOG := $(ARGOS_DIR)/argosd.log
LABEL := com.melo.argosd
PLIST := $(HOME)/Library/LaunchAgents/$(LABEL).plist
# The phone's passkey (option A): the RP ID and the origin argosd checks a phone's signature against.
# Not secrets, but one machine's own: they come from ~/.argos/make.env (Make syntax, `REMOTE_RP_ID ?= …`
# and `REMOTE_ORIGIN ?= …`, so a value in the environment wins over the file, and one on the make
# line over both), never from the repository. Without the file, or with either one empty, the phone
# is off (`argos_core::remote::Config::of`), and install-daemon says so.
-include $(ARGOS_DIR)/make.env
REMOTE_RP_ID ?=
REMOTE_ORIGIN ?=
# The development background process and the window of make dev: their own state, never ~/.argos.
DEV_HOME := $(HOME)/.argos-dev
# How long restart-daemon waits for the old argosd to leave launchd before loading the new one.
RESTART_WAIT := 30
# A file of request ids ({"note", "ids"}) that restart-daemon takes off the Pendências do Argos while argosd is stopped.
SWEEP ?=
# Before closing every session: how many (`argosd status`), and the word $(1) typed back.
# Nothing running (status exits 3): nothing to close, nothing asked.
confirm_close = open=$$(ARGOS_HOME="$(ARGOS_DIR)" "$(ARGOSD)" status); rc=$$?; \
	if [ $$rc -ne 3 ]; then \
		if [ $$rc -eq 0 ]; then what="$$open"; else echo "$$open"; what="as sessões abertas"; fi; \
		printf 'Isso fecha %s. Digite $(1) para seguir: ' "$$what"; \
		read -r ans; \
		[ "$$ans" = "$(1)" ] || { echo "Nada mudou."; exit 1; }; \
	fi

.PHONY: help dev dev-daemon dev-frontend test test-core test-ui check-names record-claude test-targets compare lint fmt icons build install signing-identity install-daemon restart-daemon uninstall clean
.DEFAULT_GOAL := help

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

dev: ## Frontend in Docker (5185) and the window in Tauri dev mode on the host, on the make dev-daemon socket
	docker compose up -d --build frontend
	$(CARGO) ARGOS_HOME="$(DEV_HOME)" cargo tauri dev

dev-daemon: ## A development background process in the foreground (its own ARGOS_HOME, no central); Ctrl+C ends its sessions
	$(CARGO) ARGOS_HOME="$(DEV_HOME)" ARGOS_CENTRAL=off ARGOS_WINDOW="$(CURDIR)/target/debug/argos" cargo run -p argosd

dev-frontend: ## Frontend only, in Docker (http://localhost:5185)
	docker compose up --build frontend

test: test-core test-ui test-targets ## Every test: Rust workspace, vitest, svelte-check and the daemon targets

test-core: ## Rust tests (core, daemon and the window shell)
	$(CARGO) cargo test --workspace

record-claude: ## Records Claude Code drawing the reading pieces against a stub API (no account, no tokens) into tests/fixtures/claude
	$(CARGO) cargo test -p argosd --test record_claude -- --ignored record_claude_pieces
	$(CARGO) cargo test -p argosd --lib -- --ignored write_pieces_replay
	$(CARGO) cargo test -p argosd --test record_claude -- --ignored record_claude_list_callout
	$(CARGO) cargo test -p argosd --lib -- --ignored write_list_callout_replay
	$(CARGO) cargo test -p argosd --test record_claude -- --ignored record_claude_permission

test-ui: ## vitest and svelte-check, inside the frontend container
	$(FRONT) npm test
	$(FRONT) npm run check

# The frontend container has no Rust (.dockerignore), so the names check mounts the whole repository,
# read only. The list stays outside it: a file, mounted read only, or NAMES=- on stdin, read straight
# from there and written nowhere (worker threads share the stdin a worker process would not have).
# The image is built only when missing: tests, src and package.json are mounted, node_modules is its.
NAMES_CHECK := docker compose run --rm --no-deps -T -v "$(CURDIR):/repo:ro" -e ARGOS_NAMES_ROOT=/repo
check-names: ## No client's name in the whole repository, the Rust too: NAMES=<file, a name per line>, or NAMES=- on stdin
	@test -n "$(NAMES)" || { echo "Diga a lista: make check-names NAMES=<arquivo>, ou NAMES=- com a lista na entrada."; exit 1; }
ifeq ($(NAMES),-)
	$(NAMES_CHECK) -e ARGOS_FORBIDDEN_NAMES=/dev/stdin frontend npx vitest run --pool=threads --maxWorkers=1 tests/no-client-names.test.ts
else
	@test -f "$(NAMES)" || { echo "A lista não existe: $(NAMES)"; exit 1; }
	$(NAMES_CHECK) -v "$(abspath $(NAMES)):/names:ro" -e ARGOS_FORBIDDEN_NAMES=/names frontend npx vitest run tests/no-client-names.test.ts
endif

test-targets: ## restart-daemon against a stand-in launchctl (the real launchd is never reached), build's two ways, the window's signature, the LaunchAgent and compare's ONLY
	bash tests/launchd/restart-daemon.sh
	bash tests/make/build-ui.sh
	bash tests/make/sign-window.sh
	bash tests/make/launch-agent.sh
	bash tests/make/compare-only.sh

# The compare runs its own frontend: `compose run` gives the container a name of its own and publishes
# no port, so two compares, and make dev's frontend on 5185, run side by side; only that container stops
# at the end. ONLY=<scene> (from the environment or the make line) runs that one scene of compare.mjs;
# empty, every scene runs.
ONLY ?=
compare: ## The real interface beside the approved mockup, in WebKit and Chromium, on a simulated shell; ONLY=<scene> runs one
	docker compose build -q frontend
	mkdir -p tests/harness/out
	cid=$$(docker compose run -d --rm --no-deps frontend) || exit 1; \
	docker run --rm --cpus 3 --memory 3g --shm-size 1g --network container:$$cid -e OUT=/harness/out -e ONLY='$(ONLY)' -v "$(CURDIR)/tests/harness:/harness" -v "$(CURDIR)/tests/fixtures/claude:/fixtures:ro" mcr.microsoft.com/playwright:v1.58.2-noble sh -c 'mkdir /tmp/c && cd /tmp/c && npm i --no-save --silent playwright@1.58.2 && cp /harness/compare.mjs . && node compare.mjs'; rc=$$?; \
	docker stop $$cid >/dev/null; exit $$rc

test-plugin: ## The argos-session plugin: validated and tested in Claude Code's own engine (light, runs on the host)
	claude plugin validate plugin/argos-session
	claude plugin test plugin/argos-session

lint: ## clippy with warnings as errors, the format check, the LaunchAgent and the daemon targets
	$(CARGO) cargo clippy --workspace --all-targets -- -D warnings
	$(CARGO) cargo fmt --all --check
	plutil -lint launchd/$(LABEL).plist.in > /dev/null
	@for t in install signing-identity install-daemon restart-daemon uninstall; do $(MAKE) -s -n $$t | bash -n || exit 1; done
	bash -n scripts/sign-argosd

fmt: ## Format the Rust code
	$(CARGO) cargo fmt --all

build: ## Build the interface (build/ui; in Docker, or UI=host with the host's Node 22) and the app bundle on the host
	$(UI_BUILD)
	test -f "$(CURDIR)/build/ui/index.html"
	$(CARGO) cargo tauri build --bundles app

icons: ## Draw the app icon from brand/icon.mjs, every size its own drawing
	docker run --rm --cpus 2 --memory 2g --shm-size 512m -v "$(CURDIR):/repo" mcr.microsoft.com/playwright:v1.58.2-noble sh -c 'mkdir /tmp/b && cp /repo/brand/*.mjs /tmp/b && cd /tmp/b && npm i --no-save --silent playwright@1.58.2 && node build.mjs /repo'
	iconutil -c icns -o "$(CURDIR)/src-tauri/icons/icon.icns" "$(CURDIR)/brand/icon.iconset"
	rm -rf "$(CURDIR)/brand/icon.iconset"

# Copied beside the old one and renamed over it: an open window keeps running the old copy, and
# the new one is the one that opens next. The background process is not touched (its sessions
# stay); it is make install-daemon. Signed ad-hoc with the hardened runtime: argosd lets only the
# window's program talk to the column terminal, and the runtime keeps a library injected at launch
# (DYLD_INSERT_LIBRARIES), a debugger and any library that is not the system's out of that program.
# The bundle carries none of its own: its binary links only the system's.
install: build ## Build, then copy the window to /Applications/Argos.app (the background process is install-daemon)
	rm -rf "/Applications/Argos.app.new"
	cp -R "$(CURDIR)/target/release/bundle/macos/Argos.app" "/Applications/Argos.app.new"
	codesign --force --deep --options runtime --sign - "/Applications/Argos.app.new"
	rm -rf "/Applications/Argos.app"
	mv "/Applications/Argos.app.new" "/Applications/Argos.app"
	@echo "Argos instalado em /Applications. Uma janela aberta segue na versão de antes até abrir de novo."

# Once, by hand: macOS pins the argosd grants (Accessibility, Screen Recording) to the binary's
# hash, so each install drops them. Signed with this identity, they pin the certificate and stay.
signing-identity: ## Once: a self-signed identity in the login keychain that install-daemon signs argosd with
	scripts/sign-argosd identity

install-daemon: ## Build argosd into ~/.argos/bin and load its LaunchAgent; a loaded one keeps running the old binary
	$(CARGO) cargo build --release -p argosd
	install -d -m 700 "$(ARGOS_DIR)" "$(ARGOS_DIR)/bin"
# A new file renamed over the old one: the running process keeps its own, and macOS never sees a
# signed binary change under it.
	install -m 755 "$(CURDIR)/target/release/argosd" "$(ARGOSD).new"
	scripts/sign-argosd sign "$(ARGOSD).new" $(LABEL)
	mv -f "$(ARGOSD).new" "$(ARGOSD)"
	mkdir -p "$(dir $(PLIST))"
	sed -e 's|@ARGOSD@|$(ARGOSD)|' -e 's|@LOG@|$(ARGOSD_LOG)|' -e "s|@LANG@|$${LANG:-en_US.UTF-8}|" -e 's|@REMOTE_RP_ID@|$(REMOTE_RP_ID)|' -e 's|@REMOTE_ORIGIN@|$(REMOTE_ORIGIN)|' "launchd/$(LABEL).plist.in" > "$(PLIST)"
	plutil -lint "$(PLIST)" > /dev/null
	$(if $(and $(REMOTE_RP_ID),$(REMOTE_ORIGIN)),,@echo "REMOTE_RP_ID ou REMOTE_ORIGIN vazio: o celular fica desligado ($(ARGOS_DIR)/make.env).")
	@if launchctl print "gui/$$(id -u)/$(LABEL)" > /dev/null 2>&1; then \
		echo "a versão nova vale depois de make restart-daemon"; \
	else \
		launchctl enable "gui/$$(id -u)/$(LABEL)" && \
		launchctl bootstrap "gui/$$(id -u)" "$(PLIST)" && \
		echo "argosd instalado: sobe no login e volta se cair."; \
	fi

# bootout + bootstrap, never kickstart -k. launchd keeps the launch constraint it took from the
# binary when the job was loaded; a binary signed another way (ad-hoc, then the argosd identity)
# fails it on every respawn, a "Launch Constraint Violation" retried every 10 s (03/11, 15:40).
# Loading the job again takes the constraint from the binary there now. Two steps, so never from
# an Argos terminal, a session's (ARGOS_SESSION) or a row's column terminal (ARGOS_TERMINAL): both
# live in argosd, and the bootout ends that terminal before the bootstrap runs.
# While the sessions are paused and argosd lives (its socket answers, or the job has a process),
# restarting it would leave the stopped trees with only their hang-up pending: the resume first.
# With argosd gone, the restart is the way out: its start continues what the pause stopped.
restart-daemon: ## Restart argosd: every open session closes in waves (argosd drain), after "reiniciar" typed back; run it in iTerm. A Ctrl+C after the drain leaves them closed, and nothing reopens for 2 min. SWEEP=<file> takes those requests off the Pendências do Argos while it is stopped
	@test -x "$(ARGOSD)" || { echo "sem $(ARGOSD): rode make install-daemon"; exit 1; }
	@test -f "$(PLIST)" || { echo "sem $(PLIST): rode make install-daemon"; exit 1; }
	@launchctl print "gui/$$(id -u)/$(LABEL)" > /dev/null 2>&1 || { echo "o LaunchAgent $(LABEL) não está carregado: rode make install-daemon"; exit 1; }
	@[ -z "$${ARGOS_SESSION:-}$${ARGOS_TERMINAL:-}" ] || { echo "Rode no iTerm: num terminal do Argos, o bootout fecha este terminal antes do bootstrap, e o argosd não volta."; exit 1; }
	@[ ! -e "$(ARGOS_DIR)/paused.json" ] || { ARGOS_HOME="$(ARGOS_DIR)" "$(ARGOSD)" status > /dev/null 2>&1; [ $$? -eq 3 ] && ! launchctl print "gui/$$(id -u)/$(LABEL)" 2>/dev/null | grep -q "pid = "; } || { echo "As sessões estão pausadas. Retome antes de reiniciar o processo de fundo."; exit 1; }
	@[ -z "$(SWEEP)" ] || [ -r "$(SWEEP)" ] || { echo "sem o arquivo da limpeza $(SWEEP); nada foi reiniciado."; exit 1; }
	@$(call confirm_close,reiniciar)
	@ARGOS_HOME="$(ARGOS_DIR)" "$(ARGOSD)" drain; rc=$$?; \
	case $$rc in \
		0|3) ;; \
		1) echo "Nada foi reiniciado."; exit 1 ;; \
		5) echo "o argosd de pé não sabe fechar em ondas; fecha tudo de uma vez, como antes." ;; \
		*) echo "o fechamento em ondas não terminou; o bootout fecha o resto de uma vez." ;; \
	esac
	@launchctl bootout "gui/$$(id -u)/$(LABEL)" || true
	@for i in $$(seq $(RESTART_WAIT)); do launchctl print "gui/$$(id -u)/$(LABEL)" > /dev/null 2>&1 || break; sleep 1; done; \
	if launchctl print "gui/$$(id -u)/$(LABEL)" > /dev/null 2>&1; then \
		echo "o argosd antigo não saiu em $(RESTART_WAIT) s; nada foi recarregado."; exit 1; \
	fi
	@[ -z "$(SWEEP)" ] || "$(ARGOSD)" pending sweep "$(SWEEP)" || echo "a limpeza das Pendências do Argos não rodou; o argosd volta assim mesmo."
	@launchctl bootstrap "gui/$$(id -u)" "$(PLIST)" || { echo "o argosd não voltou: rode make install-daemon"; exit 1; }
	@echo "argosd reiniciado com $(ARGOSD)."

# The same guard, first: from an Argos terminal the bootout ends it before the rest is removed.
# Then the pause's, alive or not: no start follows an uninstall to continue what the pause stopped,
# so the way out is a restart (with argosd gone, its start continues them) and the resume.
uninstall: ## Stop argosd (every open session closes, after "remover" typed back), remove the LaunchAgent and the app; ~/.argos stays; run it in iTerm
	@[ -z "$${ARGOS_SESSION:-}$${ARGOS_TERMINAL:-}" ] || { echo "Rode no iTerm: num terminal do Argos, o bootout fecha este terminal, e a remoção para no meio."; exit 1; }
	@[ ! -e "$(ARGOS_DIR)/paused.json" ] || { echo "As sessões estão pausadas: rode make restart-daemon (com o argosd parado ele solta o que a pausa parou) e retome na janela antes de remover."; exit 1; }
	@if launchctl print "gui/$$(id -u)/$(LABEL)" > /dev/null 2>&1; then \
		$(call confirm_close,remover); \
		launchctl bootout "gui/$$(id -u)/$(LABEL)"; \
	fi
	rm -f "$(PLIST)"
	rm -rf "/Applications/Argos.app"
	@echo "argos removido. O estado em ~/.argos fica onde está."

clean: ## Stop the frontend container and remove build artifacts (never touches ~/.argos)
	docker compose down
	$(CARGO) cargo clean
	rm -rf "$(CURDIR)/build" "$(CURDIR)/.svelte-kit"

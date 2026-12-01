# Argos

Argos is a desktop app for people who run many [Claude Code](https://claude.com/claude-code) sessions at once. One window holds a rail with every session on the left, the terminal of the session you picked in the middle, and a reading column on the right. Switching sessions switches the terminal and the column together, and the session you left keeps running.

The sessions do not live in the window. They live in a small background process, `argosd`, the way tmux sessions live in the tmux server. Closing the window, updating the app or a crash of the window ends no session.

The name comes from Argus Panoptes, the giant with a hundred eyes who saw everything at once.

> **Status.** Argos is used every day on macOS, but it is young and grew inside one person's setup. Its interface speaks Brazilian Portuguese only, for now. macOS is the supported platform; Windows and Linux builds exist and are in testing (see [Install](#install)). Everything that comes from the author's own tools is optional, and listed in [Optional integrations](#optional-integrations).

## What it does

- **A rail of sessions.** Each session has a name, a folder, a state (working, waiting for you, idle, in the background, asleep, closed) and its Claude Code conversation. Cmd+1…9 picks one; Cmd+N opens a new one; a closed session keeps its row for 7 days with a "resume" that brings the same conversation back.
- **A real terminal per session.** xterm.js drawn with WebGL, with the screen and its history kept by `argosd`, so a window that reconnects redraws every session as it was.
- **A reading column.** Your requests, a shell per row (the column terminal), and documents or pictures a session points at, each in a tab of that session.
- **Pieces drawn in the terminal.** Callouts, tables, charts and commands in an answer are drawn as cards, with copy buttons; a command can be placed at the column shell's prompt with one click, and never runs without your Enter.
- **Tools for the sessions themselves.** `argosd mcp` is an MCP server that lets a session list, read, open and end the other sessions of its own profile, leave a reminder for later, and send a note to a session that is asleep.
- **Profiles.** Sessions are grouped by profile (a set of folders and a Claude Code account). The rail shows one profile at a time.

## The two pieces

```mermaid
flowchart LR
  W["Argos window<br/>(Tauri 2, Svelte 5, xterm.js)"] -- "Unix socket<br/>~/.argos/argosd.sock" --> D["argosd<br/>(Rust, LaunchAgent)"]
  D -- "one PTY each" --> S1["claude (session 1)"]
  D --> S2["claude (session 2)"]
  D --> T["zsh (column terminal)"]
  C["a session's MCP tools<br/>(argosd mcp, stdio)"] -- "same socket" --> D
```

| Piece | Folder | What it is |
|---|---|---|
| `argosd` | `daemon/`, rules in `core/` | The background process. It owns every session's pseudo-terminal, keeps each screen, the session registry in `~/.argos/`, and the socket. On macOS it starts at login through a LaunchAgent. |
| The window | `src-tauri/` (shell), `src/` (interface) | A view of `argosd`. It never owns a terminal: it attaches to the sessions and draws them. |
| `core` | `core/` | Every rule, with no IO: names, how a session is launched, what a link opens, the socket protocol. Each rule has tests. |
| `argos-session` | `plugin/argos-session/` | A Claude Code plugin: it reports each session's state and finished turns to `argosd` and declares the `argosd mcp` server. The window installs it into a profile's account on that profile's first session. |

Updating the window (`make install`) closes nothing. Updating `argosd` is a separate, explicit step (`make restart-daemon`), because restarting it closes every session; they come back to the rail as closed, ready to resume.

## Install

### macOS

macOS 14 or newer. Tested on Apple Silicon only. You build it on your own Mac, so macOS shows no "unidentified developer" warning.

You need:

- the Xcode Command Line Tools: `xcode-select --install`;
- Rust through [rustup](https://rustup.rs), 1.90 or newer;
- the Tauri CLI: `cargo install tauri-cli --version "^2"`;
- Docker with `docker compose` (Docker Desktop, OrbStack, or Colima with the compose plugin), or Node 22 or newer;
- Claude Code installed and logged in, and found by a login zsh started from an empty environment, which is how sessions are born. The last line this prints must be a path or `claude`:

  ```sh
  env -i HOME="$HOME" USER="$USER" PATH=/usr/bin:/bin:/usr/sbin:/sbin TERM=xterm-256color /bin/zsh -l -i -c 'command -v claude'
  ```

Then:

```sh
git clone https://github.com/vinimlo/argos.git && cd argos
make install-daemon      # argosd into ~/.argos/bin, with its LaunchAgent
make install             # the window, into /Applications/Argos.app
```

Without Docker, the last line is `make install UI=host`. The first build takes a few minutes, and `target/` grows to about 9 GB.

Open Argos from `/Applications`. Cmd+N asks for a folder and a name. Use Perfis → Novo perfil… to make a profile with your own folders and Claude Code account; a profile made in the window gets its own coordinating session (the "central") and the `argos-session` plugin.

`make install-daemon` signs `argosd` by hash only. That matters only if you grant `argosd` macOS permissions (Accessibility, Screen Recording), which would then drop on every install; `make signing-identity`, run once, creates a self-signed identity so they stick.

To update: `git pull`, `make install`, and reopen the window. When the pull changed `core/`, `daemon/` or `launchd/`, also run `make install-daemon` and `make restart-daemon` from a terminal outside Argos (it asks you to type `reiniciar`, because every session closes).

To remove: `make uninstall`, from a terminal outside Argos, takes out the app and the LaunchAgent; the registry in `~/.argos` stays until you delete it.

### Windows

In testing, not released. A native build, with a named pipe in place of the Unix socket and an NSIS installer, is made by `.github/workflows/windows.yml` with the `standalone` feature (below). Running sessions on extra Claude Code accounts when one account's quota runs out is not part of Argos: it is its own project, [ondeck](https://github.com/vinimlo/ondeck).

### Linux

In testing, not released. An AppImage that installs without root is made by `.github/workflows/linux.yml`.

## Build from source

| Command | What it does |
|---|---|
| `make help` | Every target, with one line each |
| `make dev` | The interface in Docker (Vite on port 5185) and the window in Tauri dev mode, attached to `make dev-daemon` |
| `make dev-daemon` | A development `argosd` in the foreground, with its own `ARGOS_HOME` (`~/.argos-dev`); it never touches `~/.argos` |
| `make test` | Rust tests (`core`, `argosd`, the window shell), vitest and svelte-check in the container, and the Makefile targets against stand-ins |
| `make lint` | clippy with warnings as errors and `cargo fmt --check` |
| `make test-plugin` | Validates and tests the `argos-session` plugin in Claude Code's own engine |
| `make build` / `make install` | The app bundle, and its copy to `/Applications` (signed ad hoc, with the hardened runtime) |
| `make install-daemon` / `make restart-daemon` | `argosd` and its LaunchAgent; the restart closes every session and asks for confirmation |
| `make uninstall` | Removes the app and the LaunchAgent; `~/.argos` stays |
| `make clean` | Stops the container and removes build output |

`cargo` runs on the host. `npm`, `vite`, `vitest` and `svelte-check` run only inside the `frontend` container (`UI=host` is the one exception, for a Mac without Docker). `make compare` puts the real interface beside approved mockups; the main mockup is not in this repository, so a fresh clone cannot run it as is.

## Security model

In plain words:

- **No network port.** `argosd` listens on a Unix socket only, `~/.argos/argosd.sock`, mode `0600`, in a `0700` folder. Nothing listens on TCP. The registry and the other state files are `0600` and written atomically.
- **Only you, and only on this Mac.** The socket is reachable by processes of your own user. Argos does not try to defend you from a program you already run as yourself; it guards the easy paths.
- **The window lock.** The column terminal (a real shell) answers only the Argos window. `argosd` checks three things on every terminal request: the process on the other end of the socket is the window's binary at the path `argosd` was started with, the request carries a random nonce that only that connection's handshake gave, and the process is still the same one. Any other client (a script, a session, `argosd mcp`) is refused. The installed window is signed with the hardened runtime, which blocks library injection and debugger attach while SIP is on. This is a lock on the easy path, not a wall: a program running as you can re-sign or replace the app.
- **Nothing runs by itself.** A command from an answer goes to the shell's prompt as a bracketed paste, never with Enter. A one-click `open` from an answer opens only known document types; scripts, installers and anything executable are only revealed in Finder.
- **Logs carry events, never content.** `argosd` logs that a session opened or closed, never what you typed or what a session printed. The recent output it keeps to redraw a screen lives in memory only.
- **Your account stays yours.** Sessions are plain `claude` processes started through your login shell, with your own Claude Code login. Argos never reads or stores an API key, and never reads the content of Claude Code's internal transcript files (it only checks that a conversation's file exists before offering to resume it).
- **Network.** `argosd` listens on no TCP port. What Argos itself reaches is on the loopback, and each piece is optional (below). Without those services, nothing leaves the machine except what Claude Code itself sends.

## Optional integrations

Argos grew inside one person's workspace, and some features talk to tools that are not part of this repository. You need none of them: without each one, Argos runs and says what is missing.

| Integration | What it is | Without it |
|---|---|---|
| **A local reading service** on `http://localhost:3200` | The author's reading app, which serves documents and some pages of the reading column. | The column shows Argos's own lenses (Pendências, the column terminal, and a Panorama of what Argos knows). `ARGOS_DUCKOS_ADDR=off` also stops the MCP tools from asking it. |
| **An external profiles table** (`~/.config/perfis/`) | The author's profile manager: profiles, their labels and an optional "company" of sectors and posts. | Argos reads its own table, `~/.argos/profiles.json` ([format](docs/profiles-json.md)), which the window writes when you create a profile. With no table at all there is one profile and no central. |
| **The central's role file** | A written role for the coordinating session, kept in the author's workspace. | A profile made in the window uses the role embedded in Argos (`daemon/assets/central.md`). |
| **Janus** (`~/.janus/sessions`) | An older state reporter for Claude Code sessions. | The `argos-session` plugin reports state. |
| **An MCP hub** on `127.0.0.1:4120` | A central's shell waits up to 60 s for its health check before it starts Claude Code. | `ARGOS_HUB_HEALTH=off` skips the wait. |
| **The phone** (`ARGOS_REMOTE_RP_ID`, `ARGOS_REMOTE_ORIGIN`) | Confirmations answered from a phone with a passkey, through a relay that is not in this repository. | Off unless both are set (`REMOTE_RP_ID` and `REMOTE_ORIGIN` in `~/.argos/make.env`, read by `make install-daemon`); every confirmation stays in the window. |
| **`ARGOS_WORKSPACE`** (default `~/workspace`) | The folder of the default profile's central, and the folder the New session dialog suggests. | Pick another folder in the dialog, or set the variable. |
| **The pieces vocabulary** | The plugin teaches sessions a way of writing callouts and status lines, in Portuguese, that Argos draws as cards. | `ARGOS_VOCABULARY=off`: sessions write as they always do, and fewer cards are drawn. |

The `standalone` cargo feature (`cargo build -p argos --features standalone`, the one the Windows build uses) leaves out the central, the MCP hub, the reading service, the Panorama and the profiles menu.

## Contributing

The rules of the codebase, for people and coding agents alike, are in [AGENTS.md](AGENTS.md) and the topic files under [docs/agentes/](docs/agentes/), in Portuguese: where each rule lives, what each piece may not do, the commands, and the conventions (a new rule in `core` comes with its test first; code, identifiers and commit messages in English; interface text in Portuguese). The usage documentation in [docs/](docs/) is in Portuguese too: the install guide ([LEIAME.md](docs/LEIAME.md)), the profiles file format and the plugin manifest.

Every change goes through a pull request.

## License

Argos is licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE) for the third-party parts it bundles, such as the Newsreader and Literata fonts, which are under the SIL Open Font License 1.1.

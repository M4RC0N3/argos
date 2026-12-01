<script lang="ts" module>
	/**
	 * What the pane says for argosd's NOT_THE_WINDOW (`$lib/shell`): only a new connection of the
	 * window may be read as it.
	 */
	export const REOPEN = 'Reabra a janela do Argos para usar o terminal.';
	/** What the pane says once a shell that lived no longer does. */
	export const SHELL_CLOSED = 'O terminal fechou. Uma tecla abre outro.';
	/**
	 * What a take that failed on its way says (a request that threw): the window shell's own phrase
	 * for a request with no answer (`src-tauri/src/client.rs`), since whether the line landed is
	 * not known.
	 */
	export const NO_ANSWER = 'O processo de fundo não respondeu.';
</script>

<script lang="ts">
	// The column terminal: each row's shell (his own zsh, hosted by argosd), in one xterm per row
	// that has shown its Terminal or was handed a command, kept mounted and alive while the window
	// lives and argosd lists the row with a terminal; only the chosen row's is visible. A shell
	// opens (`terminal_open`, born if none lives) the first time its row shows the Terminal, at a
	// command taken to it unless it is already attached and alive (`take`), and at his key whenever
	// no shell takes his keys, except under REOPEN; it opens again, only while argosd lists it alive,
	// at the first list of each new connection and when the page let its output go (a redraw),
	// a redraw only once that first list came, or this connection opened it. A screen resets the
	// xterm and writes the kept screen, output writes on. Never a WebGL renderer nor the reading's
	// pieces: it is a shell, drawn by the DOM, and the few WebGL contexts of the page stay with the
	// sessions (spec 2026-11-10, "Memória").
	//
	// Argosd's list says whether a row's shell lives (`terminal.open`): a key to a dead shell
	// vanishes, and the end of its output may never come, so the list decides, never the stream. A
	// shell that lived and no longer does says so, and his next key opens another instead of going
	// to the dead one.
	import { onDestroy, tick, untrack } from 'svelte';
	import { Terminal } from '@xterm/xterm';
	import { FitAddon } from '@xterm/addon-fit';
	import { Unicode11Addon } from '@xterm/addon-unicode11';
	import '@xterm/xterm/css/xterm.css';

	import { NO_SESSION, OLD_DAEMON } from '$lib/column';
	import { clipboardKey, keyAction, shellKeys } from '$lib/keys';
	import { ctrlKeys } from '$lib/platform';
	import { SETTLE_MS, settled } from '$lib/layout';
	import type { Link } from '$lib/links';
	import { byBirth } from '$lib/rail';
	import { NOT_THE_WINDOW, TERMINAL_BUSY } from '$lib/shell';
	import type { SessionsStore } from '$lib/stores/sessions';
	import { attachLinks } from '$lib/terminalLinks';
	import { SHELL_OPTIONS } from '$lib/theme';
	import { encodeBase64, type Transport } from '$lib/transport';
	import type { SessionView } from '$lib/types';

	interface Props {
		store: SessionsStore;
		transport: Transport;
		/**
		 * The store's `sessions`, the very array it holds, never a filtered or derived one: a new
		 * array is read as a new list from argosd, which says whose shells live.
		 */
		sessions: SessionView[];
		selectedKey: string | null;
		/**
		 * The column shows the Terminal: the chosen row's shell opens the first time it does, and is
		 * visible only then (a visible host would show through the column's hidden pane).
		 */
		shown: boolean;
		attachTick: number;
		home: string;
		/** A link that goes to the reading column. */
		onRead: (path: string) => void;
	}

	let { store, transport, sessions, selectedKey, shown, attachTick, home, onRead }: Props = $props();

	type Entry = {
		term: Terminal;
		fit: FitAddon;
		/** The `attachTick` of its last open: a new connection has no shell attached. */
		tick: number;
		/** Argosd's list, or the window's own open, says a shell lives for the row. */
		alive: boolean;
		/** How many times its shell was seen closing: an open asked before one does not undo it. */
		closes: number;
		/** Its last open; while `opening`, a key or `take` waits for it instead of asking again. */
		asked: Promise<string | null> | null;
		opening: boolean;
		/** A redraw came while its open was on its way: one more open after it. */
		again: boolean;
		/** The size argosd last heard from it, by an open or a resize. */
		sent: { cols: number; rows: number };
		/** Writes xterm has not finished; told done when the xterm goes, so none is lost. */
		writing: Set<() => void>;
	};
	const entries = new Map<string, Entry>();
	/** What a row's pane says over its shell: SHELL_CLOSED, REOPEN, or argosd's refusal to open it. */
	let said = $state<Record<string, string>>({});
	/**
	 * The rows that showed their Terminal, or were handed a command: each keeps its xterm while
	 * argosd lists it with a terminal.
	 */
	let opened = $state<string[]>([]);
	/** The rows with a take on its way: a second one hears TERMINAL_BUSY, so a command lands once. */
	const taking = new Set<string>();

	const mounted = $derived(byBirth(sessions.filter((s) => s.terminal && opened.includes(s.key))));
	const selected = $derived(sessions.find((s) => s.key === selectedKey) ?? null);
	/** What shows instead of a shell: no row chosen, or a row from an argosd older than the shell. */
	const missing = $derived(!selected ? NO_SESSION : !selected.terminal ? OLD_DAEMON : null);
	const notice = $derived(selected?.terminal ? said[selected.key] : undefined);

	const listed = (key: string) => sessions.find((s) => s.key === key)?.terminal?.open === true;

	function say(key: string, line: string | null) {
		if ((said[key] ?? null) === line) return;
		const next = { ...said };
		if (line) next[key] = line;
		else delete next[key];
		said = next;
	}

	/** A row's keys reach its shell: one lives, and the window was not refused it. */
	const takesKeys = (key: string) => entries.get(key)?.alive === true && said[key] === undefined;

	// Registered before any xterm mounts, so no screen can arrive with nobody to take it. The store
	// is the page's one store for the window's whole life.
	// svelte-ignore state_referenced_locally
	const stopListening = store.onShellData((key, bytes, kind) => {
		const entry = entries.get(key);
		if (!entry) return;
		// The reset goes in the stream (ESC c is xterm's own), after what xterm still has to write.
		if (kind === 'screen') entry.term.write('\x1bc');
		return new Promise<void>((done) => {
			entry.writing.add(done);
			entry.term.write(bytes, () => {
				entry.writing.delete(done);
				done();
			});
		});
	});
	onDestroy(stopListening);
	// svelte-ignore state_referenced_locally
	const stopRedraw = store.onShellRedraw((key) => {
		const entry = entries.get(key);
		if (!entry) return;
		// The open on its way, the first of a shell never born too, may have sent its screen before
		// the output was let go: one more after it, sent only if that open found a shell for his keys.
		if (entry.opening) entry.again = true;
		// Between a new connection and its first list, `alive` is the list from before it, and the
		// shell may have died with that argosd: unless this connection opened it, the redraw is
		// dropped, and the first list decides; its open brings the screen back.
		else if (entry.alive && entry.tick === attachTick) void open(key, entry);
	});
	onDestroy(stopRedraw);

	/**
	 * The row's shell, born if none lives, attached at the xterm's size: argosd's refusal, or null.
	 * A request that throws is a refusal too (NO_ANSWER), so the open ends and the next one asks.
	 */
	function open(key: string, entry: Entry): Promise<string | null> {
		if (entry.opening && entry.asked) return entry.asked;
		entry.opening = true;
		entry.tick = attachTick;
		const closes = entry.closes;
		const { cols, rows } = entry.term;
		entry.sent = { cols, rows };
		const asked = store.shellOpen(key, cols, rows).catch(() => NO_ANSWER).then((error) => {
			entry.opening = false;
			const again = entry.again;
			entry.again = false;
			if (entries.get(key) !== entry) return error;
			if (error) say(key, error === NOT_THE_WINDOW ? REOPEN : error);
			// A shell seen closing while this was asked is not one it opened.
			else if (entry.closes === closes) {
				entry.alive = true;
				say(key, null);
			}
			if (takesKeys(key)) {
				// The open after a redraw carries the size; without one, a size that came while this
				// was on its way went nowhere, and the shell has the one this carried.
				if (again) void open(key, entry);
				else if (entry.term.cols !== entry.sent.cols || entry.term.rows !== entry.sent.rows) resize(key, entry);
			}
			return error;
		});
		entry.asked = asked;
		return asked;
	}

	/** The xterm's size, to its shell. */
	function resize(key: string, entry: Entry) {
		const { cols, rows } = entry.term;
		entry.sent = { cols, rows };
		store.shellResize(key, cols, rows);
	}

	/** What xterm sends by itself when the keyboard comes or goes, if a program asked: not a key of his. */
	const FOCUS_REPORTS = ['\x1b[I', '\x1b[O'];

	/**
	 * His keys to a row's shell. With none alive (closed, or never opened), a key opens one and goes
	 * nowhere itself; a window argosd refused stays refused until it connects again.
	 */
	function typed(key: string, data: string) {
		const entry = entries.get(key);
		if (!entry) return;
		if (takesKeys(key)) store.shellInput(key, encodeBase64(data));
		else if (said[key] !== REOPEN && !FOCUS_REPORTS.includes(data)) void open(key, entry);
	}

	/** How long a line of why something did nothing stays over the shell. */
	const SAID_MS = 5000;

	/** Why the last Cmd+click opened nothing, for a few seconds. */
	let linkError: string | null = $state(null);
	let linkErrorTimer: ReturnType<typeof setTimeout> | undefined;
	onDestroy(() => clearTimeout(linkErrorTimer));

	/** Opens a link of a row's shell, from the row's folder (where the shell was born). */
	function openLink(key: string, link: Link) {
		const session = sessions.find((s) => s.key === key);
		void transport.openLink(link, session?.cwd ?? home, session?.folders ?? []).then(({ read, error }) => {
			clearTimeout(linkErrorTimer);
			linkError = error;
			if (error) linkErrorTimer = setTimeout(() => (linkError = null), SAID_MS);
			if (read) onRead(read);
		});
	}

	/** Why the last take of a row placed nothing, over that row's shell only, for as long as a link's error. */
	let refused = $state.raw<{ key: string; text: string } | null>(null);
	let refusedTimer: ReturnType<typeof setTimeout> | undefined;
	onDestroy(() => clearTimeout(refusedTimer));
	// Like the pane's phrase: none over a row from an argosd older than the terminal.
	const refusal = $derived(refused && refused.key === selectedKey && selected?.terminal ? refused.text : null);

	/**
	 * A take's refusal, in a line of its own under what the pane says: never a second line for
	 * what it already says (REOPEN, OLD_DAEMON, argosd's refusal to open the shell).
	 */
	function refuse(key: string, text: string) {
		const row = sessions.find((s) => s.key === key);
		if (!row || text === (row.terminal ? said[key] : OLD_DAEMON)) return;
		clearTimeout(refusedTimer);
		refused = { key, text };
		refusedTimer = setTimeout(() => (refused = null), SAID_MS);
	}

	/** The xterm of one row's shell, on its host element, for as long as the element lives. */
	function shell(host: HTMLElement, key: string) {
		const term = new Terminal(SHELL_OPTIONS);
		const fit = new FitAddon();
		term.loadAddon(fit);
		term.loadAddon(new Unicode11Addon());
		term.unicode.activeVersion = '11';
		term.open(host);
		fit.fit();
		const entry: Entry = {
			term,
			fit,
			tick: attachTick,
			alive: listed(key),
			closes: 0,
			asked: null,
			opening: false,
			again: false,
			sent: { cols: term.cols, rows: term.rows },
			writing: new Set()
		};
		// The window's own keys (Cmd+1…9, Cmd+N) never reach the shell; the editing keys go as iTerm
		// sends them, and everything else (Enter with any modifier too) as xterm sends it.
		term.attachCustomKeyEventHandler((e) => {
			if (keyAction(e) !== null) return false;
			// Copy and paste with Ctrl, on Windows and Linux (`clipboardKey`): a paste is left to the browser, whose paste event xterm sends on. The
			// Mac asks nothing here.
			const clip = ctrlKeys ? clipboardKey(e, term.hasSelection(), true) : null;
			if (clip === 'copy' && e.type === 'keydown') {
				e.preventDefault();
				void navigator.clipboard.writeText(term.getSelection());
				term.clearSelection();
			}
			if (clip !== null) return false;
			const bytes = shellKeys(e);
			if (bytes === null) return true;
			if (e.type === 'keydown') {
				e.preventDefault();
				typed(key, bytes);
			}
			return false;
		});
		term.onData((data) => typed(key, data));
		// Mouse reports in the old X10 encoding come as one character per byte.
		term.onBinary((data) => {
			if (takesKeys(key)) store.shellInput(key, btoa(data));
		});
		// With no shell to take it, the size goes with the next open.
		term.onResize(() => {
			if (takesKeys(key)) resize(key, entry);
		});
		// Cmd+click, the underline under Cmd and OSC 8 links, as in the sessions' terminals.
		const links = attachLinks(term, host, (link) => openLink(key, link));
		const scrolled = term.onScroll(() => links.clear());
		entries.set(key, entry);
		void open(key, entry);
		return {
			destroy() {
				links.dispose();
				scrolled.dispose();
				entries.delete(key);
				for (const done of entry.writing) done();
				term.dispose();
			}
		};
	}

	// The chosen row's shell opens the first time its Terminal shows; its xterm stays after.
	$effect(() => {
		const key = shown && selected?.terminal ? selected.key : null;
		if (key && !untrack(() => opened.includes(key))) opened = [...untrack(() => opened), key];
	});

	// Each list argosd sends says whose shells live. A shell that lived and no longer does closed
	// (he typed `exit`, or argosd stopped): its pane says so over any other phrase but REOPEN (that
	// window's keys open nothing until it connects again), and it opens only at his next key. At a
	// new connection nothing is attached, and the first list decides: a shell it says lives opens
	// again, whatever its pane said; one it says does not is never opened (an open would birth
	// one), and its pane says it closed, whatever it said before. The list held when the
	// connection comes is the one from before it, and a shell it says lives may have died with an
	// argosd that restarted; argosd sends its list right after the window's hello.
	let heardList: SessionView[] | null = null;
	$effect(() => {
		const list = sessions;
		if (list === heardList) return;
		heardList = list;
		untrack(() => heard(list));
	});
	function heard(list: SessionView[]) {
		// A row that left the rail, or came from an argosd older than the terminal, takes its xterm
		// with it (`mounted`) and leaves nothing behind: back with a terminal, it gets one again only
		// when its Terminal shows, never by itself.
		const hosted = new Set(list.filter((s) => s.terminal).map((s) => s.key));
		if (opened.some((key) => !hosted.has(key))) opened = opened.filter((key) => hosted.has(key));
		if (Object.keys(said).some((key) => !hosted.has(key))) {
			said = Object.fromEntries(Object.entries(said).filter(([key]) => hosted.has(key)));
		}
		if (refused && !hosted.has(refused.key)) {
			clearTimeout(refusedTimer);
			refused = null;
		}
		for (const [key, entry] of entries) {
			if (!hosted.has(key)) continue;
			const alive = list.find((s) => s.key === key)?.terminal?.open === true;
			if (alive && !entry.alive) {
				entry.alive = true;
				if (said[key] === SHELL_CLOSED) say(key, null);
			} else if (!alive && entry.alive) {
				entry.alive = false;
				entry.closes += 1;
				if (said[key] !== REOPEN) say(key, SHELL_CLOSED);
			}
			if (entry.tick === attachTick) continue;
			if (alive) void open(key, entry);
			else say(key, SHELL_CLOSED);
		}
	}

	// Every xterm has the column's size, so a switch never resizes a shell, and a phrase lies over
	// the shells instead of above them, so one that comes or goes changes no size either. A resize
	// reaches them once it stops: each step of a drag would redraw every shell, for a size it leaves.
	let stack: HTMLElement | undefined = $state();
	$effect(() => {
		if (!stack) return;
		const fit = settled(() => {
			for (const entry of entries.values()) entry.fit.fit();
		}, SETTLE_MS);
		const observer = new ResizeObserver(() => fit.call());
		observer.observe(stack);
		return () => {
			fit.cancel();
			observer.disconnect();
		};
	});

	/** The keys to an xterm, never under an inert window (Ver todas open or in flight). */
	function keysTo(term: Terminal | undefined) {
		if (term && !term.element?.closest('[inert]')) term.focus();
	}

	/** The chosen row's shell takes the keyboard. */
	export function focus() {
		if (selectedKey) keysTo(entries.get(selectedKey)?.term);
	}

	/**
	 * A command at the prompt of a row's shell, never run (`terminal_place`, with no Enter). The
	 * row gets its xterm if it never showed its Terminal, and its shell opens before the placement,
	 * born if none lives, since argosd places only in a live shell; a shell already attached and
	 * alive is placed at once, with no open and no screen sent again. One take at a time per
	 * row: another while one is on its way hears TERMINAL_BUSY and sends nothing. The refusal's
	 * phrase (REOPEN for a window argosd does not read as the window), or null once placed.
	 *
	 * It never rejects: a request that throws on the way says NO_ANSWER. A refusal is said over
	 * the row's shell (`refuse`), unless the take is `quiet`: a card's, which says its own; a line
	 * that lands lifts a refusal said before it was asked, and never one that came while it was on
	 * its way (a second take's TERMINAL_BUSY). Every await on the way ends: the store's requests
	 * within the window shell's limit (`REPLY_WITHIN`).
	 */
	export async function take(key: string, text: string, quiet = false): Promise<string | null> {
		const before = refused;
		let answer: string | null;
		try {
			answer = await place(key, text);
		} catch {
			answer = NO_ANSWER;
		}
		if (answer) {
			if (!quiet) refuse(key, answer);
		} else if (refused !== null && refused === before && refused.key === key) {
			clearTimeout(refusedTimer);
			refused = null;
		}
		return answer;
	}

	/** The take itself, which may throw on the way: argosd's refusal, or null once placed. */
	async function place(key: string, text: string): Promise<string | null> {
		const row = sessions.find((s) => s.key === key);
		// A row off the window's list has no xterm and no shell: argosd says why.
		if (!row) return store.shellPlace(key, text);
		if (!row.terminal) return OLD_DAEMON;
		if (taking.has(key)) return TERMINAL_BUSY;
		taking.add(key);
		try {
			const fresh = !opened.includes(key);
			if (fresh) {
				opened = [...opened, key];
				await tick();
			}
			const entry = entries.get(key);
			// The row left the rail, or came back from an argosd older than the terminal, while its
			// xterm was mounting.
			if (!entry) {
				const now = sessions.find((s) => s.key === key);
				return !now ? store.shellPlace(key, text) : now.terminal ? TERMINAL_BUSY : OLD_DAEMON;
			}
			// A shell the list says lives, attached on this connection with nothing said over it, is
			// placed at once: an open would send its whole screen again and reset the xterm under what
			// he was reading. One that died an instant before hears TERMINAL_BUSY, and none is born.
			const attached = !fresh && takesKeys(key) && listed(key) && entry.tick === attachTick && !entry.opening;
			if (!attached) {
				// An xterm that just mounted asked for its shell: that open, answered or not, is this one's.
				const refused = await (fresh && entry.asked ? entry.asked : open(key, entry));
				if (refused) return refused === NOT_THE_WINDOW ? REOPEN : refused;
			}
			const placed = await store.shellPlace(key, text);
			return placed === NOT_THE_WINDOW ? REOPEN : placed;
		} finally {
			taking.delete(key);
		}
	}
</script>

<section class="shell" aria-label="Terminal da coluna">
	<div class="stack" bind:this={stack}>
		{#each mounted as s (s.key)}
			<div
				class="host"
				class:shown={shown && s.key === selectedKey}
				class:closed={said[s.key] === SHELL_CLOSED}
				use:shell={s.key}
			></div>
		{/each}
		{#if missing}
			<p class="line">{missing}</p>
		{/if}
		{#if notice || linkError || refusal}
			<div class="over">
				{#if notice}
					<p class="said" class:quiet={notice === SHELL_CLOSED} role="status">{notice}</p>
				{/if}
				{#if linkError}
					<p class="said" role="status">{linkError}</p>
				{/if}
				{#if refusal}
					<p class="said" role="status">{refusal}</p>
				{/if}
			</div>
		{/if}
	</div>
</section>

<style lang="scss">
	.shell {
		display: flex;
		flex-direction: column;
		height: 100%;
		min-width: 0;
		min-height: 0;
	}

	.stack {
		position: relative;
		flex: 1;
		min-height: 0;
		// Clipped, never hidden: a hidden box still scrolls when asked (an accent composed at the
		// right edge scrolled the main terminal sideways, 02/11).
		overflow: clip;
	}

	// Over the top of the shell, on the sheet's own color: a phrase that comes or goes takes no
	// height from the shells, so none of them is resized for it.
	.over {
		position: absolute;
		top: 0;
		right: 0;
		left: 0;
		z-index: 20;
		background: var(--sheet);
		border-bottom: 1px solid var(--line);
		pointer-events: none;
	}

	.said {
		margin: 0;
		padding: 9px 16px;
		font-size: 14px;
		line-height: 1.4;
		color: var(--wait);

		&.quiet {
			color: var(--soft);
		}
	}

	.host {
		position: absolute;
		inset: 8px 10px 10px 16px;
		visibility: hidden;

		&.shown {
			visibility: visible;
		}

		&.closed {
			opacity: 0.6;
		}

		// xterm sets its own cursor on the screen and the canvas: the pointer has to win over them.
		&:global(.on-link),
		&:global(.on-link) :global(*) {
			cursor: pointer !important;
		}

		:global(.underline) {
			position: absolute;
			inset: 0;
			z-index: 10;
			pointer-events: none;
		}

		:global(.underline > span) {
			position: absolute;
			height: 0;
			border-bottom: 1px solid var(--call);
		}
	}

	.line {
		max-width: 460px;
		margin: 0;
		padding: 64px 32px 0;
		font-size: 17px;
		line-height: 1.55;
		color: var(--soft);
	}
</style>

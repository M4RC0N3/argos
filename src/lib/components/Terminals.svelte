<script lang="ts">
	// A live xterm only for the chosen session and the last ones chosen before it (`liveKeys`,
	// 18/11: one live xterm per open session took the window's WebKit to 1.7 GB); among those,
	// choosing only changes which one is visible (the 28/10 test: 1–3 ms per switch). A chosen
	// closed session gets one too, to show the screen the background process kept of it. Choosing
	// any other session mounts its xterm, whose attach replays the screen and the history argosd
	// keeps. Every other open session keeps a screen only: an xterm never opened, with no history,
	// renderer or pieces, for Ver todas's cards and the paste of an answer. Each terminal, live or
	// screen, attaches when it is made, at every new connection (attachTick), when its session
	// opens again and when the shell asks it to redraw (it let output go while the page was
	// behind); a Screen resets it (scrollback included) and writes the kept screen, an Output
	// writes on. Each write resolves once xterm has written it: that is how the shell knows how far
	// behind the page is.
	import { ctrlKeys, keyName } from '$lib/platform';
	import { onDestroy, untrack } from 'svelte';
	import { get } from 'svelte/store';
	import { Terminal } from '@xterm/xterm';
	import { FitAddon } from '@xterm/addon-fit';
	import { Unicode11Addon } from '@xterm/addon-unicode11';
	import { WebglAddon } from '@xterm/addon-webgl';
	import { redrawOnFonts } from '$lib/atlas';
	import { answerPaste, emptiesInput } from '$lib/column';
	import { gpuKeys, gpuMax, loseContext, touch, type Renderer } from '$lib/gpu';
	import '@xterm/xterm/css/xterm.css';

	import type { Keyboard } from '$lib/keyboard';
	import { SEND_NOW, clipboardKey, keyAction, terminalKeys } from '$lib/keys';
	import { SETTLE_MS, settled } from '$lib/layout';
	import { kept, liveKeys, pasted } from '$lib/live';
	import type { Link } from '$lib/links';
	import { VEIL_LINE, VEIL_OTHERS, VEIL_TITLE, takesKeys } from '$lib/pause';
	import { byBirth, paneNotice } from '$lib/rail';
	import { KEYS_LOST, KEYS_LOST_NOW, type SessionsStore } from '$lib/stores/sessions';
	import { createPieceLayer, type PieceLayer } from '$lib/pieceLayer';
	import OldPages from './OldPages.svelte';
	import { isModifier, wantsBand } from '$lib/oldPages';
	import { countPage, startPageStats } from '$lib/pageStats';
	import { TERMINAL_PIECES } from '$lib/pieces';
	import { bufferLines, type TerminalPort } from '$lib/sync';
	import { attachLinks } from '$lib/terminalLinks';
	import { TERMINAL_OPTIONS } from '$lib/theme';
	import { encodeBase64, type Transport } from '$lib/transport';
	import type { SessionView } from '$lib/types';

	interface Props {
		store: SessionsStore;
		transport: Transport;
		sessions: SessionView[];
		selectedKey: string | null;
		attachTick: number;
		home: string;
		connected: boolean;
		keysLost: string | null;
		/** A link that goes to the reading column. */
		onRead: (path: string) => void;
		/** The chosen session's terminal scrolled: the reading follows it when the terminal leads. */
		onScrolled?: () => void;
		/** The pointer came over the terminal, which then leads the scroll. */
		onPointerEnter?: () => void;
		/**
		 * Who has the keys (`keyboard.ts`): with the shell's, the chosen terminal never takes them by
		 * itself. What gives them back calls `focus()`.
		 */
		keyboard?: Keyboard;
		/**
		 * The terminal's word of a command in an answer shows (`.takes`, app.scss): the column is
		 * there and the chosen row's argosd hosts a shell. Only the chosen terminal is on screen.
		 */
		takes?: boolean;
		/**
		 * The terminal's word pressed in a session's answer: the page takes the command to that row's
		 * shell, null once placed or the refusal's phrase, and never rejects. None, no word is built.
		 */
		onTake?: (key: string, text: string) => Promise<string | null>;
		/**
		 * "retomar esta" on the veil of a frozen session: the page takes that row out of the pause
		 * as it does its other acts, and the keys go back to the session's terminal after it (the
		 * button that had the click goes with the veil). None, the veil has no button.
		 */
		onResumeOne?: (key: string) => void;
	}

	let {
		store,
		transport,
		sessions,
		selectedKey,
		attachTick,
		home,
		connected,
		keysLost,
		onRead,
		onScrolled,
		onPointerEnter,
		keyboard = 'session',
		takes = false,
		onTake,
		onResumeOne
	}: Props = $props();

	/** What every session's xterm has, live or a screen only: what attaches and what is written. */
	type Screenful = {
		term: Terminal;
		tick: number;
		/** Writes xterm has not finished; told done when the terminal goes, so none is lost. */
		writing: Set<() => void>;
		/** How many screens it was given: an attach that errs after one came left a screen, not a hole. */
		screens: number;
	};
	type Entry = Screenful & {
		fit: FitAddon;
		open: boolean;
		/** Its WebGL renderer, while it is among the last chosen (`gpuKeys`); none, the DOM's. */
		webgl: WebglAddon | null;
		/** The reading's pieces painted in it (spec 2026-11-04); none with `TERMINAL_PIECES` off. */
		pieces: PieceLayer | null;
	};
	/** The live xterms, on the page. */
	const entries = new Map<string, Entry>();
	/** The other open sessions' screens: xterms never opened, with no history (`shade`). */
	const shadows = new Map<string, Screenful>();
	/** A session's xterm, the live one first. */
	const held = (key: string): Screenful | undefined => entries.get(key) ?? shadows.get(key);
	/**
	 * The sessions with an answer to a decision pasted in their input that he has not sent or cleared
	 * since: kept apart from the xterms, which come and go.
	 */
	const waiting = new Set<string>();
	/**
	 * What an attach answered instead of a screen (a closed session from an earlier life). A screen
	 * ends it: argosd sends the screen before the reply, so a reply that never came in time (the
	 * shell's "O processo de fundo não respondeu.") may follow a screen that is there, and the phrase
	 * stood over it, over his words, until the next attach (his screen of 13/11).
	 */
	let missing = $state<Record<string, string>>({});
	function screened(key: string) {
		if (!(key in missing)) return;
		const next = { ...missing };
		delete next[key];
		missing = next;
	}

	/** The sessions in the order he last chose them; one that closed or left the rail leaves it. */
	let recent = $state.raw<string[]>([]);
	/** The sessions that may have a live xterm: the open ones and the chosen one. */
	const candidates = $derived(sessions.filter((s) => s.open || s.key === selectedKey).map((s) => s.key));
	const live = $derived(new Set(liveKeys(recent, selectedKey, candidates)));
	const mounted = $derived(byBirth(sessions.filter((s) => live.has(s.key))));
	const selected = $derived(sessions.find((s) => s.key === selectedKey) ?? null);
	const isOpen = (key: string) => sessions.some((s) => s.key === key && s.open);
	/** What he types may go to it: open, and not frozen by the pause, whose tree takes nothing. */
	const typable = (key: string) => sessions.some((s) => s.key === key && s.open && takesKeys(s));
	/** The chosen session is frozen by the pause: a veil over its terminal, with its own way back. */
	const frozen = $derived(!!selected?.open && selected.paused === 'frozen');
	/** Other rows are in the pause too: the veil says they stay. */
	const othersPaused = $derived(sessions.some((s) => s.key !== selectedKey && s.paused));
	// The veil goes with the button that may have had the keys ("retomar esta" takes focus where a
	// click focuses a button): fallen to the body, they go back to the session's terminal at once,
	// not a frame later, which a page in the background may never draw.
	let wasFrozen = false;
	$effect(() => {
		const now = frozen;
		untrack(() => {
			const thawed = wasFrozen && !now;
			wasFrozen = now;
			const at = document.activeElement;
			if (thawed && keyboard === 'session' && (!at || at === document.body) && selectedKey) keysTo(entries.get(selectedKey)?.term);
		});
	});

	// Registered before any terminal mounts, so no screen can arrive with nobody to take it. The
	// store is the page's one store for the window's whole life.
	// svelte-ignore state_referenced_locally
	const stopListening = store.onTerminalData((key, bytes, kind) => {
		const own = entries.get(key);
		const entry = own ?? shadows.get(key);
		if (!entry) return;
		// The reset goes in the stream (ESC c is xterm's own reset), after the output xterm still
		// has to write: reset() at once would let that land above the new screen.
		if (kind === 'screen') {
			entry.screens += 1;
			screened(key);
			entry.term.write('\x1bc');
		}
		return new Promise<void>((done) => {
			entry.writing.add(done);
			entry.term.write(bytes, () => {
				entry.writing.delete(done);
				done();
				// A screen reset the buffer, and its pieces with it: read it whole.
				if (kind === 'screen') own?.pieces?.scan(true);
			});
		});
	});
	onDestroy(stopListening);
	// svelte-ignore state_referenced_locally
	const stopRedraw = store.onRedraw((key) => {
		const entry = held(key);
		if (entry) void attach(key, entry);
	});
	onDestroy(stopRedraw);
	// The page's counts of itself for the memory measurement, every 5 minutes: numbers only.
	const stopStats = startPageStats(
		() =>
			countPage({
				nodes: document.getElementsByTagName('*').length,
				live: [...entries.values()].map((e) => ({ lines: e.term.buffer.normal.length, pieces: e.pieces?.painted() ?? 0 })),
				screens: [...shadows.values()].map((s) => ({ lines: s.term.buffer.normal.length })),
				tabs: get(store).tabs,
				pages: document.querySelectorAll('.old-pages .page').length
			}),
		(stats) => transport.pageStats?.(stats)
	);
	onDestroy(stopStats);

	/** The size last sent of each session: a screen is born at it, so it never resizes a session nobody sees. */
	const sentSize = new Map<string, { cols: number; rows: number }>();

	async function attach(key: string, entry: Screenful) {
		entry.tick = attachTick;
		const { cols, rows } = entry.term;
		sentSize.set(key, { cols, rows });
		const before = entry.screens;
		const reply = await transport.request({ op: 'attach', key, cols, rows });
		if (held(key) !== entry) return;
		const next = { ...missing };
		delete next[key];
		// A refusal comes alone; an error after this attach's screen is a reply lost on the way.
		if (reply.error && entry.screens === before) next[key] = reply.error;
		missing = next;
	}

	/** Why the last Cmd+click opened nothing, for a few seconds. */
	let linkError: string | null = $state(null);
	let linkErrorTimer: ReturnType<typeof setTimeout> | undefined;
	onDestroy(() => clearTimeout(linkErrorTimer));

	/** Opens a link of a session's terminal; why it did not stays above the terminal a few seconds. */
	function openLink(key: string, link: Link) {
		const session = sessions.find((s) => s.key === key);
		void transport.openLink(link, session?.cwd ?? home, session?.folders ?? []).then(({ read, error }) => {
			clearTimeout(linkErrorTimer);
			linkError = error;
			if (error) linkErrorTimer = setTimeout(() => (linkError = null), 5000);
			if (read) onRead(read);
		});
	}

	/** His keyboard to a session, as xterm or the window's own keys send it. */
	/**
	 * The row whose band of old pages is open over its terminal (`OldPages`); null with none. It
	 * opens with a wheel up at the top of the terminal's lines, in the normal screen and with no
	 * program reading the mouse, and closes with a key he presses, another session or its own edge.
	 * Only a key of his: what xterm answers by itself through `onData` (the focus going and coming
	 * back, in the mode Claude Code turns on; its reports) never closes it.
	 */
	let bandKey = $state<string | null>(null);

	function bandWheel(e: WheelEvent) {
		if (bandKey || !selectedKey) return;
		const term = entries.get(selectedKey)?.term;
		if (!term) return;
		const buffer = term.buffer.active;
		if (buffer.type !== 'normal' || term.modes.mouseTrackingMode !== 'none') return;
		if (wantsBand(buffer.viewportY, e.deltaY)) bandKey = selectedKey;
	}

	function closeBand() {
		bandKey = null;
		if (selectedKey && keyboard === 'session') keysTo(entries.get(selectedKey)?.term);
	}

	$effect(() => {
		if (bandKey && bandKey !== selectedKey) bandKey = null;
	});

	/** The keys go back to the chosen terminal, after a click in the band that selected nothing. */
	function bandKeysBack() {
		if (selectedKey && keyboard === 'session') keysTo(entries.get(selectedKey)?.term);
	}

	function typed(key: string, data: string) {
		if (!typable(key)) return;
		if (emptiesInput(data)) waiting.delete(key);
		store.input(key, encodeBase64(data));
	}

	/** The xterm of one session, on its host element, for as long as the element lives. */
	function terminal(host: HTMLElement, key: string) {
		const term = new Terminal(TERMINAL_OPTIONS);
		const fit = new FitAddon();
		term.loadAddon(fit);
		term.loadAddon(new Unicode11Addon());
		term.unicode.activeVersion = '11';
		term.open(host);
		fit.fit();
		// The window's own keys (Cmd+1…9, Cmd+N) never reach the session. The text editing keys of
		// iTerm (Shift+Enter a new line, Option and Cmd with the arrows and Backspace) go as iTerm
		// sends them; everything else goes as xterm sends it.
		term.attachCustomKeyEventHandler((e) => {
			if (e.type === 'keydown' && bandKey === key && !isModifier(e)) bandKey = null;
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
			const bytes = terminalKeys(e);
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
			if (typable(key)) store.input(key, btoa(data));
		});
		term.onResize(({ cols, rows }) => {
			sentSize.set(key, { cols, rows });
			if (isOpen(key)) store.resize(key, cols, rows);
		});
		// Cmd+click, the underline under Cmd and OSC 8 links: what a link opens is this component's.
		const links = attachLinks(term, host, (link) => openLink(key, link));
		// What scrolls under a still mouse moves the link away from it; the chosen one's scroll leads the reading's.
		const scrolled = term.onScroll(() => {
			links.clear();
			if (key === selectedKey) onScrolled?.();
		});
		const entry: Entry = { term, fit, tick: attachTick, open: isOpen(key), writing: new Set(), webgl: null, pieces: null, screens: 0 };
		if (TERMINAL_PIECES)
			entry.pieces = createPieceLayer(
				term,
				() => sessions.find((s) => s.key === key)?.activity ?? null,
				undefined,
				// The second button of a lone code (a file's Finder, an open's abrir): what opens is the shell's to decide.
				(link) => openLink(key, link),
				// A command's terminal word, to this session's row: the page's function, read when pressed.
				onTake && ((text) => onTake!(key, text)),
				// A Para você or a Decisão sua drawn goes to argosd, which keeps the requests.
				(piece) => store.pendingSeen(key, piece)
			);
		entries.set(key, entry);
		measure();
		if (gpuKeys(recent, selectedKey, aliveKeys(), gpuMax(renderer)).includes(key)) gpuOn(entry);
		void attach(key, entry);
		if (key === selectedKey && keyboard === 'session') keysTo(term);
		return {
			destroy() {
				links.dispose();
				scrolled.dispose();
				gpuOff(entry);
				entry.pieces?.dispose();
				entries.delete(key);
				for (const done of entry.writing) done();
				term.dispose();
			}
		};
	}

	// A new connection has no attached terminal: every one attaches again, the screens too.
	$effect(() => {
		const tick = attachTick;
		for (const [key, entry] of entries) if (entry.tick !== tick) void attach(key, entry);
		for (const [key, shadow] of shadows) if (shadow.tick !== tick) void attach(key, shadow);
	});

	/** The live terminals' size, which the screens take: none before the first live one. */
	let size = $state.raw<{ cols: number; rows: number } | null>(null);
	function measure() {
		const entry: Entry | undefined = (selectedKey ? entries.get(selectedKey) : undefined) ?? entries.values().next().value;
		if (!entry) return;
		const { cols, rows } = entry.term;
		if (size?.cols !== cols || size?.rows !== rows) size = { cols, rows };
	}

	/**
	 * A session's screen with no live xterm: one never opened (no page, renderer, addon but the
	 * widths, pieces or history), at the size last sent of that session (the live one's for a
	 * session never sent one), so becoming a screen never resizes a session. It reads the output for `tail` and `answer`, and answers what
	 * the program asks of its terminal, as a hidden xterm did.
	 */
	function shade(key: string, live: { cols: number; rows: number }) {
		const at = sentSize.get(key) ?? live;
		const term = new Terminal({ ...TERMINAL_OPTIONS, scrollback: 0, cols: at.cols, rows: at.rows });
		term.loadAddon(new Unicode11Addon());
		term.unicode.activeVersion = '11';
		term.onData((data) => typed(key, data));
		term.onBinary((data) => {
			if (typable(key)) store.input(key, btoa(data));
		});
		term.onResize(({ cols, rows }) => {
			sentSize.set(key, { cols, rows });
			if (isOpen(key)) store.resize(key, cols, rows);
		});
		const shadow: Screenful = { term, tick: attachTick, writing: new Set(), screens: 0 };
		shadows.set(key, shadow);
		void attach(key, shadow);
	}
	function unshade(key: string) {
		const shadow = shadows.get(key);
		if (!shadow) return;
		shadows.delete(key);
		for (const done of shadow.writing) done();
		shadow.term.dispose();
	}
	onDestroy(() => {
		for (const key of [...shadows.keys()]) unshade(key);
	});
	// Each open session with no live xterm has a screen; one that becomes live, closes or leaves the
	// rail loses it. Whichever goes first, the attach of the one that comes replays the screen.
	$effect(() => {
		const want = new Set(sessions.filter((s) => s.open && !live.has(s.key)).map((s) => s.key));
		const at = size;
		untrack(() => {
			for (const key of [...shadows.keys()]) if (!want.has(key)) unshade(key);
			if (at) for (const key of want) if (!shadows.has(key)) shade(key, at);
		});
	});

	/**
	 * The keys to a terminal, never under an inert window (Ver todas open or in flight): a choice made
	 * there asks for them a frame later, mid-flight, and Chromium let the terminal take them under
	 * `inert` (02/11). The way back gives them (`onClosed`).
	 */
	function keysTo(term: Terminal | undefined) {
		if (term && !term.element?.closest('[inert]')) term.focus();
	}

	// WebKit gives a page a handful of WebGL contexts, and a terminal past them, or whose context was
	// lost, fell to the DOM renderer for good. Only the last chosen keep one (`gpuKeys`), and one
	// chosen again gets it back. Only one terminal is on screen, so the others lose nothing seen.
	const aliveKeys = () => mounted.map((s) => s.key);
	// How the terminals draw, asked of the shell once for the page's life: WebGL until it says, and
	// when it cannot say (a shell of before, a failure). `dom` is for a measurement (slice 1.2).
	let renderer = $state<Renderer>('webgl');
	// svelte-ignore state_referenced_locally
	void transport.renderer?.().then(
		(said) => (renderer = said),
		() => {}
	);
	function gpuOn(entry: Entry) {
		if (entry.webgl) return;
		try {
			const webgl = new WebglAddon();
			webgl.onContextLoss(() => gpuOff(entry));
			entry.term.loadAddon(webgl);
			entry.webgl = webgl;
		} catch {
			// No WebGL here: the DOM renderer draws it.
		}
	}
	function gpuOff(entry: Entry) {
		const webgl = entry.webgl;
		if (!webgl) return;
		entry.webgl = null;
		// The addon's dispose drops its canvas but not the context, which WebKit frees only at a later
		// garbage collection: give it back now, before the canvas goes.
		loseContext(entry.term.element);
		webgl.dispose();
	}
	$effect(() => {
		const wanted = new Set(gpuKeys(recent, selectedKey, aliveKeys(), gpuMax(renderer)));
		for (const [key, entry] of entries) {
			if (wanted.has(key)) gpuOn(entry);
			else gpuOff(entry);
		}
	});

	// A choice puts its session first in the order of choice, which says whose xterm stays live.
	$effect(() => {
		const chosen = selectedKey;
		if (!chosen) return;
		untrack(() => {
			if (recent[0] !== chosen) recent = touch(recent, chosen);
		});
	});
	// A session that closed or left the rail leaves the order: opened again, it is not among the
	// last chosen until he chooses it.
	$effect(() => {
		const can = candidates;
		untrack(() => {
			const next = kept(recent, can);
			if (next.length !== recent.length) recent = next;
		});
	});

	// The letters a renderer drew while the window's fonts were settling are drawn again once they
	// settle (src/lib/atlas.ts, 16/11).
	$effect(() =>
		redrawOnFonts(document.fonts, () => {
			for (const entry of entries.values()) if (entry.webgl) entry.term.clearTextureAtlas();
		})
	);

	// A session that stops (or starts waiting for him) has a settled screen: its pieces are read there.
	const activities = new Map<string, SessionView['activity']>();
	$effect(() => {
		for (const s of sessions) {
			if (activities.get(s.key) === s.activity) continue;
			activities.set(s.key, s.activity);
			entries.get(s.key)?.pieces?.scan();
		}
	});

	// A session that opens again (resumed) may live on a new screen: its terminal attaches to it.
	$effect(() => {
		for (const s of sessions) {
			// A session that closed took its input with it.
			if (!s.open) waiting.delete(s.key);
			const entry = entries.get(s.key);
			if (!entry) continue;
			if (s.open && !entry.open) void attach(s.key, entry);
			entry.open = s.open;
		}
	});

	// Only the session on screen takes a new size, once the resize stops (19/11: a let-go of the
	// divider resized all 44 open sessions at once, and each Claude Code, mostly in swap, woke to
	// redraw; the Mac froze). Each other one takes it when it shows, below.
	let stack: HTMLElement | undefined = $state();
	$effect(() => {
		if (!stack) return;
		const fit = settled(() => {
			if (selectedKey) entries.get(selectedKey)?.fit.fit();
			measure();
		}, SETTLE_MS);
		const observer = new ResizeObserver(() => fit.call());
		observer.observe(stack);
		return () => {
			fit.cancel();
			observer.disconnect();
		};
	});

	// The session that shows takes the size of the stack, if a resize came while it was hidden.
	$effect(() => {
		const key = selectedKey;
		if (!key) return;
		untrack(() => {
			entries.get(key)?.fit.fit();
			measure();
		});
	});

	/** The chosen session's terminal takes the keyboard. */
	export function focus() {
		if (selectedKey) keysTo(entries.get(selectedKey)?.term);
	}

	/**
	 * Ctrl+Enter from the app menu: with the keyboard in the reading column no key reaches the
	 * terminal, which takes it back. A terminal with the keyboard hears the key itself, so the menu
	 * never sends it twice.
	 */
	export function sendNow() {
		if (!selectedKey || document.activeElement?.tagName !== 'IFRAME') return;
		if (typable(selectedKey)) store.input(selectedKey, encodeBase64(SEND_NOW));
		focus();
	}

	/** A session's terminal (the chosen one's by default) as the scroll of the reading reads and moves it; none with no terminal. */
	export function scrollPort(key: string | null = selectedKey): TerminalPort | null {
		const entry = key ? entries.get(key) : undefined;
		if (!entry) return null;
		const { term } = entry;
		const buffer = term.buffer.active;
		return {
			normal: buffer.type === 'normal',
			length: buffer.length,
			rows: term.rows,
			cols: term.cols,
			top: buffer.viewportY,
			first: buffer.getLine(0)?.translateToString(true) ?? '',
			lines: () => bufferLines(buffer),
			scrollToLine: (line) => term.scrollToLine(line)
		};
	}

	/** The last rows of a session's screen, for its card, from its live xterm or its screen; none with neither. */
	export function tail(key: string, rows: number): string[] {
		const entry = held(key);
		if (!entry) return [];
		const buffer = entry.term.buffer.active;
		const end = buffer.baseY + entry.term.rows;
		const lines: string[] = [];
		for (let y = Math.max(0, end - rows); y < end; y++) {
			lines.push(buffer.getLine(y)?.translateToString(true) ?? '');
		}
		while (lines.length && !lines[lines.length - 1].trim()) lines.pop();
		return lines;
	}

	/**
	 * Text in a session's terminal (the chosen one's by default) as xterm pastes it: the session sees
	 * a paste. False when there was nowhere to paste, or, with `bracketedOnly`, when the session has
	 * not asked for a bracketed paste, where each new line would be an Enter. A session with a screen
	 * only gets the bytes xterm would send for the paste, and the keys stay where they are: the page
	 * chooses that session next, and its live xterm takes them.
	 */
	export function paste(text: string, key: string | null = selectedKey, bracketedOnly = false): boolean {
		const own = key ? entries.get(key) : undefined;
		const entry = own ?? (key ? shadows.get(key) : undefined);
		if (!entry || !key || !typable(key)) return false;
		const bracketed = entry.term.modes.bracketedPasteMode;
		if (bracketedOnly && !bracketed) return false;
		if (own) {
			own.term.paste(text);
			keysTo(own.term);
		} else typed(key, pasted(text, bracketed));
		return true;
	}

	/**
	 * His answer to a decision in a session's input, as a bracketed paste: after a blank line when
	 * an earlier answer still waits there. False when it was not placed.
	 */
	export function answer(text: string, key: string): boolean {
		if (!held(key) || !paste(answerPaste(text, waiting.has(key)), key, true)) return false;
		waiting.add(key);
		return true;
	}

	// A prop read from the store runs this at every line of the rail: only a new session takes the
	// keyboard, or each line would pull it out of the rail, the column or a dialog. Never while the
	// shell has the keys, asked when the frame comes: the page gives them back by `focus()`.
	let keyboardAt: string | null = null;
	$effect(() => {
		const key = selectedKey;
		if (key === keyboardAt) return;
		keyboardAt = key;
		if (key) requestAnimationFrame(() => keyboard === 'session' && keysTo(entries.get(key)?.term));
	});

</script>

<section class="terminal" class:takes aria-label="Terminal" onpointerenter={onPointerEnter}>
	{#if selected && keysLost === selected.key}
		<p class="lost" role="status">{connected ? KEYS_LOST : KEYS_LOST_NOW}</p>
	{/if}
	{#if linkError}
		<p class="lost" role="status">{linkError}</p>
	{/if}
	<div class="stack" bind:this={stack} onwheelcapture={bandWheel}>
		{#each mounted as s (s.key)}
			<div
				class="host"
				data-key={s.key}
				class:shown={s.key === selectedKey}
				class:closed={!s.open}
				use:terminal={s.key}
			></div>
		{/each}
		{#if bandKey && bandKey === selectedKey}
			{#key bandKey}
				<OldPages {store} rowKey={bandKey} onClose={closeBand} onKeysBack={bandKeysBack} />
			{/key}
		{/if}
		{#if frozen}
			<div class="veil" role="status">
				<div class="card">
					<h2>
						<svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
							<rect x="4" y="3" width="2.6" height="10" rx="1" />
							<rect x="9.4" y="3" width="2.6" height="10" rx="1" />
						</svg>
						{VEIL_TITLE}
					</h2>
					<p>{VEIL_LINE}</p>
					<div class="acts">
						{#if onResumeOne}
							<button onclick={() => selected && onResumeOne(selected.key)}>
								<svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
									<path d="M5 3.2v9.6c0 .5.5.8.9.5l7-4.8a.6.6 0 0 0 0-1L5.9 2.7c-.4-.3-.9 0-.9.5z" />
								</svg>
								retomar esta
							</button>
						{/if}
						{#if othersPaused}<span>{VEIL_OTHERS}</span>{/if}
					</div>
				</div>
			</div>
		{/if}
		{#if selected && paneNotice(selected, missing[selected.key])}
			<p class="line"><span>{paneNotice(selected, missing[selected.key])}</span></p>
		{:else if !selected}
			<p class="line"><span>Escolha uma sessão no trilho, ou abra uma nova com <kbd>{keyName('new')}</kbd>.</span></p>
		{/if}
	</div>
</section>

<style lang="scss">
	.terminal {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
	}

	.lost {
		margin: 0;
		padding: 9px 26px;
		font-size: 14px;
		line-height: 1.4;
		color: var(--wait);
	}

	.stack {
		position: relative;
		flex: 1;
		min-height: 0;
		// While a resize settles the terminal keeps its size, and it stays on its side of the divider.
		// Clipped, never hidden: a hidden box still scrolls when asked, and an accent composed at the
		// right edge (´ then e) scrolled it sideways to show the composition, cutting the terminal's
		// left (his screen of 02/11, 16:23).
		overflow: clip;
	}

	.host {
		position: absolute;
		inset: 6px 8px 12px 24px;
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

	// Over a frozen session's terminal: what it did stays on screen, dimmed, under the way back.
	.veil {
		position: absolute;
		inset: 0;
		z-index: 20;
		display: flex;
		align-items: center;
		justify-content: center;
		background: rgb(29 27 25 / 0.72);
		-webkit-backdrop-filter: blur(2px);
		backdrop-filter: blur(2px);
	}

	.card {
		width: min(380px, calc(100% - 48px));
		padding: 18px 20px 16px;
		border-radius: 12px;
		background: #33302b;
		box-shadow:
			inset 0 1px rgb(255 255 255 / 0.07),
			0 18px 40px rgb(0 0 0 / 0.45);

		h2 {
			display: flex;
			align-items: center;
			gap: 9px;
			margin: 0 0 6px;
			font: 500 19px/1.25 var(--read-title);
			color: var(--strong);

			svg {
				flex: none;
				fill: var(--gold);
			}
		}

		p {
			margin: 0;
			font-size: 14px;
			line-height: 1.45;
			color: var(--ink);
		}
	}

	.acts {
		display: flex;
		align-items: center;
		gap: 14px;
		margin-top: 14px;

		button {
			display: flex;
			align-items: center;
			gap: 6px;
			padding: 5px 11px 5px 9px;
			background: rgb(255 255 255 / 0.08);
			border: 0;
			border-radius: 8px;
			font-size: 14px;
			font-weight: 600;
			color: var(--strong);
			cursor: pointer;
			transition: background 0.14s;

			&:hover,
			&:focus-visible {
				background: rgb(255 255 255 / 0.13);
				outline: none;
			}

			svg {
				fill: currentColor;
			}
		}

		span {
			font-size: 13px;
			color: var(--faint);
		}
	}

	.line {
		position: absolute;
		inset: 0;
		display: grid;
		place-content: center;
		margin: 0;
		padding: 0 40px;
		text-align: center;
		font-size: 15px;
		line-height: 1.5;
		color: var(--soft);
		pointer-events: none;
	}
</style>

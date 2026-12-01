// The terminals' own attaches, on the mounted component: jsdom draws no canvas, so xterm and its
// addons are stand-ins, and the store is the real one, wired to the component as the page wires it.
// The last part mounts the reading column beside them, with the row's shell in it, as the page does.
import { afterEach, describe, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { get } from 'svelte/store';

import ReadingColumn from '../src/lib/components/ReadingColumn.svelte';
import Terminals from '../src/lib/components/Terminals.svelte';
import type { Keyboard } from '../src/lib/keyboard';
import { createSessionsStore, type SessionsState } from '../src/lib/stores/sessions';
import { NO_TABS, onScreen } from '../src/lib/tabs';
import { SETTLE_MS } from '../src/lib/layout';
import { decodeBase64, type Transport } from '../src/lib/transport';
import type { DaemonEvent, SessionView, TerminalView } from '../src/lib/types';

const COLS = 100;
const ROWS = 30;

/** A key as the terminal's key handler gets it. */
type KeyDown = Pick<KeyboardEvent, 'type' | 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'preventDefault'>;

/** What the tests read of a stand-in xterm: what was pasted in it, and its own ways to speak for his keyboard. */
interface StandIn {
	element: HTMLElement | undefined;
	/** What it was made with: a screen only has no history. */
	options: Record<string, unknown>;
	cols: number;
	rows: number;
	modes: { bracketedPasteMode: boolean };
	buffer: { active: unknown };
	pasted: string[];
	/** What was written in it, in turn. */
	writes: unknown[];
	/** How many times it took the keyboard, and whether it is gone. */
	focused: number;
	disposed: boolean;
	/** What xterm sends for a key or a paste. */
	data: (data: string) => void;
	/** What xterm sends for a mouse report in the old X10 encoding, a character per byte. */
	binary: (data: string) => void;
	/** A key the window may take before xterm does. */
	key: (e: KeyDown) => boolean;
}

/** Every stand-in xterm, in the order the component made them. */
const xterms = vi.hoisted(() => ({ made: [] as unknown[] }));
/** The size a fit gives a live xterm: the stack's width, as the test sets it. */
const fitSize = vi.hoisted(() => ({ cols: 100, rows: 30 }));

vi.mock('@xterm/xterm', () => {
	const disposable = () => ({ dispose() {} });
	class Terminal {
		cols = 100;
		rows = 30;
		element: HTMLElement | undefined;
		options: Record<string, unknown> = {};
		unicode = { activeVersion: '6' };
		modes = { bracketedPasteMode: true };
		buffer: { active: unknown; normal: { length: number } } = (() => {
			const normal = { type: 'normal', length: 0, viewportY: 0, baseY: 0, getLine: () => undefined };
			return { active: normal, normal };
		})();
		pasted: string[] = [];
		writes: unknown[] = [];
		focused = 0;
		disposed = false;
		data: (data: string) => void = () => {};
		key: (e: unknown) => boolean = () => true;
		resized: (size: { cols: number; rows: number }) => void = () => {};
		constructor(options: Record<string, unknown> = {}) {
			this.options = { ...options };
			if (typeof options.cols === 'number') this.cols = options.cols;
			if (typeof options.rows === 'number') this.rows = options.rows;
			xterms.made.push(this);
		}
		loadAddon(addon: { activate?: (term: unknown) => void }) {
			addon.activate?.(this);
		}
		open(host: HTMLElement) {
			this.element = host;
		}
		attachCustomKeyEventHandler(handler: (e: unknown) => boolean) {
			this.key = handler;
		}
		onData(handler: (data: string) => void) {
			this.data = handler;
			return disposable();
		}
		binary: (data: string) => void = () => {};
		onBinary(handler: (data: string) => void) {
			this.binary = handler;
			return disposable();
		}
		onResize(handler: (size: { cols: number; rows: number }) => void) {
			this.resized = handler;
			return disposable();
		}
		onScroll = disposable;
		resize(cols: number, rows: number) {
			this.cols = cols;
			this.rows = rows;
			this.resized({ cols, rows });
		}
		write(data: unknown, done?: () => void) {
			this.writes.push(data);
			done?.();
		}
		focus() {
			this.focused += 1;
		}
		paste(text: string) {
			this.pasted.push(text);
		}
		scrollToLine() {}
		dispose() {
			this.disposed = true;
		}
	}
	return { Terminal };
});
vi.mock('@xterm/addon-fit', () => ({
	FitAddon: class {
		term: { cols: number; rows: number; resize(cols: number, rows: number): void } | undefined;
		activate(term: FitAddon['term']) {
			this.term = term;
		}
		// As xterm's: a resize only when the size changes.
		fit() {
			const t = this.term;
			if (t && (t.cols !== fitSize.cols || t.rows !== fitSize.rows)) t.resize(fitSize.cols, fitSize.rows);
		}
	}
}));
type FitAddon = { term: { cols: number; rows: number; resize(cols: number, rows: number): void } | undefined };
vi.mock('@xterm/addon-unicode11', () => ({ Unicode11Addon: class {} }));
/** Every WebGL addon made, and whether it was disposed. */
const webgls = vi.hoisted(() => ({ made: [] as { disposed: boolean }[] }));
vi.mock('@xterm/addon-webgl', () => ({
	WebglAddon: class {
		disposed = false;
		constructor() {
			webgls.made.push(this);
		}
		onContextLoss() {
			return { dispose() {} };
		}
		dispose() {
			this.disposed = true;
		}
	}
}));
/** Every piece layer the component made, with its xterm and the take its terminal's word calls. */
const layers = vi.hoisted(() => ({
	made: [] as { term: unknown; take?: (text: string) => Promise<string | null>; disposed: boolean }[]
}));
// The page's counts: the count and the send Terminals hands the clock, to call by hand.
const stats = vi.hoisted(() => ({
	count: null as null | (() => import('../src/lib/pageStats').PageStats),
	send: null as null | ((s: import('../src/lib/pageStats').PageStats) => Promise<void> | undefined)
}));
vi.mock('$lib/pageStats', async (original) => ({
	...(await original<typeof import('../src/lib/pageStats')>()),
	startPageStats: (count: () => import('../src/lib/pageStats').PageStats, send: (s: import('../src/lib/pageStats').PageStats) => Promise<void> | undefined) => {
		stats.count = count;
		stats.send = send;
		return () => {};
	}
}));
vi.mock('$lib/pieceLayer', () => ({
	createPieceLayer: (term: unknown, _activity: unknown, _overlay: unknown, _ask: unknown, take?: (text: string) => Promise<string | null>) => {
		const layer = { term, take, disposed: false };
		layers.made.push(layer);
		return {
			scan() {},
			painted: () => 2,
			dispose() {
				layer.disposed = true;
			}
		};
	}
}));

// jsdom has no ResizeObserver: the stand-in keeps each callback, for a test to say the stack resized.
const observers: (() => void)[] = [];
vi.stubGlobal(
	'ResizeObserver',
	class {
		run: () => void;
		constructor(run: () => void) {
			this.run = run;
		}
		observe() {
			observers.push(this.run);
		}
		disconnect() {
			const at = observers.indexOf(this.run);
			if (at >= 0) observers.splice(at, 1);
		}
	}
);

/** The frames asked for, run only when a test says the next one came. */
const frames: FrameRequestCallback[] = [];
vi.stubGlobal('requestAnimationFrame', (run: FrameRequestCallback) => frames.push(run));
function nextFrame() {
	for (const run of frames.splice(0)) run(0);
}

/** A transport that keeps what was asked and lets the test speak for the background process. */
function fakeTransport() {
	const asked: object[] = [];
	const sent: object[] = [];
	let listener: ((e: DaemonEvent) => void) | null = null;
	const transport: Transport = {
		async request(body) {
			asked.push(body);
			return { error: null, key: null };
		},
		async send(body) {
			sent.push(body);
		},
		subscribe(on) {
			listener = on;
		},
		written() {},
		async duckosUp() {
			return true;
		},
		async openLink() {
			return { read: null, error: null };
		},
		sessionLines: async () => ({})
	};
	const emit = (e: DaemonEvent) => {
		if (!listener) throw new Error('nobody subscribed');
		listener(e);
		flushSync();
	};
	return { transport, asked, sent, emit };
}

function session(key: string, number: number, open: boolean, terminal?: TerminalView): SessionView {
	return {
		key,
		number,
		name: `bancada-${number}`,
		cwd: '/Users/v/workspace',
		central: false,
		open,
		activity: open ? 'idle' : null,
		reason: null,
		claude_session_id: null,
		closed_at: open ? null : 1_700_000_000,
		reading: 'duckos',
		pid: open ? 4000 + number : null,
		arriving: false,
		profile: 'workspace',
		...(terminal ? { terminal } : {})
	};
}

const attach = (key: string) => ({ op: 'attach', key, cols: COLS, rows: ROWS });

let teardown: (() => void) | null = null;
afterEach(() => {
	teardown?.();
	teardown = null;
	xterms.made.splice(0);
	layers.made.splice(0);
	webgls.made.splice(0);
	frames.splice(0);
	fitSize.cols = COLS;
	fitSize.rows = ROWS;
	document.body.removeAttribute('inert');
});

/** What the page may hand the terminals beyond the store: whether the terminal's word shows, and what it calls. */
interface Extra {
	/** The shell's answer to how the terminals draw; none given, the transport has no such call. */
	renderer?: () => Promise<'dom' | 'webgl'>;
	takes?: () => boolean;
	onTake?: () => ((key: string, text: string) => Promise<string | null>) | undefined;
	onResumeOne?: () => ((key: string) => void) | undefined;
}

/** The terminals mounted on a connected store with these sessions, `selected` chosen; `keyboard` says who has the keys. */
function mounted(sessions: SessionView[], selected: string, keyboard: () => Keyboard = () => 'session', extra: Extra = {}) {
	const { transport, asked, sent, emit } = fakeTransport();
	if (extra.renderer) transport.renderer = extra.renderer;
	// Each xterm attaches right after it is made, live or a screen: its first attach names its session.
	const owner = new Map<StandIn, string>();
	const request = transport.request;
	transport.request = (body) => {
		const b = body as { op?: string; key?: string };
		const last = xterms.made.at(-1) as StandIn | undefined;
		if (b.op === 'attach' && b.key && last && !owner.has(last)) owner.set(last, b.key);
		return request(body);
	};
	const store = createSessionsStore(transport);
	store.start();
	emit({ kind: 'connected' });
	emit({ kind: 'sessions', sessions, outside: [] });
	store.select(selected);
	// What the page passes from `$store`, kept in step with the store.
	let state = $state.raw<SessionsState>(get(store));
	const stop = store.subscribe((s) => (state = s));
	const component = mount(Terminals, {
		target: document.body,
		props: {
			store,
			transport,
			home: '/Users/v',
			onRead: () => {},
			get sessions() {
				return state.sessions;
			},
			get selectedKey() {
				return state.selectedKey;
			},
			get attachTick() {
				return state.attachTick;
			},
			get connected() {
				return state.connected;
			},
			get keysLost() {
				return state.keysLost;
			},
			get keyboard() {
				return keyboard();
			},
			// None given, none passed: the component's own default.
			get takes() {
				return extra.takes?.();
			},
			get onTake() {
				return extra.onTake?.();
			},
			get onResumeOne() {
				return extra.onResumeOne?.();
			}
		}
	});
	flushSync();
	teardown = () => {
		unmount(component);
		stop();
		document.body.replaceChildren();
	};
	const attaches = () => asked.filter((body) => (body as { op?: string }).op === 'attach');
	/** Forgets what was asked so far. */
	const forget = () => asked.splice(0);
	/** The stand-in xterm of each mounted session, in the order of `sessions`, ready for a bracketed paste. */
	const terms = (xterms.made as StandIn[]).map((term) => {
		term.modes.bracketedPasteMode = true;
		return term;
	});
	const made = () => xterms.made as StandIn[];
	/** The live xterm of a session, on the page; none when it has none. */
	const liveOf = (key: string) => made().find((t) => owner.get(t) === key && !t.disposed && t.element);
	/** The screen of a session with no live xterm: an xterm never opened; none when it has none. */
	const screenOf = (key: string) => made().find((t) => owner.get(t) === key && !t.disposed && !t.element);
	/** The sessions with a live xterm, as the page holds them. */
	const liveKeys = () => [...document.querySelectorAll<HTMLElement>('section.terminal .host')].map((h) => h.dataset.key);
	/** The sessions with a screen only. */
	const screenKeys = () => made().flatMap((t) => (!t.disposed && !t.element && owner.has(t) ? [owner.get(t)] : []));
	/** He chooses these sessions, in turn. */
	const choose = (...keys: string[]) => {
		for (const key of keys) {
			store.select(key);
			flushSync();
		}
	};
	/** What was typed into a session, as text. */
	const typedInto = (key: string) =>
		(sent as { op?: string; key?: string; data?: string }[])
			.filter((b) => b.op === 'input' && b.key === key)
			.map((b) => new TextDecoder().decode(decodeBase64(b.data ?? '')));
	return {
		store,
		emit,
		attaches,
		forget,
		component,
		terms,
		transport,
		asked,
		sent,
		state: () => state,
		owner,
		liveOf,
		screenOf,
		liveKeys,
		screenKeys,
		choose,
		typedInto
	};
}

describe('the terminals attach again', () => {
	test('a reconnect asks every mounted terminal to attach again, at its size', () => {
		const { emit, attaches, forget } = mounted(
			[session('k-a', 2, true), session('k-b', 3, true), session('k-c', 4, false)],
			'k-a'
		);
		// The mount: the chosen one's live xterm, then the other open session's screen (the closed
		// one not chosen has none), each once.
		expect(attaches()).toEqual([attach('k-a'), attach('k-b')]);
		forget();

		emit({ kind: 'disconnected' });
		emit({ kind: 'sessions', sessions: [session('k-a', 2, true), session('k-b', 3, true), session('k-c', 4, false)], outside: [] });
		expect(attaches()).toEqual([]);

		emit({ kind: 'connected' });
		expect(attaches()).toEqual([attach('k-a'), attach('k-b')]);
		forget();

		emit({ kind: 'disconnected' });
		emit({ kind: 'connected' });
		expect(attaches()).toEqual([attach('k-a'), attach('k-b')]);
	});

	test('a closed session that opens again attaches to its new screen', () => {
		const { emit, attaches, forget } = mounted([session('k-a', 2, true), session('k-b', 3, false)], 'k-b');
		// The chosen closed session has a terminal too, for the screen kept of it; the open one a
		// screen, made once the live one gives it its size.
		expect(attaches()).toEqual([attach('k-b'), attach('k-a')]);
		forget();

		emit({ kind: 'sessions', sessions: [session('k-a', 2, true), session('k-b', 3, true)], outside: [] });
		expect(attaches()).toEqual([attach('k-b')]);
		forget();

		// Staying open is no reason to attach again.
		emit({ kind: 'sessions', sessions: [session('k-a', 2, true), session('k-b', 3, true)], outside: [] });
		expect(attaches()).toEqual([]);
	});
});

/** The attach of `key` answered when the test says, with the error it says; every other request at once. */
function heldAttach(transport: Transport, key: string) {
	let answer: (reply: { error: string | null; key: string | null }) => void = () => {};
	const at = transport.request;
	transport.request = (body) => {
		const asked = body as { op?: string; key?: string };
		return asked.op === 'attach' && asked.key === key ? new Promise((done) => (answer = done)) : at(body);
	};
	return (error: string | null) => answer({ error, key: null });
}

describe('what a pane says instead of a screen (13/11)', () => {
	const NO_ANSWER = 'O processo de fundo não respondeu.';
	const NO_SCREEN = 'A tela dessa sessão não ficou guardada.';
	const notice = () => document.querySelector('.line')?.textContent?.trim() ?? null;
	const settle = async () => {
		await new Promise((done) => setTimeout(done, 0));
		flushSync();
	};

	test('an attach whose screen came before its answer timed out says nothing over that screen', async () => {
		// Mutation: the answer's error stands whatever came before it -> "O processo de fundo não
		// respondeu." over a live screen, over his words, until the next attach (his screen of 13/11).
		// argosd sends the screen before the reply: a reply lost on the way leaves the screen there.
		const { emit, transport } = mounted([session('k-a', 2, true)], 'k-a');
		await settle();
		const answer = heldAttach(transport, 'k-a');
		emit({ kind: 'redraw', keys: ['k-a'], terminals: [] });
		emit({ kind: 'screen', key: 'k-a', data: btoa('tela') });
		answer(NO_ANSWER);
		await settle();
		expect(notice()).toBeNull();
	});

	test('a screen that comes after the attach gave up takes its notice away', async () => {
		const { emit, transport } = mounted([session('k-a', 2, true)], 'k-a');
		await settle();
		const answer = heldAttach(transport, 'k-a');
		emit({ kind: 'redraw', keys: ['k-a'], terminals: [] });
		answer(NO_ANSWER);
		await settle();
		expect(notice()).toBe(NO_ANSWER);
		emit({ kind: 'screen', key: 'k-a', data: btoa('tela') });
		await settle();
		expect(notice()).toBeNull();
	});

	test("a refusal, which comes with no screen, stays said, whatever another session's screen does", async () => {
		const { emit, transport } = mounted([session('k-a', 2, true), session('k-b', 3, false)], 'k-b');
		await settle();
		const answer = heldAttach(transport, 'k-b');
		emit({ kind: 'redraw', keys: ['k-b'], terminals: [] });
		answer(NO_SCREEN);
		await settle();
		expect(notice()).toBe(NO_SCREEN);
		emit({ kind: 'screen', key: 'k-a', data: btoa('tela') });
		await settle();
		expect(notice()).toBe(NO_SCREEN);
	});
});

describe('his answers to decisions in one input', () => {
	const NAME = 'Sobre a decisão: o nome\nMinha resposta: curto';
	const COLOR = 'Sobre a decisão: a cor\nMinha resposta: azul';
	const PORT = 'Sobre a decisão: a porta\nMinha resposta: 5185';

	test('an answer after one he has not sent goes after a blank line, in that session only', () => {
		// Mutation: pasted as it came -> several decisions answered at once read glued in the input (10/11).
		const { component, liveOf, choose } = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a');
		choose('k-b', 'k-a');
		const [a, b] = [liveOf('k-a')!, liveOf('k-b')!];
		expect(component.answer(NAME, 'k-a')).toBe(true);
		expect(component.answer(COLOR, 'k-a')).toBe(true);
		expect(component.answer(PORT, 'k-b')).toBe(true);
		expect(a.pasted).toEqual([NAME, `\n\n${COLOR}`]);
		expect(b.pasted).toEqual([PORT]);
	});

	test('what xterm sends for the paste itself, and what he types after it, leave the answer waiting', () => {
		const { component, terms } = mounted([session('k-a', 2, true)], 'k-a');
		const [a] = terms;
		component.answer(NAME, 'k-a');
		a.data('\x1b[200~Sobre a decisão: o nome\rMinha resposta: curto\x1b[201~');
		a.data(' e mais isto');
		component.answer(COLOR, 'k-a');
		expect(a.pasted).toEqual([NAME, `\n\n${COLOR}`]);
	});

	test('once he sends or clears the input, the next answer goes as the first', () => {
		const { component, terms } = mounted([session('k-a', 2, true)], 'k-a');
		const [a] = terms;
		const down = (over: Partial<KeyDown>): KeyDown => ({
			type: 'keydown',
			key: 'Enter',
			ctrlKey: false,
			metaKey: false,
			altKey: false,
			shiftKey: false,
			preventDefault() {},
			...over
		});
		// Enter, as xterm sends it.
		component.answer(NAME, 'k-a');
		a.data('\r');
		component.answer(COLOR, 'k-a');
		// Ctrl+C, which clears the box.
		a.data('\x03');
		component.answer(PORT, 'k-a');
		// Ctrl+Enter, the send now the window sends itself.
		expect(a.key(down({ ctrlKey: true }))).toBe(false);
		component.answer(NAME, 'k-a');
		// Shift+Enter is a new line of his, in the same input.
		expect(a.key(down({ shiftKey: true }))).toBe(false);
		component.answer(COLOR, 'k-a');
		expect(a.pasted).toEqual([NAME, COLOR, PORT, NAME, `\n\n${COLOR}`]);
	});

	test('an answer that was not placed leaves nothing waiting', () => {
		const { component, terms, emit } = mounted([session('k-a', 2, true)], 'k-a');
		const [a] = terms;
		// No bracketed paste asked: each new line would be an Enter.
		a.modes.bracketedPasteMode = false;
		expect(component.answer(NAME, 'k-a')).toBe(false);
		expect(component.answer(NAME, 'k-z')).toBe(false);
		a.modes.bracketedPasteMode = true;
		expect(component.answer(COLOR, 'k-a')).toBe(true);
		expect(a.pasted).toEqual([COLOR]);
		// A session that closed holds no input: when it opens again, its first answer goes as it is.
		emit({ kind: 'sessions', sessions: [session('k-a', 2, false)], outside: [] });
		emit({ kind: 'sessions', sessions: [session('k-a', 2, true)], outside: [] });
		expect(component.answer(PORT, 'k-a')).toBe(true);
		expect(a.pasted).toEqual([COLOR, PORT]);
	});
});

describe('a session the pause froze', () => {
	const frozen = (key: string, number: number): SessionView => ({ ...session(key, number, true), activity: 'working', paused: 'frozen' });

	test('nothing typed, pasted, sent now or reported by the mouse leaves the page for it, and all of it goes once it is out', () => {
		// Mutation: `typable` back to `isOpen` in any of the four -> that path hands a frozen row's
		// keys to the store. The store drops them too, so what the component asks of it is counted.
		const { component, emit, liveOf, typedInto, store } = mounted([frozen('k-a', 2)], 'k-a');
		const a = liveOf('k-a')!;
		const asked: string[] = [];
		const input = store.input;
		store.input = (key, data) => {
			asked.push(key);
			input(key, data);
		};
		a.data('ls');
		a.binary('\x1b[M !!');
		expect(component.answer('Sobre a decisão: o nome\nMinha resposta: curto', 'k-a')).toBe(false);
		expect(component.paste('texto', 'k-a')).toBe(false);
		// Ctrl+Enter from the menu goes only with the keyboard in the column's frame.
		const frame = document.createElement('iframe');
		document.body.append(frame);
		frame.focus();
		component.sendNow();
		expect(asked).toEqual([]);
		expect(typedInto('k-a')).toEqual([]);
		expect(a.pasted).toEqual([]);
		emit({ kind: 'sessions', sessions: [{ ...frozen('k-a', 2), paused: null }], outside: [] });
		a.data('ls');
		a.binary('\x1b[M !!');
		frame.focus();
		component.sendNow();
		expect(component.paste('texto', 'k-a')).toBe(true);
		expect(asked).toEqual(['k-a', 'k-a', 'k-a']);
		expect(typedInto('k-a')).toEqual(['ls', '\x1b[M !!', '\x1b[27;5;13~']);
		expect(a.pasted).toEqual(['texto']);
	});

	test('its veil says so, and "retomar esta" hands the page that row; out of the pause, no veil', () => {
		const resumed: string[] = [];
		const { emit } = mounted([frozen('k-a', 2), frozen('k-b', 3)], 'k-a', () => 'session', {
			onResumeOne: () => (key) => resumed.push(key)
		});
		const veil = document.querySelector('section.terminal .veil');
		expect(veil?.querySelector('h2')?.textContent?.trim()).toBe('Esta sessão está pausada.');
		expect(veil?.querySelector('.acts span')?.textContent).toBe('As outras seguem pausadas.');
		veil?.querySelector<HTMLButtonElement>('.acts button')?.click();
		expect(resumed).toEqual(['k-a']);
		emit({ kind: 'sessions', sessions: [{ ...frozen('k-a', 2), paused: null }, frozen('k-b', 3)], outside: [] });
		expect(document.querySelector('section.terminal .veil')).toBeNull();
	});

	test('the keys that fell with the veil\'s button go back to the session\'s terminal, at once', () => {
		// Mutation: no refocus when the veil goes -> where a click focuses a button (WebKit on
		// Linux), the keys stay on the body, and what he types next is lost.
		const { emit, liveOf } = mounted([frozen('k-a', 2)], 'k-a', () => 'session', { onResumeOne: () => () => {} });
		const a = liveOf('k-a')!;
		document.querySelector<HTMLButtonElement>('section.terminal .veil .acts button')!.focus();
		const before = a.focused;
		emit({ kind: 'sessions', sessions: [{ ...frozen('k-a', 2), paused: null }], outside: [] });
		expect(a.focused).toBe(before + 1);
		// Keys elsewhere (a field, the rail) stay there when a veil goes.
		emit({ kind: 'sessions', sessions: [frozen('k-a', 2)], outside: [] });
		const field = document.createElement('input');
		document.body.append(field);
		field.focus();
		emit({ kind: 'sessions', sessions: [{ ...frozen('k-a', 2), paused: null }], outside: [] });
		expect(a.focused).toBe(before + 1);
	});
});

describe('who has the keys', () => {
	test('while the shell has them the chosen terminal takes none by itself, and given back it takes them', () => {
		// Mutation: the focus effect, or the mount of a chosen closed session, deaf to `keyboard` ->
		// a session chosen by the store pulls the keys out of the shell he is typing in.
		let keyboard = $state<Keyboard>('shell');
		const { store, liveOf } = mounted(
			[session('k-a', 2, true), session('k-b', 3, true), session('k-c', 4, false)],
			'k-a',
			() => keyboard
		);
		const a = liveOf('k-a')!;
		nextFrame();
		expect(a.focused).toBe(0);
		// Chosen, it gets its live xterm only now: its mount takes no keys either.
		store.select('k-b');
		flushSync();
		nextFrame();
		const b = liveOf('k-b')!;
		expect(b.focused).toBe(0);
		// A chosen closed session gets its xterm only now: its mount takes no keys either.
		store.select('k-c');
		flushSync();
		nextFrame();
		const c = liveOf('k-c')!;
		expect(c.focused).toBe(0);
		// Given back (a session chosen, a dialog closed, Ver todas left), the chosen one takes them.
		keyboard = 'session';
		store.select('k-a');
		flushSync();
		nextFrame();
		expect([a.focused, b.focused, c.focused]).toEqual([1, 0, 0]);
	});

	test('with the keys the session\'s, a session chosen takes them, as before the shell', () => {
		const { store, liveOf } = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a');
		const a = liveOf('k-a')!;
		nextFrame();
		store.select('k-b');
		flushSync();
		nextFrame();
		// Mounted as it is chosen, it takes them as it mounts and again at the frame.
		expect(liveOf('k-b')!.focused).toBeGreaterThan(0);
		expect(a.focused).toBeGreaterThan(0);
	});
});

describe('the terminal\'s word of a command', () => {
	test('the session terminal shows it only while the page says the row\'s shell can take it', () => {
		// Plan's test. Mutation: the class always on, or never -> the word shows with no column or
		// over a row from an older argosd, where a click finds no shell; or it never shows at all.
		let takes = $state(false);
		mounted([session('k-a', 2, true)], 'k-a', () => 'session', { takes: () => takes });
		const section = () => document.querySelector('section.terminal');
		expect(section()?.classList.contains('takes')).toBe(false);
		takes = true;
		flushSync();
		expect(section()?.classList.contains('takes')).toBe(true);
		// The layer's word lies under the session's xterm, which the section holds (app.scss: `.takes .piece-command .copy.take`).
		expect(section()?.querySelector('.host')).not.toBeNull();
		takes = false;
		flushSync();
		expect(section()?.classList.contains('takes')).toBe(false);
	});

	test('with nothing said by the page, the word does not show', () => {
		mounted([session('k-a', 2, true)], 'k-a');
		expect(document.querySelector('section.terminal')?.classList.contains('takes')).toBe(false);
	});

	test('each session\'s word takes its command to its own row, through what the page hands now', async () => {
		// Mutation: the chosen key, or the key of the last terminal made, captured -> a click in one
		// session's answer places the line in another row's shell. And the page's function read when
		// the layer was made, not when pressed.
		const calls: string[] = [];
		const first = async (key: string, text: string) => {
			calls.push(`first ${key} ${text}`);
			return null;
		};
		const second = async (key: string, text: string) => {
			calls.push(`second ${key} ${text}`);
			return 'O terminal está ocupado.';
		};
		let onTake = $state<(key: string, text: string) => Promise<string | null>>(first);
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', () => 'session', { onTake: () => onTake });
		t.choose('k-b', 'k-a');
		const [a, b] = layers.made;
		expect(a.term).toBe(t.liveOf('k-a'));
		expect(b.term).toBe(t.liveOf('k-b'));
		expect(await a.take?.('make test')).toBeNull();
		onTake = second;
		flushSync();
		expect(await b.take?.('git log')).toBe('O terminal está ocupado.');
		expect(calls).toEqual(['first k-a make test', 'second k-b git log']);
	});

	test('with no function from the page, no layer is handed a take', () => {
		// Pins the default: C3's word is built only with a take.
		mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a').choose('k-b');
		expect(layers.made.map((l) => l.take)).toEqual([undefined, undefined]);
	});
});

describe('the row\'s shell in the column', () => {
	/** A shell lives for the row. */
	const LIVE: TerminalView = { open: true, busy: false };
	/** The row has a terminal, and argosd hosts no shell for it yet. */
	const NONE: TerminalView = { open: false, busy: false };
	const CONVERSATION_B = '5d0b8e2f-7a41-4c69-9e3b-1f6a2d8c4b70';

	/** The terminals and the reading column, mounted on one store as the page mounts them. */
	async function page(
		sessions: SessionView[],
		selected: string,
		keyboard: () => Keyboard = () => 'session',
		duckos: () => Promise<boolean> = async () => true
	) {
		const t = mounted(sessions, selected, keyboard);
		t.transport.duckosUp = duckos;
		const state = t.state;
		const column = mount(ReadingColumn, {
			target: document.body,
			props: {
				store: t.store,
				transport: t.transport,
				home: '/Users/v',
				terminal: () => null,
				onRead: () => {},
				onLink: () => {},
				onShown: () => {},
				onShowTab: () => {},
				onCloseTab: () => {},
				onSession: () => false,
				onSessions: () => [],
				onAnswer: () => ({ placed: false, why: 'closed' }),
				onGesture: () => {},
				onPinchWheel: () => {},
				get sessions() {
					return state().sessions;
				},
				get attachTick() {
					return state().attachTick;
				},
				get view() {
					return state().view;
				},
				get session() {
					return state().sessions.find((s) => s.key === state().selectedKey) ?? null;
				},
				get profile() {
					return state().profile;
				},
				get tabs() {
					const s = state();
					return s.selectedKey ? (s.tabs[s.selectedKey] ?? NO_TABS) : NO_TABS;
				},
				get document() {
					const s = state();
					return onScreen({ view: s.view, lens: s.lens, tabs: s.selectedKey ? (s.tabs[s.selectedKey] ?? NO_TABS) : NO_TABS });
				}
			}
		});
		const terminals = teardown;
		teardown = () => {
			unmount(column);
			terminals?.();
		};
		// The column asks whether the duck-os is up as it mounts.
		await new Promise((done) => setTimeout(done, 0));
		flushSync();
		const shellOf = new Set<StandIn>();
		/** Marks the xterms that live in the column's shell, while they are on the page. */
		const look = () => {
			for (const term of xterms.made as StandIn[]) if (term.element?.closest('section.shell')) shellOf.add(term);
		};
		/** The xterms made for the column's shell, in the order they were made. */
		const shells = () => (xterms.made as StandIn[]).filter((term) => shellOf.has(term));
		const pane = () => document.querySelector('section.column section.shell');
		return { ...t, column, shells, look, pane };
	}

	test('the column keeps the shell under every lens and shows it only under the Terminal', async () => {
		// Mutation: the shell mounted only under the Terminal -> each lens away kills the xterm, and
		// the scrollback he was reading with it.
		const t = await page([session('k-a', 2, true, NONE)], 'k-a');
		expect(t.pane()).not.toBeNull();
		expect(t.pane()?.closest('.shown')).toBeNull();
		t.store.setView('terminal');
		flushSync();
		t.look();
		expect(t.shells()).toHaveLength(1);
		expect(t.pane()?.closest('.shown')).not.toBeNull();
		expect(document.querySelector('section.column iframe')).toBeNull();
		expect(document.querySelectorAll('section.shell .host.shown')).toHaveLength(1);
		t.store.setView('panorama');
		flushSync();
		expect(t.pane()?.closest('.shown')).toBeNull();
		// The chosen row's own host is hidden too: a visible child would show through a hidden pane.
		// Mutation: the host shown for the chosen row whatever the lens -> under the Panorama, its xterm on screen.
		expect(document.querySelectorAll('section.shell .host.shown')).toHaveLength(0);
		expect(t.shells()[0].disposed).toBe(false);
		// The Panorama is the window's own since 25/11 (plan 2026-11-25): its lens, never a frame.
		expect(document.querySelector('section.column iframe')).toBeNull();
		expect(document.querySelector('section.column .panorama, section.column p.line')).not.toBeNull();
		t.store.setView('terminal');
		flushSync();
		t.look();
		expect(t.shells()).toHaveLength(1);
	});

	test('the Terminal shows before the duck-os first answers: it is argosd\'s, not the duck-os\'s', async () => {
		// Mutation: the column waits for the duck-os -> with the duck-os slow or down at the start, the
		// Terminal is an empty column.
		const t = await page([session('k-a', 2, true, NONE)], 'k-a', () => 'session', () => new Promise(() => {}));
		t.store.setView('terminal');
		flushSync();
		t.look();
		expect(t.pane()?.closest('.shown')).not.toBeNull();
		expect(t.shells()).toHaveLength(1);
	});

	test('the shell takes the keys only on screen, and never under an inert window', async () => {
		// Mutation: focusShell with the shell out of sight -> his keys go to a shell he cannot see.
		const t = await page([session('k-a', 2, true, NONE)], 'k-a', () => 'shell');
		t.store.setView('terminal');
		flushSync();
		t.look();
		t.store.setView('panorama');
		flushSync();
		const [shell] = t.shells();
		t.column.focusShell();
		expect(shell.focused).toBe(0);
		t.store.setView('terminal');
		flushSync();
		t.column.focusShell();
		expect(shell.focused).toBe(1);
		document.body.setAttribute('inert', '');
		t.column.focusShell();
		expect(shell.focused).toBe(1);
	});

	test('a row taken off with its Terminal on screen leaves no xterm, and the column shows the Pendências of the one now chosen', async () => {
		// Plan review item 4. Mutation: the shell's xterm kept for a row that is gone, or the Terminal
		// kept on screen -> an orphan xterm under the next session's column.
		const leaving = { ...session('k-a', 2, false, LIVE), claude_session_id: '0e9c3a71-2b58-4f4d-8d16-6a7f0c2e9b35' };
		const staying = { ...session('k-b', 3, true, NONE), claude_session_id: CONVERSATION_B };
		const t = await page([leaving, staying], 'k-a', () => 'shell');
		t.store.setView('terminal');
		flushSync();
		t.look();
		const [shell] = t.shells();
		expect(shell).toBeDefined();
		const leavingTerm = t.liveOf('k-a')!;
		expect((await t.store.dismiss('k-a')).error).toBeNull();
		flushSync();
		expect(shell.disposed).toBe(true);
		const alive = (xterms.made as StandIn[]).filter((term) => !term.disposed && term.element?.closest('section.shell'));
		expect(alive).toHaveLength(0);
		// The main terminal of the row that left went with it; the one now chosen has a live one.
		expect(leavingTerm.disposed).toBe(true);
		expect(t.liveKeys()).toEqual(['k-b']);
		expect(get(t.store).selectedKey).toBe('k-b');
		expect(t.pane()?.closest('.shown')).toBeNull();
		const frame = document.querySelector('section.column iframe') as HTMLIFrameElement | null;
		expect(frame?.getAttribute('src')).toBe(
			`http://localhost:3200/embed/pending?session=${CONVERSATION_B}&host=argos&profile=workspace`
		);
	});
});

describe('a live xterm only for the chosen session and the last chosen (18/11)', () => {
	// The window's WebKit reached 1.7 GB with ~40 sessions in the rail, one live xterm each. The
	// chosen session and the three chosen before it keep one; every other open session keeps a
	// screen only, an xterm never opened and with no history.
	const six = () => [1, 2, 3, 4, 5, 6].map((n) => session(`k-${n}`, n, true));
	const NAME = 'Sobre a decisão: o nome\nMinha resposta: curto';
	const COLOR = 'Sobre a decisão: a cor\nMinha resposta: azul';

	test('the chosen one and the last three chosen are live; the others keep a screen with no history', () => {
		// Mutation: every open session mounted (the filter of before) -> six live xterms; the cap
		// off by one -> five or three.
		const t = mounted(six(), 'k-1');
		expect(t.liveKeys()).toEqual(['k-1']);
		expect(t.screenKeys()).toEqual(['k-2', 'k-3', 'k-4', 'k-5', 'k-6']);
		t.choose('k-2', 'k-3', 'k-4', 'k-5');
		expect(t.liveKeys()).toEqual(['k-2', 'k-3', 'k-4', 'k-5']);
		expect(t.screenKeys().sort()).toEqual(['k-1', 'k-6']);
		// A screen has no history, and the live ones' size.
		const screen = t.screenOf('k-6')!;
		expect(screen.options.scrollback).toBe(0);
		expect([screen.cols, screen.rows]).toEqual([COLS, ROWS]);
		// Among the live ones, a choice only changes which one shows.
		const made = xterms.made.length;
		t.choose('k-3', 'k-5');
		expect(xterms.made.length).toBe(made);
		expect(document.querySelector('.host.shown')?.getAttribute('data-key')).toBe('k-5');
	});

	test('choosing a session with no live xterm mounts one, attaches it, and the one that left keeps a screen', () => {
		// Mutation: the order of choice never touched -> the newly chosen session has no xterm on screen.
		const t = mounted(six(), 'k-1');
		t.choose('k-2', 'k-3', 'k-4');
		t.forget();
		t.choose('k-6');
		const six_ = t.liveOf('k-6');
		expect(six_?.element?.classList.contains('shown')).toBe(true);
		expect(t.screenOf('k-6')).toBeUndefined();
		// Its attach replays the screen and the history; the one that left the live set attaches
		// again as a screen.
		expect(t.attaches()).toEqual(expect.arrayContaining([attach('k-6'), attach('k-1')]));
		expect(t.attaches()).toHaveLength(2);
		expect(t.screenOf('k-1')).toBeDefined();
		// The kept screen lands in the new live xterm.
		t.emit({ kind: 'screen', key: 'k-6', data: btoa('tela') });
		expect(six_?.writes.length).toBeGreaterThan(0);
	});

	test('the xterm that leaves the live set goes with everything it owns', () => {
		// Mutation: the host kept with `visibility` (the code of before) or the destroy skipped ->
		// the xterm, its renderer and its pieces stay in memory for every session he ever chose.
		const t = mounted(six(), 'k-1');
		const first = t.liveOf('k-1')!;
		const layer = layers.made.find((l) => l.term === first)!;
		const webgl = webgls.made[0];
		expect(webgl.disposed).toBe(false);
		t.choose('k-2', 'k-3', 'k-4', 'k-5');
		expect(first.disposed).toBe(true);
		expect(layer.disposed).toBe(true);
		expect(webgl.disposed).toBe(true);
		expect(document.querySelector('[data-key="k-1"]')).toBeNull();
		// Its output goes to its screen now, never to the xterm that left.
		const before = first.writes.length;
		t.emit({ kind: 'output', key: 'k-1', data: btoa('mais') });
		expect(first.writes.length).toBe(before);
		expect(t.screenOf('k-1')!.writes.length).toBeGreaterThan(0);
	});

	test('a screen made live goes too, and a session that closes leaves the order of choice', () => {
		// Mutation: the order kept for a closed session -> opened again, it comes back live without
		// being chosen, in the place of one he chose.
		const t = mounted(six(), 'k-1');
		const screen = t.screenOf('k-3')!;
		t.choose('k-2', 'k-3', 'k-4');
		expect(screen.disposed).toBe(true);
		expect(t.liveKeys()).toEqual(['k-1', 'k-2', 'k-3', 'k-4']);
		const three = t.liveOf('k-3')!;
		const closed = six().map((s) => (s.key === 'k-3' ? session('k-3', 3, false) : s));
		t.emit({ kind: 'sessions', sessions: closed, outside: [] });
		expect(three.disposed).toBe(true);
		expect(t.liveKeys()).toEqual(['k-1', 'k-2', 'k-4']);
		expect(t.screenOf('k-3')).toBeUndefined();
		t.emit({ kind: 'sessions', sessions: six(), outside: [] });
		expect(t.liveKeys()).toEqual(['k-1', 'k-2', 'k-4']);
		expect(t.screenOf('k-3')).toBeDefined();
	});

	test('a session with a screen only still gives its card its last rows', () => {
		// Mutation: `tail` read from the live xterms only -> Ver todas shows empty cards for all but four.
		const t = mounted(six(), 'k-1');
		const screen = t.screenOf('k-2')!;
		const rows = Array.from({ length: ROWS }, (_, y) => (y >= ROWS - 3 ? `linha ${y}` : ''));
		screen.buffer = {
			active: { type: 'normal', length: ROWS, viewportY: 0, baseY: 0, getLine: (y: number) => ({ translateToString: () => rows[y] }) }
		};
		expect(t.component.tail('k-2', 2)).toEqual([`linha ${ROWS - 2}`, `linha ${ROWS - 1}`]);
		expect(t.component.tail('k-9', 2)).toEqual([]);
	});

	test('his answer to a session with a screen only goes in its input as xterm would paste it', () => {
		// Mutation: `answer` through the live xterms only -> an answer from the column to a session
		// he has not chosen lately says "closed" and is lost.
		const t = mounted(six(), 'k-1');
		expect(t.component.answer(NAME, 'k-2')).toBe(true);
		expect(t.component.answer(COLOR, 'k-2')).toBe(true);
		expect(t.typedInto('k-2')).toEqual([
			'\x1b[200~Sobre a decisão: o nome\rMinha resposta: curto\x1b[201~',
			'\x1b[200~\r\rSobre a decisão: a cor\rMinha resposta: azul\x1b[201~'
		]);
		// No bracketed paste asked: each new line would be an Enter, and nothing goes.
		t.screenOf('k-3')!.modes.bracketedPasteMode = false;
		expect(t.component.answer(NAME, 'k-3')).toBe(false);
		expect(t.typedInto('k-3')).toEqual([]);
		// Chosen afterwards, its live xterm still knows an answer waits there.
		t.choose('k-2');
		t.component.answer(NAME, 'k-2');
		expect(t.liveOf('k-2')!.pasted).toEqual([`\n\n${NAME}`]);
	});

	test('a screen answers what the program asks its terminal, and attaches again at a new connection', () => {
		// Mutation: the screen deaf to its own data -> a program waiting on the terminal's answer
		// (a hidden session as it starts) waits for ever.
		const t = mounted(six(), 'k-1');
		t.screenOf('k-4')!.data('\x1b[?1;2c');
		expect(t.typedInto('k-4')).toEqual(['\x1b[?1;2c']);
		t.forget();
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		expect(t.attaches()).toEqual(['k-1', 'k-2', 'k-3', 'k-4', 'k-5', 'k-6'].map(attach));
	});
});

describe('only the session on screen changes size when the divider is let go (19/11)', () => {
	// His Mac froze at a let-go of the divider: every open session (44) got the new size at once,
	// and each Claude Code, most of it in swap, woke to redraw. Now the chosen session takes the
	// size, and each other one takes it when it shows.
	const six = () => [1, 2, 3, 4, 5, 6].map((n) => session(`k-${n}`, n, true));
	const resizes = (sent: object[]) => sent.filter((b) => (b as { op?: string }).op === 'resize');
	/** The stack takes a new width, and the settle passes. */
	async function letGo(cols: number) {
		fitSize.cols = cols;
		for (const run of [...observers]) run();
		await new Promise((done) => setTimeout(done, SETTLE_MS + 20));
		flushSync();
	}

	test('a let-go resizes the chosen session only: the other live ones and the screens keep their size', async () => {
		// Mutation: every live xterm fitted and the screens following `size` (before) -> resizes of
		// k-2, k-3 and the screens k-4 to k-6 too.
		const t = mounted(six(), 'k-1');
		t.choose('k-2', 'k-3', 'k-1');
		t.sent.splice(0);
		await letGo(140);
		expect(resizes(t.sent)).toEqual([{ op: 'resize', key: 'k-1', cols: 140, rows: ROWS }]);
		expect(t.liveOf('k-2')?.cols).toBe(COLS);
		expect(t.screenOf('k-5')?.cols).toBe(COLS);
	});

	test('the next one shown takes the size once, and showing it again sends nothing', async () => {
		// Mutation: no fit on a choice -> k-2 shows at the old width and its session never hears of the new one.
		const t = mounted(six(), 'k-1');
		t.choose('k-2', 'k-3', 'k-1');
		await letGo(140);
		t.sent.splice(0);
		t.choose('k-2');
		expect(resizes(t.sent)).toEqual([{ op: 'resize', key: 'k-2', cols: 140, rows: ROWS }]);
		t.choose('k-1', 'k-2');
		expect(resizes(t.sent)).toHaveLength(1);
	});

	test('a session with a screen only, shown, attaches at the new size; the one that leaves the live set keeps its own', async () => {
		// Mutation: a new screen born at the live size (`size`, before) -> k-1's screen attaches at
		// 140 and resizes a session nobody is looking at.
		const t = mounted(six(), 'k-1');
		t.choose('k-2', 'k-3', 'k-4');
		await letGo(140);
		t.forget();
		t.choose('k-6');
		expect(t.attaches()).toEqual(
			expect.arrayContaining([
				{ op: 'attach', key: 'k-6', cols: 140, rows: ROWS },
				{ op: 'attach', key: 'k-1', cols: COLS, rows: ROWS }
			])
		);
		expect(t.screenOf('k-1')?.cols).toBe(COLS);
	});
});

describe('the DOM renderer, for a measurement (21/11, slice 1.2)', () => {
	const six = () => [1, 2, 3, 4, 5, 6].map((n) => session(`k-${n}`, n, true));
	const kept = () => webgls.made.filter((w) => !w.disposed).length;
	const answered = async () => {
		await new Promise((done) => setTimeout(done, 0));
		flushSync();
	};

	test('with the shell saying dom, no live terminal keeps WebGL, nor one chosen later', async () => {
		// Mutation: the answer never read -> the chosen one and the last one keep their contexts.
		const t = mounted(six(), 'k-1', () => 'session', { renderer: async () => 'dom' });
		await answered();
		expect(kept()).toBe(0);
		t.choose('k-2', 'k-3');
		expect(kept()).toBe(0);
	});

	test('with webgl, or a shell that cannot say, the chosen one and the last one keep WebGL, as today', async () => {
		// Mutation: a failed answer read as dom -> a shell of before loses its WebGL.
		for (const renderer of [async () => 'webgl' as const, () => Promise.reject(new Error('no command'))]) {
			const t = mounted(six(), 'k-1', () => 'session', { renderer });
			t.choose('k-2');
			await answered();
			expect(kept()).toBe(2);
			teardown?.();
			teardown = null;
			webgls.made.splice(0);
			xterms.made.splice(0);
		}
	});
});

describe('the page counts itself for the memory measurement (22/11, stage 4)', () => {
	test('the count has the live xterms and the screens, their lines, the pieces, and goes to the shell', async () => {
		// Mutation: the screens left out -> screens 0, and 24 lines less.
		const sessions = [1, 2, 3].map((n) => session(`k-${n}`, n, true));
		const t = mounted(sessions, 'k-1');
		for (const x of xterms.made) (x as unknown as { buffer: { normal: { length: number } } }).buffer.normal.length = 12;
		const c = stats.count!();
		expect(c.live + c.screens).toBe(3);
		expect(c.live).toBeGreaterThan(0);
		expect(c.lines).toBe(36);
		expect(c.pieces).toBe(2 * c.live);
		expect(c.tabs).toBe(0);
		expect(c.dom_nodes).toBeGreaterThan(0);
		const sent: unknown[] = [];
		t.transport.pageStats = async (s) => {
			sent.push(s);
		};
		await stats.send!(c);
		expect(sent).toEqual([c]);
	});
});

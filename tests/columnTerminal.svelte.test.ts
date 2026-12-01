// The column terminal on the mounted component: jsdom draws no canvas, so xterm and its addons are
// stand-ins (those of terminals.svelte.test.ts, with a size that changes), and the store is the
// real one, wired to the component as the page wires it.
import { afterEach, describe, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { get } from 'svelte/store';

import ColumnTerminal from '../src/lib/components/ColumnTerminal.svelte';
import { SETTLE_MS } from '../src/lib/layout';
import { createSessionsStore, type SessionsState } from '../src/lib/stores/sessions';
import type { Reply, Transport } from '../src/lib/transport';
import type { DaemonEvent, SessionView, TerminalView } from '../src/lib/types';

// The plan's phrases, as he reads them.
const NOT_THE_WINDOW = 'Só a janela do Argos fala com o terminal da coluna.';
const BUSY = 'O terminal está ocupado.';
const OLD_DAEMON = 'O terminal chega quando o processo de fundo for reiniciado.';
const REOPEN = 'Reabra a janela do Argos para usar o terminal.';
const SHELL_CLOSED = 'O terminal fechou. Uma tecla abre outro.';
// The window shell's phrases for a request the link did not carry (`src-tauri/src/client.rs`).
const CLOSED = 'O processo de fundo fechou a conexão.';
const NO_ANSWER = 'O processo de fundo não respondeu.';
// And for one asked while the window has no link (`src-tauri/src/commands.rs`).
const NOT_CONNECTED = 'A janela ainda não se ligou ao processo de fundo.';

const COLS = 100;
const ROWS = 30;

/** A key as the terminal's key handler gets it. */
type KeyDown = Pick<KeyboardEvent, 'type' | 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'preventDefault'>;

/** What the tests read of a stand-in xterm. */
interface StandIn {
	element: HTMLElement | undefined;
	/** What was written in it, as text. */
	written: string[];
	focused: number;
	disposed: boolean;
	/** What xterm sends for a key or a paste. */
	data: (data: string) => void;
	/** A key the window may take before xterm does. */
	key: (e: KeyDown) => boolean;
}

/** Every stand-in xterm in the order the component made them, the size a fit finds, and what must never be made. */
const xterms = vi.hoisted(() => ({
	made: [] as unknown[],
	size: { cols: 100, rows: 30 },
	webgl: 0,
	pieces: 0,
	/** What each ResizeObserver calls when the column's size changes. */
	observers: [] as (() => void)[]
}));

vi.mock('@xterm/xterm', () => {
	const disposable = () => ({ dispose() {} });
	class Terminal {
		cols = 100;
		rows = 30;
		element: HTMLElement | undefined;
		options: Record<string, unknown> = {};
		unicode = { activeVersion: '6' };
		modes = { bracketedPasteMode: false };
		buffer = { active: { type: 'normal', length: 0, viewportY: 0, baseY: 0, getLine: () => undefined } };
		written: string[] = [];
		focused = 0;
		disposed = false;
		data: (data: string) => void = () => {};
		key: (e: unknown) => boolean = () => true;
		resized: (size: { cols: number; rows: number }) => void = () => {};
		constructor() {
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
		onBinary = disposable;
		onResize(handler: (size: { cols: number; rows: number }) => void) {
			this.resized = handler;
			return disposable();
		}
		onScroll = disposable;
		/** What a fit does: the new size, told to whoever listens, when it is new. */
		resizeTo(cols: number, rows: number) {
			if (cols === this.cols && rows === this.rows) return;
			this.cols = cols;
			this.rows = rows;
			this.resized({ cols, rows });
		}
		write(data: string | Uint8Array, done?: () => void) {
			this.written.push(typeof data === 'string' ? data : new TextDecoder().decode(data));
			done?.();
		}
		focus() {
			this.focused += 1;
		}
		paste() {}
		scrollToLine() {}
		dispose() {
			this.disposed = true;
		}
	}
	return { Terminal };
});
// jsdom lays nothing out, so the fit stands in for the column's layout: the stack is a flex child of
// the section, and every other child the section has takes two rows from it.
vi.mock('@xterm/addon-fit', () => {
	type Fitted = { element?: HTMLElement; resizeTo(cols: number, rows: number): void };
	return {
		FitAddon: class {
			term: Fitted | null = null;
			activate(term: Fitted) {
				this.term = term;
			}
			fit() {
				const section = this.term?.element?.closest('.stack')?.parentElement;
				const others = section ? section.children.length - 1 : 0;
				this.term?.resizeTo(xterms.size.cols, xterms.size.rows - 2 * others);
			}
		}
	};
});
vi.mock('@xterm/addon-unicode11', () => ({ Unicode11Addon: class {} }));
vi.mock('@xterm/addon-webgl', () => ({
	WebglAddon: class {
		constructor() {
			xterms.webgl += 1;
		}
		onContextLoss() {
			return { dispose() {} };
		}
		dispose() {}
	}
}));
vi.mock('$lib/pieceLayer', () => ({
	createPieceLayer: () => {
		xterms.pieces += 1;
		return { scan() {}, painted: () => 0, dispose() {} };
	}
}));

// jsdom has no ResizeObserver: the tests call what it would when they say the column resized, and
// it calls it by itself when the observed box's flex siblings come or go (which change its height).
vi.stubGlobal(
	'ResizeObserver',
	class {
		changed: () => void;
		siblings: MutationObserver | null = null;
		constructor(changed: () => void) {
			this.changed = changed;
			xterms.observers.push(changed);
		}
		observe(box: HTMLElement) {
			if (!box.parentElement) return;
			this.siblings = new MutationObserver(() => this.changed());
			this.siblings.observe(box.parentElement, { childList: true });
		}
		disconnect() {
			this.siblings?.disconnect();
		}
	}
);

type Body = { op: string } & Record<string, unknown>;

/** A transport that keeps what was asked and lets the test answer for the background process. */
function fakeTransport() {
	const asked: Body[] = [];
	/** What argosd answers each operation, in turn; none left, it answers with no refusal. */
	const answers: Record<string, (string | null)[]> = {};
	/** Requests of an operation whose answer the test gives when it chooses, in turn. */
	const deferred: Record<string, { answer?: (error: string | null) => void }[]> = {};
	/** Operations whose request fails on the way, as a bug of the page or the shell would. */
	const rejects = new Set<string>();
	let listener: ((e: DaemonEvent) => void) | null = null;
	const transport: Transport = {
		async request(body) {
			const b = body as Body;
			asked.push(b);
			if (rejects.has(b.op)) throw new Error(`${b.op} lost on the way`);
			const slot = deferred[b.op]?.shift();
			if (slot) return new Promise<Reply>((done) => (slot.answer = (error) => done({ error, key: null })));
			return { error: answers[b.op]?.shift() ?? null, key: null };
		},
		async send(body) {
			asked.push(body as Body);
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
	/** The next request of `op` waits; the function returned answers it (a refusal, or none). */
	const defer = (op: string) => {
		const slot: { answer?: (error: string | null) => void } = {};
		(deferred[op] ??= []).push(slot);
		return async (error: string | null = null) => {
			if (!slot.answer) throw new Error(`no ${op} was asked`);
			slot.answer(error);
			await settle();
		};
	};
	return { transport, asked, answers, rejects, emit, defer };
}

/** No shell yet: the row has a terminal, and argosd hosts none for it. */
const NONE: TerminalView = { open: false, busy: false };
/** A shell lives for the row. */
const LIVE: TerminalView = { open: true, busy: false };

/** A row; `terminal` null is a row from a background process older than the column terminal. */
function session(key: string, number: number, open: boolean, terminal: TerminalView | null = NONE): SessionView {
	return {
		key,
		number,
		name: `bancada-${number}`,
		cwd: `/Users/v/workspace/obra-${number}`,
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

const opening = (key: string, cols = COLS, rows = ROWS) => ({ op: 'terminal_open', key, cols, rows });
const typing = (key: string, text: string) => ({ op: 'terminal_input', key, data: btoa(text) });

/** The answers already on their way land, and the page draws what they changed. */
async function settle() {
	for (let i = 0; i < 10; i++) await Promise.resolve();
	flushSync();
}

let teardown: (() => void) | null = null;
afterEach(() => {
	teardown?.();
	teardown = null;
	xterms.made.splice(0);
	xterms.observers.splice(0);
	xterms.size = { cols: COLS, rows: ROWS };
	xterms.webgl = 0;
	xterms.pieces = 0;
	vi.useRealTimers();
});

/** The column terminal mounted on a connected store with these rows, `selected` chosen, the Terminal on screen or not. */
function mounted(sessions: SessionView[], selected: string, shown: boolean) {
	const { transport, asked, answers, rejects, emit, defer } = fakeTransport();
	const store = createSessionsStore(transport);
	store.start();
	emit({ kind: 'connected' });
	emit({ kind: 'sessions', sessions, outside: [] });
	store.select(selected);
	// What the page passes from `$store`, kept in step with the store, and what the column shows.
	let state = $state.raw<SessionsState>(get(store));
	const stop = store.subscribe((s) => (state = s));
	const column = $state({ shown });
	const component = mount(ColumnTerminal, {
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
			get shown() {
				return column.shown;
			}
		}
	});
	flushSync();
	teardown = () => {
		unmount(component);
		stop();
		document.body.replaceChildren();
		document.body.removeAttribute('inert');
	};
	const of = (op: string) => () => asked.filter((body) => body.op === op);
	return {
		component,
		answers,
		rejects,
		defer,
		emit,
		/** Argosd's list of rows, as it sends one at every change. */
		list: (rows: SessionView[]) => emit({ kind: 'sessions', sessions: rows, outside: [] }),
		show(on: boolean) {
			column.shown = on;
			flushSync();
		},
		select(key: string) {
			store.select(key);
			flushSync();
		},
		opens: of('terminal_open'),
		inputs: of('terminal_input'),
		resizes: of('terminal_resize'),
		places: of('terminal_place'),
		asked: () => asked.map(({ op, key }) => `${op} ${key}`),
		/** Forgets what was asked so far. */
		forget: () => asked.splice(0),
		/** The stand-in xterms, in the order the component made them. */
		terms: () => xterms.made as StandIn[],
		hosts: () => [...document.querySelectorAll<HTMLElement>('section.shell .host')],
		/** What the pane says over the chosen row's shell, if anything. */
		said: () => document.querySelector('section.shell .said')?.textContent ?? null,
		/** Every line over the chosen row's shell, in order. */
		over: () => [...document.querySelectorAll('section.shell .over p')].map((p) => p.textContent),
		/** What the pane says instead of a shell, if anything. */
		line: () => document.querySelector('section.shell .line')?.textContent ?? null
	};
}

const keyDown = (over: Partial<KeyDown>): KeyDown => ({
	type: 'keydown',
	key: 'a',
	ctrlKey: false,
	metaKey: false,
	altKey: false,
	shiftKey: false,
	preventDefault() {},
	...over
});

describe('one shell per row, opened the first time its Terminal shows', () => {
	test('a row opens its shell only the first time it shows the Terminal, and keeps it after', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', false);
		// Nothing shown, nothing made: a row that never shows its Terminal costs nothing.
		t.select('k-b');
		t.select('k-a');
		expect(t.terms()).toHaveLength(0);
		expect(t.opens()).toEqual([]);

		t.show(true);
		expect(t.terms()).toHaveLength(1);
		expect(t.opens()).toEqual([opening('k-a')]);
		await settle();
		t.list([session('k-a', 2, true, LIVE), session('k-b', 3, true)]);

		// Hidden and shown again, the same xterm on the same shell: nothing is asked again.
		t.show(false);
		t.show(true);
		await settle();
		expect(t.terms()).toHaveLength(1);
		expect(t.terms()[0].disposed).toBe(false);
		expect(t.opens()).toEqual([opening('k-a')]);
	});

	test('each row has its own xterm, only the chosen row is visible, and a row that leaves takes its own', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', true);
		t.select('k-b');
		t.select('k-a');
		await settle();
		expect(t.terms()).toHaveLength(2);
		expect(t.opens()).toEqual([opening('k-a'), opening('k-b')]);
		expect(t.hosts().map((h) => h.classList.contains('shown'))).toEqual([true, false]);

		// A row's bytes reach its own xterm only.
		const [a, b] = t.terms();
		t.emit({ kind: 'terminal_output', key: 'k-b', data: btoa('obra 3') });
		expect(a.written).toEqual([]);
		expect(b.written).toEqual(['obra 3']);

		t.list([session('k-a', 2, true, LIVE)]);
		expect(t.hosts()).toHaveLength(1);
		expect(b.disposed).toBe(true);
		expect(a.disposed).toBe(false);
	});

	test('a shell has no WebGL renderer and no layer of pieces', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, false)], 'k-a', true);
		t.select('k-b');
		await settle();
		t.emit({ kind: 'terminal_screen', key: 'k-b', data: btoa('$ ') });
		t.emit({ kind: 'terminal_output', key: 'k-b', data: btoa('make test\r\n') });
		expect(t.terms()).toHaveLength(2);
		expect(xterms.webgl).toBe(0);
		expect(xterms.pieces).toBe(0);
	});

	test('a row whose session closed still types in its shell', () => {
		const t = mounted([session('k-a', 2, false, LIVE)], 'k-a', true);
		const [term] = t.terms();
		term.data('git status\r');
		expect(t.inputs()).toEqual([typing('k-a', 'git status\r')]);
	});
});

describe('what the pane says instead of the shell', () => {
	test('a row from a background process older than the terminal says so, and no shell opens', () => {
		const t = mounted([session('k-a', 2, true, null)], 'k-a', true);
		expect(t.line()).toBe(OLD_DAEMON);
		expect(t.terms()).toHaveLength(0);
		expect(t.opens()).toEqual([]);
	});

	test('a window argosd does not read as the window is told to reopen, and its keys reach no shell', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		t.answers.terminal_open = [NOT_THE_WINDOW];
		t.show(true);
		await settle();
		expect(t.said()).toBe(REOPEN);
		// The same connection stays refused: a key asks nothing, and goes nowhere.
		t.forget();
		t.terms()[0].data('ls\r');
		await settle();
		expect(t.asked()).toEqual([]);
		expect(t.said()).toBe(REOPEN);
	});

	test('exit with the Terminal on screen says it closed, and the next key opens another instead of going to the dead shell', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		const [term] = t.terms();
		const [host] = t.hosts();
		term.data('exit\r');
		expect(t.inputs()).toEqual([typing('k-a', 'exit\r')]);
		t.forget();

		// The shell exited: argosd's list says so.
		t.list([session('k-a', 2, true, NONE)]);
		expect(t.said()).toBe(SHELL_CLOSED);
		expect(host.classList.contains('closed')).toBe(true);
		expect(t.opens()).toEqual([]);

		// The next key opens another; it does not go to the dead shell, nor do the keys while it comes.
		term.data('l');
		term.data('s');
		expect(t.inputs()).toEqual([]);
		expect(t.opens()).toEqual([opening('k-a')]);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		expect(t.said()).toBeNull();
		expect(host.classList.contains('closed')).toBe(false);

		term.data('ls\r');
		expect(t.inputs()).toEqual([typing('k-a', 'ls\r')]);
		expect(t.opens()).toHaveLength(1);
	});

	test('a shell that lived and is gone says it closed over the phrase its pane held', async () => {
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		await settle();
		// A redraw's open has no answer in time: the pane says so, and the shell lives on.
		t.answers.terminal_open = [NO_ANSWER];
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		await settle();
		expect(t.said()).toBe(NO_ANSWER);
		t.forget();

		t.list([session('k-a', 2, true, NONE)]);
		expect(t.said()).toBe(SHELL_CLOSED);
		expect(t.opens()).toEqual([]);
		t.terms()[0].data('l');
		expect(t.opens()).toEqual([opening('k-a')]);
		expect(t.inputs()).toEqual([]);
	});

	test('a shell that lived and is gone under a refused window keeps the reopen phrase until a new connection', async () => {
		// "Uma tecla abre outro" would be untrue there: that window's keys open nothing.
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', false);
		t.answers.terminal_open = [NOT_THE_WINDOW];
		t.show(true);
		await settle();
		expect(t.said()).toBe(REOPEN);
		t.forget();

		t.list([session('k-a', 2, true, NONE)]);
		expect(t.said()).toBe(REOPEN);
		t.terms()[0].data('l');
		await settle();
		expect(t.asked()).toEqual([]);
	});

	test('with no row chosen there is no shell to show', () => {
		const t = mounted([session('k-a', 2, true)], 'k-z', true);
		expect(t.line()).toBe('Escolha uma sessão no trilho.');
		expect(t.terms()).toHaveLength(0);
	});
});

describe('the shell attaches again', () => {
	test('a new connection opens again the shell argosd lists as alive, and its kept screen is drawn anew', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		const [term] = t.terms();
		t.emit({ kind: 'terminal_output', key: 'k-a', data: btoa('$ make test\r\n') });
		t.forget();

		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		// The list held at the connection is the one from before it; argosd's next one decides.
		expect(t.opens()).toEqual([]);
		t.list([session('k-a', 2, true, LIVE)]);
		expect(t.opens()).toEqual([opening('k-a')]);
		await settle();

		// The kept screen resets the xterm, and is written whole.
		term.written.splice(0);
		t.emit({ kind: 'terminal_screen', key: 'k-a', data: btoa('$ make test\r\nok\r\n$ ') });
		expect(term.written).toEqual(['\x1bc', '$ make test\r\nok\r\n$ ']);
		term.data('l');
		expect(t.inputs()).toEqual([typing('k-a', 'l')]);

		// Another list on the same connection opens nothing again.
		t.forget();
		t.list([session('k-a', 2, true, LIVE)]);
		expect(t.opens()).toEqual([]);
	});

	test('a shell that died with argosd while the window was away does not come back by itself', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		t.forget();

		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.list([session('k-a', 2, false, NONE)]);
		expect(t.opens()).toEqual([]);
		expect(t.said()).toBe(SHELL_CLOSED);

		t.terms()[0].data('\r');
		expect(t.opens()).toEqual([opening('k-a')]);
		expect(t.inputs()).toEqual([]);
	});

	test('a shell the first list of a new connection says is gone is not opened, whatever its pane said, until his key', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		// A redraw's open is on its way when argosd restarts: the link drops under it.
		const answer = t.defer('terminal_open');
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		t.emit({ kind: 'disconnected' });
		await answer(CLOSED);
		expect(t.said()).toBe(CLOSED);
		t.emit({ kind: 'connected' });
		t.forget();

		// The new argosd lists no shell for the row: none is born without a key of his.
		t.list([session('k-a', 2, true, NONE)]);
		expect(t.opens()).toEqual([]);
		expect(t.said()).toBe(SHELL_CLOSED);
		// Another list on the same connection changes nothing.
		t.list([session('k-a', 2, true, NONE)]);
		expect(t.opens()).toEqual([]);
		expect(t.said()).toBe(SHELL_CLOSED);

		// His key opens one and goes nowhere itself; a list that does not show the new shell yet
		// does not count as one closing.
		const born = t.defer('terminal_open');
		t.terms()[0].data('l');
		expect(t.opens()).toEqual([opening('k-a')]);
		expect(t.inputs()).toEqual([]);
		t.list([session('k-a', 2, true, NONE)]);
		await born(null);
		expect(t.said()).toBeNull();
		t.terms()[0].data('s');
		expect(t.inputs()).toEqual([typing('k-a', 's')]);
	});

	test('a shell the first list of a new connection says is gone lifts the reopen phrase, and opens only at his key', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		t.answers.terminal_open = [NOT_THE_WINDOW];
		t.show(true);
		await settle();
		expect(t.said()).toBe(REOPEN);

		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();
		t.list([session('k-a', 2, true, NONE)]);
		expect(t.opens()).toEqual([]);
		expect(t.said()).toBe(SHELL_CLOSED);

		t.terms()[0].data('l');
		expect(t.opens()).toEqual([opening('k-a')]);
		expect(t.inputs()).toEqual([]);
	});

	test('a shell the first list of a new connection says lives opens again, though its pane said to reopen the window', async () => {
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', false);
		t.answers.terminal_open = [NOT_THE_WINDOW];
		t.show(true);
		await settle();
		expect(t.said()).toBe(REOPEN);

		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();
		t.list([session('k-a', 2, true, LIVE)]);
		expect(t.opens()).toEqual([opening('k-a')]);
		await settle();
		expect(t.said()).toBeNull();
		t.terms()[0].data('l');
		expect(t.inputs()).toEqual([typing('k-a', 'l')]);
	});

	test('a Terminal shown while the link is down says it closed at the first list with no shell for it', async () => {
		// Final review of B, M3. Mutation: only the reopen phrase gives way at a new connection -> the
		// pane goes on saying the window is not connected, once it is.
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		t.emit({ kind: 'disconnected' });
		t.answers.terminal_open = [NOT_CONNECTED];
		t.show(true);
		await settle();
		expect(t.said()).toBe(NOT_CONNECTED);

		t.emit({ kind: 'connected' });
		t.forget();
		t.list([session('k-a', 2, true, NONE)]);
		expect(t.opens()).toEqual([]);
		expect(t.said()).toBe(SHELL_CLOSED);
		t.terms()[0].data('l');
		expect(t.opens()).toEqual([opening('k-a')]);
		expect(t.inputs()).toEqual([]);
	});

	test('a redraw before the first list of a new connection opens nothing, and a list that says no shell lives keeps it so', async () => {
		// Final review of B, M1. Mutation: a redraw trusts the list of the connection before -> a zsh
		// is born for a shell that died with the argosd before, with no key of his.
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();

		// The page lets the shell's output go before argosd's first list: the list it holds is the
		// one from before the connection, which says the shell lives.
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		expect(t.opens()).toEqual([]);
		t.list([session('k-a', 2, true, NONE)]);
		expect(t.opens()).toEqual([]);
		expect(t.said()).toBe(SHELL_CLOSED);
	});

	test('a redraw before the first list of a new connection leaves the open to a list that says the shell lives', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();

		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		expect(t.opens()).toEqual([]);
		t.list([session('k-a', 2, true, LIVE)]);
		expect(t.opens()).toEqual([opening('k-a')]);
		await settle();
		expect(t.opens()).toHaveLength(1);
		expect(t.said()).toBeNull();

		// Once that list came, a redraw opens it again.
		t.forget();
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		expect(t.opens()).toEqual([opening('k-a')]);
	});

	test('a new connection to a background process older than the terminal opens no shell', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();

		t.list([session('k-a', 2, true, null)]);
		expect(t.opens()).toEqual([]);
		expect(t.line()).toBe(OLD_DAEMON);
	});

	test('a redraw of the row shell opens it again, and a redraw of its session does not', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		t.forget();

		t.emit({ kind: 'redraw', keys: ['k-a'], terminals: [] });
		expect(t.opens()).toEqual([]);
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		expect(t.opens()).toEqual([opening('k-a')]);
	});
});

describe('the size and the keys', () => {
	test('a new size reaches the shell only once the column stops resizing', async () => {
		vi.useFakeTimers();
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, LIVE)]);
		const resized = () => xterms.observers.forEach((changed) => changed());

		xterms.size = { cols: 46, rows: 20 };
		resized();
		vi.advanceTimersByTime(SETTLE_MS - 1);
		// The drag goes on: the wait starts over.
		xterms.size = { cols: 52, rows: 22 };
		resized();
		vi.advanceTimersByTime(SETTLE_MS - 1);
		expect(t.resizes()).toEqual([]);
		vi.advanceTimersByTime(1);
		expect(t.resizes()).toEqual([{ op: 'terminal_resize', key: 'k-a', cols: 52, rows: 22 }]);
	});

	test('the window keeps its own keys, and Enter with a modifier is left to xterm, as an ordinary terminal sends it', () => {
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		const [term] = t.terms();
		// Cmd+2, the window's: the shell never hears it.
		expect(term.key(keyDown({ key: '2', metaKey: true }))).toBe(false);
		// Option+Left, a word back, as iTerm sends it.
		expect(term.key(keyDown({ key: 'ArrowLeft', altKey: true }))).toBe(false);
		// Ctrl+Enter is not Claude Code's send now here.
		expect(term.key(keyDown({ key: 'Enter', ctrlKey: true }))).toBe(true);
		expect(t.inputs()).toEqual([typing('k-a', '\x1bb')]);
	});

	test('focus gives the keys to the chosen row shell, never under an inert window', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', true);
		t.select('k-b');
		await settle();
		const [a, b] = t.terms();
		t.component.focus();
		expect([a.focused, b.focused]).toEqual([0, 1]);
		document.body.setAttribute('inert', '');
		t.component.focus();
		expect(b.focused).toBe(1);
	});
});

describe('a command taken to the row shell', () => {
	test('the shell opens before the command is placed, with an xterm for a row that never showed its Terminal', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, false)], 'k-a', false);
		expect(await t.component.take('k-b', 'make test')).toBeNull();
		expect(t.asked()).toEqual(['terminal_open k-b', 'terminal_place k-b']);
		expect(t.places()).toEqual([{ op: 'terminal_place', key: 'k-b', text: 'make test' }]);
		// Its xterm takes the shell's screen, hidden behind the chosen row.
		expect(t.terms()).toHaveLength(1);
		expect(t.hosts().map((h) => h.classList.contains('shown'))).toEqual([false]);

		// Again, on the shell the list now says lives and this connection attached: placed with no
		// open, which would send the whole screen again (final review, M1).
		t.forget();
		t.list([session('k-a', 2, true), session('k-b', 3, false, LIVE)]);
		expect(await t.component.take('k-b', 'git log')).toBeNull();
		expect(t.asked()).toEqual(['terminal_place k-b']);
	});

	test('a take on a shell attached and alive places at once: no open, and no screen sent again', async () => {
		// Final review, M1. Mutation: an open before every placement -> his column terminal resets and
		// redraws up to 2000 lines at each click, jumping off the log he was reading.
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		await settle();
		t.forget();
		expect(await t.component.take('k-a', 'make test')).toBeNull();
		expect(t.opens()).toEqual([]);
		expect(t.places()).toEqual([{ op: 'terminal_place', key: 'k-a', text: 'make test' }]);
	});

	test('a take opens first on a shell that closed, and after a new connection', async () => {
		// Mutation: the open skipped on what the window last knew -> no shell born for a closed one,
		// and a shell of the argosd before a restart taken as attached.
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		await settle();
		t.list([session('k-a', 2, true, NONE)]);
		t.forget();
		expect(await t.component.take('k-a', 'make test')).toBeNull();
		expect(t.asked()).toEqual(['terminal_open k-a', 'terminal_place k-a']);

		t.list([session('k-a', 2, true, LIVE)]);
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();
		expect(await t.component.take('k-a', 'git log')).toBeNull();
		expect(t.asked()).toEqual(['terminal_open k-a', 'terminal_place k-a']);
	});

	test('a refusal comes back as its phrase, and a window argosd refuses never places', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true, null)], 'k-a', true);
		await settle();
		t.answers.terminal_place = [BUSY];
		expect(await t.component.take('k-a', 'make test')).toBe(BUSY);

		t.forget();
		t.answers.terminal_open = [NOT_THE_WINDOW];
		expect(await t.component.take('k-a', 'make test')).toBe(REOPEN);
		expect(t.places()).toEqual([]);

		// A row from an older background process has no shell to take it.
		t.forget();
		expect(await t.component.take('k-b', 'make test')).toBe(OLD_DAEMON);
		expect(t.asked()).toEqual([]);
	});

	test('two takes of a row whose shell shows: one placement, and the second hears BUSY', async () => {
		// The shell is attached and alive, so neither take opens it again (final review, M1).
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		await settle();
		t.forget();
		const first = t.component.take('k-a', 'make test');
		const second = t.component.take('k-a', 'make test');
		expect(await second).toBe(BUSY);
		expect(await first).toBeNull();
		expect(t.asked()).toEqual(['terminal_place k-a']);
		// The take done, the next one goes.
		t.forget();
		expect(await t.component.take('k-a', 'git log')).toBeNull();
		expect(t.asked()).toEqual(['terminal_place k-a']);
	});

	test('two takes of a row whose xterm is not mounted yet: one open, one placement, and the second hears BUSY', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, false)], 'k-a', false);
		const first = t.component.take('k-b', 'make test');
		const second = t.component.take('k-b', 'make test');
		expect(await second).toBe(BUSY);
		expect(await first).toBeNull();
		expect(t.asked()).toEqual(['terminal_open k-b', 'terminal_place k-b']);
		expect(t.terms()).toHaveLength(1);
	});

	test('a row that lost its terminal while its xterm was mounting says the background process is older', async () => {
		// Re-review of B5. Mutation: BUSY for any row still listed -> he waits for a shell that never comes.
		const t = mounted([session('k-a', 2, true), session('k-b', 3, false)], 'k-a', false);
		const taken = t.component.take('k-b', 'make test');
		// argosd restarted older, before the xterm mounted: the row is listed with no terminal.
		t.list([session('k-a', 2, true), session('k-b', 3, false, null)]);
		expect(await taken).toBe(OLD_DAEMON);
		expect(t.places()).toEqual([]);
		expect(t.terms()).toHaveLength(0);
	});

	test('a row off the list asks argosd for the placement alone, with no xterm made', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		t.answers.terminal_place = ['Essa sessão não existe mais.'];
		expect(await t.component.take('k-z', 'make test')).toBe('Essa sessão não existe mais.');
		expect(t.asked()).toEqual(['terminal_place k-z']);
		expect(t.terms()).toHaveLength(0);
	});
});

describe('what a take that placed nothing says over the shell', () => {
	test('a refusal is one line over its own row\'s shell for 5 s, as a link\'s error', async () => {
		// Plan's test. Mutation: the refusal left to the button -> a click that places nothing says
		// nothing; or said over every row's shell; or kept past the link error's time.
		vi.useFakeTimers();
		const t = mounted([session('k-a', 2, true, LIVE), session('k-b', 3, true, LIVE)], 'k-a', true);
		await settle();
		t.answers.terminal_place = [BUSY];
		expect(await t.component.take('k-a', 'make test')).toBe(BUSY);
		expect(t.over()).toEqual([BUSY]);
		t.select('k-b');
		expect(t.over()).toEqual([]);
		t.select('k-a');
		expect(t.over()).toEqual([BUSY]);
		vi.advanceTimersByTime(4999);
		flushSync();
		expect(t.over()).toEqual([BUSY]);
		vi.advanceTimersByTime(1);
		flushSync();
		expect(t.over()).toEqual([]);
	});

	test('a card\'s take, quiet, says no refusal over the shell: the card says it', async () => {
		// Mutation: quiet ignored -> "ocupado" over the shell and on the card at once.
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		await settle();
		t.answers.terminal_place = [BUSY, BUSY];
		expect(await t.component.take('k-a', 'make test', true)).toBe(BUSY);
		expect(t.over()).toEqual([]);
		// The button's take still says its own.
		expect(await t.component.take('k-a', 'make test')).toBe(BUSY);
		expect(t.over()).toEqual([BUSY]);
	});

	test('a refusal goes with the terminal of a row that comes back from an older argosd', async () => {
		// C5 review, M-5, and final review, M6. Mutation: the refusal kept for a row with no terminal ->
		// "ocupado" stands over the line that says the terminal comes after a restart.
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		await settle();
		t.answers.terminal_place = [BUSY];
		expect(await t.component.take('k-a', 'make test')).toBe(BUSY);
		expect(t.over()).toEqual([BUSY]);
		t.list([session('k-a', 2, true, null)]);
		expect(t.line()).toBe(OLD_DAEMON);
		expect(t.over()).toEqual([]);
		// Back with its terminal within the 5 s, the refusal is gone, not only hidden.
		t.list([session('k-a', 2, true, LIVE)]);
		await settle();
		expect(t.over()).toEqual([]);
	});

	test('a refusal the pane already says adds no second line', async () => {
		// Mutation: every refusal said again -> "Reabra a janela" twice, or a line over the phrase of
		// an older argosd.
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true, null)], 'k-a', false);
		t.answers.terminal_open = [NOT_THE_WINDOW];
		expect(await t.component.take('k-a', 'make test')).toBe(REOPEN);
		expect(t.over()).toEqual([REOPEN]);
		t.select('k-b');
		expect(await t.component.take('k-b', 'make test')).toBe(OLD_DAEMON);
		expect(t.line()).toBe(OLD_DAEMON);
		expect(t.over()).toEqual([]);
	});

	test('a shell that closed while the take opened it keeps its phrase, with the refusal under it', async () => {
		// Mutation: the refusal in place of the standing phrase -> the pane stops saying the shell closed.
		// The list has not said the shell lives, so the take opens it first.
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		const answer = t.defer('terminal_open');
		const taken = t.component.take('k-a', 'make test');
		t.list([session('k-a', 2, true, NONE)]);
		t.answers.terminal_place = [BUSY];
		await answer(null);
		expect(await taken).toBe(BUSY);
		expect(t.over()).toEqual([SHELL_CLOSED, BUSY]);
	});

	test('a take that lands lifts the refusal said before it, never one that came while it was on its way', async () => {
		// Mutation: no lift -> "ocupado" over a line that just landed; lifted by any landing -> the
		// second take's BUSY gone the moment the first one lands, before he could read it.
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', true);
		await settle();
		t.answers.terminal_place = [BUSY];
		await t.component.take('k-a', 'make test');
		expect(t.over()).toEqual([BUSY]);
		expect(await t.component.take('k-a', 'make test')).toBeNull();
		expect(t.over()).toEqual([]);

		const answer = t.defer('terminal_place');
		const first = t.component.take('k-a', 'git log');
		expect(await t.component.take('k-a', 'git status')).toBe(BUSY);
		expect(t.over()).toEqual([BUSY]);
		await settle();
		await answer(null);
		expect(await first).toBeNull();
		expect(t.over()).toEqual([BUSY]);
		expect(t.places().map((p) => p.text)).toEqual(['make test', 'make test', 'git log']);
	});

	test('a take that fails on its way resolves with a phrase and says it: it never rejects', async () => {
		// Review of C3, addition 1. Mutation: the failure passed on -> the button drops it unseen, and
		// his click shows nothing; or the row kept busy after it.
		// The list never says the shell lives, so every take opens it first.
		const t = mounted([session('k-a', 2, true)], 'k-a', true);
		await settle();
		t.rejects.add('terminal_place');
		await expect(t.component.take('k-a', 'make test')).resolves.toBe(NO_ANSWER);
		expect(t.over()).toEqual([NO_ANSWER]);
		t.rejects.delete('terminal_place');
		expect(await t.component.take('k-a', 'make test')).toBeNull();
		t.rejects.add('terminal_open');
		await expect(t.component.take('k-a', 'git log')).resolves.toBe(NO_ANSWER);
		expect(t.over()).toEqual([NO_ANSWER]);
		// C5 review, M-2. Mutation: the open's rejection leaves it opening -> every later open hands
		// back the same rejection, and the row's shell is dead until the xterm is made again.
		t.rejects.delete('terminal_open');
		const opens = t.opens().length;
		expect(await t.component.take('k-a', 'git log')).toBeNull();
		expect(t.opens()).toHaveLength(opens + 1);
		expect(t.over()).toEqual([]);
	});
});

describe('what lands while an open is on its way', () => {
	test('a shell that closes while its open is on its way stays closed, and keeps the keys from the dead shell', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		const answer = t.defer('terminal_open');
		t.show(true);
		expect(t.opens()).toEqual([opening('k-a')]);
		// Born, and gone at once (a profile that exits), before the open is answered.
		t.list([session('k-a', 2, true, LIVE)]);
		t.list([session('k-a', 2, true, NONE)]);
		await answer(null);
		expect(t.said()).toBe(SHELL_CLOSED);

		t.forget();
		t.terms()[0].data('l');
		expect(t.inputs()).toEqual([]);
		expect(t.opens()).toEqual([opening('k-a')]);
	});

	test('a redraw while the open is on its way asks for one more open after it, and only one', async () => {
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', false);
		const answer = t.defer('terminal_open');
		t.show(true);
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		expect(t.opens()).toEqual([opening('k-a')]);
		await answer(null);
		expect(t.opens()).toEqual([opening('k-a'), opening('k-a')]);
		await settle();
		expect(t.opens()).toHaveLength(2);
	});

	test('a redraw during the first open of a shell never born asks for one more open after it', async () => {
		// Re-review of B5: the redraw was dropped, since the shell was not alive yet, and the screen
		// the first open drew before the output was let go stayed. Mutation: alive looked at first.
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		const answer = t.defer('terminal_open');
		t.show(true);
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		expect(t.opens()).toEqual([opening('k-a')]);
		await answer(null);
		expect(t.opens()).toEqual([opening('k-a'), opening('k-a')]);
	});

	test('the open after a redraw goes out only when the first one found a shell for his keys', async () => {
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		const answer = t.defer('terminal_open');
		t.show(true);
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		await answer(NOT_THE_WINDOW);
		expect(t.opens()).toEqual([opening('k-a')]);
		expect(t.said()).toBe(REOPEN);
	});

	test('a redraw while the open is on its way asks nothing more once the list says the shell closed', async () => {
		const t = mounted([session('k-a', 2, true, LIVE)], 'k-a', false);
		const answer = t.defer('terminal_open');
		t.show(true);
		t.emit({ kind: 'redraw', keys: [], terminals: ['k-a'] });
		t.list([session('k-a', 2, true, NONE)]);
		await answer(null);
		expect(t.opens()).toEqual([opening('k-a')]);
		expect(t.said()).toBe(SHELL_CLOSED);
	});

	test('a size that changes while the first open is on its way reaches the shell once it is open', async () => {
		vi.useFakeTimers();
		const t = mounted([session('k-a', 2, true)], 'k-a', false);
		const answer = t.defer('terminal_open');
		t.show(true);
		xterms.size = { cols: 46, rows: 20 };
		xterms.observers.forEach((changed) => changed());
		vi.advanceTimersByTime(SETTLE_MS);
		expect(t.resizes()).toEqual([]);
		await answer(null);
		expect(t.resizes()).toEqual([{ op: 'terminal_resize', key: 'k-a', cols: 46, rows: 20 }]);
		// The size it has is the one the shell has: nothing more goes.
		await settle();
		expect(t.resizes()).toHaveLength(1);
	});
});

describe('what never changes a size or stays behind', () => {
	test('a phrase that comes or goes over the shell resizes no shell', async () => {
		vi.useFakeTimers();
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', true);
		t.select('k-b');
		t.select('k-a');
		await settle();
		t.list([session('k-a', 2, true, LIVE), session('k-b', 3, true, LIVE)]);
		const settled = async () => {
			await settle();
			vi.advanceTimersByTime(SETTLE_MS);
		};

		// k-a's shell closed: its phrase shows over it.
		t.list([session('k-a', 2, true, NONE), session('k-b', 3, true, LIVE)]);
		expect(t.said()).toBe(SHELL_CLOSED);
		await settled();
		// To the row with no phrase and back.
		t.select('k-b');
		expect(t.said()).toBeNull();
		await settled();
		t.select('k-a');
		await settled();
		// A key opens another, and the phrase leaves.
		t.terms()[0].data('\r');
		await settled();
		expect(t.said()).toBeNull();
		await settled();
		expect(t.resizes()).toEqual([]);
	});

	test('a row that leaves the rail leaves nothing behind: back under its key, no xterm until it shows, and no phrase', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', true);
		await settle();
		t.answers.terminal_open = [NOT_THE_WINDOW];
		t.select('k-b');
		await settle();
		expect(t.said()).toBe(REOPEN);
		t.select('k-a');
		t.show(false);

		t.list([session('k-a', 2, true, LIVE)]);
		expect(t.terms()[1].disposed).toBe(true);
		t.forget();
		// Keys are never used twice; this is only how the test sees what was kept of the one that left.
		t.list([session('k-a', 2, true, LIVE), session('k-b', 3, true)]);
		t.select('k-b');
		await settle();
		expect(t.hosts()).toHaveLength(1);
		expect(t.opens()).toEqual([]);
		expect(t.said()).toBeNull();
	});

	test('a row that lost its terminal forgets it showed its Terminal: back with one, it opens nothing by itself', async () => {
		// Final review of B, M2. Mutation: only a row off the rail is forgotten -> back from a newer
		// argosd, a zsh is born for every row that once showed its Terminal.
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', true);
		t.select('k-b');
		await settle();
		t.list([session('k-a', 2, true, LIVE), session('k-b', 3, true, LIVE)]);
		expect(t.hosts()).toHaveLength(2);

		// He restarts argosd on a build older than the terminal: the rows come with none, and their
		// xterms go.
		t.show(false);
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.list([session('k-a', 2, true, null), session('k-b', 3, true, null)]);
		expect(t.hosts()).toHaveLength(0);

		// Then on a newer one, with no Terminal on screen: no shell opens, and no xterm comes back.
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();
		t.list([session('k-a', 2, true, NONE), session('k-b', 3, true, NONE)]);
		await settle();
		expect(t.opens()).toEqual([]);
		expect(t.hosts()).toHaveLength(0);

		// He shows the Terminal: the chosen row's opens, and only it.
		t.show(true);
		expect(t.opens()).toEqual([opening('k-b')]);
		expect(t.hosts()).toHaveLength(1);
	});

	test('a row back with its terminal while its Terminal is on screen opens, with nothing its pane said before', async () => {
		const t = mounted([session('k-a', 2, true), session('k-b', 3, true)], 'k-a', true);
		t.select('k-b');
		await settle();
		t.list([session('k-a', 2, true, LIVE), session('k-b', 3, true, LIVE)]);
		// k-b's shell exited: its pane says so.
		t.list([session('k-a', 2, true, LIVE), session('k-b', 3, true, NONE)]);
		expect(t.said()).toBe(SHELL_CLOSED);

		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.list([session('k-a', 2, true, null), session('k-b', 3, true, null)]);
		expect(t.line()).toBe(OLD_DAEMON);

		// Back on a newer argosd, k-b's Terminal on screen: its shell opens, k-a's does not, and the
		// phrase over the shell before is gone with it.
		t.emit({ kind: 'disconnected' });
		t.emit({ kind: 'connected' });
		t.forget();
		const answer = t.defer('terminal_open');
		t.list([session('k-a', 2, true, NONE), session('k-b', 3, true, NONE)]);
		expect(t.opens()).toEqual([opening('k-b')]);
		expect(t.hosts()).toHaveLength(1);
		expect(t.said()).toBeNull();
		await answer(null);
		expect(t.said()).toBeNull();
		expect(t.opens()).toHaveLength(1);
	});
});

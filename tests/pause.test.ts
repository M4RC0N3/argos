import { afterEach, describe, expect, test, vi } from 'vitest';
import { get } from 'svelte/store';

import { keyAction, menuKeyAction, pressOnce } from '../src/lib/keys';
import {
	RESUMING_MS,
	SEAL,
	bandOf,
	holds,
	pauseAction,
	readPause,
	sealOf,
	takesKeys
} from '../src/lib/pause';
import { paneState, plateLine, resumableCount, stateOf } from '../src/lib/rail';
import { createSessionsStore } from '../src/lib/stores/sessions';
import type { Transport } from '../src/lib/transport';
import type { DaemonEvent, SessionView } from '../src/lib/types';

function row(over: Partial<SessionView> = {}): SessionView {
	return {
		key: 'k2',
		number: 2,
		name: 'estufa-prateleiras',
		cwd: '/Users/v/oficina',
		central: false,
		open: true,
		activity: 'working',
		reason: null,
		claude_session_id: '00000000-0000-4000-8000-000000000002',
		closed_at: null,
		reading: 'duckos',
		pid: 4242,
		arriving: false,
		profile: 'oficina',
		...over
	};
}

const HELD = 'Pausado desde 21:02. 12 congeladas, 27 fechadas sem perda.';
const GOING = 'Retomando: 12 voltaram, 27 na fila das ondas.';

describe('the pause message', () => {
	test('is read as argosd sends it, and anything else is none', () => {
		expect(readPause({ kind: 'pause', since: 100, available: true, said: HELD })).toEqual({ since: 100, available: true, said: HELD });
		expect(readPause({ kind: 'pause', since: null, available: false })).toEqual({ since: null, available: false, said: null });
		expect(readPause({ kind: 'pause', since: 'x', available: true })).toBeNull();
		expect(readPause({ kind: 'pause', since: null })).toBeNull();
		expect(holds({ since: 100, available: true, said: HELD })).toBe(true);
		expect(holds({ since: null, available: true, said: GOING })).toBe(false);
		expect(holds(null)).toBe(false);
	});

	test('the band says argosd\'s words, its first sentence in bold: held while it holds, going right after', () => {
		expect(bandOf({ since: 100, available: true, said: HELD })).toEqual({
			tone: 'held',
			lead: 'Pausado desde 21:02.',
			rest: '12 congeladas, 27 fechadas sem perda.'
		});
		expect(bandOf({ since: 100, available: true, said: 'Pausado desde 21:02.' })).toEqual({
			tone: 'held',
			lead: 'Pausado desde 21:02.',
			rest: ''
		});
		expect(bandOf({ since: null, available: true, said: GOING })).toEqual({
			tone: 'going',
			lead: 'Retomando:',
			rest: '12 voltaram, 27 na fila das ondas.'
		});
	});

	test('no pause and nothing said is no band', () => {
		expect(bandOf(null)).toBeNull();
		expect(bandOf({ since: null, available: true, said: null })).toBeNull();
	});

	test('the button pauses with none holding, resumes while one holds, and is not there where the system cannot pause', () => {
		expect(pauseAction({ since: null, available: true, said: null })).toBe('pause');
		expect(pauseAction({ since: null, available: true, said: GOING })).toBe('pause');
		expect(pauseAction({ since: 100, available: true, said: HELD })).toBe('resume');
		expect(pauseAction({ since: null, available: false, said: null })).toBeNull();
		// An argosd before the pause sends no message: nothing to press.
		expect(pauseAction(null)).toBeNull();
	});
});

describe('a paused row', () => {
	test('carries the seal only in the pause, with how it stands', () => {
		expect(sealOf(row({ paused: 'frozen' }))).toBe('pausada, congelada no meio do turno');
		expect(sealOf(row({ paused: 'frozen', activity: 'background' }))).toBe('pausada, congelada no meio do turno');
		// Frozen at rest (a central, a full input box): no turn to be in the middle of.
		expect(sealOf(row({ paused: 'frozen', activity: 'idle' }))).toBe('pausada, congelada');
		expect(sealOf(row({ paused: 'closed', open: false, activity: null }))).toBe('pausada, fechada sem perda');
		expect(sealOf(row({ paused: null }))).toBeNull();
		expect(sealOf(row())).toBeNull();
	});

	test('a frozen row takes no key, and one the pause closed is clicked like any closed row', () => {
		expect(takesKeys(row({ paused: 'frozen' }))).toBe(false);
		expect(takesKeys(row({ paused: 'closed', open: false, activity: null }))).toBe(true);
		expect(takesKeys(row())).toBe(true);
	});

	test('the rail shows the seal in place of its state, the pane and the central\'s plate say pausada', () => {
		expect(stateOf(row({ paused: 'frozen' }))).toEqual({ tone: 'paused', text: 'pausada, congelada no meio do turno' });
		expect(stateOf(row({ paused: 'closed', open: false, activity: null }))).toEqual({ tone: 'paused', text: 'pausada, fechada sem perda' });
		expect(paneState(row({ paused: 'frozen' }))).toBe(SEAL);
		const central = row({ key: 'k1', number: 1, name: 'central', central: true, paused: 'frozen', activity: 'idle' });
		expect(plateLine([central, row({ paused: 'frozen' })], central)).toBe(SEAL);
	});

	test('Retomar todas never counts a row the pause closed: only the pause\'s Retomar brings it back', () => {
		const closed = row({ open: false, activity: null, closed_at: 1 });
		expect(resumableCount([closed, { ...closed, key: 'k3' }])).toBe(2);
		expect(resumableCount([closed, { ...closed, key: 'k3', paused: 'closed' }])).toBe(1);
	});
});

describe('the key and the menu item', () => {
	const key = (over: Partial<KeyboardEvent>) =>
		({ metaKey: true, ctrlKey: false, altKey: false, shiftKey: true, key: '>', code: 'Period', ...over }) as KeyboardEvent;

	test('Shift+Cmd+. pauses or resumes, by the key\'s place whatever the layout gives it', () => {
		expect(keyAction(key({}), false)).toEqual({ kind: 'pause' });
		// ABNT2: Shift and the period key give ":".
		expect(keyAction(key({ key: ':' }), false)).toEqual({ kind: 'pause' });
		expect(keyAction(key({ shiftKey: false, key: '.' }), false)).toBeNull();
		// Off the Mac there is no key for it.
		expect(keyAction(key({ metaKey: false, ctrlKey: true }), true)).toBeNull();
		expect(pressOnce({ kind: 'pause' })).toBe(true);
	});

	test('the Sessões item is the same action', () => {
		expect(menuKeyAction('pause-sessions')).toEqual({ kind: 'pause' });
	});
});

describe('the store', () => {
	afterEach(() => vi.useRealTimers());

	function started() {
		const asked: object[] = [];
		const sent: object[] = [];
		let listener: ((e: DaemonEvent) => void) | null = null;
		const transport: Transport = {
			sessionLines: async () => ({}),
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
			}
		};
		const store = createSessionsStore(transport);
		store.start();
		const emit = (e: DaemonEvent) => listener!(e);
		emit({ kind: 'connected' });
		return { store, emit, asked, sent };
	}

	test('keeps the pause argosd says, and the resume\'s line goes 10 s after it came', () => {
		vi.useFakeTimers();
		const { store, emit } = started();
		expect(get(store).pause).toBeNull();
		emit({ kind: 'pause', since: 100, available: true, said: HELD });
		expect(get(store).pause).toEqual({ since: 100, available: true, said: HELD });
		emit({ kind: 'pause', since: null, available: true, said: GOING });
		vi.advanceTimersByTime(RESUMING_MS - 1);
		expect(get(store).pause?.said).toBe(GOING);
		vi.advanceTimersByTime(1);
		expect(get(store).pause).toEqual({ since: null, available: true, said: null });
	});

	test('a new pause within the 10 s is not taken away by the resume\'s timer', () => {
		vi.useFakeTimers();
		const { store, emit } = started();
		emit({ kind: 'pause', since: null, available: true, said: GOING });
		vi.advanceTimersByTime(4000);
		emit({ kind: 'pause', since: 200, available: true, said: HELD });
		vi.advanceTimersByTime(RESUMING_MS);
		expect(get(store).pause).toEqual({ since: 200, available: true, said: HELD });
	});

	test('the link going takes the pause with it: the next hello says it anew', () => {
		const { store, emit } = started();
		emit({ kind: 'pause', since: 100, available: true, said: HELD });
		emit({ kind: 'disconnected' });
		expect(get(store).pause).toBeNull();
	});

	test('pause, resume and one row\'s resume are the window\'s three requests', async () => {
		const { store, asked } = started();
		await store.pause();
		await store.resumePaused();
		await store.resumeOne('k2');
		expect(asked).toEqual([{ op: 'pause' }, { op: 'pause_resume' }, { op: 'pause_resume_one', key: 'k2' }]);
	});

	test('a key typed into a frozen row never leaves the page', () => {
		const { store, emit, sent } = started();
		emit({ kind: 'sessions', sessions: [row({ paused: 'frozen' }), row({ key: 'k3', number: 3 })], outside: [] });
		store.input('k2', 'YQ==');
		store.input('k3', 'YQ==');
		expect(sent).toEqual([{ op: 'input', key: 'k3', data: 'YQ==' }]);
	});
});

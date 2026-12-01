import { describe, expect, it } from 'vitest';

import { pullEvents } from '../src/lib/transport';
import type { DaemonEvent } from '../src/lib/types';

/** A shell that answers `subscribe` and `events` from a script, and says what it was asked. */
function shell(script: Array<{ cmd: string; answer?: unknown; fail?: boolean }>) {
	const asked: Array<{ cmd: string; args?: object }> = [];
	let done: () => void = () => undefined;
	const finished = new Promise<void>((resolve) => (done = resolve));
	const call = async <T>(cmd: string, args?: object): Promise<T> => {
		asked.push({ cmd, args });
		const next = script.shift();
		if (!next) {
			done();
			return new Promise<T>(() => undefined);
		}
		expect(next.cmd).toBe(cmd);
		if (next.fail) throw new Error('caiu');
		return next.answer as T;
	};
	return { call, asked, finished };
}

const ev = (n: number) => ({ kind: 'output', key: 'a', data: String(n) }) as unknown as DaemonEvent;
const noPause = () => Promise.resolve();

describe('pullEvents: the events come as a command answer, never as JavaScript run in the page (18/11)', () => {
	it('hands every event of each batch in order, asking with its page number', async () => {
		const s = shell([
			{ cmd: 'subscribe', answer: 7 },
			{ cmd: 'events', answer: [ev(1), ev(2)] },
			{ cmd: 'events', answer: [] },
			{ cmd: 'events', answer: [ev(3)] }
		]);
		const seen: DaemonEvent[] = [];
		void pullEvents(s.call, (e) => seen.push(e), noPause);
		await s.finished;
		expect(seen).toEqual([ev(1), ev(2), ev(3)]);
		expect(s.asked.filter((a) => a.cmd === 'events').every((a) => (a.args as { page: number }).page === 7)).toBe(true);
	});

	it('asks again after a failure', async () => {
		const s = shell([
			{ cmd: 'subscribe', answer: 1 },
			{ cmd: 'events', fail: true },
			{ cmd: 'events', answer: [ev(1)] }
		]);
		const seen: DaemonEvent[] = [];
		void pullEvents(s.call, (e) => seen.push(e), noPause);
		await s.finished;
		expect(seen).toEqual([ev(1)]);
	});

	it('subscribes again when its page stopped taking, and asks with the new number', async () => {
		const s = shell([
			{ cmd: 'subscribe', answer: 1 },
			{ cmd: 'events', answer: null },
			{ cmd: 'subscribe', answer: 2 },
			{ cmd: 'events', answer: [ev(5)] }
		]);
		const seen: DaemonEvent[] = [];
		void pullEvents(s.call, (e) => seen.push(e), noPause);
		await s.finished;
		expect(seen).toEqual([ev(5)]);
		expect(s.asked.at(-1)).toEqual({ cmd: 'events', args: { page: 2 } });
	});
});

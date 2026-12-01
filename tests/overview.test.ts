import { expect, test } from 'vitest';

import { cardLine, centralLines, flightTarget, overviewCards } from '../src/lib/overview';
import type { SessionView } from '../src/lib/types';

const id = (n: number) => `00000000-0000-4000-8000-${String(n).padStart(12, '0')}`;

function session(over: Partial<SessionView> = {}): SessionView {
	const number = over.number ?? 2;
	return {
		key: `k${number}`,
		number,
		name: `s${number}`,
		cwd: '/w',
		central: false,
		open: true,
		activity: 'working',
		reason: null,
		claude_session_id: id(number),
		closed_at: null,
		reading: 'duckos',
		pid: 1,
		arriving: false,
		profile: 'workspace',
		...over
	};
}

const central = session({ number: 1, name: 'central', central: true });

test('who waits says why, over any line', () => {
	expect(cardLine(session({ activity: 'waiting', reason: 'question' }), 'Auditoria')).toBe(
		'esperando você: pergunta'
	);
});

test('a session says what it said last', () => {
	expect(cardLine(session(), 'Auditoria')).toBe('Auditoria');
});

test('with no line it says its state', () => {
	expect(cardLine(session(), undefined)).toBe('trabalhando');
});

test('a session whose reading stays in the terminal keeps its line, which never leaves the window', () => {
	expect(cardLine(session({ reading: 'unknown' }), 'Proposta')).toBe('Proposta');
});


test('the lines come by the Claude Code id', () => {
	const [card] = overviewCards([session()], { [id(2)]: 'Auditoria' }, '');
	expect(card.line).toBe('Auditoria');
});

test('a session with no conversation yet has no line', () => {
	const [card] = overviewCards([session({ claude_session_id: null })], { [id(2)]: 'x' }, '');
	expect(card.line).toBe('trabalhando');
});

test('the central with no line counts the sessions', () => {
	const cards = overviewCards([central, session()], {}, '');
	expect(cards[0].line).toBe('Acompanhando 1 sessão');
});

test('the central with a line says it', () => {
	const cards = overviewCards([central, session()], { [id(1)]: 'Duas esperam' }, '');
	expect(cards[0].line).toBe('Duas esperam');
});

test('each card knows its size', () => {
	const waiting = session({ number: 3, activity: 'waiting' });
	const cards = overviewCards([central, session(), waiting], {}, '');
	expect(cards.map((c) => c.span)).toEqual(['central', 'single', 'wide']);
});

test('each card carries its key on the rail', () => {
	const cards = overviewCards([central, session()], {}, '');
	expect(cards.map((c) => c.shortcut)).toEqual(['⌘1', '⌘2']);
});

test('the filter takes the name or the line, in any case', () => {
	const rows = [session(), session({ number: 3, name: 'gama' })];
	const lines = { [id(2)]: 'Auditoria' };
	expect(overviewCards(rows, lines, 'GAMA').map((c) => c.key)).toEqual(['k3']);
	expect(overviewCards(rows, lines, 'audit').map((c) => c.key)).toEqual(['k2']);
	expect(overviewCards(rows, lines, 'zzz')).toEqual([]);
});

test('the central lists who waits first', () => {
	const rows = [central, session(), session({ number: 3, activity: 'waiting' })];
	expect(centralLines(overviewCards(rows, {}, '')).map((c) => c.key)).toEqual(['k3', 'k2']);
});

test('the central lists at most six', () => {
	const rows = [central, ...Array.from({ length: 9 }, (_, i) => session({ number: i + 2 }))];
	expect(centralLines(overviewCards(rows, {}, ''))).toHaveLength(6);
});

test('the flight goes to the chosen one', () => {
	const cards = overviewCards([central, session()], {}, '');
	expect(flightTarget(cards, 'k2')).toBe('k2');
});

test('a chosen one that is gone sends the flight to the first card', () => {
	const cards = overviewCards([central, session()], {}, '');
	expect(flightTarget(cards, 'gone')).toBe('k1');
	expect(flightTarget(cards, null)).toBe('k1');
});

test('with no cards there is nowhere to fly', () => {
	expect(flightTarget([], 'k2')).toBeNull();
});

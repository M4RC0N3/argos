import { expect, test } from 'vitest';
import { LIVE_RECENT, kept, liveKeys, pasted } from '../src/lib/live';

// 18/11: one live xterm per open session took the window's WebKit to 1.7 GB. Only the chosen
// session and the last ones chosen before it keep one.

test('the chosen session and the last chosen ones keep a live xterm, up to the cap', () => {
	const can = Array.from({ length: 40 }, (_, i) => `s${i}`);
	const order = ['s7', 's3', 's9', 's1', 's20'];
	expect(LIVE_RECENT).toBe(3);
	expect(liveKeys(order, 's30', can)).toEqual(['s30', 's7', 's3', 's9']);
	// The chosen one already in the order counts once.
	expect(liveKeys(order, 's9', can)).toEqual(['s9', 's7', 's3', 's1']);
});

test('only the open sessions and the chosen one may keep one', () => {
	// s3 closed: it is not among `can`, and its place goes to the next in the order.
	expect(liveKeys(['s7', 's3', 's9', 's1'], 's2', ['s1', 's2', 's7', 's9'])).toEqual(['s2', 's7', 's9', 's1']);
	// None chosen: the last chosen, up to the cap.
	expect(liveKeys(['a', 'b', 'c', 'd', 'e'], null, ['a', 'b', 'c', 'd', 'e'])).toEqual(['a', 'b', 'c']);
	// A chosen key the rail no longer has gets nothing, and takes no place.
	expect(liveKeys(['a', 'b', 'c', 'd'], 'gone', ['a', 'b', 'c', 'd'])).toEqual(['a', 'b', 'c']);
	expect(liveKeys([], null, [])).toEqual([]);
});

test('a session that closed or left the rail leaves the order', () => {
	expect(kept(['a', 'b', 'c'], ['a', 'c', 'z'])).toEqual(['a', 'c']);
	expect(kept([], ['a'])).toEqual([]);
});

test('a paste as xterm sends it: new lines as Enters, between the marks when the program asked', () => {
	expect(pasted('Sobre a decisão: o nome\nMinha resposta: curto', true)).toBe(
		'\x1b[200~Sobre a decisão: o nome\rMinha resposta: curto\x1b[201~'
	);
	expect(pasted('um\r\ndois', false)).toBe('um\rdois');
});

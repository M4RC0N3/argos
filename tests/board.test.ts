// The board of the fronts as the Panorama draws it (plan 2026-11-29, v0b): which open requests the
// window may vouch for, the words of a block's state and a session's place, and a board read from the
// argosd message. Every name and id is invented.
import { expect, test } from 'vitest';

import { frontState, hisMark, numberSource, openIds, readBoard, sessionWord, type BoardFront, type BoardSession } from '../src/lib/board';
import type { Panorama } from '../src/lib/panorama';
import WIRE from './harness/board-message.json';

// The very message argosd sends, pinned by core's test of the wire (`board::wire`): the page reads
// what the Rust side writes, and neither can drift (review of #231).

const panorama = (open_ids: string[] | null | undefined, unread: string[] = []) =>
	({ read_at: '13:21', title: '', unread, fronts: [], moving: [], others: [], open_ids }) as unknown as Panorama;

test('the open ids are every open ask the read brought, the hidden and the merged ones too', () => {
	// a1 hidden by a done line and a2 merged into a line with a3: both still open in the duck-os
	expect(openIds(panorama(['aaaa1111', 'bbbb2222', 'cccc3333']), 'duck-os')).toEqual(['aaaa1111', 'bbbb2222', 'cccc3333']);
	expect(openIds(panorama([]), 'duck-os')).toEqual([]);
});

test('with no read, a read that failed or a shell before the open ids, the window vouches for none', () => {
	expect(openIds(null, 'duck-os')).toBeNull();
	expect(openIds(panorama(['aaaa1111'], ['Não li os seus pedidos agora: o duck-os não respondeu.']), 'duck-os')).toBeNull();
	expect(openIds(panorama(null), 'duck-os')).toBeNull();
	expect(openIds(panorama(undefined), 'duck-os')).toBeNull();
});

test('only a profile whose Pendências come from the duck-os has a list to vouch for', () => {
	// his requests on the Argos are never in the duck-os read: every item would read as gone
	expect(openIds(panorama(['aaaa1111']), 'argos')).toBeNull();
	expect(openIds(panorama(['aaaa1111']), null)).toBeNull();
	expect(openIds(panorama(['aaaa1111']), undefined)).toBeNull();
});

test('the board message argosd sends reads, numbers and all', () => {
	const got = readBoard(WIRE);
	expect(got?.profile).toBe('perfil-teste');
	const vitrine = got?.view.sectors[0].fronts[0];
	expect(vitrine?.numbers.map((n) => [n.value, n.label, numberSource(n)])).toEqual([
		['R$ 12,50', 'gasto hoje', 'o painel inventado, lido em 29/11 13:21'],
		['3 contas', 'do anúncio hoje', 'o painel inventado, lido em 29/11 13:21']
	]);
	expect(vitrine?.his.map(hisMark)).toEqual([null, 'saiu da lista']);
	expect(got?.view.sectors.map((s) => s.fronts.map(frontState))).toEqual([
		[{ word: 'espera você', tone: 'waits', who: 'site-novo' }, { word: 'sem sessão', tone: 'stops', who: null }],
		[{ word: 'andando', tone: 'going', who: 'jardim' }]
	]);
});

const session = (over: Partial<BoardSession> = {}): BoardSession => ({ name: 'loja-codigo', place: 'open', line: null, ...over });
const line = (word: string, wait: string | null = null) => ({ word, front: null, next: null, wait, age: 'há 7 min' });
const front = (sessions: BoardSession[]): BoardFront =>
	({ id: 'f', title: 'F', at: 'A frente.', moved: [], next: '', his: [], sessions, numbers: [] }) as BoardFront;

test('a session says where it is: its line and its age, closed, or off the rail', () => {
	expect(sessionWord(session({ line: line('andando') }))).toBe('andando, há 7 min');
	expect(sessionWord(session({ line: line('esperando', 'ele') }))).toBe('espera você, há 7 min');
	expect(sessionWord(session({ line: line('esperando', 'central') }))).toBe('espera central, há 7 min');
	expect(sessionWord(session())).toBe('aberta, sem linha de Estado');
	expect(sessionWord(session({ place: 'closed' }))).toBe('fechada');
	expect(sessionWord(session({ place: 'gone' }))).toBe('saiu do trilho');
});

test('a block says, at its right, the state that matters most: waiting on him, then going, then the rest', () => {
	const him = session({ name: 'a', line: line('esperando', 'ele') });
	const going = session({ name: 'b', line: line('andando') });
	expect(frontState(front([going, him]))).toEqual({ word: 'espera você', tone: 'waits', who: 'a' });
	expect(frontState(front([going]))).toEqual({ word: 'andando', tone: 'going', who: 'b' });
	expect(frontState(front([session({ name: 'c', line: line('esperando', 'central') })]))).toEqual({ word: 'espera central', tone: 'stops', who: 'c' });
	expect(frontState(front([session({ name: 'd', place: 'closed' })]))).toEqual({ word: 'sem sessão aberta', tone: 'stops', who: null });
	expect(frontState(front([]))).toEqual({ word: 'sem sessão', tone: 'stops', who: null });
});

test('his item is marked gone only when the window read the open list', () => {
	expect(hisMark({ text: 'x', id: 'aaaa1111', open: false })).toBe('saiu da lista');
	expect(hisMark({ text: 'x', id: 'aaaa1111', open: true })).toBeNull();
	expect(hisMark({ text: 'x', id: 'aaaa1111', open: null })).toBeNull();
	expect(hisMark({ text: 'x', id: null, open: null })).toBeNull();
});

test('a number says its source and when it was read there', () => {
	expect(numberSource({ value: 'R$ 1', label: 'gasto', source: 'o painel inventado', read: '29/11 13:21' })).toBe('o painel inventado, lido em 29/11 13:21');
});

test('a board message reads, and anything else is none', () => {
	const view = { sectors: [{ id: 'loja', label: 'A loja', by: 'loja-chefe', age: 'há 2 h', fronts: [] }] };
	expect(readBoard({ profile: 'p', board: view })).toEqual({ profile: 'p', view });
	expect(readBoard({ profile: 'p', board: { sectors: 'x' } })).toBeNull();
	expect(readBoard({ board: view })).toBeNull();
	expect(readBoard(null)).toBeNull();
});

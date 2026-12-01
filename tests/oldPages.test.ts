import { expect, test } from 'vitest';
import {
	LIVE_PAGES,
	answers,
	asking,
	blocks,
	closesFromBand,
	emptyBand,
	isModifier,
	goneLine,
	liveCount,
	nextAsk,
	pageNumber,
	readPage,
	wantsBand,
	when,
	withPage,
	type Page,
	type PageEntry
} from '../src/lib/oldPages';

// His words, 26/11: "todo chat que se respeita no mundo, whatsapp, etc, só carrega mensagens
// antigas quando voce rola para cima, e faz paginacao". The texts here are invented.

const C = '0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d';

const entry = (n: number, who: 'him' | 'answer' = n % 2 ? 'him' : 'answer'): PageEntry => ({
	n,
	at: 1_795_000_000 + n * 60,
	who,
	text: who === 'him' ? `Pergunta inventada ${n}?` : `Resposta inventada ${n}.`
});

/** The page argosd sends for `before`: up to 8 entries ending just before it, oldest first. */
function page(before: number | null, last = 40, key = 'k', conversation: string | null = C): Page {
	const end = before === null ? last : before - 1;
	const start = Math.max(1, end - 7);
	const entries = end < 1 ? [] : Array.from({ length: end - start + 1 }, (_, i) => entry(start + i));
	return { key, conversation, entries, older: start > 1 && end >= 1 ? start : null };
}

test('the band opens with a wheel up at the top of the terminal lines, and not before', () => {
	expect(wantsBand(0, -12)).toBe(true);
	expect(wantsBand(0, 12)).toBe(false);
	expect(wantsBand(3, -12)).toBe(false);
	expect(wantsBand(0, 0)).toBe(false);
});

test('a page reads only from the message argosd sends', () => {
	const sent = { kind: 'pages', key: 'k', conversation: C, entries: [entry(1), entry(2)], older: null };
	expect(readPage(sent)).toEqual({ key: 'k', conversation: C, entries: [entry(1), entry(2)], older: null });
	expect(readPage({ ...sent, conversation: null, entries: [] })?.entries).toEqual([]);
	// A field out of shape is no page; an entry of another kind of speaker is left out.
	expect(readPage({ ...sent, entries: 'x' })).toBeNull();
	expect(readPage({ ...sent, key: 3 })).toBeNull();
	expect(readPage({ ...sent, older: 'x' })).toBeNull();
	expect(readPage({ ...sent, entries: [entry(1), { n: 2, at: 1, who: 'outro', text: 'x' }] })?.entries).toEqual([entry(1)]);
});

test('a page says the cursor it answers, and is taken only for the ask of that cursor', () => {
	const sent = { kind: 'pages', key: 'k', conversation: C, entries: [entry(1)], older: null };
	expect(readPage({ ...sent, before: 33 })?.before).toBe(33);
	expect(readPage({ ...sent, before: null })?.before).toBeNull();
	// An argosd from before the echo says nothing: the page is taken as before.
	expect(readPage(sent)?.before).toBeUndefined();
	expect(readPage({ ...sent, before: 'x' })).toBeNull();
	const p = readPage({ ...sent, before: 33 })!;
	expect(answers(p, 33)).toBe(true);
	expect(answers(p, 25)).toBe(false);
	expect(answers(p, null)).toBe(false);
	expect(answers(readPage({ ...sent, before: null })!, null)).toBe(true);
	expect(answers(readPage(sent)!, 25)).toBe(true);
	// The mark of an entry cut by argosd comes along.
	expect(readPage({ ...sent, entries: [{ ...entry(1), cut: true }] })?.entries[0].cut).toBe(true);
});

test('the first ask is the newest page, then each older one by its cursor, until the start', () => {
	let band = emptyBand('k');
	expect(nextAsk(band)).toEqual({ before: null });
	band = asking(band);
	expect(nextAsk(band)).toBeNull();
	band = withPage(band, null, page(null));
	expect(band.slots.map((s) => s.entries?.map((e) => e.n))).toEqual([[33, 34, 35, 36, 37, 38, 39, 40]]);
	expect(nextAsk(band)).toEqual({ before: 33 });
	band = withPage(asking(band), 33, page(33));
	expect(nextAsk(band)).toEqual({ before: 25 });
	// The start of the conversation: nothing more to ask.
	band = withPage(band, 25, { key: 'k', conversation: C, entries: [entry(1)], older: null });
	expect(nextAsk(band)).toBeNull();
	expect(band.older).toBeNull();
});

test('a conversation with nothing kept yet opens with no page and asks nothing more', () => {
	const band = withPage(asking(emptyBand('k')), null, { key: 'k', conversation: C, entries: [], older: null });
	expect(band.slots).toEqual([]);
	expect(band.older).toBeNull();
	expect(band.loading).toBe(false);
	expect(nextAsk(band)).toBeNull();
});

test('a fourth page lets the newest one go from the window, and it keeps its cursor to come back', () => {
	let band = emptyBand('k');
	for (const before of [null, 33, 25, 17]) band = withPage(asking(band), before, page(before));
	expect(LIVE_PAGES).toBe(3);
	expect(liveCount(band)).toBe(3);
	// Oldest first: the newest, at the bottom, is the one that left.
	expect(band.slots.map((s) => [s.before, s.entries === null])).toEqual([
		[17, false],
		[25, false],
		[33, false],
		[null, true]
	]);
	expect(pageNumber(band, 3)).toBe(1);
	expect(pageNumber(band, 0)).toBe(4);
	expect(goneLine(1)).toBe('A página 1 saiu da memória da janela. Ela volta quando você rolar até aqui.');
	// Scrolling back to it brings it again, by the same cursor, and the page farthest from it goes.
	band = withPage(band, null, page(null));
	expect(band.slots.map((s) => [s.before, s.entries === null])).toEqual([
		[17, true],
		[25, false],
		[33, false],
		[null, false]
	]);
	expect(liveCount(band)).toBe(3);
});

test('a page of another row, or another conversation of the same row, starts the band over', () => {
	let band = withPage(asking(emptyBand('k')), null, page(null));
	expect(withPage(band, null, page(null, 40, 'outra'))).toBe(band);
	band = withPage(band, null, page(null, 5, 'k', 'f0e1d2c3-b4a5-4968-8776-655443322110'));
	expect(band.conversation).toBe('f0e1d2c3-b4a5-4968-8776-655443322110');
	expect(band.slots).toHaveLength(1);
	expect(band.slots[0].entries?.map((e) => e.n)).toEqual([1, 2, 3, 4, 5]);
});

test('the hour of an entry is the local day and time', () => {
	const at = new Date(2026, 10, 24, 17, 4).getTime() / 1000;
	expect(when(at)).toBe('24/11 17:04');
});

test('a text becomes paragraphs with its code and bold, never markup', () => {
	expect(blocks('Primeiro parágrafo\ncom duas linhas.\n\nSegundo, com `make test` e **negrito**.')).toEqual([
		{ kind: 'text', runs: [{ text: 'Primeiro parágrafo\ncom duas linhas.' }] },
		{
			kind: 'text',
			runs: [{ text: 'Segundo, com ' }, { text: 'make test', code: true }, { text: ' e ' }, { text: 'negrito', bold: true }, { text: '.' }]
		}
	]);
	// A quote loses its marks; a fenced block stays as it was, blank lines included.
	expect(blocks('> **Estado:** feito')).toEqual([{ kind: 'text', runs: [{ text: 'Estado:', bold: true }, { text: ' feito' }] }]);
	expect(blocks('Antes.\n\n```bash\nmake test\n\nmake lint\n```\nDepois.')).toEqual([
		{ kind: 'text', runs: [{ text: 'Antes.' }] },
		{ kind: 'code', text: 'make test\n\nmake lint' },
		{ kind: 'text', runs: [{ text: 'Depois.' }] }
	]);
	expect(blocks('<b>x</b>')).toEqual([{ kind: 'text', runs: [{ text: '<b>x</b>' }] }]);
	expect(blocks('  \n\n ')).toEqual([]);
});

test('a modifier alone and a shortcut with Cmd or Ctrl are no key that closes the band', () => {
	const k = (key: string, over: Partial<{ metaKey: boolean; ctrlKey: boolean }> = {}) => ({ key, metaKey: false, ctrlKey: false, ...over });
	expect(isModifier(k('Shift'))).toBe(true);
	expect(isModifier(k('a'))).toBe(false);
	expect(closesFromBand(k('a'))).toBe(true);
	expect(closesFromBand(k('Enter'))).toBe(true);
	expect(closesFromBand(k('Meta'))).toBe(false);
	expect(closesFromBand(k('c', { metaKey: true }))).toBe(false);
	expect(closesFromBand(k('c', { ctrlKey: true }))).toBe(false);
});

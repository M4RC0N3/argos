// The band of old pages over the terminal, as the sample he approved on 27/11: it asks argosd for
// the newest page when it opens, the page before at each wheel up at its top, keeps three in the
// window and closes with a wheel down at its bottom or a click on its edge. Every text is invented.
import { afterEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { writable } from 'svelte/store';

import OldPages from '../src/lib/components/OldPages.svelte';
import { BAD_REQUEST } from '../src/lib/pendingList';
import { CUT, EDGE, NONE, NOT_ARRIVED, OLD_DAEMON, PAGE_WAIT_MS, goneLine, pageTitle, type Page } from '../src/lib/oldPages';
import type { SessionsStore } from '../src/lib/stores/sessions';

const C = '0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d';

/** argosd's file of a conversation with `last` entries: the page that ends just before `before`. */
function pageOf(before: number | null, last: number, text = (n: number) => (n % 2 ? `Pergunta inventada ${n}?` : `Resposta inventada ${n}.`)): Page {
	const end = before === null ? last : before - 1;
	const start = Math.max(1, end - 7);
	const entries =
		end < 1
			? []
			: Array.from({ length: end - start + 1 }, (_, i) => ({
					n: start + i,
					at: 1_795_000_000 + (start + i) * 60,
					who: (start + i) % 2 ? ('him' as const) : ('answer' as const),
					text: text(start + i)
				}));
	return { key: 'k', conversation: C, entries, older: start > 1 && end >= 1 ? start : null };
}

let shown: ReturnType<typeof mount> | null = null;
afterEach(() => {
	if (shown) unmount(shown);
	shown = null;
	document.body.innerHTML = '';
	vi.useRealTimers();
});

/** `answer` gives the page argosd sends, its refusal, or null for a yes whose page never comes. */
function show(answer: (key: string, before: number | null) => Page | string | null) {
	const state = writable({ oldPage: null as Page | null });
	const asked: (number | null)[] = [];
	let closed = 0;
	const store = {
		subscribe: state.subscribe,
		async listPages(key: string, before: number | null) {
			asked.push(before);
			const got = answer(key, before);
			if (typeof got === 'string') return got;
			if (got) state.set({ oldPage: got });
			return null;
		}
	} as unknown as SessionsStore;
	let back = 0;
	shown = mount(OldPages, { target: document.body, props: { store, rowKey: 'k', onClose: () => closed++, onKeysBack: () => back++ } });
	flushSync();
	return { asked, closed: () => closed, back: () => back };
}

const text = (sel: string) => [...document.querySelectorAll(sel)].map((e) => e.textContent?.replace(/\s+/g, ' ').trim());
const band = () => document.querySelector('.old-pages') as HTMLElement;
async function settle() {
	for (let i = 0; i < 4; i++) await tick();
	flushSync();
}
const wheel = (deltaY: number) => band().dispatchEvent(new WheelEvent('wheel', { deltaY, bubbles: true }));

test('it opens on the newest page, his messages and the answers each with who said them', async () => {
	const { asked } = show((_, before) => pageOf(before, 20));
	await settle();
	expect(asked).toEqual([null]);
	expect(text('.page .head b')).toEqual([pageTitle(1)]);
	expect(text('.turn .who').slice(0, 2)).toEqual(['você', 'a sessão']);
	expect(text('.turn p:not(.who)')[0]).toBe('Pergunta inventada 13?');
	expect(text('.edge')).toEqual([EDGE]);
});

test('a wheel up at its top asks the page before, and a fourth page lets the newest go', async () => {
	const { asked } = show((_, before) => pageOf(before, 40));
	await settle();
	for (let i = 0; i < 3; i++) {
		wheel(-30);
		await settle();
	}
	expect(asked).toEqual([null, 33, 25, 17]);
	expect(text('.page .head b')).toEqual([pageTitle(4), pageTitle(3), pageTitle(2)]);
	expect(text('.gone')).toEqual([goneLine(1)]);
});

test('a wheel down at its bottom and a click on its edge close it', async () => {
	const { closed } = show((_, before) => pageOf(before, 4));
	await settle();
	wheel(30);
	expect(closed()).toBe(1);
	(document.querySelector('.edge') as HTMLButtonElement).click();
	expect(closed()).toBe(2);
});

test('the start of the conversation asks nothing more, and an empty one says so', async () => {
	const { asked } = show(() => ({ key: 'k', conversation: C, entries: [], older: null }));
	await settle();
	wheel(-30);
	await settle();
	expect(asked).toEqual([null]);
	expect(text('.note')).toEqual([NONE]);
});

test('a refusal is said in the band; an argosd from before the pages, in words of its own', async () => {
	show(() => 'Só a janela do Argos lê as páginas antigas.');
	await settle();
	expect(text('.note.error')).toEqual(['Só a janela do Argos lê as páginas antigas.']);
	unmount(shown!);
	shown = null;
	show(() => BAD_REQUEST);
	await settle();
	expect(text('.note.error')).toEqual([OLD_DAEMON]);
});

test('a text is drawn as text, its code and bold in their own elements, never as markup', async () => {
	show((_, before) => pageOf(before, 2, (n) => (n === 1 ? '<b>x</b> e `make test`' : '**feito**')));
	await settle();
	expect(document.querySelector('.turn b')).toBeNull();
	expect(text('.turn code')).toEqual(['make test']);
	expect(text('.turn strong')).toEqual(['feito']);
	expect(text('.turn p:not(.who)')[0]).toBe('<b>x</b> e make test');
});

test('a yes whose page never comes stops the waiting, says so, and the next wheel asks again', async () => {
	vi.useFakeTimers();
	let pages = 0;
	const { asked } = show((_, before) => (pages++ === 0 ? null : pageOf(before, 20)));
	await settle();
	expect(document.querySelector('.note')?.textContent).toBe('Carregando mensagens antigas…');
	vi.advanceTimersByTime(PAGE_WAIT_MS);
	await settle();
	expect(text('.note.error')).toEqual([NOT_ARRIVED]);
	wheel(-30);
	await settle();
	expect(asked).toEqual([null, null]);
	// The page that came takes the phrase away.
	expect(text('.note.error')).toEqual([]);
	expect(text('.page .head b')).toEqual([pageTitle(1)]);
	// Its own timeout, later, changes nothing.
	vi.advanceTimersByTime(PAGE_WAIT_MS);
	await settle();
	expect(text('.note.error')).toEqual([]);
});

test('a refusal leaves with the next page that comes', async () => {
	let first = true;
	show((_, before) => {
		if (first) {
			first = false;
			return 'O processo de fundo não respondeu.';
		}
		return pageOf(before, 20);
	});
	await settle();
	expect(text('.note.error')).toEqual(['O processo de fundo não respondeu.']);
	wheel(-30);
	await settle();
	expect(text('.note.error')).toEqual([]);
	expect(text('.page .head b')).toEqual([pageTitle(1)]);
});

test('a click that selects nothing gives the keys back; a key with them nowhere closes, Cmd+C does not', async () => {
	const { back, closed } = show((_, before) => pageOf(before, 4));
	await settle();
	document.querySelector('.turn p:not(.who)')!.dispatchEvent(new Event('pointerup', { bubbles: true }));
	expect(back()).toBe(1);
	// The edge's click closes, and gives nothing back on its own.
	document.querySelector('.edge')!.dispatchEvent(new Event('pointerup', { bubbles: true }));
	expect(back()).toBe(1);
	window.dispatchEvent(new KeyboardEvent('keydown', { key: 'c', metaKey: true }));
	expect(closed()).toBe(0);
	window.dispatchEvent(new KeyboardEvent('keydown', { key: 'x' }));
	expect(closed()).toBe(1);
});

test('a key while another element has them (a dialog, the column) is none of the band', async () => {
	const { closed } = show((_, before) => pageOf(before, 4));
	await settle();
	const input = document.createElement('input');
	document.body.append(input);
	input.focus();
	input.dispatchEvent(new KeyboardEvent('keydown', { key: 'x', bubbles: true }));
	expect(closed()).toBe(0);
});

test('a late page of another cursor is not taken for the ask on its way', async () => {
	vi.useFakeTimers();
	// argosd answers the newest page's ask with the page of cursor 33, as a late one of an earlier ask.
	show((_, before) => ({ ...pageOf(33, 40), before: before === null ? 33 : before }));
	await settle();
	expect(text('.page .head b')).toEqual([]);
	expect(document.querySelector('.note')?.textContent).toBe('Carregando mensagens antigas…');
	vi.advanceTimersByTime(PAGE_WAIT_MS);
	await settle();
	expect(text('.note.error')).toEqual([NOT_ARRIVED]);
});

test('the page of the cursor asked is taken', async () => {
	show((_, before) => ({ ...pageOf(before, 20), before }));
	await settle();
	expect(text('.page .head b')).toEqual([pageTitle(1)]);
});

test('a click that leaves text selected keeps the keys where they are', async () => {
	const { back } = show((_, before) => pageOf(before, 4));
	await settle();
	const p = document.querySelector('.turn p:not(.who)')!;
	const range = document.createRange();
	range.selectNodeContents(p);
	window.getSelection()!.removeAllRanges();
	window.getSelection()!.addRange(range);
	p.dispatchEvent(new Event('pointerup', { bubbles: true }));
	expect(back()).toBe(0);
	window.getSelection()!.removeAllRanges();
	p.dispatchEvent(new Event('pointerup', { bubbles: true }));
	expect(back()).toBe(1);
});

test('an entry argosd cut says so under its text', async () => {
	show((_, before) => {
		const got = pageOf(before, 2);
		return { ...got, entries: got.entries.map((e) => (e.n === 1 ? { ...e, cut: true } : e)) };
	});
	await settle();
	expect(text('.turn .cut')).toEqual([CUT]);
});

test('a band that leaves while a page is on its way leaves no timer behind', async () => {
	vi.useFakeTimers();
	show(() => null);
	await settle();
	expect(vi.getTimerCount()).toBe(1);
	unmount(shown!);
	shown = null;
	expect(vi.getTimerCount()).toBe(0);
});

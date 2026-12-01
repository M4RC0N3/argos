// The Volta lens (livro de pedidos): the answers he has not seen, each its lead under his question
// in a small line, then his questions without an answer; five at most, then "mais N"; the seen ones
// folded. The window draws what argosd built, and asks again while on screen. Every text is invented.
import { afterEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import ColumnVolta from '../src/lib/components/ColumnVolta.svelte';
import {
	EMPTY_VOLTA,
	OLD_DAEMON_VOLTA,
	VOLTA_EVERY,
	VOLTA_SETTLE,
	type Volta,
	type VoltaItem
} from '../src/lib/volta';

const answer = (n: number, over: Partial<VoltaItem> = {}): VoltaItem => ({
	id: `a${n}`,
	key: `k-${n}`,
	hour: `10:0${n}`,
	question: `pergunta inventada ${n}`,
	label: null,
	lead: `Resposta inventada ${n}.`,
	waiting: null,
	...over
});

const waiting = (n: number, wait: string): VoltaItem => ({
	id: `w${n}`,
	key: `k-w${n}`,
	hour: `09:0${n}`,
	question: `pergunta sem resposta ${n}`,
	label: null,
	lead: null,
	waiting: wait
});

const volta = (items: VoltaItem[], seen: VoltaItem[] = []): Volta => ({ title_count: items.length, items, seen });

let shown: ReturnType<typeof mount> | null = null;
afterEach(() => {
	if (shown) unmount(shown);
	shown = null;
	document.body.innerHTML = '';
	vi.useRealTimers();
});

function show(props: { volta: Volta | null; old?: boolean; mark?: string }) {
	const asked: number[] = [];
	const chosen: string[] = [];
	const state = $state({ ...props });
	shown = mount(ColumnVolta, {
		target: document.body,
		props: {
			get volta() {
				return state.volta;
			},
			get old() {
				return state.old ?? false;
			},
			get mark() {
				return state.mark ?? '';
			},
			ask: () => {
				asked.push(Date.now());
			},
			onSelect: (key: string) => chosen.push(key)
		}
	});
	flushSync();
	return { asked, chosen, state };
}

const text = (sel: string) => [...document.querySelectorAll(sel)].map((e) => e.textContent?.replace(/\s+/g, ' ').trim());
const button = (words: string) =>
	[...document.querySelectorAll('button')].find((b) => b.textContent?.replace(/\s+/g, ' ').trim() === words) as HTMLButtonElement;

test('the_answer_leads_and_the_question_is_a_small_line_above', () => {
	show({ volta: volta([answer(1, { label: 'Decisão sua', lead: 'Sigo com a opção um?' }), answer(2)]) });
	expect(text('h1')).toEqual(['RESPOSTAS PARA VOCÊ (2)']);
	const first = document.querySelector('.items .item') as HTMLElement;
	// His question on top, one small line with the hour; then the lead, its label first in its colour.
	expect(first.querySelector('.ask')?.textContent?.replace(/\s+/g, ' ').trim()).toBe('10:01 pergunta inventada 1');
	expect(first.querySelector('.ask .hour')?.textContent).toBe('10:01');
	const lead = first.querySelector('.answer') as HTMLElement;
	expect(first.querySelector('.ask')?.compareDocumentPosition(lead)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
	expect(lead.querySelector('.label')?.textContent).toBe('Decisão sua');
	expect(lead.querySelector('.label')?.classList.contains('gold')).toBe(true);
	expect(lead.textContent?.replace(/\s+/g, ' ').trim()).toBe('Decisão sua Sigo com a opção um?');
	expect(text('.items .item .answer')[1]).toBe('Resposta inventada 2.');
	// The session's name, ids and keys never show.
	expect(document.body.textContent).not.toMatch(/k-1|a1\b|k-2/);
});

test('the colour of a label says whose it is', () => {
	show({
		volta: volta([
			answer(1, { label: 'Para você', lead: 'Rode o roteiro.' }),
			answer(2, { label: 'Atenção', lead: 'A chave venceu.' }),
			answer(3, { label: 'Achado', lead: 'O teste inventado.' })
		])
	});
	const tones = [...document.querySelectorAll('.label')].map((l) => [...l.classList].find((c) => c !== 'label'));
	expect(tones).toEqual(['work', 'call', 'soft']);
});

test('at_most_five_items_then_mais_n', () => {
	show({ volta: volta([1, 2, 3, 4, 5, 6, 7].map((n) => answer(n))) });
	expect(document.querySelectorAll('.items .item')).toHaveLength(5);
	expect(text('h1')).toEqual(['RESPOSTAS PARA VOCÊ (7)']);
	// A click shows the rest in place, and "mais" leaves.
	button('mais 2').click();
	flushSync();
	expect(document.querySelectorAll('.items .item')).toHaveLength(7);
	expect(button('mais 2')).toBeUndefined();
});

test('seen_answers_are_folded_not_listed', () => {
	show({ volta: volta([answer(1)], [answer(8), answer(9)]) });
	expect(document.querySelectorAll('.item')).toHaveLength(1);
	expect(text('.item .answer')).toEqual(['Resposta inventada 1.']);
	const fold = button('Já vistas (2)');
	expect(fold.getAttribute('aria-expanded')).toBe('false');
	expect(fold.querySelector('svg')).not.toBeNull();
	fold.click();
	flushSync();
	expect(fold.getAttribute('aria-expanded')).toBe('true');
	// In the same layout, under the fold.
	expect(text('.seen .item .answer')).toEqual(['Resposta inventada 8.', 'Resposta inventada 9.']);
	expect(text('.seen .item .ask')).toEqual(['10:08 pergunta inventada 8', '10:09 pergunta inventada 9']);
	fold.click();
	flushSync();
	expect(document.querySelector('.seen')).toBeNull();
});

test('a_question_without_answer_says_how_long', () => {
	show({ volta: volta([answer(1), waiting(1, 'Sem resposta há 2 h'), waiting(2, 'Sem resposta há 40 min')]) });
	expect(text('.item .none')).toEqual([
		'Sem resposta há 2 h · “pergunta sem resposta 1”',
		'Sem resposta há 40 min · “pergunta sem resposta 2”'
	]);
	expect(document.querySelector('.none .q')?.textContent).toBe('“pergunta sem resposta 1”');
	// One line: no hour line, no lead.
	const item = document.querySelectorAll('.items .item')[1];
	expect(item.querySelector('.ask')).toBeNull();
});

test('clicking_an_item_selects_its_row', () => {
	const { chosen } = show({ volta: volta([answer(1), waiting(1, 'Sem resposta há 3 min')], [answer(9)]) });
	(document.querySelectorAll('.items .item')[0] as HTMLButtonElement).click();
	(document.querySelectorAll('.items .item')[1] as HTMLButtonElement).click();
	button('Já vistas (1)').click();
	flushSync();
	(document.querySelector('.seen .item') as HTMLButtonElement).click();
	expect(chosen).toEqual(['k-1', 'k-w1', 'k-9']);
});

test('nothing_waiting_says_so', () => {
	show({ volta: volta([], [answer(9)]) });
	expect(text('h1')).toEqual(['RESPOSTAS PARA VOCÊ (0)']);
	expect(document.body.textContent).toContain(EMPTY_VOLTA);
	expect(document.querySelectorAll('.items')).toHaveLength(0);
	// The fold still shows.
	expect(button('Já vistas (1)')).toBeDefined();
});

test('nothing at all: no fold', () => {
	show({ volta: volta([]) });
	expect(document.body.textContent).toContain(EMPTY_VOLTA);
	expect(document.querySelector('.folded')).toBeNull();
});

test('an_old_argosd_says_restart', () => {
	show({ volta: null, old: true });
	expect(document.body.textContent?.trim()).toBe(OLD_DAEMON_VOLTA);
	expect(document.querySelector('h1')).toBeNull();
});

test('it asks when it shows, every minute on screen, and soon after he types in a row', () => {
	vi.useFakeTimers();
	const { asked, state } = show({ volta: null, mark: 'k-1:100' });
	expect(asked).toHaveLength(1);
	vi.advanceTimersByTime(VOLTA_EVERY);
	expect(asked).toHaveLength(2);
	// He types in a row: one ask, not before VOLTA_SETTLE after the last, however often he types.
	state.mark = 'k-1:101';
	flushSync();
	state.mark = 'k-1:102';
	flushSync();
	vi.advanceTimersByTime(VOLTA_SETTLE - 1);
	expect(asked).toHaveLength(2);
	vi.advanceTimersByTime(1);
	expect(asked).toHaveLength(3);
	// The same mark again asks nothing.
	vi.advanceTimersByTime(VOLTA_SETTLE * 2);
	expect(asked).toHaveLength(3);
});

test('hidden, it never asks', () => {
	vi.useFakeTimers();
	const { asked } = show({ volta: null });
	expect(asked).toHaveLength(1);
	const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
	vi.advanceTimersByTime(VOLTA_EVERY * 3);
	expect(asked).toHaveLength(1);
	hidden.mockRestore();
	// Gone from the column: nothing more.
	unmount(shown!);
	shown = null;
	vi.advanceTimersByTime(VOLTA_EVERY * 3);
	expect(asked).toHaveLength(1);
});

// The native Panorama lens, direction 2 (plan 2026-11-25; his choice of 25/11): the window draws
// what `argos_core::panorama` built, one card per front stopped on him, asks again every minute
// while on screen and as soon as the company lines come, and says the duck-os down in its place.
// Every name is invented.
import { afterEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import ColumnPanorama from '../src/lib/components/ColumnPanorama.svelte';
import { NO_PANORAMA_SHELL, PANORAMA_EVERY, type Panorama, type PanoramaAsk } from '../src/lib/panorama';
import type { Transport } from '../src/lib/transport';
import WIRE from './harness/board-message.json';

const settle = () => new Promise((r) => setTimeout(r, 0));

const ask = (id: string, short: string, over: Partial<PanoramaAsk> = {}): PanoramaAsk => ({
	id,
	short,
	title: short,
	decision: true,
	recommendation: null,
	command: null,
	times: 1,
	from: 'loja-chefe',
	asked: 'há 40 min',
	...over
});

const PANORAMA: Panorama = {
	read_at: '15:52',
	title: '2 frentes estão paradas em você. Uma anda sozinha.',
	unread: [],
	fronts: [
		{
			front: 'o texto de domingo',
			waited: '2',
			unit: 'h',
			session: 'blog',
			next: 'o ok do texto',
			asks: []
		},
		{
			front: 'a vitrine nova na loja',
			waited: '40',
			unit: 'min',
			session: 'loja-chefe',
			next: null,
			asks: [
				ask('a1', 'Abrir agora o posto loja-codigo', {
					title: 'Abrir agora o posto loja-codigo, para cuidar dos seis PRs sem dono?',
					recommendation: 'Recomendo abrir, porque sem um posto de código ninguém leva o cartão.',
					times: 2
				}),
				ask('a2', 'Pôr o acesso do revisor na produção', { decision: false, command: 'sh /tmp/acesso.sh' })
			]
		}
	],
	moving: [
		{ name: 'vitrine', title: 'as fotos novas', front: 'as fotos novas', next: 'subir as fotos', wait: null, age: 'há 5 min' },
		{ name: 'fotos-soltas', title: 'fotos-app, sem frente escrita', front: null, next: null, wait: 'espera loja-chefe', age: 'há 9 min' }
	],
	others: [ask('a3', 'Guardar os códigos de recuperação', { decision: false, asked: 'há 20 dias', from: 'central' })]
};

let shown: ReturnType<typeof mount> | null = null;
afterEach(() => {
	if (shown) unmount(shown);
	shown = null;
	document.body.innerHTML = '';
	vi.useRealTimers();
});

async function show(panorama: Transport['panorama'], extra: { takes?: boolean; onTake?: (t: string) => Promise<string | null> } = {}) {
	shown = mount(ColumnPanorama, { target: document.body, props: { profile: 'oficina', transport: { panorama } as Transport, ...extra } });
	await settle();
	flushSync();
}

const text = (sel: string) => [...document.querySelectorAll(sel)].map((e) => e.textContent?.replace(/\s+/g, ' ').trim());

test('one card per front stopped on him: the wait large, the front as its title, never the session name', async () => {
	await show(async () => ({ panorama: PANORAMA, down: null }));
	expect(text('h1')).toEqual([PANORAMA.title]);
	expect(text('.read')).toEqual(['Lido às 15:52']);
	expect(text('.card .clock')).toEqual(['2h', '40min']);
	expect(text('.card h3')).toEqual(['o texto de domingo', 'a vitrine nova na loja']);
	// Mutation: the session's name under the title -> the second defect of sample C is back.
	expect(document.querySelector('.card')?.textContent).not.toContain('blog');
	// a card with no ask says its line's next step
	expect(text('.card .next')).toEqual(['o ok do texto']);
});

test('each ask is one line with what he does, and opens to its words, the recommendation and who asked', async () => {
	await show(async () => ({ panorama: PANORAMA, down: null }));
	expect(text('.card summary .short')).toEqual(['Abrir agora o posto loja-codigo2 vezes', 'Pôr o acesso do revisor na produção']);
	expect(text('.card summary .verb')).toEqual(['decidir', 'fazer']);
	const first = document.querySelector('.card details') as HTMLDetailsElement;
	// closed: the question in full is in the detail only
	expect(first.open).toBe(false);
	expect(text('.card .detail .full')).toEqual(['Abrir agora o posto loja-codigo, para cuidar dos seis PRs sem dono?']);
	expect(text('.card .detail .rec')[0]).toBe('Recomendo abrir, porque sem um posto de código ninguém leva o cartão.');
	expect(text('.card .detail .from')[0]).toBe('Pedido por loja-chefe, há 40 min.');
	// a short line that is the whole ask does not say it twice
	expect(document.querySelectorAll('.card .detail .full')).toHaveLength(1);
});

test('what moves without him comes after the cards, and the asks no session waits on are folded with their age', async () => {
	await show(async () => ({ panorama: PANORAMA, down: null }));
	expect([text('.moving .what'), text('.moving .how')]).toEqual([
		['as fotos novas', 'fotos-app, sem frente escrita'],
		['andando', 'espera loja-chefe']
	]);
	// Mutation: the name when the front is missing -> "fotos-soltas" on the screen (review of #141).
	expect(document.querySelector('.moving')?.textContent).not.toContain('fotos-soltas');
	const others = document.querySelector('details.others') as HTMLDetailsElement;
	expect(others.open).toBe(false);
	expect(text('details.others > summary')).toEqual(['E um pedido que nenhuma sessão espera agora']);
	expect(text('.others summary .verb')).toEqual(['há 20 dias']);
});

test('a command is in the detail only, and takes the terminal word only when the column can take one', async () => {
	const taken: string[] = [];
	await show(async () => ({ panorama: PANORAMA, down: null }), {
		takes: true,
		onTake: async (t) => {
			taken.push(t);
			return null;
		}
	});
	expect([...document.querySelectorAll('.card summary .command')]).toHaveLength(0);
	expect([...document.querySelectorAll('.detail .command button')].map((b) => b.textContent)).toEqual(['terminal', 'copiar']);
	(document.querySelector('.detail .command button') as HTMLButtonElement).click();
	await settle();
	expect(taken).toEqual(['sh /tmp/acesso.sh']);
	unmount(shown!);
	await show(async () => ({ panorama: PANORAMA, down: null }));
	expect([...document.querySelectorAll('.detail .command button')].map((b) => b.textContent)).toEqual(['copiar']);
});

test('a step in an app is part of the detail, with no box to copy', async () => {
	const step = { ...PANORAMA, others: [ask('a9', 'Ligar o setor', { decision: false, command: 'Shift+Cmd+M → "Ligar" no setor' })] };
	await show(async () => ({ panorama: step, down: null }));
	expect(text('.others .detail .step')).toEqual(['Shift+Cmd+M → "Ligar" no setor']);
	expect(document.querySelectorAll('.others .detail .command')).toHaveLength(0);
});

test('the duck-os down is said in its place, and a part not read is said under the sentence', async () => {
	await show(async () => ({ panorama: null, down: 'O duck-os está fora do ar; o Panorama volta quando ele subir.' }));
	expect(text('p.line')).toEqual(['O duck-os está fora do ar; o Panorama volta quando ele subir.']);
	expect(document.querySelector('h1')).toBeNull();
	unmount(shown!);
	const unread = ['Os pedidos vêm do duck-os, que está fora do ar.'];
	await show(async () => ({ panorama: { ...PANORAMA, unread }, down: null }));
	expect(text('.missing')).toEqual(unread);
});

test('a shell with no Panorama says to open the window again', async () => {
	await show(undefined);
	expect(text('p.line')).toEqual([NO_PANORAMA_SHELL]);
});

test('it asks again every minute while on screen, and keeps the last answer until the next one comes', async () => {
	vi.useFakeTimers();
	let n = 0;
	let answer: (v: { panorama: Panorama; down: null }) => void = () => undefined;
	shown = mount(ColumnPanorama, {
		target: document.body,
		props: {
			profile: 'oficina',
			transport: {
				panorama: () => {
					n++;
					return new Promise((r) => (answer = r));
				}
			} as unknown as Transport
		}
	});
	// The first read goes out when the lens mounts.
	flushSync();
	await vi.advanceTimersByTimeAsync(0);
	expect(n).toBe(1);
	answer({ panorama: PANORAMA, down: null });
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
	await vi.advanceTimersByTimeAsync(PANORAMA_EVERY);
	flushSync();
	expect(n).toBe(2);
	// The second read still on its way: the first one's day stays on screen.
	expect(text('h1')).toEqual([PANORAMA.title]);
	answer({ panorama: { ...PANORAMA, title: 'Nenhuma frente está parada em você. Nenhuma anda sozinha.' }, down: null });
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
	expect(text('h1')).toEqual(['Nenhuma frente está parada em você. Nenhuma anda sozinha.']);
	unmount(shown);
	shown = null;
	await vi.advanceTimersByTimeAsync(PANORAMA_EVERY * 2);
	expect(n).toBe(2);
});

test('it asks again as soon as the company lines come, not a minute later (review of #137)', async () => {
	vi.useFakeTimers();
	const rails: boolean[] = [];
	const props = $state({
		profile: 'oficina',
		rail: { rows: [], lines_known: false, lines_refused: null as string | null },
		transport: {
			panorama: async (_: string, rail: { lines_known: boolean }) => {
				rails.push(rail.lines_known);
				return { panorama: PANORAMA, down: null };
			}
		} as unknown as Transport
	});
	shown = mount(ColumnPanorama, { target: document.body, props });
	flushSync();
	await vi.advanceTimersByTimeAsync(0);
	expect(rails).toEqual([false]);
	// The lines came: the lens asks with them now.
	props.rail = { ...props.rail, lines_known: true };
	flushSync();
	await vi.advanceTimersByTimeAsync(0);
	expect(rails).toEqual([false, true]);
	// A new rail that reads the same (another snapshot of the sessions) asks nothing more.
	props.rail = { ...props.rail };
	flushSync();
	await vi.advanceTimersByTimeAsync(0);
	expect(rails).toEqual([false, true]);
	// A refusal asks again too, so its sentence comes at once.
	props.rail = { ...props.rail, lines_refused: 'A empresa não lê: x' };
	flushSync();
	await vi.advanceTimersByTimeAsync(0);
	expect(rails).toEqual([false, true, true]);
});

test('lines that come while a read is on its way are asked for right after it', async () => {
	vi.useFakeTimers();
	const rails: boolean[] = [];
	let answer: (v: { panorama: Panorama; down: null }) => void = () => undefined;
	const props = $state({
		profile: 'oficina',
		rail: { rows: [], lines_known: false, lines_refused: null as string | null },
		transport: {
			panorama: (_: string, rail: { lines_known: boolean }) => {
				rails.push(rail.lines_known);
				return new Promise((r) => (answer = r));
			}
		} as unknown as Transport
	});
	shown = mount(ColumnPanorama, { target: document.body, props });
	flushSync();
	await vi.advanceTimersByTimeAsync(0);
	props.rail = { ...props.rail, lines_known: true };
	flushSync();
	await vi.advanceTimersByTimeAsync(0);
	// Mutation: a read asked while one is on its way dropped -> the old "Ainda não li" stays a minute.
	expect(rails).toEqual([false]);
	answer({ panorama: PANORAMA, down: null });
	await vi.advanceTimersByTimeAsync(0);
	expect(rails).toEqual([false, true]);
});

// The board as argosd sends it: the file core's test of the wire pins (review of #231).
const BOARD = WIRE.board;

test('the board of the fronts comes under the title, a block per front, after each read with every open id it read', async () => {
	const askBoard = vi.fn(async () => null);
	// a line drawn for two asks (times 2) no longer turns the list off: the read carries every id
	const read = { ...PANORAMA, open_ids: ['a1', 'a1b', 'a2', 'a3', 'h9'] };
	await show(async () => ({ panorama: read, down: null }), { board: BOARD, askBoard, pending: 'duck-os' } as never);
	expect(askBoard).toHaveBeenCalledWith(['a1', 'a1b', 'a2', 'a3', 'h9']);
	expect(text('.board h2')).toEqual(['A lojaquadro de loja-chefe, há 2 h', 'A hortaquadro de central, há 20 min']);
	expect(text('.front h3')).toEqual(['A vitrine nova', 'A loja na App Store', 'As chaves da horta']);
	expect(text('.front .where')[0]).toBe('A vitrine está pronta e espera o ok para entrar no ar.');
	expect(text('.front .his li')).toEqual(['Juntar o vitrine #21.a1b2c3d4', 'Escolher a cor do botão.a9b8c7d6saiu da lista']);
	expect(text('.front .num b')).toEqual(['R$ 12,50', '3 contas']);
	expect(text('.front .num small')).toEqual(['o painel inventado, lido em 29/11 13:21', 'o painel inventado, lido em 29/11 13:21']);
	// the board comes before the cards
	const board = document.querySelector('.board') as Element;
	const card = document.querySelector('.card') as Element;
	expect(board.compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test('a profile whose Pendências are the Argos\'s asks the board with no open list', async () => {
	const askBoard = vi.fn(async () => null);
	const read = { ...PANORAMA, open_ids: ['a1', 'a2', 'a3'] };
	await show(async () => ({ panorama: read, down: null }), { askBoard, pending: 'argos' } as never);
	expect(askBoard).toHaveBeenCalledWith(null);
	expect(document.querySelector('.board')).toBeNull();
});

test('with the duck-os down, the board still draws', async () => {
	await show(async () => ({ panorama: null, down: 'Os pedidos vêm do duck-os, que está fora do ar.' }), { board: BOARD, askBoard: async () => null } as never);
	expect(text('.front h3')).toEqual(['A vitrine nova', 'A loja na App Store', 'As chaves da horta']);
});

test('a profile on the Argos asks by its row, and one on the duck-os by none', async () => {
	// Mutation: the row never passed -> the shell reads the duck-os's list for a profile on the Argos.
	const asked: (string | null | undefined)[] = [];
	const panorama = async (_: string | null, __: unknown, argos?: string | null) => {
		asked.push(argos);
		return { panorama: PANORAMA, down: null };
	};
	shown = mount(ColumnPanorama, {
		target: document.body,
		props: { profile: 'oficina', argos: 'k-central', transport: { panorama } as unknown as Transport }
	});
	await vi.waitFor(() => expect(asked).toEqual(['k-central']));
	unmount(shown);
	shown = mount(ColumnPanorama, {
		target: document.body,
		props: { profile: 'oficina', transport: { panorama } as unknown as Transport }
	});
	await vi.waitFor(() => expect(asked).toEqual(['k-central', null]));
});

// The Pendências do Argos lens (spec 2026-11-17-argos-app-com-plugins §4.3, slice 1): his requests
// of the chosen session, drawn by the window; he takes one off, and may put it back for 10 s.
import { afterEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import PendingList from '../src/lib/components/PendingList.svelte';
import { ANSWER_WHY, hhmm, seenAge, sessionEnded, EMPTY, OLD_DAEMON_PENDING, TITLE, answerText } from '../src/lib/pendingList';
import type { AnswerResult } from '../src/lib/column';
import type { PendingItem } from '../src/lib/pending';

const item = (over: Partial<PendingItem> = {}): PendingItem => ({
	id: '0123456789abcdef',
	key: 'k2',
	conversation: 'c-inventada',
	kind: 'task',
	title: 'Rodar o roteiro inventado.',
	body: 'Depois confira.',
	commands: ['make teste'],
	state: 'open',
	seen_at: 100,
	removed_at: null,
	note: null,
	...over
});

let shown: ReturnType<typeof mount> | null = null;
afterEach(() => {
	if (shown) unmount(shown);
	shown = null;
	document.body.innerHTML = '';
	vi.useRealTimers();
});

function show(
	props: Partial<{
		items: PendingItem[];
		old: boolean;
		result: AnswerResult;
		elsewhere: PendingItem[];
		ended: string[];
		takes: boolean;
		cleared: PendingItem[];
	}> = {}
) {
	const limpos: string[][] = [];
	const taken: string[] = [];
	const removed: string[] = [];
	const restored: string[] = [];
	const parted: string[] = [];
	const answered: [string, string][] = [];
	shown = mount(PendingList, {
		target: document.body,
		props: {
			items: props.items ?? [],
			old: props.old ?? false,
			onAnswer: (id: string, text: string) => {
				answered.push([id, text]);
				return props.result ?? { placed: true };
			},
			elsewhere: props.elsewhere ?? [],
			cleared: props.cleared ?? [],
			onClear: async (ids: string[]) => {
				limpos.push(ids);
				return null;
			},
			nameOf: (key: string) => (key === 'k3' ? 'outra-sessao' : null),
			endedOf: (key: string) => (props.ended ?? []).includes(key),
			takes: props.takes ?? false,
			onTake: async (text: string) => {
				taken.push(text);
				return null;
			},
			onRemove: async (id: string) => {
				removed.push(id);
				return null;
			},
			onRestore: async (id: string) => {
				restored.push(id);
				return null;
			},
			onSeparate: async (id: string) => {
				parted.push(id);
				return id === 'recusado' ? 'Esse pedido não é repetido.' : null;
			}
		}
	});
	flushSync();
	return { removed, restored, answered, taken, parted, limpos };
}

const text = () => document.body.textContent ?? '';
const button = (word: string) =>
	[...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === word) as HTMLButtonElement;

test('the requests show in order, under the title', () => {
	show({ items: [item(), item({ id: 'ffff', kind: 'decision', title: 'Trocar agora?' })] });
	expect(text()).toContain(TITLE);
	const first = text().indexOf('Rodar o roteiro inventado.');
	const second = text().indexOf('Trocar agora?');
	expect(first).toBeGreaterThan(-1);
	expect(second).toBeGreaterThan(first);
	expect(text()).toContain('Para você');
	expect(text()).toContain('Decisão sua');
	expect(text()).toContain('make teste');
});

test('none says nothing waits', () => {
	show();
	expect(text()).toContain(EMPTY);
});

test('a note of who checked it shows', () => {
	show({ items: [item({ note: 'vi o #140' })] });
	expect(text()).toContain('Conferido: vi o #140');
});

test('Tirar takes it off and offers desfazer for 10 s', async () => {
	vi.useFakeTimers();
	const asked = show({ items: [item()] });
	button('Tirar').click();
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
	expect(asked.removed).toEqual(['0123456789abcdef']);
	expect(text()).toContain('Saiu: Rodar o roteiro inventado.');
	button('desfazer').click();
	await vi.advanceTimersByTimeAsync(0);
	expect(asked.restored).toEqual(['0123456789abcdef']);
});

test('the desfazer line goes after 10 s', async () => {
	vi.useFakeTimers();
	show({ items: [item()] });
	button('Tirar').click();
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
	expect(text()).toContain('Saiu:');
	await vi.advanceTimersByTimeAsync(10_000);
	flushSync();
	expect(text()).not.toContain('Saiu:');
});

test('an argosd before the requests says so', () => {
	show({ old: true });
	expect(text()).toContain(OLD_DAEMON_PENDING);
	expect(text()).not.toContain(EMPTY);
});

const HEAD = 'Sobre a decisão: Trocar agora?\nVocê recomendou: Recomendo depois.\nMinha resposta: ';
const decision = (over: Partial<PendingItem> = {}) =>
	item({ id: 'dddd', kind: 'decision', title: 'Trocar agora?', answer: { head: HEAD, room: 100 }, ...over });
const field = () => document.querySelector('textarea') as HTMLTextAreaElement;
function type(text: string) {
	field().value = text;
	field().dispatchEvent(new Event('input', { bubbles: true }));
	flushSync();
}

test('only a decision the argosd worded gets responder', () => {
	show({ items: [item(), decision({ id: 'eeee', answer: null }), decision()] });
	expect([...document.querySelectorAll('button')].filter((b) => b.textContent?.trim() === 'responder')).toHaveLength(1);
});

test('responder takes his words to the session, and the request leaves with desfazer', async () => {
	vi.useFakeTimers();
	const asked = show({ items: [decision()] });
	button('responder').click();
	flushSync();
	expect(field().getAttribute('aria-label')).toBe('Sua resposta');
	expect(button('levar à sessão').disabled).toBe(true);
	type('  depois, no fim do mês  ');
	button('levar à sessão').click();
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
	expect(asked.answered).toEqual([['c-inventada', HEAD + 'depois, no fim do mês']]);
	expect(asked.removed).toEqual(['dddd']);
	expect(text()).toContain('Saiu: Trocar agora?');
	expect(document.querySelector('textarea')).toBeNull();
});

test('a refused answer keeps his words and says why', async () => {
	const asked = show({ items: [decision()], result: { placed: false, why: 'closed' } });
	button('responder').click();
	flushSync();
	type('depois');
	// WebKit gives no focus to a button clicked: the field loses it.
	field().blur();
	button('levar à sessão').click();
	await Promise.resolve();
	flushSync();
	expect(asked.removed).toEqual([]);
	expect(field().value).toBe('depois');
	expect(text()).toContain(ANSWER_WHY.closed);
	await new Promise((done) => setTimeout(done, 0));
	expect(document.activeElement).toBe(field());
});

test('Cmd+Enter sends and Esc puts the box away', async () => {
	const asked = show({ items: [decision()] });
	button('responder').click();
	flushSync();
	type('depois');
	field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', metaKey: true, bubbles: true }));
	await Promise.resolve();
	flushSync();
	expect(asked.answered).toHaveLength(1);
	unmount(shown!);
	shown = null;
	document.body.innerHTML = '';
	const again = show({ items: [decision()] });
	button('responder').click();
	flushSync();
	type('depois');
	field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
	await new Promise((done) => setTimeout(done, 0));
	flushSync();
	expect(document.querySelector('textarea')).toBeNull();
	expect(again.answered).toEqual([]);
	expect(document.activeElement?.textContent?.trim()).toBe('responder');
});

test('his words lose control characters and fit the room, never half a character', () => {
	expect(answerText({ head: 'H: ', room: 10 }, '  a\u001b[2Jb  ')).toBe('H: a[2Jb');
	expect(answerText({ head: 'H: ', room: 3 }, 'ab\u{1F600}')).toBe('H: ab');
	expect(answerText({ head: 'H: ', room: 4 }, 'ab\u{1F600}c')).toBe('H: ab\u{1F600}');
	expect(answerText({ head: 'H: ', room: 10 }, ' \n ')).toBeNull();
});

test('Enter without Cmd and the Enter of an accent send nothing; the box holds the room', async () => {
	const asked = show({ items: [decision({ answer: { head: HEAD, room: 7 } })] });
	button('responder').click();
	flushSync();
	expect(field().maxLength).toBe(7);
	type('depois');
	field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
	field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', metaKey: true, isComposing: true, bubbles: true }));
	await Promise.resolve();
	flushSync();
	expect(asked.answered).toEqual([]);
	expect(field()).not.toBeNull();
});

test('a refusal says the duck-os words', () => {
	expect(ANSWER_WHY.refused).toBe('O Argos não respondeu.');
});

test('the other sessions of the profile wait folded under Em outras sessões, with how many', () => {
	show({
		items: [item()],
		elsewhere: [item({ id: 'aaaa', key: 'k3', title: 'Ler a outra.' }), item({ id: 'bbbb', key: 'k3', title: 'Rodar a outra.' })]
	});
	const fold = button('Em outras sessões2') ?? null;
	expect(fold).not.toBeNull();
	const others = document.getElementById(fold.getAttribute('aria-controls')!) as HTMLElement;
	expect(fold.getAttribute('aria-expanded')).toBe('false');
	expect(others.hidden).toBe(true);
	fold.click();
	flushSync();
	expect(fold.getAttribute('aria-expanded')).toBe('true');
	expect(others.hidden).toBe(false);
	const mine = text().indexOf('Rodar o roteiro inventado.');
	const first = text().indexOf('Ler a outra.');
	expect(mine).toBeGreaterThan(-1);
	expect(first).toBeGreaterThan(mine);
	expect(text().indexOf('Rodar a outra.')).toBeGreaterThan(first);
	expect(text()).toContain('outra-sessao');
});

test('with none here and some elsewhere, it says nothing waits here and keeps the fold', () => {
	show({ elsewhere: [item({ id: 'aaaa', key: 'k3', title: 'Ler a outra.' })] });
	expect(text()).toContain(EMPTY);
	expect(button('Em outras sessões1')).toBeDefined();
});

test('a decision of another session has responder too', () => {
	show({ elsewhere: [decision({ key: 'k3' })] });
	button('Em outras sessões1').click();
	flushSync();
	expect(button('responder')).toBeDefined();
});

test('the terminal word is only on a request of the shown session', () => {
	show({
		takes: true,
		items: [item({ commands: ['make teste'] })],
		elsewhere: [item({ id: 'aaaa', key: 'k3', title: 'Ler a outra.', commands: ['make outro'] })]
	});
	button('Em outras sessões1').click();
	flushSync();
	const words = (selector: string) =>
		[...document.querySelectorAll(`${selector} .command button`)].map((b) => b.textContent);
	expect(words('.here')).toEqual(['terminal', 'copiar']);
	expect(words('#pendencias-outras')).toEqual(['copiar']);
});

test('a card of another session says whose and how long ago', () => {
	const now = Math.floor(Date.now() / 1000);
	show({ elsewhere: [item({ id: 'aaaa', key: 'k3', title: 'Ler a outra.', seen_at: now - 5 * 60 })] });
	expect(document.querySelector('#pendencias-outras .whose')?.textContent).toBe('outra-sessao · há 5 min');
});

test('a request asked again is one card with +N, which opens its repeats', () => {
	const now = Math.floor(Date.now() / 1000);
	const again = (id: string, key: string, title: string, ago: number) => ({
		id,
		key,
		conversation: null,
		title,
		body: '',
		commands: [],
		seen_at: now - ago,
		by: 'words' as const
	});
	show({
		items: [
			item({ repeats: [again('r1', 'k3', 'Rodar de novo o roteiro', 5 * 60), again('r2', 'k1', 'Rodar o roteiro já', 20)] }),
			item({ id: 'ffff', title: 'Outro.' })
		]
	});
	// As the duck-os: "+N", named for how many times it was asked, and only on the repeated one.
	const times = button('+2');
	expect(times).toBeDefined();
	expect(times.getAttribute('aria-label')).toBe('pedido 3 vezes: ver as repetições');
	expect(times.getAttribute('aria-expanded')).toBe('false');
	expect(document.querySelectorAll('.card .times')).toHaveLength(1);
	expect(document.querySelector('.again')).toBeNull();
	times.click();
	flushSync();
	expect(times.getAttribute('aria-expanded')).toBe('true');
	const lines = [...document.querySelectorAll('.again li span')].map((l) => l.textContent?.trim());
	expect(lines).toEqual(['outra-sessao · há 5 min · Rodar de novo o roteiro', 'agora · Rodar o roteiro já']);
	times.click();
	flushSync();
	expect(document.querySelector('.again')).toBeNull();
});

test('each repeat has separar, which parts it from the one it went under', async () => {
	const again = (id: string, title: string) => ({
		id,
		key: 'k3',
		conversation: null,
		title,
		body: '',
		commands: [],
		seen_at: Math.floor(Date.now() / 1000),
		by: 'words' as const
	});
	const { parted } = show({ items: [item({ repeats: [again('r1', 'Um.'), again('recusado', 'Dois.')] })] });
	button('+2').click();
	flushSync();
	const separar = [...document.querySelectorAll<HTMLButtonElement>('.again li button')];
	expect(separar.map((b) => b.textContent?.trim())).toEqual(['separar', 'separar']);
	separar[0].click();
	await Promise.resolve();
	flushSync();
	expect(parted).toEqual(['r1']);
	expect(document.querySelector('.error')).toBeNull();
	// A refusal says why, as one of Tirar does.
	separar[1].click();
	await Promise.resolve();
	flushSync();
	expect(parted).toEqual(['r1', 'recusado']);
	expect(document.querySelector('.error')?.textContent).toBe('Esse pedido não é repetido.');
});

test('the requests of a closed session wait in their own fold', () => {
	show({
		ended: ['k4'],
		elsewhere: [item({ id: 'aaaa', key: 'k3', title: 'Ler a outra.' }), item({ id: 'bbbb', key: 'k4', title: 'De uma fechada.' })]
	});
	expect(button('Em outras sessões1')).toBeDefined();
	const ended = button('De sessões encerradas1');
	expect(ended).toBeDefined();
	const fold = document.getElementById(ended.getAttribute('aria-controls')!) as HTMLElement;
	expect(fold.hidden).toBe(true);
	expect(fold.textContent).toContain('De uma fechada.');
	expect(document.getElementById('pendencias-outras')!.textContent).not.toContain('De uma fechada.');
});

test('each fold remembers whether he left it open', () => {
	localStorage.clear();
	show({ ended: ['k4'], elsewhere: [item({ id: 'aaaa', key: 'k3' }), item({ id: 'bbbb', key: 'k4' })] });
	button('Em outras sessões1').click();
	flushSync();
	expect(localStorage.getItem('pendencias.outras')).toBe('1');
	expect(localStorage.getItem('pendencias.encerradas')).toBeNull();
	unmount(shown!);
	shown = null;
	document.body.innerHTML = '';
	show({ ended: ['k4'], elsewhere: [item({ id: 'aaaa', key: 'k3' }), item({ id: 'bbbb', key: 'k4' })] });
	expect(button('Em outras sessões1').getAttribute('aria-expanded')).toBe('true');
	expect(button('De sessões encerradas1').getAttribute('aria-expanded')).toBe('false');
	localStorage.clear();
});

test('an age reads as the duck-os writes it', () => {
	const now = new Date(2026, 10, 29, 12, 0, 0).getTime() / 1000;
	expect(seenAge(now - 20, now)).toBe('agora');
	expect(seenAge(now - 59 * 60, now)).toBe('há 59 min');
	expect(seenAge(now - 3 * 3600, now)).toBe('há 3 h');
	expect(seenAge(now - 26 * 3600, now)).toBe('ontem');
	expect(seenAge(now - 4 * 86400, now)).toBe('há 4 dias');
});

test('a session that comes back with its conversation never ended', () => {
	// The review of #213: asleep, waiting its wave, closed by the pause and on its way in, a row
	// keeps its front and comes back with the same conversation, so its requests stay in "Em
	// outras sessões"; closed, or off the rail, it ended.
	const closed = { open: false, arriving: false };
	expect(sessionEnded({ ...closed, open: true })).toBe(false);
	expect(sessionEnded({ ...closed, asleep: true })).toBe(false);
	expect(sessionEnded({ ...closed, queued: true })).toBe(false);
	expect(sessionEnded({ ...closed, paused: 'closed' })).toBe(false);
	expect(sessionEnded({ ...closed, open: true, paused: 'frozen' })).toBe(false);
	expect(sessionEnded({ ...closed, arriving: true })).toBe(false);
	expect(sessionEnded(closed)).toBe(true);
	expect(sessionEnded({ ...closed, paused: null, asleep: false, queued: false })).toBe(true);
	expect(sessionEnded(undefined)).toBe(true);
});

test('with none elsewhere, no fold', () => {
	show({ items: [item()] });
	expect(text()).not.toContain('Em outras sessões');
});

test('what left on a proof waits in the fold Saiu porque foi feito, last, with Limpar and desfazer', async () => {
	localStorage.clear();
	const now = Math.floor(Date.now() / 1000);
	const left = item({
		id: 'aaaa',
		key: 'k3',
		state: 'cleared',
		note: 'Gravei em /tmp/saida.txt.',
		checked_at: now - 200,
		checked_by: 'k3',
		cleared_at: now - 180,
		session_name: 'nome-de-antes'
	});
	const answered = item({
		id: 'bbbb',
		key: 'k4',
		kind: 'decision',
		title: 'Qual painel fica?',
		state: 'cleared',
		note: 'Ele aprovou a A.',
		checked_at: now - 100,
		checked_by: null,
		cleared_at: now - 90,
		session_name: 'teste-antiga'
	});
	const gone = item({ id: 'cccc', key: 'k4', session_name: 'teste-antiga' });
	const got = show({ ended: ['k4'], elsewhere: [gone], cleared: [answered, left] });
	const head = button('Saiu porque foi feito2');
	expect(head.getAttribute('aria-expanded')).toBe('false');
	const fold = document.getElementById(head.getAttribute('aria-controls')!) as HTMLElement;
	expect(fold.hidden).toBe(true);
	// Last, after the closed sessions' fold, as the duck-os has them.
	const words = [...document.querySelectorAll('button')].map((b) => b.textContent?.trim());
	expect(words.indexOf('Saiu porque foi feito2')).toBeGreaterThan(words.indexOf('De sessões encerradas1'));
	// The duck-os's words, newest first.
	expect(fold.textContent).toContain(`outra-sessao conferiu às ${hhmm(now - 200)}: Gravei em /tmp/saida.txt.`);
	expect(fold.textContent).toContain('outra-sessao · saiu há 3 min');
	expect(fold.textContent).toContain('Decisão sua · respondida');
	expect(fold.textContent).toContain(`o agente registrou a resposta às ${hhmm(now - 100)}: Ele aprovou a A.`);
	// A row off the rail is named as its session was when it asked, as the duck-os's
	// `session_title`; a row on it, by its name now.
	expect(fold.textContent).toContain('teste-antiga · saiu há 1 min');
	expect(fold.textContent).not.toContain('nome-de-antes');
	expect(document.querySelector('#pendencias-encerradas .whose')?.textContent).toContain('teste-antiga · ');
	expect(fold.textContent!.indexOf('Qual painel fica?')).toBeLessThan(fold.textContent!.indexOf('Rodar o roteiro inventado.'));
	// Opened, it remembers, in the duck-os's key.
	head.click();
	flushSync();
	expect(localStorage.getItem('pendencias.feitos')).toBe('1');
	// Limpar, folded or not, takes every one of the fold at once.
	button('Limpar').click();
	await Promise.resolve();
	expect(got.limpos).toEqual([['bbbb', 'aaaa']]);
	// Each one's desfazer puts it back.
	const undo = [...fold.querySelectorAll('button')].filter((b) => b.textContent?.trim() === 'desfazer');
	expect(undo).toHaveLength(2);
	undo[1].click();
	await Promise.resolve();
	expect(got.restored).toEqual(['aaaa']);
	localStorage.clear();
});

test('with nothing that left on a proof, no fold', () => {
	show({ items: [item()] });
	expect(text()).not.toContain('Saiu porque foi feito');
	expect(button('Limpar')).toBeUndefined();
});

test('a time of day reads as hh:mm', () => {
	const at = new Date(2026, 10, 29, 9, 5).getTime() / 1000;
	expect(hhmm(at)).toBe('09:05');
});

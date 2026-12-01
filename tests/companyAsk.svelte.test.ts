// The dialog of his ok for a company action: the verb takes a click of the pointer only, a second
// after the dialog appeared; Enter and
// space never answer; Esc is "Agora não"; the keys go back to whoever had them. Names invented.
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import CompanyAsk from '../src/lib/components/CompanyAsk.svelte';
import type { CompanyAsk as Ask } from '../src/lib/companyAsk';

const dialogs = HTMLDialogElement.prototype as HTMLDialogElement & Record<string, unknown>;
if (typeof dialogs.showModal !== 'function') {
	dialogs.showModal = function (this: HTMLDialogElement) {
		this.setAttribute('open', '');
	};
}
if (typeof dialogs.close !== 'function') {
	dialogs.close = function (this: HTMLDialogElement) {
		this.removeAttribute('open');
		this.dispatchEvent(new Event('close'));
	};
}

const ASK: Ask = {
	ask: 4,
	profile: 'workspace',
	title: 'Ligar o setor padaria?',
	what: 'O chefe padaria-chefe abre em ~/padaria e começa a trabalhar.',
	verb: 'Ligar',
	by: 'central',
	reason: 'A fornada de domingo está travada.',
	secs: 120,
	deadline: 0,
	action: 'power',
	code: null
};

let shown: ReturnType<typeof mount> | null = null;
let answers: boolean[] = [];

beforeEach(() => {
	vi.useFakeTimers();
	answers = [];
});

afterEach(() => {
	if (shown) unmount(shown);
	shown = null;
	vi.useRealTimers();
	document.body.innerHTML = '';
});

function open(note: string | null = null, refusal: string | null = null, left = 120_000) {
	shown = mount(CompanyAsk, {
		target: document.body,
		props: {
			ask: { ...ASK, deadline: Date.now() + left },
			note,
			onAnswer: async (yes: boolean) => {
				answers.push(yes);
				return refusal;
			}
		}
	});
	flushSync();
	const d = document.querySelector('dialog') as HTMLDialogElement;
	return {
		d,
		go: d.querySelector('button.go') as HTMLButtonElement,
		word: d.querySelector('button.word') as HTMLButtonElement
	};
}

const pointer = (b: HTMLElement) => b.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
const byKey = (b: HTMLElement) => b.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 0 }));
const settle = async () => {
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
};

test('the dialog says what the yes does, who asked and its reason, as the sample', () => {
	const { d, go } = open();
	expect(d.open).toBe(true);
	expect(d.querySelector('h2')?.textContent).toBe('Ligar o setor padaria?');
	expect([...d.querySelectorAll('.what code')].map((c) => c.textContent)).toEqual(['padaria-chefe', '~/padaria']);
	expect(d.querySelector('.what')?.textContent?.trim()).toBe(ASK.what);
	expect(d.querySelector('.who')?.textContent).toBe('Pedido de central');
	expect(d.querySelector('.said')?.textContent).toBe('o motivo, nas palavras da sessãoA fornada de domingo está travada.');
	expect(d.querySelector('.left')?.textContent).toBe('Sai sozinho em 2:00');
	expect(go.textContent).toBe('Ligar');
	expect(d.querySelector('.profile')).toBeNull();
});

test('the icon is the one of what is asked', () => {
	const { d } = open();
	expect(d.querySelector('.top svg')?.classList.contains('power')).toBe(true);
	unmount(shown!);
	shown = mount(CompanyAsk, {
		target: document.body,
		props: { ask: { ...ASK, action: 'hire', deadline: Date.now() + 1000 }, note: null, onAnswer: async () => null }
	});
	flushSync();
	expect(document.querySelector('dialog .top svg')?.classList.contains('hire')).toBe(true);
});

test("a phone's key shows the code he compares and no session; the verb still waits a second", async () => {
	shown = mount(CompanyAsk, {
		target: document.body,
		props: {
			ask: {
				...ASK,
				action: 'key',
				code: '048201',
				by: 'celular',
				reason: '',
				profile: '',
				title: 'Cadastrar este celular?',
				verb: 'Cadastrar',
				deadline: Date.now() + 120_000
			},
			note: null,
			onAnswer: async (yes: boolean) => {
				answers.push(yes);
				return null;
			}
		}
	});
	flushSync();
	const d = document.querySelector('dialog') as HTMLDialogElement;
	expect(d.querySelector('.top svg')?.classList.contains('key')).toBe(true);
	expect([...d.querySelectorAll('.digits span')].map((s) => s.textContent)).toEqual(['048', '201']);
	expect(d.querySelector('.who')).toBeNull();
	expect(d.querySelector('.said')).toBeNull();
	const go = d.querySelector('button.go') as HTMLButtonElement;
	expect(go.textContent).toBe('Cadastrar');
	expect(go.disabled).toBe(true);
	await vi.advanceTimersByTimeAsync(1000);
	flushSync();
	byKey(go);
	await settle();
	expect(answers).toEqual([]);
	pointer(go);
	await settle();
	expect(answers).toEqual([true]);
});

test("a sector the phone asked says he may confirm there, with no reason", () => {
	shown = mount(CompanyAsk, {
		target: document.body,
		props: { ask: { ...ASK, by: 'celular', reason: '', deadline: Date.now() + 1000 }, note: null, onAnswer: async () => null }
	});
	flushSync();
	const d = document.querySelector('dialog') as HTMLDialogElement;
	expect(d.querySelector('.who')?.textContent).toBe('Pedido do celular. Você também pode confirmar lá, com Face ID.');
	expect(d.querySelector('.said')).toBeNull();
	expect(d.querySelector('.digits')).toBeNull();
});

test('an ask of another profile says which one', () => {
	const { d } = open('perfil Oficina, que não está à mostra');
	expect(d.querySelector('.top')?.textContent?.trim()).toBe('Pede o seu ok · perfil Oficina, que não está à mostra');
});

test('the verb takes a click only a second after the dialog appeared', async () => {
	const { go } = open();
	expect(go.disabled).toBe(true);
	pointer(go);
	await settle();
	expect(answers).toEqual([]);
	await vi.advanceTimersByTimeAsync(1000);
	flushSync();
	expect(go.disabled).toBe(false);
	pointer(go);
	await settle();
	expect(answers).toEqual([true]);
});

test('Enter and space never answer, and a click made by a key does nothing', async () => {
	const { d, go, word } = open();
	await vi.advanceTimersByTimeAsync(1500);
	flushSync();
	for (const key of ['Enter', ' ']) {
		const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
		go.dispatchEvent(e);
		expect(e.defaultPrevented, key).toBe(true);
	}
	byKey(go);
	byKey(word);
	await settle();
	expect(answers).toEqual([]);
	expect(d.open).toBe(true);
});

test('Esc answers no, and the dialog waits for argosd to take it off', async () => {
	const { d } = open();
	const esc = new Event('cancel', { cancelable: true });
	d.dispatchEvent(esc);
	await settle();
	expect(esc.defaultPrevented).toBe(true);
	expect(answers).toEqual([false]);
	expect(d.open).toBe(true);
});

test('"Agora não" answers no', async () => {
	const { word } = open();
	pointer(word);
	await settle();
	expect(answers).toEqual([false]);
});

test('the time left is to the end argosd said: a window that came in the middle shows what is left', () => {
	const { d } = open(null, null, 37_000);
	expect(d.querySelector('.left')?.textContent).toBe('Sai sozinho em 0:37');
});

test('his answer goes once: a second Esc or a click after it sends nothing more', async () => {
	const { d, word } = open();
	d.dispatchEvent(new Event('cancel', { cancelable: true }));
	await settle();
	const again = new Event('cancel', { cancelable: true });
	d.dispatchEvent(again);
	pointer(word);
	await settle();
	expect(again.defaultPrevented).toBe(true);
	expect(answers).toEqual([false]);
});

test('a dialog the engine closes by itself opens again while the ask is his', async () => {
	// The close-watcher rule lets a second Esc close a modal; no key may stay held with no dialog.
	const { d } = open();
	d.removeAttribute('open');
	d.dispatchEvent(new Event('close'));
	flushSync();
	expect(d.open).toBe(true);
});

test('the time left counts down', async () => {
	const { d } = open();
	await vi.advanceTimersByTimeAsync(12_000);
	flushSync();
	expect(d.querySelector('.left')?.textContent).toBe('Sai sozinho em 1:48');
});

test('a refusal of argosd is said in the dialog, and he may answer again', async () => {
	const { d, word } = open(null, 'O processo de fundo não respondeu.');
	pointer(word);
	await settle();
	expect(d.querySelector('.error')?.textContent).toBe('O processo de fundo não respondeu.');
	pointer(word);
	await settle();
	expect(answers).toEqual([false, false]);
});

test('the keys go back to whoever had them when the dialog goes', () => {
	const field = document.createElement('textarea');
	document.body.append(field);
	field.focus();
	open();
	expect(document.activeElement).not.toBe(field);
	unmount(shown!);
	shown = null;
	expect(document.activeElement).toBe(field);
});

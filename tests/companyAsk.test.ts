// His ok in the window for a company action a session asks through the MCP: what the window
// reads of argosd's
// `confirm` message and how the dialog of the approved sample says it. The names are invented.
import { expect, test } from 'vitest';

import { VERB_AFTER_MS, bounces, codeGroups, fromPhone, leftText, otherProfile, parts, readAsk, verbReady, withAsk, withoutAsk } from '../src/lib/companyAsk';

const ASK = {
	kind: 'confirm',
	ask: 3,
	profile: 'oficina',
	title: 'Ligar o setor padaria?',
	what: 'O chefe padaria-chefe abre em ~/padaria e começa a trabalhar.',
	verb: 'Ligar',
	by: 'central',
	reason: 'A fornada de domingo está travada.',
	secs: 120
};

test("argosd's confirm message is read whole", () => {
	expect(readAsk(ASK, 1_000_000)).toEqual({
		ask: 3,
		profile: 'oficina',
		title: 'Ligar o setor padaria?',
		what: 'O chefe padaria-chefe abre em ~/padaria e começa a trabalhar.',
		verb: 'Ligar',
		by: 'central',
		reason: 'A fornada de domingo está travada.',
		secs: 120,
		deadline: 1_120_000,
		action: 'power',
		code: null
	});
});

test("a phone's key comes with the 6 digits he compares, or is no ask the window can draw", () => {
	const key = { ...ASK, action: 'key', by: 'celular', reason: '', profile: '', title: 'Cadastrar este celular?', verb: 'Cadastrar', code: '048201' };
	expect(readAsk(key)?.action).toBe('key');
	expect(readAsk(key)?.code).toBe('048201');
	for (const code of [undefined, null, '4820', '04820a', 48201, '0482011']) expect(readAsk({ ...key, code })).toBeNull();
	// A code on anything else is not drawn.
	expect(readAsk({ ...ASK, code: '048201' })?.code).toBeNull();
	expect(codeGroups('048201')).toEqual(['048', '201']);
});

test("the phone's asks say so, with no session's reason", () => {
	expect(fromPhone(readAsk({ ...ASK, by: 'celular', reason: '' })!)).toBe(true);
	expect(fromPhone(readAsk(ASK)!)).toBe(false);
});

test("two turns: the window keeps every ask on its screen and shows the oldest first", () => {
	const central = readAsk(ASK)!;
	const phone = readAsk({ ...ASK, ask: 4, by: 'celular', reason: '' })!;
	let queue = withAsk([], central);
	queue = withAsk(queue, phone);
	expect(queue.map((a) => a.ask)).toEqual([3, 4]);
	// The same ask again, from a connection that started listening anew, takes its own place.
	expect(withAsk(queue, { ...phone, title: 'outro' }).map((a) => [a.ask, a.title])).toEqual([
		[3, 'Ligar o setor padaria?'],
		[4, 'outro']
	]);
	expect(withoutAsk(queue, 3).map((a) => a.ask)).toEqual([4]);
	expect(withoutAsk(queue, 9)).toEqual(queue);
});

test('what is asked draws the icon: hiring, or power for anything else (an argosd of before it)', () => {
	expect(readAsk({ ...ASK, action: 'hire' })?.action).toBe('hire');
	expect(readAsk({ ...ASK, action: 'power' })?.action).toBe('power');
	expect(readAsk({ ...ASK, action: 'outra' })?.action).toBe('power');
	expect(readAsk({ ...ASK, action: 'key', code: '123456' })?.action).toBe('key');
});

test('the time left counts to the end argosd says, not to 120 s from when the window heard it', () => {
	// A window that connects in the middle hears the same line again (review of #136).
	expect(readAsk({ ...ASK, until: 1_090 }, 1_000_000)?.deadline).toBe(1_090_000);
	// An argosd of before `until`: from when the window heard it.
	expect(readAsk({ ...ASK, until: 0 }, 1_000_000)?.deadline).toBe(1_120_000);
	expect(readAsk({ ...ASK, until: 'logo' }, 1_000_000)?.deadline).toBe(1_120_000);
});

test('the Dock bounces once for an ask that came with the window behind, never for one in front', () => {
	expect(bounces(3, null, false)).toBe(true);
	expect(bounces(3, 3, false)).toBe(false);
	expect(bounces(4, 3, false)).toBe(true);
	expect(bounces(5, 4, true)).toBe(false);
});

test('a message with a field missing or of another type is no ask', () => {
	for (const field of ['ask', 'profile', 'title', 'what', 'verb', 'by', 'reason', 'secs']) {
		const { [field]: _gone, ...rest } = ASK as Record<string, unknown>;
		expect(readAsk(rest), field).toBeNull();
	}
	expect(readAsk({ ...ASK, ask: '3' })).toBeNull();
	expect(readAsk({ ...ASK, secs: 0 })).toBeNull();
	expect(readAsk({ ...ASK, secs: 1.5 })).toBeNull();
	expect(readAsk({ ...ASK, verb: '' })).toBeNull();
	expect(readAsk(null)).toBeNull();
});

test('the time left reads as minutes and seconds, never below zero', () => {
	expect(leftText(120_000)).toBe('Sai sozinho em 2:00');
	expect(leftText(108_000)).toBe('Sai sozinho em 1:48');
	expect(leftText(36_200)).toBe('Sai sozinho em 0:37');
	expect(leftText(0)).toBe('Sai sozinho em 0:00');
	expect(leftText(-5_000)).toBe('Sai sozinho em 0:00');
});

test('the verb takes a click only a second after the dialog appeared', () => {
	expect(VERB_AFTER_MS).toBe(1000);
	expect(verbReady(10_000, 10_000)).toBe(false);
	expect(verbReady(10_000, 10_999)).toBe(false);
	expect(verbReady(10_000, 11_000)).toBe(true);
});

test("a session's name and a folder in what the yes does are drawn as code", () => {
	expect(parts('O chefe padaria-chefe abre em ~/padaria e começa a trabalhar.')).toEqual([
		{ text: 'O chefe ', code: false },
		{ text: 'padaria-chefe', code: true },
		{ text: ' abre em ', code: false },
		{ text: '~/padaria', code: true },
		{ text: ' e começa a trabalhar.', code: false }
	]);
	expect(parts('O chefe atelie-chefe escreve a mesa e fecha; as tarefas ficam.')).toEqual([
		{ text: 'O chefe ', code: false },
		{ text: 'atelie-chefe', code: true },
		{ text: ' escreve a mesa e fecha; as tarefas ficam.', code: false }
	]);
	// A word with a hyphen in plain Portuguese is no name: it has a letter out of the name's rule.
	expect(parts('Pede-se o ok.')).toEqual([{ text: 'Pede-se o ok.', code: false }]);
	expect(parts('Abre em /Users/v/obra, já.')).toEqual([
		{ text: 'Abre em ', code: false },
		{ text: '/Users/v/obra', code: true },
		{ text: ', já.', code: false }
	]);
});

test('an ask of a profile not on screen says which one, by its word', () => {
	const profiles = [
		{ id: 'workspace', root: '/u/w', label: 'Pessoal' },
		{ id: 'oficina', root: '/u/o', label: 'Oficina' },
		{ id: 'casa', root: '/u/c' }
	];
	expect(otherProfile('oficina', 'oficina', profiles)).toBeNull();
	expect(otherProfile('oficina', 'workspace', profiles)).toBe('perfil Oficina, que não está à mostra');
	expect(otherProfile('casa', 'workspace', profiles)).toBe('perfil Casa, que não está à mostra');
	expect(otherProfile('sumido', 'workspace', profiles)).toBe('perfil Sumido, que não está à mostra');
});

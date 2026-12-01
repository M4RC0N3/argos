import { beforeEach, expect, test, vi } from 'vitest';

// The shell's side of `invoke`, held open until the test answers it.
const tauri = vi.hoisted(() => {
	type Call = {
		cmd: string;
		args: Record<string, unknown> | undefined;
		resolve: (v: unknown) => void;
		reject: (e: unknown) => void;
	};
	const calls: Call[] = [];
	const invoke = (cmd: string, args?: Record<string, unknown>) =>
		new Promise((resolve, reject) => {
			calls.push({ cmd, args, resolve, reject });
		});
	return { calls, invoke };
});

vi.mock('@tauri-apps/api/core', () => ({ invoke: tauri.invoke }));

import { tauriTransport } from '../src/lib/transport';
import type { DaemonEvent } from '../src/lib/types';

const settle = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
	tauri.calls.length = 0;
});

test('keys go out one after another, in the order typed', async () => {
	const t = tauriTransport();
	const first = t.send({ op: 'input', key: 'k', data: 'YQ==' });
	const second = t.send({ op: 'input', key: 'k', data: 'Yg==' });
	await settle();
	expect(tauri.calls.map((c) => c.args)).toEqual([
		{ body: { op: 'input', key: 'k', data: 'YQ==' } }
	]);
	tauri.calls[0].resolve(null);
	await first;
	await settle();
	expect(tauri.calls.map((c) => c.args?.body)).toEqual([
		{ op: 'input', key: 'k', data: 'YQ==' },
		{ op: 'input', key: 'k', data: 'Yg==' }
	]);
	tauri.calls[1].resolve(null);
	await second;
});

test('a send that failed does not hold the next one', async () => {
	const t = tauriTransport();
	const first = t.send({ op: 'resize', key: 'k', cols: 80, rows: 24 });
	const second = t.send({ op: 'input', key: 'k', data: 'YQ==' });
	await settle();
	tauri.calls[0].reject('A janela ainda não se ligou ao processo de fundo.');
	await expect(first).rejects.toBe('A janela ainda não se ligou ao processo de fundo.');
	await settle();
	expect(tauri.calls).toHaveLength(2);
	tauri.calls[1].resolve(null);
	await second;
});

test('a request gives the error and the key of its reply', async () => {
	const t = tauriTransport();
	const asked = t.request({ op: 'resume', key: 'k' });
	await settle();
	expect(tauri.calls[0].cmd).toBe('request');
	expect(tauri.calls[0].args).toEqual({ body: { op: 'resume', key: 'k' } });
	tauri.calls[0].resolve({ kind: 'reply', id: 4, error: null, key: 'k' });
	expect(await asked).toEqual({ error: null, key: 'k' });
});

test('a request the shell could not make says why', async () => {
	const t = tauriTransport();
	const asked = t.request({ op: 'resume_all' });
	await settle();
	tauri.calls[0].reject('O processo de fundo não respondeu.');
	expect(await asked).toEqual({ error: 'O processo de fundo não respondeu.', key: null });
});

test('the events come as the answer of events, asked with the page number subscribe gave', async () => {
	// 18/11: a channel handed each event to the page as JavaScript to run, and WebKit kept every
	// script's source.
	const t = tauriTransport();
	const got: DaemonEvent[] = [];
	t.subscribe((e) => got.push(e));
	await settle();
	expect(tauri.calls[0].cmd).toBe('subscribe');
	expect(tauri.calls[0].args).toBeUndefined();
	tauri.calls[0].resolve(3);
	await settle();
	expect(tauri.calls[1]).toMatchObject({ cmd: 'events', args: { page: 3 } });
	tauri.calls[1].resolve([{ kind: 'connected' }]);
	await settle();
	expect(got).toEqual([{ kind: 'connected' }]);
	expect(tauri.calls[2]).toMatchObject({ cmd: 'events', args: { page: 3 } });
});

test('what the terminals wrote is told at once, not behind the keys', async () => {
	const t = tauriTransport();
	void t.send({ op: 'input', key: 'k', data: 'YQ==' });
	await settle();
	// The key is still in flight; the count does not wait for it.
	t.written(4096);
	expect(tauri.calls.map((c) => [c.cmd, c.args])).toEqual([
		['send', { body: { op: 'input', key: 'k', data: 'YQ==' } }],
		['written', { chars: 4096 }]
	]);
	tauri.calls[1].reject('gone');
	tauri.calls[0].resolve(null);
	await settle();
});

test('duck-os is down when the shell cannot tell', async () => {
	const t = tauriTransport();
	const up = t.duckosUp();
	await settle();
	expect(tauri.calls[0].cmd).toBe('duckos_up');
	tauri.calls[0].reject('boom');
	expect(await up).toBe(false);
});

test('a link goes to the shell with the session folder: the file the column takes, or the phrase of its refusal', async () => {
	const t = tauriTransport();
	const link = { kind: 'path' as const, path: 'src/lib/links.ts', line: 12 };
	const opened = t.openLink(link, '/w/argos');
	await settle();
	expect(tauri.calls[0].cmd).toBe('open_link');
	expect(tauri.calls[0].args).toEqual({ link, cwd: '/w/argos', folders: [] });
	tauri.calls[0].resolve(null);
	expect(await opened).toEqual({ read: null, error: null });

	const reader = t.openLink(link, '/w/argos');
	await settle();
	tauri.calls[1].resolve('/w/argos/AGENTS.md');
	expect(await reader).toEqual({ read: '/w/argos/AGENTS.md', error: null });

	const refused = t.openLink(link, '/w/argos');
	await settle();
	tauri.calls[2].reject('O arquivo não existe: src/lib/links.ts');
	expect(await refused).toEqual({ read: null, error: 'O arquivo não existe: src/lib/links.ts' });
});

test('a link goes with the folders the session has beyond its own', async () => {
	// Mutation: the folders left out -> a picture in a folder the session was given is not its own.
	const t = tauriTransport();
	const link = { kind: 'picture' as const, path: 'docs/tela.png' };
	void t.openLink(link, '/w/argos', ['/w/outra']);
	await settle();
	expect(tauri.calls[0].args).toEqual({ link, cwd: '/w/argos', folders: ['/w/outra'] });
});

test('a picture comes from the shell as its bytes, or as the phrase of its refusal', async () => {
	const t = tauriTransport();
	const bytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47]).buffer;
	const got = t.picture!('/w/argos/docs/tela.png', '/w/argos', ['/w/outra']);
	await settle();
	expect(tauri.calls[0].cmd).toBe('picture');
	expect(tauri.calls[0].args).toEqual({ path: '/w/argos/docs/tela.png', cwd: '/w/argos', folders: ['/w/outra'] });
	tauri.calls[0].resolve(bytes);
	expect(await got).toEqual({ bytes, error: null });

	const refused = t.picture!('/w/fora/tela.png', '/w/argos', []);
	await settle();
	tauri.calls[1].reject('A imagem está fora das pastas desta sessão.');
	expect(await refused).toEqual({ bytes: null, error: 'A imagem está fora das pastas desta sessão.' });
});

test('the session lines come from the shell by id', async () => {
	const lines = tauriTransport().sessionLines(['a']);
	expect(tauri.calls[0]).toMatchObject({ cmd: 'session_lines', args: { ids: ['a'] } });
	tauri.calls[0].resolve({ a: 'Auditoria' });
	expect(await lines).toEqual({ a: 'Auditoria' });
});

test('a shell that fails gives no lines, and the cards fall back on the state', async () => {
	const lines = tauriTransport().sessionLines(['a']);
	tauri.calls[0].reject('no');
	expect(await lines).toEqual({});
});

test('the page counts go to the shell as numbers, under stats', async () => {
	tauri.calls.length = 0;
	const stats = { dom_nodes: 9, live: 4, screens: 30, lines: 900, pieces: 2, tabs: 1, pages: 0 };
	const sent = tauriTransport().pageStats!(stats);
	await settle();
	expect(tauri.calls[0]).toMatchObject({ cmd: 'page_stats', args: { stats } });
	tauri.calls[0].resolve(null);
	await sent;
});

test('the renderer is dom only when the shell says dom; anything else, or no answer, is WebGL', async () => {
	// Mutation: the answer passed through as it came -> a shell that says something else draws nothing known.
	const said = async (answer: (c: (typeof tauri.calls)[number]) => void) => {
		tauri.calls.length = 0;
		const r = tauriTransport().renderer!();
		await settle();
		expect(tauri.calls[0]).toMatchObject({ cmd: 'renderer' });
		answer(tauri.calls[0]);
		return r;
	};
	expect(await said((c) => c.resolve('dom'))).toBe('dom');
	expect(await said((c) => c.resolve('webgl'))).toBe('webgl');
	expect(await said((c) => c.resolve('gpu'))).toBe('webgl');
	expect(await said((c) => c.reject(new Error('unknown command')))).toBe('webgl');
});

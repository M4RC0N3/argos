// A picture in a tab of the reading column, drawn by the window (his idea of 23/11): the bytes the
// shell hands over, or the phrase of its refusal. The page never gives the file's path to the
// engine to fetch: what it draws is an address that carries the bytes.
import { afterEach, expect, test } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import ColumnPicture from '../src/lib/components/ColumnPicture.svelte';
import type { Link } from '../src/lib/links';
import { NO_PICTURE_SHELL } from '../src/lib/picture';
import type { Transport } from '../src/lib/transport';

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47]);
const PATH = '/w/obra/docs/tela.png';
const settle = () => new Promise((r) => setTimeout(r, 0));

let shown: ReturnType<typeof mount> | null = null;
afterEach(() => {
	if (shown) unmount(shown);
	shown = null;
	document.body.innerHTML = '';
});

async function show(picture: Transport['picture']) {
	const asked: Link[] = [];
	shown = mount(ColumnPicture, {
		target: document.body,
		props: {
			path: PATH,
			cwd: '/w/obra',
			folders: ['/w/outra'],
			transport: { picture } as Transport,
			onLink: (link: Link) => asked.push(link)
		}
	});
	await settle();
	flushSync();
	return { asked, img: () => document.querySelector('img'), said: () => document.querySelector('p.line')?.textContent ?? null };
}

test('the picture is drawn from the bytes the shell hands over, asked once with the session\'s folders', async () => {
	const calls: unknown[][] = [];
	const t = await show(async (...args) => {
		calls.push(args);
		return { bytes: PNG.buffer, error: null };
	});
	expect(calls).toEqual([[PATH, '/w/obra', ['/w/outra']]]);
	// Mutation: the path given to the engine -> the page fetches a file, and any address would do.
	expect(t.img()?.getAttribute('src')).toBe('data:image/png;base64,iVBORw==');
	expect(t.img()?.getAttribute('alt')).toBe('tela.png');
	expect(t.said()).toBeNull();
});

test('a refusal is said in a line, and nothing is drawn', async () => {
	const t = await show(async () => ({ bytes: null, error: 'A imagem está fora das pastas desta sessão.' }));
	expect(t.img()).toBeNull();
	expect(t.said()).toBe('A imagem está fora das pastas desta sessão.');
});

test('a shell that reads no picture says to open the window again', async () => {
	const t = await show(undefined);
	expect(t.img()).toBeNull();
	expect(t.said()).toBe(NO_PICTURE_SHELL);
	expect(NO_PICTURE_SHELL).toBe('Reabra a janela do Argos para ver a imagem.');
});

test('a click enlarges the picture to its own size, and another fits it to the column again', async () => {
	await show(async () => ({ bytes: PNG.buffer, error: null }));
	const button = document.querySelector<HTMLButtonElement>('button.picture')!;
	expect(button.classList.contains('whole')).toBe(false);
	expect(button.title).toBe('Ampliar');
	button.click();
	flushSync();
	expect(button.classList.contains('whole')).toBe(true);
	expect(button.title).toBe('Ajustar à coluna');
	button.click();
	flushSync();
	expect(button.classList.contains('whole')).toBe(false);
});

test('the Finder shows where the picture is, by the same link as a file\'s', async () => {
	const t = await show(async () => ({ bytes: PNG.buffer, error: null }));
	const finder = [...document.querySelectorAll('button')].find((b) => b.textContent === 'Finder')!;
	finder.click();
	expect(t.asked).toEqual([{ kind: 'reveal', path: PATH }]);
});

test('an answer that comes after the tab left draws nothing', async () => {
	let answer: (v: { bytes: ArrayBuffer | null; error: string | null }) => void = () => {};
	await show(() => new Promise((resolve) => (answer = resolve)));
	unmount(shown!);
	shown = null;
	answer({ bytes: PNG.buffer, error: null });
	await settle();
	expect(document.querySelector('img')).toBeNull();
});

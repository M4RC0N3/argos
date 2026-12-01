// The "Novo perfil" dialog (slice 3 part D), as the sample he approved on 24/11 draws it: the name,
// the folders with the main one marked, and the account, new or one that exists. Every refusal is
// argosd's: the dialog says it under the fields and holds the button until he changes a field.
import { afterEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import NewProfile from '../src/lib/components/NewProfile.svelte';
import { sharedLine } from '../src/lib/newProfile';
import type { ProfileView } from '../src/lib/types';

const picked: string[][] = [];
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: async () => picked.shift() ?? null }));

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

const PROFILES: ProfileView[] = [
	{ id: 'casa', root: '/u/casa', account: '/u/.claude-casa' },
	{ id: 'obra', root: '/u/obra', account: '/u/.claude-obra' }
];
const settle = () => new Promise((r) => setTimeout(r, 0));

let shown: ReturnType<typeof mount> | null = null;
afterEach(() => {
	if (shown) unmount(shown);
	shown = null;
	document.body.innerHTML = '';
});

function open(answer: string | null = null) {
	const asked: object[] = [];
	let closed = 0;
	shown = mount(NewProfile, {
		target: document.body,
		props: {
			profiles: PROFILES,
			home: '/u',
			folder: '/u/estudio',
			onCreate: async (body: object) => {
				asked.push(body);
				return answer;
			},
			onClose: () => closed++
		}
	});
	flushSync();
	const q = <T extends Element>(s: string) => document.querySelector<T>(s)!;
	const type = (selector: string, value: string) => {
		const field = q<HTMLInputElement>(selector);
		field.value = value;
		field.dispatchEvent(new Event('input', { bubbles: true }));
		flushSync();
	};
	const button = (text: string) =>
		[...document.querySelectorAll<HTMLButtonElement>('dialog button')].find((b) => b.textContent?.trim() === text)!;
	const submit = async () => {
		q<HTMLFormElement>('dialog form').requestSubmit();
		await settle();
		flushSync();
	};
	return { asked, closed: () => closed, q, type, button, submit };
}

test('a new account is the folder of the name, and follows the name', () => {
	const d = open();
	expect(d.q('h2').textContent).toBe('Novo perfil');
	d.type('#new-profile-name', 'estudio');
	expect(d.q<HTMLInputElement>('#new-profile-account').value).toBe('/u/.claude-estudio');
	expect(d.q<HTMLInputElement>('#new-profile-account').readOnly).toBe(true);
	expect(d.q('#new-profile-account-hint').textContent).toBe(
		'A pasta nasce vazia. A primeira sessão deste perfil pede o /login do Claude Code.'
	);
	d.type('#new-profile-name', 'lago');
	expect(d.q<HTMLInputElement>('#new-profile-account').value).toBe('/u/.claude-lago');
});

test("a refusal of argosd is said and holds the button until he changes a field", async () => {
	const d = open('A pasta /u/casa já é do perfil casa.');
	d.type('#new-profile-name', 'estudio');
	d.type('#new-profile-folder', '/u/casa');
	await d.submit();
	expect(d.asked).toEqual([{ op: 'profile_create', profile: 'estudio', pastas: ['/u/casa'] }]);
	expect(d.q('#new-profile-error').textContent).toBe('A pasta /u/casa já é do perfil casa.');
	expect(d.q<HTMLInputElement>('#new-profile-folder').getAttribute('aria-invalid')).toBe('true');
	expect(d.button('Criar o perfil').disabled).toBe(true);
	// The compare scene saw it: the held button let the focus fall out of the dialog, and his keys
	// went nowhere. They go to the field the refusal names.
	expect(document.activeElement).toBe(d.q('#new-profile-folder'));
	expect(d.closed()).toBe(0);
	// Mutation: the refusal kept after a change -> the button stays held.
	d.type('#new-profile-folder', '/u/estudio');
	expect(d.q('#new-profile-error').textContent).toBe('');
	expect(d.button('Criar o perfil').disabled).toBe(false);
});

test('an account another profile uses is said under it, and goes as the account that exists', async () => {
	const d = open();
	d.type('#new-profile-name', 'estudio');
	d.q<HTMLInputElement>('input[value="existing"]').click();
	flushSync();
	d.type('#new-profile-account', '~/.claude-casa');
	expect(d.q('#new-profile-account-hint').textContent).toBe(sharedLine('casa'));
	await d.submit();
	expect(d.asked).toEqual([
		{ op: 'profile_create', profile: 'estudio', pastas: ['/u/estudio'], conta: '/u/.claude-casa' }
	]);
	expect(d.closed()).toBe(1);
});

test('the folders picked at once: the first is the main one, and another can take its place', async () => {
	picked.push(['/u/estudio', '/u/clientes/lago']);
	const d = open();
	d.button('Escolher…').click();
	await settle();
	flushSync();
	expect([...document.querySelectorAll('.more .path')].map((p) => p.textContent)).toEqual(['/u/clientes/lago']);
	d.button('tornar principal').click();
	flushSync();
	expect(d.q<HTMLInputElement>('#new-profile-folder').value).toBe('/u/clientes/lago');
	expect([...document.querySelectorAll('.more .path')].map((p) => p.textContent)).toEqual(['/u/estudio']);
	d.button('tirar').click();
	flushSync();
	expect(document.querySelector('.more')).toBe(null);
});

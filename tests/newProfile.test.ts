// "Novo perfil" in the window:
// what the dialog asks argosd for, and the line it says when the account is another profile's too.
// The rules of the profile itself (the name, the folders, the account that exists) are argosd's.
import { expect, test } from 'vitest';

import { newAccount, profileRequest, refusedField, sharedLine, sharedWith } from '../src/lib/newProfile';
import type { ProfileView } from '../src/lib/types';

const PROFILES: ProfileView[] = [
	{ id: 'casa', root: '/u/casa', account: '/u/.claude-casa' },
	{ id: 'loja', root: '/u/loja' },
	{ id: 'obra', root: '/u/obra', account: '/u/.claude-obra' }
];

test('a new account is the folder of the name in the home', () => {
	expect(newAccount('/u', 'estudio')).toBe('/u/.claude-estudio');
	expect(newAccount('/u/', 'estudio')).toBe('/u/.claude-estudio');
});

test('an account another profile uses is said, with ~ and an end slash read as the same folder', () => {
	// Mutation: compared as typed -> the folder with a slash at the end is no one's.
	expect(sharedWith('~/.claude-casa/', PROFILES, '/u')).toBe('casa');
	expect(sharedWith('/u/.claude-obra', PROFILES, '/u')).toBe('obra');
	expect(sharedWith('/u/.claude-outra', PROFILES, '/u')).toBe(null);
	expect(sharedWith('  ', PROFILES, '/u')).toBe(null);
});

test('the line of the shared account is the approved one', () => {
	expect(sharedLine('casa')).toBe('Esta conta também é do perfil casa: os dois dividem memória e regras.');
});

test('the request names the folders whole, the main one first, and the account only when it exists', () => {
	expect(profileRequest('estudio', '~/estudio', ['/u/clientes/lago/', '~/estudio'], null, '/u')).toEqual({
		op: 'profile_create',
		profile: 'estudio',
		pastas: ['/u/estudio', '/u/clientes/lago']
	});
	expect(profileRequest('estudio', '/u/estudio', [], '~/.claude-casa', '/u')).toEqual({
		op: 'profile_create',
		profile: 'estudio',
		pastas: ['/u/estudio'],
		conta: '/u/.claude-casa'
	});
});

test("the field a refusal names is read from how argosd's sentence begins, never a word of a path in it", () => {
	// Review of #120: a folder with "conta" or "nome" in its path marked the account or the name.
	expect(refusedField('A pasta não existe: /u/conta-nome')).toBe('folder');
	expect(refusedField('A pasta /u/nome já é do perfil casa.')).toBe('folder');
	expect(refusedField('A pasta da conta nova já existe: /u/.claude-x. Escolha "Uma que já existe".')).toBe('account');
	expect(refusedField('A conta escolhida não existe: /u/pasta')).toBe('account');
	expect(refusedField('Já existe um perfil com esse nome: casa')).toBe('name');
	expect(refusedField('O perfil precisa de um nome com letras minúsculas, números e hífen: Casa')).toBe('name');
	expect(refusedField('A tabela de perfis ainda é a do perfis: o perfil novo entra depois que o perfis gravar a do Argos.')).toBe(null);
	expect(refusedField(null)).toBe(null);
});

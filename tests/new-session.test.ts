import { describe, expect, test } from 'vitest';

import {
	checkConversation,
	checkFolders,
	checkName,
	expandFolder,
	extraFolders,
	FOLDERS_MAX,
	suggestion,
	proposedFolder,
	titleSuggestion
} from '../src/lib/newSession';
import type { SessionView } from '../src/lib/types';

const RULE = 'O nome usa só letras minúsculas, números e hífen, até 40 caracteres.';

function session(name: string, open = true): SessionView {
	return {
		key: `k-${name}`,
		number: 2,
		name,
		cwd: '/Users/v/workspace',
		central: false,
		open,
		activity: open ? 'idle' : null,
		reason: null,
		claude_session_id: null,
		closed_at: open ? null : 10,
		reading: 'duckos',
		pid: null,
		arriving: false,
		profile: 'workspace'
	};
}

describe('a new session', () => {
	test('names follow the daemon rules and copy', () => {
		const rail = [session('forja'), session('velha', false)];
		for (const bad of ['', 'Forja', 'ação', 'duas palavras', 'under_score', 'x'.repeat(41)]) {
			expect(checkName(bad, rail), bad).toBe(RULE);
		}
		expect(checkName('central', rail)).toBe('Esse nome é da central.');
		expect(checkName('forja', rail)).toBe('Já existe uma sessão com esse nome.');
		// A closed session still holds its name until it leaves the rail.
		expect(checkName('velha', rail)).toBe('Já existe uma sessão com esse nome.');
		for (const ok of ['forja-x', 'olympia-e1-4', 'a', 'x'.repeat(40)]) {
			expect(checkName(ok, rail), ok).toBeNull();
		}
	});

	test('the suggestion starts from the folder', () => {
		const h = '/Users/v';
		expect(suggestion('/Users/v/workspace/apps/olympia', h)).toBe('olympia-');
		expect(suggestion('/Users/v/workspace', h)).toBe('workspace-');
		expect(suggestion('/Users/v/Documents/Ação Final', h)).toBe('acao-final-');
		expect(suggestion('/Users/v', h)).toBe('');
	});

	test('the suggestion is cut like the daemon cuts it', () => {
		const h = '/Users/v';
		expect(suggestion('/Users/v/workspace/', h)).toBe('workspace-');
		expect(suggestion('/Users/v/', h)).toBe('');
		expect(suggestion('/Users/v/__', h)).toBe('');
		expect(suggestion('/Users/v/--Já Foi--', h)).toBe('ja-foi-');
		expect(suggestion(`/Users/v/${'a'.repeat(29)}_b`, h)).toBe(`${'a'.repeat(29)}-`);
		expect(suggestion(`/Users/v/${'b'.repeat(35)}`, h)).toBe(`${'b'.repeat(30)}-`);
	});

	test('a folder typed with ~ starts at his home', () => {
		const h = '/Users/v';
		expect(expandFolder('~', h)).toBe('/Users/v');
		expect(expandFolder('~/workspace/apps/', h)).toBe('/Users/v/workspace/apps');
		expect(expandFolder('  /Users/v/estudio  ', h)).toBe('/Users/v/estudio');
		expect(expandFolder('/', h)).toBe('/');
		// Only his own home: `~outro` is left for the background process to refuse.
		expect(expandFolder('~outro/x', h)).toBe('~outro/x');
	});
});

describe('a name from a title, and a conversation id', () => {
	const h = '/Users/v';

	test('a title becomes a name', () => {
		expect(titleSuggestion('Plano do artefato Claude', '/Users/v/workspace', h)).toBe(
			'plano-do-artefato-claude'
		);
		expect(titleSuggestion('Ação: revisão — 29/10', '/Users/v/workspace', h)).toBe(
			'acao-revisao-29-10'
		);
		const long = titleSuggestion(
			'Organização do onsite da OpenAI a partir do Mail e da agenda dele',
			'/Users/v/workspace',
			h
		);
		expect(long.length).toBeLessThanOrEqual(40);
		expect(long).toBe('organizacao-do-onsite-da-openai-a-partir');
		expect(titleSuggestion(null, '/Users/v/workspace', h)).toBe(suggestion('/Users/v/workspace', h));
		expect(titleSuggestion('!!!', '/Users/v/workspace', h)).toBe(suggestion('/Users/v/workspace', h));
	});

	test('a conversation id is a lowercase uuid', () => {
		expect(checkConversation('f2a9c4e7-1b3d-4f6e-9a8c-2d4b6f8e0a17')).toBeNull();
		for (const bad of ['', '../x', 'F2A9C4E7-1B3D-4F6E-9A8C-2D4B6F8E0A17', 'f2a9c4e71b3d4f6e9a8c2d4b6f8e0a17']) {
			expect(checkConversation(bad)).toBe('Esse id de conversa não é válido.');
		}
	});
});

describe('the folder Cmd+N proposes', () => {
	test('the chosen session\'s, as today', () => {
		expect(proposedFolder('/Users/v/estudio/x', '/Users/v/estudio', '/Users/v')).toBe('/Users/v/estudio/x');
	});

	test('with none chosen, the root of the profile', () => {
		expect(proposedFolder(undefined, '/Users/v/estudio', '/Users/v')).toBe('/Users/v/estudio');
	});

	test('a profile with no root is the workspace, and with no home it proposes nothing', () => {
		expect(proposedFolder(undefined, null, '/Users/v')).toBe('/Users/v/workspace');
		expect(proposedFolder(undefined, null, '')).toBe('');
	});
});

describe('the folders a session works in beyond its own', () => {
	test('each once, without a slash at the end, in the order picked', () => {
		expect(extraFolders('/Users/v/loja', ['/Users/v/agente/', '/Users/v/bar', ' /Users/v/agente'])).toEqual([
			'/Users/v/agente',
			'/Users/v/bar'
		]);
	});

	test("the session's own folder and a blank one are left out", () => {
		expect(extraFolders('/Users/v/loja/', ['/Users/v/loja', '', '/'])).toEqual(['/']);
		expect(extraFolders('/Users/v/loja', [])).toEqual([]);
	});

	test('past the ceiling every folder he picked stays, and the check says the phrase of the background process', () => {
		const many = Array.from({ length: 10 }, (_, n) => `/Users/v/p${n}`);
		expect(extraFolders('/Users/v/loja', many)).toEqual(many);
		expect(FOLDERS_MAX).toBe(8);
		expect(checkFolders(many.slice(0, FOLDERS_MAX))).toBeNull();
		expect(checkFolders(many.slice(0, FOLDERS_MAX + 1))).toBe('Uma sessão leva até 8 pastas a mais.');
		expect(checkFolders([])).toBeNull();
	});
});

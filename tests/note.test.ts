import { describe, expect, test } from 'vitest';

import { columnContent, DUCKOS, noteOnScreen } from '../src/lib/column';
import { alignOf, editorUrl, isNote, missingWiki, NOTE_OUTSIDE, noteLink, wikiPath } from '../src/lib/note';
import { NO_TABS, onScreen, openTab, tabElsewhere, type ColumnDocument, type ColumnState } from '../src/lib/tabs';
import type { SessionView } from '../src/lib/types';

const tab = (path: string, native?: false): ColumnDocument => ({
	id: 1,
	path,
	title: null,
	moved: null,
	...(native === false ? { native } : {})
});

const NOTE = '/Users/v/oficina/cerebro/projetos/estufa.md';

describe('a note in a tab of the column', () => {
	test('a .md is a note; a duck-os page and anything else are not', () => {
		expect(isNote('/a/plano.md')).toBe(true);
		expect(isNote('/a/PLANO.MD')).toBe(true);
		expect(isNote('/a/.md')).toBe(false);
		expect(isNote('/a/notas.md/leia')).toBe(false);
		expect(isNote('/a/tela.png')).toBe(false);
		// A tab's path is the shell's, whole and real: a home not yet folded is not one.
		expect(isNote('~/a/plano.md')).toBe(false);
		expect(isNote(`${DUCKOS}/embed/wiki/open?path=/a.md`)).toBe(false);
	});

	test('the window draws the note only with a shell that reads it, duck-os or not', () => {
		const session = { cwd: '/Users/v/oficina', reading: 'duckos' } as unknown as SessionView;
		expect(columnContent('document', session, false, tab(NOTE), null, true)).toEqual({
			kind: 'note',
			path: NOTE
		});
		// Mutation: the native tab with no shell command -> a shell of before draws nothing.
		const old = columnContent('document', session, true, tab(NOTE));
		expect(old.kind).toBe('frame');
		// The shell said the note is out of the session's folders: the duck-os page, as before.
		const elsewhere = columnContent('document', session, true, tab(NOTE, false), null, true);
		expect(elsewhere.kind).toBe('frame');
		expect((elsewhere as { url: string }).url).toContain('/embed/wiki/open?path=');
		expect(noteOnScreen('document', tab(NOTE), true)).toBe(true);
		expect(noteOnScreen('reading', tab(NOTE), true)).toBe(false);
		expect(noteOnScreen('document', tab(`${DUCKOS}/embed/wiki/cerebro/index`), true)).toBe(false);
	});

	test('the refusal that sends the note back to the duck-os is the core phrase', () => {
		expect(NOTE_OUTSIDE).toBe('O documento está fora das pastas desta sessão.');
	});

	test('a link in a note opens from the note folder', () => {
		expect(noteLink({ kind: 'web', url: 'https://exemplo.com/feira' }, NOTE)).toEqual({
			kind: 'url',
			url: 'https://exemplo.com/feira'
		});
		expect(noteLink({ kind: 'note', path: 'prateleiras.md', anchor: 'medidas' }, NOTE)).toEqual({
			kind: 'path',
			path: '/Users/v/oficina/cerebro/projetos/prateleiras.md',
			line: null
		});
		expect(noteLink({ kind: 'note', path: '../index.md', anchor: null }, NOTE)).toEqual({
			kind: 'path',
			path: '/Users/v/oficina/cerebro/projetos/../index.md',
			line: null
		});
		// An absolute path and the home stay as written; the shell folds and resolves them.
		expect(noteLink({ kind: 'file', path: '/Users/v/fotos/muro.png' }, NOTE)).toEqual({
			kind: 'path',
			path: '/Users/v/fotos/muro.png',
			line: null
		});
		expect(noteLink({ kind: 'file', path: '~/fotos/muro.png' }, NOTE)).toEqual({
			kind: 'path',
			path: '~/fotos/muro.png',
			line: null
		});
		// A wikilink is the note of that name beside this one.
		expect(noteLink({ kind: 'wiki', name: 'canteiro' }, NOTE)).toEqual({
			kind: 'path',
			path: '/Users/v/oficina/cerebro/projetos/canteiro.md',
			line: null
		});
		// A heading of the same note is the page's to scroll to: no link for the window.
		expect(noteLink({ kind: 'anchor', id: 'o-que-falta' }, NOTE)).toBeNull();
	});

	test('a wikilink opens the note the shell found for it, by name anywhere in the vault', () => {
		const wikis = {
			canteiro: '/Users/v/oficina/cerebro/mocs/canteiro.md',
			'mudas-de-inverno': null
		};
		// Mutation: the shell's answer ignored -> the note beside, which is not there.
		expect(noteLink({ kind: 'wiki', name: 'canteiro' }, NOTE, wikis)).toEqual({
			kind: 'path',
			path: '/Users/v/oficina/cerebro/mocs/canteiro.md',
			line: null
		});
		// No note of that name: nothing to open, and the page dims it.
		expect(noteLink({ kind: 'wiki', name: 'mudas-de-inverno' }, NOTE, wikis)).toBeNull();
		expect(missingWiki({ kind: 'wiki', name: 'mudas-de-inverno' }, wikis)).toBe(true);
		expect(missingWiki({ kind: 'wiki', name: 'canteiro' }, wikis)).toBe(false);
		// A name the shell did not look for (a shell of before, a walk that stopped): beside the note.
		expect(noteLink({ kind: 'wiki', name: 'rega' }, NOTE, wikis)).toEqual({
			kind: 'path',
			path: '/Users/v/oficina/cerebro/projetos/rega.md',
			line: null
		});
		expect(missingWiki({ kind: 'wiki', name: 'rega' }, wikis)).toBe(false);
		expect(missingWiki({ kind: 'wiki', name: 'rega' }, undefined)).toBe(false);
		// A name that is a property of every object is still only a name.
		expect(missingWiki({ kind: 'wiki', name: '__proto__' }, wikis)).toBe(false);
		expect(noteLink({ kind: 'wiki', name: 'constructor' }, NOTE, wikis)).toEqual({
			kind: 'path',
			path: '/Users/v/oficina/cerebro/projetos/constructor.md',
			line: null
		});
	});

	test('"Abrir no VS Code" sends the path percent-encoded, as the core builds it', () => {
		expect(editorUrl('/Users/v/oficina/plano.md')).toBe('vscode://file/Users/v/oficina/plano.md');
		// Mutation: the path as written -> a space, `#` or `?` cuts the address.
		expect(editorUrl('/Users/v/minhas notas/a#b?c.md')).toBe(
			'vscode://file/Users/v/minhas%20notas/a%23b%3Fc.md'
		);
		expect(editorUrl('/Users/v/ação.md')).toBe('vscode://file/Users/v/a%C3%A7%C3%A3o.md');
	});

	test('a note the shell sends back goes to the duck-os page, that tab only', () => {
		const start: ColumnState = { view: 'reading', lens: 'reading', tabs: NO_TABS };
		const other = '/Users/v/oficina/cerebro/projetos/outra.md';
		const c = tabElsewhere([other, NOTE].reduce(openTab, start), NOTE);
		const session = { cwd: '/Users/v/oficina', reading: 'duckos' } as unknown as SessionView;
		// Mutation: a no-op -> the tab stays native and the window draws it blank.
		const here = onScreen(c) as ColumnDocument;
		expect(here.path).toBe(NOTE);
		expect(here.native).toBe(false);
		const content = columnContent('document', session, true, here, null, true);
		expect(content.kind).toBe('frame');
		expect((content as { url: string }).url).toContain('/embed/wiki/open?path=');
		// The other note stays the window's.
		const kept = c.tabs.list.find((t) => t.path === other) as ColumnDocument;
		expect(kept.native).toBeUndefined();
		expect(columnContent('document', session, true, kept, null, true).kind).toBe('note');
	});

	test('a wikilink names a note, with its heading and extension left out', () => {
		expect(wikiPath('canteiro', NOTE)).toBe('/Users/v/oficina/cerebro/projetos/canteiro.md');
		expect(wikiPath('canteiro.md', NOTE)).toBe('/Users/v/oficina/cerebro/projetos/canteiro.md');
		expect(wikiPath('canteiro#rega', NOTE)).toBe('/Users/v/oficina/cerebro/projetos/canteiro.md');
		expect(wikiPath('../mocs/apps', NOTE)).toBe('/Users/v/oficina/cerebro/projetos/../mocs/apps.md');
	});
	test('a column keeps the alignment its table says, and none leaves the table its own', () => {
		expect(alignOf('right')).toBe('right');
		expect(alignOf('center')).toBe('center');
		expect(alignOf('none')).toBeNull();
		expect(alignOf(undefined)).toBeNull();
	});
});

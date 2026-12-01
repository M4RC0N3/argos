// No name of his clients in this repository's files (12/11/2026). The repository has collaborators
// from outside, and a client's name here is client data outside that client's folder. Nothing made
// from the names lives here either, not even a hash: a hash whose salt is in the repository gives a
// short name back at once, and confirms any guess. The names come from a file outside the
// repository, one per line, named by ARGOS_FORBIDDEN_NAMES; without it the check of the tree is
// skipped, and the rule it uses is still tested here, on invented names.
//
// A name is found as a folder spells it (lowercase, no accents, its words hyphenated or run together)
// and as people write it: the words of every file are read run together, and a name is found where
// it starts and ends with words, whatever split its words or one of them (a space, a hyphen, a
// capital inside an identifier, a terminal's escape, a row the screen wrapped). What an escape
// carries, a window's title or a link, is read as text. A file that is not UTF-8 is read as Latin-1
// too. A name of fewer than SHORT letters is found only as one word: run together, short words
// would carry it everywhere ('a na casa'). A hit is said by the file and the name's place in the
// list, never by the name.
//
// The whole check needs the whole repository: the frontend container has no Rust (.dockerignore).
// `make check-names` mounts it.

import { describe, expect, test } from 'vitest';

// The window runs no Node, so the project has no Node types (no @types/node): the module comes in
// by a name TypeScript does not resolve, with the signatures this file uses.
const builtin = (name: string) => import(/* @vite-ignore */ name);
const fs: {
	readdirSync(path: URL, options: { withFileTypes: true }): { name: string; isDirectory(): boolean; isFile(): boolean }[];
	readFileSync(path: URL | string): Uint8Array;
} = await builtin('node:fs');
const env = (globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env ?? {};

/** The file of the names to keep out, outside this repository. */
const LIST = env.ARGOS_FORBIDDEN_NAMES;

/** The repository's root: ARGOS_NAMES_ROOT when make check-names mounts the whole of it. */
const ROOT = env.ARGOS_NAMES_ROOT ? new URL(`file://${env.ARGOS_NAMES_ROOT.replace(/\/?$/, '/')}`) : new URL('../', import.meta.url);
/** Fewer letters than these, and a name is found only as one word. */
const SHORT = 6;
/** The repository's parts, each with its own files to read. */
const PARTS = ['core', 'daemon', 'src-tauri', 'src', 'tests'];
/** Not the repository's own: dependencies, builds, the harness's screenshots. Dot folders too, but .github. */
const SKIP = new Set(['node_modules', 'target', 'gen', 'build', 'dist', 'out']);
/** Files with no text: a word in their bytes is chance. */
const NO_TEXT = /\.(png|icns|ico|jpe?g|gif|webp|woff2?|ttf|otf|pdf)$/i;

/** Whether the tree here has a folder at its root. */
function has(part: string): boolean {
	return fs.readdirSync(ROOT, { withFileTypes: true }).some((e) => e.isDirectory() && e.name === part);
}

/** The repository's files, as paths from its root. */
function files(at = ''): string[] {
	return fs.readdirSync(new URL(at, ROOT), { withFileTypes: true }).flatMap((e) => {
		if (e.isDirectory()) {
			const skip = SKIP.has(e.name) || (e.name.startsWith('.') && e.name !== '.github');
			return skip ? [] : files(`${at}${e.name}/`);
		}
		return e.isFile() && !NO_TEXT.test(e.name) ? [`${at}${e.name}`] : [];
	});
}

/**
 * The words of a text, lowercase and without accents. A terminal's escapes are read as spaces, and
 * what one carries (a title, a link) as text; a capital after a small letter, or before one after
 * another capital, starts a word (an identifier's).
 */
function words(text: string): string[] {
	return text
		.replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, ' ')
		.replace(/\x1b[@-_]/g, ' ')
		.replace(/(\p{Lu})(\p{Lu}\p{Ll})/gu, '$1 $2')
		.replace(/([\p{Ll}\d])(\p{Lu})/gu, '$1 $2')
		.normalize('NFD')
		.replace(/\p{M}/gu, '')
		.toLowerCase()
		.split(/[^a-z0-9]+/)
		.filter(Boolean);
}

/** The names of `names` a text carries, by their place in the list (from 1). */
function carried(text: string, names: readonly string[]): number[] {
	// The words run together, with where each starts and ends.
	let joined = '';
	const starts = new Set<number>();
	const ends = new Set<number>();
	for (const w of words(text)) {
		starts.add(joined.length);
		joined += w;
		ends.add(joined.length);
	}
	return names.flatMap((n, i) => {
		const name = words(n).join('');
		if (!name) return [];
		const end = (at: number) => at + name.length;
		// A short one is one word: no word starts inside it.
		const whole = (at: number) => name.length >= SHORT || ![...Array(name.length - 1)].some((_, k) => starts.has(at + k + 1));
		for (let at = joined.indexOf(name); at >= 0; at = joined.indexOf(name, at + 1))
			if (starts.has(at) && ends.has(end(at)) && whole(at)) return [i + 1];
		return [];
	});
}

/** The names a file's bytes carry: read as UTF-8, and as Latin-1 when they are not UTF-8. */
function carriedIn(bytes: Uint8Array, names: readonly string[]): number[] {
	const utf8 = new TextDecoder().decode(bytes);
	const texts = utf8.includes('\uFFFD') ? [utf8, new TextDecoder('latin1').decode(bytes)] : [utf8];
	return [...new Set(texts.flatMap((t) => carried(t, names)))].sort((a, b) => a - b);
}

/** The list: one name per line; a blank line and a line opening with # say nothing. */
const readList = (text: string) =>
	text
		.split('\n')
		.map((l) => l.trim())
		.filter((l) => l && !l.startsWith('#'));

describe("no client's name in the repository", () => {
	test('a name is found as a folder spells it, as people write it, and inside a recorded screen', () => {
		// Invented clients: one whose folder hyphenates its two words, one whose folder runs them together.
		const names = readList('# invented\nhorta-comunitaria\n\nvilaverde\n');
		expect(names).toEqual(['horta-comunitaria', 'vilaverde']);
		for (const text of [
			'a Horta Comunitária pediu o relatório',
			'clientes/horta-comunitaria/notas.md',
			'HortaComunitaria',
			'semana 1 \x1b[14GHorta\x1b[C\x1b[22GComunitária: 20'
		])
			expect(carried(text, names), text).toEqual([1]);
		expect(carried('a Vila Verde ligou', names)).toEqual([2]);
		for (const text of ['uma horta só', 'comunitária horta', 'hortas comunitarias', 'a vila e o verde'])
			expect(carried(text, names), text).toEqual([]);
		// A name of three words is found as three words in a row.
		expect(carried('o Grupo Vila Verde ligou', ['grupo-vila-verde'])).toEqual([1]);
	});

	test('a name is found whatever splits its words or one of them', () => {
		const names = ['horta-comunitaria', 'vilaverde'];
		for (const text of [
			// A terminal's escape inside a word, and a row the screen wrapped in the middle of one.
			'a Hor\x1b[1mta Comunitária',
			'a Horta Comuni\r\ntária ligou',
			// An identifier, with a word before the name.
			'loadHortaComunitaria()',
			'XMLHortaComunitaria',
			// What an escape carries: a window's title, a link.
			'\x1b]0;Horta Comunitária\x07',
			'\x1b]8;;https://example.invalid/horta-comunitaria\x1b\\o link\x1b]8;;\x1b\\'
		])
			expect(carried(text, names), text).toEqual([1]);
		expect(carried('const isVilaVerde = true', names)).toEqual([2]);
		// A short name is found only as one word.
		expect(carried('a Ana ligou', ['ana'])).toEqual([1]);
		for (const text of ['a na casa', 'de o arquivo', 'set Up tools'])
			expect(carried(text, ['ana', 'deo', 'setup']), text).toEqual([]);
		// Still words: a name inside a longer word is not one.
		for (const text of ['hortacomunitarias', 'a hortacomunitariano', 'prehortacomunitaria'])
			expect(carried(text, names), text).toEqual([]);
	});

	test('a file not in UTF-8 is read as Latin-1 too', () => {
		const latin1 = Uint8Array.from([...'a Horta Comunit'].map((c) => c.charCodeAt(0)).concat([0xe1], [...'ria'].map((c) => c.charCodeAt(0))));
		expect(carriedIn(latin1, ['horta-comunitaria'])).toEqual([1]);
		expect(carriedIn(new TextEncoder().encode('a Horta Comunitária'), ['horta-comunitaria'])).toEqual([1]);
	});

	test('the walk reaches the tests, the recorded screens and the source, and every part the tree has', () => {
		const all = files();
		expect(all).toContain('tests/chart.test.ts');
		expect(all).toContain('tests/fixtures/claude/pieces.replay.bin');
		expect(all).toContain('src/lib/components/Rail.svelte');
		// The Rust parts are not in the frontend container (.dockerignore): where they are, they are walked.
		for (const part of PARTS) if (has(part)) expect(all.some((p) => p.startsWith(`${part}/`)), part).toBe(true);
	});

	test.skipIf(!LIST)('no file carries a name of the list in ARGOS_FORBIDDEN_NAMES', () => {
		const names = readList(new TextDecoder().decode(fs.readFileSync(LIST as string)));
		// An empty list checks nothing: it is a mistake, not a pass.
		expect(names.length).toBeGreaterThan(0);
		// Nor does a part of the tree: in the frontend container the Rust is not there.
		const all = files();
		const missing = PARTS.filter((part) => !all.some((p) => p.startsWith(`${part}/`)));
		expect(missing, 'the tree is not whole here: run make check-names, which mounts the whole repository').toEqual([]);
		const found = all.flatMap((path) =>
			carriedIn(fs.readFileSync(new URL(path, ROOT)), names).map((at) => `${path}: name ${at} of the list`)
		);
		expect(found).toEqual([]);
	});
});

import { describe, expect, test } from 'vitest';

import { lineAround, linkAt, linkSpanAt, oscLink, spanRows } from '../src/lib/links';

/** The link under the first character of `needle` in `text`. */
const at = (text: string, needle: string, shift = 0) => linkAt(text, text.indexOf(needle) + shift);

describe('linkAt', () => {
	test('a URL under the click, without the punctuation that ends the sentence', () => {
		const text = 'Veja em https://code.claude.com/docs/en/hooks. Depois volte.';
		expect(at(text, 'claude.com')).toEqual({ kind: 'url', url: 'https://code.claude.com/docs/en/hooks' });
		expect(at(text, 'https')).toEqual({ kind: 'url', url: 'https://code.claude.com/docs/en/hooks' });
	});

	test('a URL in parentheses or in backticks stops at them', () => {
		expect(at('(http://localhost:3200/today)', 'local')).toEqual({ kind: 'url', url: 'http://localhost:3200/today' });
		expect(at('abra `http://localhost:3200/wiki` agora', 'wiki')).toEqual({
			kind: 'url',
			url: 'http://localhost:3200/wiki'
		});
	});

	test('an absolute path, a home path and a relative path with an extension, with its line', () => {
		expect(at('Escrevi /Users/vm/workspace/apps/argos/AGENTS.md hoje', 'argos')).toEqual({
			kind: 'path',
			path: '/Users/vm/workspace/apps/argos/AGENTS.md',
			line: null
		});
		expect(at('em ~/workspace/cerebro/projetos/argos.md.', 'cerebro')).toEqual({
			kind: 'path',
			path: '~/workspace/cerebro/projetos/argos.md',
			line: null
		});
		expect(at('● Read(src/lib/components/Terminals.svelte:107)', 'Terminals')).toEqual({
			kind: 'path',
			path: 'src/lib/components/Terminals.svelte',
			line: 107
		});
		expect(at('`apps/argos/daemon/src/cli.rs:42:7`', 'daemon')).toEqual({
			kind: 'path',
			path: 'apps/argos/daemon/src/cli.rs',
			line: 42
		});
		expect(at('rode ./scripts/check.sh', 'scripts')).toEqual({ kind: 'path', path: './scripts/check.sh', line: null });
	});

	test('a folder path counts when it is absolute or from the home', () => {
		expect(at('a pasta ~/workspace/apps/argos/ tem', 'apps')).toEqual({
			kind: 'path',
			path: '~/workspace/apps/argos/',
			line: null
		});
	});

	test('words, a slash between words and a click outside any link are nothing', () => {
		expect(at('trabalhando ou parada', 'parada')).toBeNull();
		expect(at('leitura e/ou terminal', 'ou')).toBeNull();
		expect(at('um ratio 3/4 de tela', '3/4')).toBeNull();
		expect(at('Veja em https://x.com/a hoje', 'hoje')).toBeNull();
		expect(linkAt('/', 0)).toBeNull();
		expect(linkAt('', 0)).toBeNull();
	});

	test('box drawing around a path is not part of it', () => {
		expect(at('│ /Users/vm/notes.md │', 'notes')).toEqual({ kind: 'path', path: '/Users/vm/notes.md', line: null });
	});
});

describe('lineAround', () => {
	/** Terminal rows of `cols` cells; a row marked wrapped continues the one above it. */
	const buffer = (rows: [string, boolean][]) => ({
		getLine: (y: number) =>
			rows[y] && { isWrapped: rows[y][1], translateToString: () => rows[y][0] }
	});

	test('a path that wraps into the next row is found from either row', () => {
		const b = buffer([
			['● nada aqui     ', false],
			['abc /Users/vm/lo', false],
			['ng/file.md      ', true],
			['outra linha     ', false]
		]);
		const below = lineAround(b, 2, 2, 16);
		expect(below.first).toBe(1);
		expect(below.text).toBe('abc /Users/vm/long/file.md      ');
		expect(below.index).toBe(18);
		expect(linkAt(below.text, below.index)).toEqual({ kind: 'path', path: '/Users/vm/long/file.md', line: null });
		const above = lineAround(b, 1, 6, 16);
		expect(above.index).toBe(6);
		expect(linkAt(above.text, above.index)).toEqual({ kind: 'path', path: '/Users/vm/long/file.md', line: null });
	});

	test('a row on its own is its own line', () => {
		const b = buffer([['outra linha     ', false]]);
		expect(lineAround(b, 0, 3, 16)).toEqual({ text: 'outra linha     ', index: 3, first: 0 });
	});
});

describe('the span a Cmd+hover underlines', () => {
	test('a path with its line, and a URL without the period after it', () => {
		const text = '● Read(src/lib/x.ts:107)';
		const span = linkSpanAt(text, text.indexOf('lib'));
		expect(span?.link).toEqual({ kind: 'path', path: 'src/lib/x.ts', line: 107 });
		expect(text.slice(span?.start, span?.end)).toBe('src/lib/x.ts:107');
		const page = 'Veja https://x.com/a.';
		const url = linkSpanAt(page, page.indexOf('x.com'));
		expect(page.slice(url?.start, url?.end)).toBe('https://x.com/a');
		expect(linkSpanAt(page, 0)).toBeNull();
	});

	test('the cells of a span, row by row, when it wraps', () => {
		expect(spanRows(18, 22, 16)).toEqual([{ row: 1, col: 2, length: 4 }]);
		expect(spanRows(14, 20, 16)).toEqual([
			{ row: 0, col: 14, length: 2 },
			{ row: 1, col: 0, length: 4 }
		]);
		expect(spanRows(0, 32, 16)).toEqual([
			{ row: 0, col: 0, length: 16 },
			{ row: 1, col: 0, length: 16 }
		]);
	});
});

describe('a link Claude Code marks (OSC 8)', () => {
	test('a file URL is a path, decoded; a web address is a URL', () => {
		expect(oscLink('file:///Users/v/workspace/notas%20de%20hoje.md')).toEqual({
			kind: 'path',
			path: '/Users/v/workspace/notas de hoje.md',
			line: null
		});
		expect(oscLink('file://localhost/tmp/x.ts')).toEqual({ kind: 'path', path: '/tmp/x.ts', line: null });
		expect(oscLink('https://code.claude.com/docs')).toEqual({ kind: 'url', url: 'https://code.claude.com/docs' });
	});

	test('anything else opens nothing', () => {
		expect(oscLink('javascript:alert(1)')).toBeNull();
		expect(oscLink('file://other-host/x')).toBeNull();
		expect(oscLink('not a url')).toBeNull();
	});
});

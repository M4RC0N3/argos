// The box tables of slice 3 (spec 2026-11-04, peças ricas): read from the cells as Claude Code
// 2.1.318 prints them. The rows are copied from the recording; tests/pieces-fixture.test.ts reads
// the recording itself.

import { describe, expect, test } from 'vitest';

import { recognize, type Cell, type Piece, type PieceLine } from '../src/lib/pieces';

/** The color of inline code, as a cell says it: the palette's 12, the Leitura theme's. */
const CODE = (1 << 24) | 12;
const COLS = 110;

/** A row of COLS cells; the words in `bold` and `code` take bold or the color of inline code where they first appear. */
function row(text: string, opts: { bold?: string[]; code?: string[]; dim?: string[]; wrapped?: boolean } = {}): PieceLine {
	const chars = [...text.padEnd(COLS)];
	const marks = (words: string[] | undefined) => {
		const on = chars.map(() => false);
		for (const w of words ?? []) {
			const at = text.indexOf(w);
			for (let x = at; x < at + w.length; x++) on[x] = true;
		}
		return on;
	};
	const code = marks(opts.code);
	return { chars, bold: marks(opts.bold), dim: marks(opts.dim), fg: code.map((c) => (c ? CODE : 0)), wrapped: opts.wrapped ?? false };
}

const blank = () => row('');
const words = (cell: Cell) => cell.map((r) => r.text).join('');
const tables = (lines: PieceLine[]) => recognize(lines).filter((p): p is Extract<Piece, { kind: 'table' }> => p.kind === 'table');

const COMPARISON = [
	'  ┌───────┬──────────────────┬───────────────┐',
	'  │       │       OVH        │    Hetzner    │',
	'  ├───────┼──────────────────┼───────────────┤',
	'  │ Preço │ R$ 40 por mês    │ R$ 30 por mês │',
	'  ├───────┼──────────────────┼───────────────┤',
	'  │ Disco │ 80 GB em ~/dados │ 160 GB        │',
	'  └───────┴──────────────────┴───────────────┘'
];
const comparison = (head = { bold: ['Hetzner'] }) =>
	COMPARISON.map((t, i) => row(t, i === 1 ? head : i === 5 ? { code: ['~/dados'] } : {}));

const PLAIN = [
	'  ┌────────┬─────────────┬────────────────────────────┐',
	'  │ Sessão │   Estado    │           Pasta            │',
	'  ├────────┼─────────────┼────────────────────────────┤',
	'  │ monca  │ trabalhando │ ~/workspace/apps/monca-app │',
	'  ├────────┼─────────────┼────────────────────────────┤',
	'  │ argos  │ esperando   │ ~/workspace/apps/argos     │',
	'  └────────┴─────────────┴────────────────────────────┘'
];

const TALL = [
	'  ┌────────────────┬───────────────────────────────────────────────┬──────────────────────────────────────┐',
	'  │     Parte      │                  O que muda                   │               Por quê                │',
	'  ├────────────────┼───────────────────────────────────────────────┼──────────────────────────────────────┤',
	'  │                │ a tabela e o gráfico passam a ser lidos nas   │ o Claude Code imprime a moldura com  │',
	'  │ Reconhecimento │ células do terminal, linha por linha, com a   │ caracteres de caixa e o cabeçalho em │',
	'  │                │ moldura inteira                               │  negrito                             │',
	'  ├────────────────┼───────────────────────────────────────────────┼──────────────────────────────────────┤',
	'  │ Desenho        │ a tabela da leitura por cima das linhas       │ a mesma letra e as mesmas cores da   │',
	'  │                │                                               │ coluna                               │',
	'  └────────────────┴───────────────────────────────────────────────┴──────────────────────────────────────┘'
];

describe('a box table', () => {
	test('a comparison table: its head, its body, and the bold head cell is the recommended column', () => {
		const [t] = tables([blank(), ...comparison(), blank()]);
		expect(t).toMatchObject({ kind: 'table', line: 1, rows: 7, rec: 2 });
		expect(t.head.map(words)).toEqual(['', 'OVH', 'Hetzner']);
		expect(t.body.map((r) => r.map(words))).toEqual([
			['Preço', 'R$ 40 por mês', 'R$ 30 por mês'],
			['Disco', '80 GB em ~/dados', '160 GB']
		]);
		expect(recognize([blank(), ...comparison(), blank()]).map((p) => p.kind)).toEqual(['table']);
	});

	test('inline code in a cell is a run of its own', () => {
		const [t] = tables(comparison());
		expect(t.body[1][1]).toEqual([
			{ text: '80 GB em ', bold: false, code: false },
			{ text: '~/dados', bold: false, code: true }
		]);
		expect(t.head[2]).toEqual([{ text: 'Hetzner', bold: true, code: false }]);
	});

	test('a cell broken over rows joins with one space, its rows read in order', () => {
		const [t] = tables(TALL.map((text) => row(text)));
		expect(t.rows).toBe(10);
		expect(t.body.map((r) => r.map(words))).toEqual([
			[
				'Reconhecimento',
				'a tabela e o gráfico passam a ser lidos nas células do terminal, linha por linha, com a moldura inteira',
				'o Claude Code imprime a moldura com caracteres de caixa e o cabeçalho em negrito'
			],
			['Desenho', 'a tabela da leitura por cima das linhas', 'a mesma letra e as mesmas cores da coluna']
		]);
	});

	test('a plain table has no recommended column', () => {
		const [t] = tables(PLAIN.map((text) => row(text)));
		expect(t.rec).toBeNull();
		expect(t.head.map(words)).toEqual(['Sessão', 'Estado', 'Pasta']);
	});

	test('two bold head cells: no recommended column', () => {
		expect(tables(comparison({ bold: ['OVH', 'Hetzner'] }))[0].rec).toBeNull();
	});

	test('a frame that does not close, a row out of its columns, a frame away from the margin, or a row the terminal broke is no table', () => {
		expect(tables([...comparison().slice(0, 6), blank()])).toEqual([]);
		const shifted = comparison();
		shifted[3] = row('  │ Preço  │ R$ 40 por mês   │ R$ 30 por mês │');
		expect(tables(shifted)).toEqual([]);
		expect(tables(COMPARISON.map((t) => row('   ' + t)))).toEqual([]);
		const broken = comparison();
		broken[3] = { ...broken[3], wrapped: true };
		expect(tables(broken)).toEqual([]);
	});

	test('a box drawn inside a code block is no table: in the color of code, or under the word of its language', () => {
		const BOX = ['  ┌────────┐', '  │ Janela │', '  └────────┘'];
		const box = () => BOX.map((t) => row(t));
		// The same box out of a block is a table of one column.
		expect(tables([blank(), ...box(), blank()])).toHaveLength(1);
		// A block with no language: every written cell in the color of code.
		const colored = box().map((l) => ({ ...l, fg: l.chars.map((c) => (c.trim() ? CODE : 0)) }));
		expect(tables([blank(), ...colored, blank()])).toEqual([]);
		// A language Claude Code does not color: its word dim at the margin, the code plain under it,
		// read as one paragraph with the word, so the box in it is never tried as a table.
		const word = row('  text', { dim: ['text'] });
		expect(tables([blank(), word, ...box(), blank()])).toEqual([]);
		expect(tables([blank(), word, row('  a janela:'), ...box(), blank()])).toEqual([]);
	});
});

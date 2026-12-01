import { describe, expect, test } from 'vitest';

import {
	isReady,
	pieceKey,
	readLine,
	reconcile,
	recognize,
	screenSettled,
	stillThere,
	type CellLike,
	type LineLike,
	type Piece,
	type PieceLine
} from '../src/lib/pieces';

/**
 * A row of the terminal, cell by cell, from its text: one character per column, and bold over the
 * half-open ranges given. Claude Code places each word by moving the cursor, so the space between
 * two bold words is a cell it never wrote, and never bold: the ranges here leave those spaces out.
 */
function line(text: string, boldRanges: [number, number][] = []): PieceLine {
	const chars = [...text];
	const bold = chars.map((_, x) => boldRanges.some(([from, to]) => x >= from && x < to));
	return { chars, bold };
}

const cell = (chars: string, width = 1, bold = false, dim = false): CellLike => ({
	getChars: () => chars,
	getWidth: () => width,
	isBold: () => (bold ? 1 : 0),
	isDim: () => (dim ? 1 : 0)
});

/** A row whose written cells (not its spaces) are dim, the way Claude Code prints a code block's language. */
function dimLine(text: string): PieceLine {
	return { ...line(text), dim: [...text].map((c) => c !== ' ') };
}

describe('one row of the terminal, cell by cell', () => {
	test("readLine keeps one cell per column, '' for the right half of a wide char", () => {
		const cells = [cell(''), cell(' '), cell('⏺', 2), cell('', 0), cell('x', 1, true), cell('y', 1, false, true)];
		const row: LineLike = { length: cells.length, getCell: (x) => cells[x], isWrapped: true };
		expect(readLine(row, 7)).toEqual({
			chars: [' ', ' ', '⏺', '', 'x', 'y', ' '],
			bold: [false, false, false, false, true, false, false],
			dim: [false, false, false, false, false, true, false],
			fg: [0, 0, 0, 0, 0, 0, 0],
			wrapped: true
		});
	});

	test('readLine keeps the color of each cell, 0 for the default, the right half of a wide char as its left', () => {
		const colored = (chars: string, width: number, mode: number, color: number): CellLike => ({
			...cell(chars, width),
			getFgColorMode: () => mode,
			getFgColor: () => color
		});
		const cells = [colored('a', 1, 0, -1), colored('b', 1, 1 << 24, 12), colored('界', 2, 3 << 24, 0xb1b9f9), colored('', 0, 0, -1)];
		const row: LineLike = { length: cells.length, getCell: (x) => cells[x] };
		expect(readLine(row, 5).fg).toEqual([0, (1 << 24) | 12, (3 << 24) | 0xb1b9f9, (3 << 24) | 0xb1b9f9, 0]);
	});

	test('readLine keeps which cells are italic, on a row that has one: the rest of a quote inside a list item is told by it', () => {
		const slanted = (chars: string, on: boolean, width = 1): CellLike => ({ ...cell(chars, width), isItalic: () => (on ? 1 : 0) });
		// The right half of a wide character is no cell of its own: never italic, as never bold.
		const cells = [slanted(' ', false), slanted('a', true), slanted('界', true, 2), slanted('', true, 0)];
		const row: LineLike = { length: cells.length, getCell: (x) => cells[x] };
		expect(readLine(row, 5).italic).toEqual([false, true, true, false, false]);
		const upright: LineLike = { length: 2, getCell: (x) => [slanted('a', false), slanted('b', false)][x] };
		expect(readLine(upright, 2).italic).toBeUndefined();
	});

	test('readLine keeps the background of each cell, on a row that has one: his message is told by it (13/11)', () => {
		const backed = (chars: string, width: number, mode: number, color: number): CellLike => ({
			...cell(chars, width),
			getBgColorMode: () => mode,
			getBgColor: () => color
		});
		const back = (3 << 24) | 0x36332f;
		// The right half of a wide character is the background of its left, as its color is.
		const cells = [backed(' ', 1, 0, -1), backed('a', 1, 3 << 24, 0x36332f), backed('界', 2, 3 << 24, 0x36332f), backed('', 0, 0, -1)];
		const row: LineLike = { length: cells.length, getCell: (x) => cells[x] };
		expect(readLine(row, 5).bg).toEqual([0, back, back, back, 0]);
		// A row on the terminal's own background has none, as a row with no italic has no italic.
		const bare: LineLike = { length: 2, getCell: (x) => [backed('a', 1, 0, -1), cell('b')][x] };
		expect(readLine(bare, 2).bg).toBeUndefined();
	});

	test('readLine of a missing row is a blank row', () => {
		expect(readLine(undefined, 3)).toEqual({
			chars: [' ', ' ', ' '],
			bold: [false, false, false],
			dim: [false, false, false],
			fg: [0, 0, 0],
			wrapped: false
		});
	});
});

describe('the callouts', () => {
	test('a two-row Atenção callout', () => {
		const lines = [
			line('  ▎ Atenção: o destaque que não', [[4, 12]]),
			line('  ▎ pode passar batido.'),
			line('  depois do destaque')
		];
		expect(recognize(lines)).toEqual([
			{
				kind: 'callout',
				line: 0,
				rows: 2,
				text: '  ▎ Atenção: o destaque que não\n  ▎ pode passar batido.',
				label: 'Atenção',
				tone: 'attention',
				width: 31,
				cols: 31,
				labelSpan: { row: 0, start: 4, end: 12 },
				bars: [
					{ row: 0, start: 2, end: 3 },
					{ row: 1, start: 2, end: 3 }
				],
				commands: [],
				title: null,
				paragraphs: [[{ text: 'o destaque que não pode passar batido.', bold: false, code: false }]],
				state: null,
				room: { above: 0, below: 0 }
			}
		]);
	});

	test('each label has its owner: Estado the state, Decisão sua a decision, Para você yours, any other a note', () => {
		const lines = [
			line('  ▎ Estado: esperando · frente: x · prova: vi', [[4, 11]]),
			line(''),
			line('  ▎ Decisão sua: Trocar agora?', [
				[4, 11],
				[12, 16]
			]),
			line('  ▎ Recomendo no fim do mês.'),
			line(''),
			line('  ▎ Para você: Reiniciar o hub.', [
				[4, 8],
				[9, 14]
			]),
			line(''),
			line('  ▎ Causa: o cache.', [[4, 10]])
		];
		const found = recognize(lines);
		expect(found.map((p) => p.kind === 'callout' && [p.label, p.tone, p.line, p.rows])).toEqual([
			['Estado', 'state', 0, 1],
			['Decisão sua', 'decision', 2, 2],
			['Para você', 'yours', 5, 1],
			['Causa', 'note', 7, 1]
		]);
	});

	test('a callout keeps the width Claude Code printed its answer at, read in the rows around it', () => {
		const lines = [
			line('x'.repeat(50)),
			line(''),
			line('  ▎ Atenção: um destaque estreito', [[4, 12]]),
			line('  ▎ de duas linhas.'),
			line(''),
			line('y'.repeat(20))
		];
		const [c] = recognize(lines).filter((p) => p.kind === 'callout');
		expect(c).toMatchObject({ kind: 'callout', width: 50 });
		// With nothing around it, its own widest row.
		const [alone] = recognize(lines.slice(2, 4)).filter((p) => p.kind === 'callout');
		expect(alone).toMatchObject({ kind: 'callout', width: 33 });
	});

	test('a colon after the bold run still makes a label', () => {
		const [piece] = recognize([line('  ▎ Achado: a causa era outra', [[4, 10]])]);
		expect(piece).toMatchObject({ kind: 'callout', label: 'Achado', tone: 'note', labelSpan: { row: 0, start: 4, end: 11 } });
	});

	test('a quote with no bold label is not a callout', () => {
		expect(recognize([line('  ▎ só uma citação')])).toEqual([]);
	});

	test('a bold run of five words is not a label', () => {
		expect(recognize([line('  ▎ Um dois três quatro cinco: x', [[4, 30]])])).toEqual([]);
	});

	test('a callout in tool output is not a piece', () => {
		expect(recognize([line('     ▎ Atenção: x', [[7, 15]])])).toEqual([]);
	});
});

describe('the stamps', () => {
	test('three stamps on consecutive rows are one piece, an item each', () => {
		const found = recognize([line('  - [feito] a'), line('  - [aberto] b'), line('  - [bloqueado] c')]);
		expect(found).toEqual([
			{
				kind: 'stamp',
				line: 0,
				rows: 3,
				text: '  - [feito] a\n  - [aberto] b\n  - [bloqueado] c',
				items: [
					{ stamp: 'feito', body: [{ text: 'a', bold: false, code: false }], row: 0, rows: 1 },
					{ stamp: 'aberto', body: [{ text: 'b', bold: false, code: false }], row: 1, rows: 1 },
					{ stamp: 'bloqueado', body: [{ text: 'c', bold: false, code: false }], row: 2, rows: 1 }
				]
			}
		]);
	});

	test('a single stamp is a list of one', () => {
		expect(recognize([line('  - [aberto] uma coisa'), line('')])).toEqual([
			{
				kind: 'stamp',
				line: 0,
				rows: 1,
				text: '  - [aberto] uma coisa',
				items: [{ stamp: 'aberto', body: [{ text: 'uma coisa', bold: false, code: false }], row: 0, rows: 1 }]
			}
		]);
	});

	test('a blank row between stamps makes two pieces', () => {
		const found = recognize([line('  - [feito] a'), line('  - [feito] b'), line(''), line('  - [aberto] c')]);
		expect(found.map((p) => p.kind === 'stamp' && [p.line, p.rows, p.items.map((i) => i.stamp)])).toEqual([
			[0, 2, ['feito', 'feito']],
			[3, 1, ['aberto']]
		]);
	});

	test('another item ends the list, and a stamp after it opens a new one', () => {
		const found = recognize([line('  - [feito] a'), line('  - uma coisa sem selo'), line('  - [aberto] b')]);
		expect(found.map((p) => [p.kind, p.line, p.rows])).toEqual([
			['stamp', 0, 1],
			['stamp', 2, 1]
		]);
	});

	test('an item the terminal broke after a narrowing stays in the list, its rows whole', () => {
		const found = recognize([line('  - [feito] a primeira, com texto que'), { ...line('não coube'), wrapped: true }, line('  - [aberto] b')]);
		const items = [
			[0, 2],
			[2, 1]
		];
		expect(found.map((p) => p.kind === 'stamp' && [p.line, p.rows, p.items.map((i) => [i.row, i.rows])])).toEqual([[0, 3, items]]);
	});

	test('a nested or mid-line stamp is not a piece', () => {
		expect(recognize([line('    - [feito] a'), line('  - feito [feito]'), line('     ⎿  - [feito] a')])).toEqual([]);
	});

	test('a list drawn before an item had its bold is drawn again', () => {
		const plain = recognize([line('  - [feito] a'), line('  - [aberto] Merge: espera')])[0];
		const bold = recognize([line('  - [feito] a'), line('  - [aberto] Merge: espera', [[13, 19]])])[0];
		expect(plain.text).toBe(bold.text);
		expect(pieceKey(plain)).not.toBe(pieceKey(bold));
	});
});

describe('the number strip', () => {
	test('a number strip of three', () => {
		const found = recognize([
			line('  1609 testes · 3,5 s de suíte · 0 falhas', [
				[2, 6],
				[16, 19],
				[20, 21],
				[33, 34]
			])
		]);
		expect(found).toEqual([
			{
				kind: 'numbers',
				line: 0,
				rows: 1,
				text: '  1609 testes · 3,5 s de suíte · 0 falhas',
				values: [
					{ row: 0, start: 2, end: 6 },
					{ row: 0, start: 16, end: 21 },
					{ row: 0, start: 33, end: 34 }
				],
				dots: [
					{ row: 0, start: 14, end: 15 },
					{ row: 0, start: 31, end: 32 }
				],
				parts: [
					{ value: '1609', label: 'testes' },
					{ value: '3,5 s', label: 'de suíte' },
					{ value: '0', label: 'falhas' }
				],
				room: { above: 0, below: 0 }
			}
		]);
	});

	test('one bold part, or five, is not a strip', () => {
		expect(recognize([line('  Nota solta', [[2, 6]])])).toEqual([]);
		expect(
			recognize([
				line('  1 a · 2 b · 3 c · 4 d · 5 e', [
					[2, 3],
					[8, 9],
					[14, 15],
					[20, 21],
					[26, 27]
				])
			])
		).toEqual([]);
	});

	test('a part that does not open in bold is not a strip', () => {
		expect(recognize([line('  1609 testes · de suíte', [[2, 6]])])).toEqual([]);
	});

	test('a strip may open the answer', () => {
		const found = recognize([
			line('⏺ 12 casos · 0 erros', [
				[2, 4],
				[13, 14]
			])
		]);
		expect(found).toMatchObject([
			{
				kind: 'numbers',
				line: 0,
				rows: 1,
				values: [
					{ row: 0, start: 2, end: 4 },
					{ row: 0, start: 13, end: 14 }
				],
				dots: [{ row: 0, start: 11, end: 12 }]
			}
		]);
	});
});

describe('the grafico block', () => {
	test('a grafico block is a chart piece over its rows and the blank row after', () => {
		const found = recognize([dimLine('  grafico'), line('  barras h · horas'), line('  a: 2'), line('  b: 3'), line(''), line('  depois')]);
		expect(found).toMatchObject([{ kind: 'chart', line: 0, rows: 5, source: 'barras h · horas\na: 2\nb: 3' }]);
	});

	test('a grafico word that is not dim opens nothing', () => {
		expect(recognize([line('  grafico'), line('  barras'), line('  a: 2'), line('')])).toEqual([]);
	});
});

describe('the mermaid block', () => {
	test('a mermaid block is its header, its code and the blank row after', () => {
		const found = recognize([
			dimLine('  mermaid'),
			line('  flowchart LR'),
			line('    A --> B'),
			line('    B --> C'),
			line(''),
			line('  Fim.')
		]);
		expect(found).toHaveLength(1);
		expect(found[0]).toMatchObject({ kind: 'mermaid', line: 0, rows: 5, source: 'flowchart LR\n  A --> B\n  B --> C' });
	});

	test('the code ends at the first blank row', () => {
		const found = recognize([dimLine('  mermaid'), line('  graph TD'), line('    X --> Y'), line(''), line('  depois do diagrama')]);
		expect(found).toMatchObject([{ kind: 'mermaid', rows: 4, source: 'graph TD\n  X --> Y' }]);
	});

	test('a mermaid word that is not dim opens nothing', () => {
		expect(recognize([line('  mermaid'), line('  flowchart LR'), line('    A --> B'), line('')])).toEqual([]);
	});

	test('a mermaid header with no code is no piece', () => {
		expect(recognize([dimLine('  mermaid'), line(''), line('  texto')])).toEqual([]);
	});

	test('a row the terminal wrapped, when it narrowed, joins the code row before it', () => {
		const found = recognize([
			dimLine('  mermaid'),
			line('  flowchart LR'),
			line('    A[frase] --> B[parti'),
			{ ...line('da]'), wrapped: true },
			line('    B --> C'),
			line('')
		]);
		expect(found).toMatchObject([{ kind: 'mermaid', rows: 6, source: 'flowchart LR\n  A[frase] --> B[partida]\n  B --> C' }]);
	});

	test('a code block of another language is no mermaid', () => {
		expect(recognize([dimLine('  python'), line('  print(1)'), line('  x = 2'), line('')])).toEqual([]);
	});
});

test('pieces come back in line order, with their text', () => {
	const found = recognize([
		line('  - [aberto] uma coisa'),
		line(''),
		line('  ▎ Achado: outra   ', [[4, 10]]),
		line(''),
		line('  2 PRs · 0 falhas', [
			[2, 3],
			[10, 11]
		])
	]);
	expect(found.map((p) => [p.kind, p.line, p.text])).toEqual([
		['stamp', 0, '  - [aberto] uma coisa'],
		['callout', 2, '  ▎ Achado: outra'],
		['numbers', 4, '  2 PRs · 0 falhas']
	]);
});

describe('when the pieces are ready, and what to redraw', () => {
	const estado = (): Piece => recognize([line('  ▎ Estado: livre', [[4, 11]])])[0];
	const placed = (piece: Piece, at: number, rows = piece.rows): Piece => ({ ...piece, line: at, rows }) as Piece;

	test('screenSettled maps the six activities and null: opening says nothing yet, as no Janus', () => {
		expect(
			(['idle', 'waiting', 'background', 'working', 'starting', 'unknown', null] as const).map((a) => screenSettled(a))
		).toEqual([true, true, true, false, null, null, null]);
	});

	test('a piece above the screen is ready while the session works', () => {
		expect(isReady(placed(estado(), 10, 2), 12, false)).toBe(true);
	});

	test('a piece on the screen waits for the session', () => {
		expect(isReady(placed(estado(), 11, 2), 12, false)).toBe(false);
		expect(isReady(placed(estado(), 11, 2), 12, true)).toBe(true);
	});

	test('stillThere is false once one of its rows changed', () => {
		const lines = [line('  ▎ Atenção: um', [[4, 12]]), line('  ▎ dois')];
		const [piece] = recognize(lines);
		expect(stillThere(piece, lines)).toBe(true);
		expect(stillThere(piece, [lines[0], line('  ▎ outro')])).toBe(false);
		expect(stillThere(piece, [lines[0]])).toBe(false);
	});

	test('two equal Estado lines are two pieces', () => {
		const at3 = placed(estado(), 3);
		const at40 = placed(estado(), 40);
		expect(reconcile([{ line: 3, key: pieceKey(at3) }], [at3, at40], 0, 50)).toEqual({ add: [at40], remove: [] });
	});

	test('reconcile leaves alone what is outside the window', () => {
		expect(reconcile([{ line: 2, key: pieceKey(estado()) }], [], 10, 50)).toEqual({ add: [], remove: [] });
	});

	test('reconcile removes a drawn piece the window no longer finds', () => {
		const drawn = [
			{ line: 1, key: pieceKey(estado()) },
			{ line: 12, key: pieceKey(estado()) }
		];
		expect(reconcile(drawn, [], 10, 50)).toEqual({ add: [], remove: [1] });
	});
});

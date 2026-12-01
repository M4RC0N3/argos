// The reading pieces of slice 4 (spec 2026-11-04, peças ricas), read in full from the cells as
// Claude Code 2.1.318 prints them: the rows are copied from the recording, and
// tests/pieces-fixture.test.ts reads the recording itself.

import { describe, expect, test } from 'vitest';

import { recognize, type Piece, type PieceLine } from '../src/lib/pieces';
import { ATTENTION, blank, LIST_ITEM, LIST_QUOTE, LIST_QUOTE_AT_WIDTH, only, quote, row, STATE, STRIP, TIMELINE, words } from './rows';

describe('the timeline', () => {
	test('a run of timeline items: the time bold, the wrapped item whole, two at least', () => {
		const [tl] = only([blank(), ...TIMELINE, blank()], 'timeline');
		expect(tl.line).toBe(1);
		expect(tl.rows).toBe(4);
		expect(tl.items.map((i) => [i.when, words(i.body), i.row, i.rows])).toEqual([
			['10:37', 'a primeira coisa aconteceu', 0, 1],
			['10:52', 'a segunda, com texto bastante para quebrar numa segunda linha do terminal de teste de cento e dez colunas', 1, 2],
			['29/10', 'a terceira, numa data', 3, 1]
		]);
		expect(only([blank(), TIMELINE[0], blank()], 'timeline')).toEqual([]);
	});

	test('each item is read by its own form: a seal before it, a plain item after it', () => {
		const lines = [row('  - [aberto] a segunda coisa'), ...TIMELINE, row('  - feito [feito] no meio'), blank()];
		expect(recognize(lines).map((p) => [p.kind, p.line, p.rows])).toEqual([
			['stamp', 0, 1],
			['timeline', 1, 4]
		]);
	});
});

describe('the seals', () => {
	test('a seal takes its wrapped rows and its text in runs', () => {
		const [seal] = only(
			[
				row('  - [aberto] Merge do PR: espera você, com texto bastante para quebrar numa segunda linha do terminal de teste', {
					bold: ['Merge do PR: ']
				}),
				row('    de cento e dez colunas'),
				blank()
			],
			'stamp'
		);
		expect(seal.rows).toBe(2);
		const [item] = seal.items;
		expect([item.stamp, item.row, item.rows]).toEqual(['aberto', 0, 2]);
		expect(words(item.body)).toBe('Merge do PR: espera você, com texto bastante para quebrar numa segunda linha do terminal de teste de cento e dez colunas');
		expect(item.body.filter((r) => r.bold).map((r) => r.text)).toEqual(['Merge do PR:']);
	});

	test('a list of seals, one with a row of its own going on, is one piece up to the timeline', () => {
		const lines = [
			row('  - [feito] a primeira coisa'),
			row('  - [aberto] Merge do PR: espera você, com texto bastante para quebrar numa segunda linha do terminal de teste', {
				bold: ['Merge do PR: ']
			}),
			row('    de cento e dez colunas'),
			row('  - [bloqueado] a terceira'),
			...TIMELINE,
			blank()
		];
		const found = recognize(lines);
		expect(found.map((p) => [p.kind, p.line, p.rows])).toEqual([
			['stamp', 0, 4],
			['timeline', 4, 4]
		]);
		const [seals] = only(lines, 'stamp');
		expect(seals.items.map((i) => [i.stamp, words(i.body).slice(0, 12), i.row, i.rows])).toEqual([
			['feito', 'a primeira c', 0, 1],
			['aberto', 'Merge do PR:', 1, 2],
			['bloqueado', 'a terceira', 3, 1]
		]);
	});
});

describe('the callouts', () => {
	test('Para você: the first sentence is the title, the command apart', () => {
		const [c] = only(
			[
				blank(),
				quote('Para você: Reiniciar o hub do MCP.', { bold: ['Para você:'] }),
				quote(''),
				quote('make -C ~/workspace/infra/mcp-hub restart', { code: ['make -C ~/workspace/infra/mcp-hub restart'] }),
				blank()
			],
			'callout'
		);
		expect(words(c.title)).toBe('Reiniciar o hub do MCP.');
		expect(c.paragraphs).toEqual([]);
		expect(c.commands.map((m) => m.copy)).toEqual(['make -C ~/workspace/infra/mcp-hub restart']);
	});

	test('Decisão sua: the question is the title, the recommendation the text', () => {
		const [c] = only(
			[
				blank(),
				quote('Decisão sua: Trocar agora ou no fim do mês?', { bold: ['Decisão sua:'] }),
				quote('Recomendo no fim do mês, porque o custo é igual.'),
				blank()
			],
			'callout'
		);
		expect(words(c.title)).toBe('Trocar agora ou no fim do mês?');
		expect(c.paragraphs.map(words)).toEqual(['Recomendo no fim do mês, porque o custo é igual.']);
	});

	test('Atenção has no title: label and text', () => {
		const [c] = only([blank(), ...ATTENTION, blank()], 'callout');
		expect(c.title).toBeNull();
		expect(c.paragraphs.map(words)).toEqual([
			'um destaque que não pode passar batido, com texto suficiente para ocupar duas linhas no terminal de teste.'
		]);
		expect(c.state).toBeNull();
	});

	test('Estado reads its word and its fields', () => {
		const [c] = only([blank(), STATE, blank()], 'callout');
		expect(c.state).toEqual({ word: 'esperando', fields: ['frente: teste', 'próximo: nada', 'espera: ele', 'prova: vi'] });
	});

	test('the line a Decisão sua closes with, on a row of its own in another callout, is part of its text', () => {
		const [c] = only(
			[
				blank(),
				quote('Atenção: a troca muda o provedor de todos.', { bold: ['Atenção:'] }),
				quote('Ela vale para o mês inteiro.'),
				quote('Sem resposta em 2 h: sigo a recomendada. Desfaz: nada'),
				blank()
			],
			'callout'
		);
		expect(c.paragraphs.map(words)).toEqual([
			'a troca muda o provedor de todos. Ela vale para o mês inteiro. Sem resposta em 2 h: sigo a recomendada. Desfaz: nada'
		]);
	});
});

// Claude Code 2.1.322 prints a quote inside a list item at the margin, its bar on the first row only:
// the rest goes on at the margin with no bar, italic as the quote's text (the recording of 11/11).
describe('a callout inside a list item', () => {
	const ITEM_QUOTE_ROW = LIST_ITEM.findIndex((l) => l.chars.join('').includes('▎'));
	const rest = LIST_ITEM[ITEM_QUOTE_ROW + 1];

	test('holds its whole quote: the rest at the margin with no bar goes on it, the next item does not', () => {
		const [c, ...more] = only(LIST_ITEM, 'callout');
		expect(more).toEqual([]);
		expect([c.line, c.rows, c.label, c.tone]).toEqual([ITEM_QUOTE_ROW, 2, 'Atenção', 'attention']);
		expect(c.paragraphs.map(words)).toEqual([LIST_QUOTE]);
		expect(c.text).not.toContain('Segundo');
		// The blank row between the item's code and the quote is its room, as above a callout outside a list.
		expect(c.room).toEqual({ above: 1, below: 0 });
	});

	test('takes nothing that is not the quote', () => {
		const quoteRows = LIST_ITEM.slice(ITEM_QUOTE_ROW, ITEM_QUOTE_ROW + 2);
		const after = [
			// A paragraph of the same item, at the item's column.
			row('     um parágrafo do mesmo item, depois da citação'),
			// The same, in italic to its first space: the margin's cells are italic, and blank.
			row('     um parágrafo em itálico', { italic: ['     um parágrafo em itálico'] }),
			// A code line of the item.
			row('     make test', { code: ['make test'] }),
			// A paragraph at the margin, not italic.
			row('  depois do destaque'),
			// The rest of an item of a bulleted list, at its column 4, italic: the margin and the cell after it are blank.
			row('    o resto de um item com marcador, em itálico', { italic: ['o resto de um item com marcador, em itálico'] }),
			// A new answer on the answer's mark, italic after it: the mark is no margin.
			row('⏺ uma resposta nova, em itálico', { italic: ['uma resposta nova, em itálico'] })
		];
		for (const next of after) {
			const [c] = only([blank(), ...quoteRows, next, blank()], 'callout');
			expect([c.rows, words(c.paragraphs[0])], next.chars.join('').trim()).toEqual([2, LIST_QUOTE]);
		}
		// A callout outside a list, then a row right under it that is not italic: it stays out.
		const [top] = only([blank(), ...ATTENTION, row('  depois do destaque'), blank()], 'callout');
		expect(top.rows).toBe(2);
		// A row at the margin with no bar is never a callout's first row.
		expect(only([blank(), rest, blank()], 'callout')).toEqual([]);
	});

	test('the rest goes on it however it starts: at the margin, or one cell after the space a break left there', () => {
		const first = quote('Atenção: ao regar, a mangueira molha os três canteiros do fundo: até dez mudas novas ficam encharcadas nos', {
			bold: ['Atenção:'],
			italic: ['Atenção: ao regar, a mangueira molha os três canteiros do fundo: até dez mudas novas ficam encharcadas nos']
		});
		const spaced = row('   mesmos dias, todas juntas. Isso não se desfaz.', { italic: [' mesmos dias, todas juntas. Isso não se desfaz.'] });
		expect(spaced.italic?.[2]).toBe(true);
		const [c] = only([blank(), first, spaced, row('  4. Quarto passo, logo depois da citação.'), blank()], 'callout');
		expect([c.rows, c.paragraphs.map(words)]).toEqual([2, [LIST_QUOTE_AT_WIDTH]]);
	});

	test('a rest of three rows, and one after a row the terminal broke when it narrowed, all go on it', () => {
		const [three] = only(
			[
				blank(),
				quote('Atenção: um', { bold: ['Atenção:'], italic: ['Atenção: um'] }),
				row('  dois', { italic: ['dois'] }),
				row('  três', { italic: ['três'] }),
				row('  2. Segundo passo')
			],
			'callout'
		);
		expect([three.rows, three.paragraphs.map(words)]).toEqual([3, ['um dois três']]);
		// The terminal breaks a row full to its last cell: the first row takes all 110.
		const head = `Atenção: ${'palavra '.repeat(11)}outros do`;
		const broken = quote(head, { bold: ['Atenção:'], italic: [head] });
		expect(broken.chars.join('').trimEnd()).toHaveLength(110);
		const [narrowed] = only(
			[blank(), broken, row('is', { italic: ['is'], wrapped: true }), row('  três', { italic: ['três'] }), row('  2. Segundo passo')],
			'callout'
		);
		expect([narrowed.rows, narrowed.paragraphs.map(words)]).toEqual([3, [`${'palavra '.repeat(11)}outros dois três`]]);
	});

	test('the rest after a line with its own bar goes on it: a Decisão sua whose second line wraps', () => {
		const [c] = only(
			[
				blank(),
				quote('Decisão sua: A rega fica para amanhã?', { bold: ['Decisão sua:'], italic: ['Decisão sua: A rega fica para amanhã?'] }),
				quote('Recomendo hoje, porque o risco de', { italic: ['Recomendo hoje, porque o risco de'] }),
				row('  esperar é maior.', { italic: ['esperar é maior.'] }),
				row('  6. Sexto passo')
			],
			'callout'
		);
		expect([c.rows, words(c.title), c.paragraphs.map(words)]).toEqual([3, 'A rega fica para amanhã?', ['Recomendo hoje, porque o risco de esperar é maior.']]);
	});

	// An italic row at the margin right under any callout goes on it. Claude Code prints none that is
	// not the quote's: the recording of 11/11 has a blank row between a quote and a heading under it
	// (the one block italic at the margin), and a paragraph right under a quote is the quote's own lazy
	// continuation in markdown.
	test('an italic row right under a callout outside a list goes on it too', () => {
		const italicAfter = row('  um parágrafo em itálico logo abaixo', { italic: ['um parágrafo em itálico logo abaixo'] });
		const [top] = only([blank(), ...ATTENTION, italicAfter, blank()], 'callout');
		expect(top.rows).toBe(3);
	});
});

describe('the strip and the room around', () => {
	test('the strip says each value and its label', () => {
		const [s] = only([blank(), STRIP, blank()], 'numbers');
		expect(s.parts).toEqual([
			{ value: '1609', label: 'testes' },
			{ value: '3,5 s', label: 'de suíte' },
			{ value: '0', label: 'falhas' }
		]);
	});

	test('a callout and a strip take the blank rows around them, never those of another piece', () => {
		const room = (lines: PieceLine[]) => recognize(lines).map((p) => [p.kind, p.room ?? null]);
		expect(room([blank(), ...ATTENTION, blank(), blank(), STRIP, blank()])).toEqual([
			['callout', { above: 1, below: 1 }],
			['numbers', { above: 1, below: 1 }]
		]);
		expect(room([...ATTENTION, blank(), STRIP, blank()])).toEqual([
			['callout', { above: 0, below: 1 }],
			['numbers', { above: 0, below: 1 }]
		]);
		expect(room([blank(), STATE])).toEqual([['callout', { above: 1, below: 0 }]]);
	});
});

/** Where the strip of the test breaks, as a terminal 110 columns wide would. */
const COLS_OF_TEST = 110;

describe('after a narrowing, rows the terminal broke', () => {
	const CMD = 'gh pr merge 7 --repo exemplo/argos --squash --match-head-commit a1ee79fa9d2c58796aa1490b5450cb885fc63cb6 && git -C ~/workspace/apps/argos pull --ff-only';

	test('a callout command broken by the terminal is whole, in its own row of the drawing', () => {
		const first = `  ▎ ${CMD.slice(0, 106)}`;
		const [c] = only(
			[
				blank(),
				quote('Para você: Mesclar o PR.', { bold: ['Para você:'] }),
				quote(''),
				row(first, { dim: ['▎'], code: [CMD.slice(0, 106)] }),
				row(CMD.slice(106), { code: [CMD.slice(106)], wrapped: true }),
				blank()
			],
			'callout'
		);
		expect(c.commands.map((m) => m.copy)).toEqual([CMD]);
		expect(c.paragraphs).toEqual([]);
	});

	test('a command alone broken by the terminal is whole', () => {
		const [c] = only(
			[blank(), row(`  ${CMD.slice(0, 108)}`, { code: [CMD.slice(0, 108)] }), row(CMD.slice(108), { code: [CMD.slice(108)], wrapped: true }), blank()],
			'command'
		);
		expect(c.command.copy).toBe(CMD);
		expect(c.rows).toBe(2);
	});

	test('a strip broken by the terminal reads all its parts', () => {
		const text = '  1609 testes · 3,5 s de suíte · 0 falhas · 12 arquivos novos nesta parte do trabalho que ficou bem longa demais';
		const cut = COLS_OF_TEST;
		const [s] = only(
			[
				blank(),
				row(text.slice(0, cut), { bold: ['1609 ', '3,5 s ', '0 ', '12 '] }),
				row(text.slice(cut), { wrapped: true }),
				blank()
			],
			'numbers'
		);
		expect(s.rows).toBe(2);
		expect(s.parts.map((p) => p.label)).toEqual(['testes', 'de suíte', 'falhas', 'arquivos novos nesta parte do trabalho que ficou bem longa demais']);
	});

	test('a row the terminal broke from a recommendation is never the line a Decisão sua closes with', () => {
		// The recommendation's line runs past the test's columns, and the terminal broke it where the
		// broken row, from its text's column on, opens with that line's words: still the recommendation.
		const text = '  ▎ Recomendo no fim do mês, porque o custo é igual, e deixo no aviso da troca, para quem chega só depois do mês: Sem resposta em 2 h: sigo a recomendada. Desfaz: nada';
		const cut = COLS_OF_TEST;
		expect(text.slice(cut + 4)).toMatch(/^Sem resposta em 2 h/);
		const [c] = only(
			[
				blank(),
				quote('Decisão sua: Trocar o provedor agora ou no fim do mês?', { bold: ['Decisão sua:'] }),
				row(text.slice(0, cut), { dim: ['▎'] }),
				row(text.slice(cut), { wrapped: true }),
				blank()
			],
			'callout'
		);
		expect(words(c.title)).toBe('Trocar o provedor agora ou no fim do mês?');
		expect(c.paragraphs.map(words)).toEqual([text.slice(4)]);
	});
});

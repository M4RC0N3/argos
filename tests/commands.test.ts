// The commands of slice 2 (spec 2026-11-04, peças ricas): the `⏺ Bash(…)` calls and a command alone
// on its rows, found by their cells. The rows are made by hand here; tests/pieces-fixture.test.ts
// reads the same pieces from the real Claude Code.

import { describe, expect, test } from 'vitest';

import { ACT_CELLS, COPY_CELLS, recognize, type Command, type Piece, type PieceLine } from '../src/lib/pieces';

/** The color of inline code, as a cell says it: the palette's 12 (mode 1 << 24), the Leitura theme's. */
const CODE = (1 << 24) | 12;

/**
 * A row of `cols` cells from its text, bold and colored over the half-open ranges given; a color
 * range takes its spaces too, as Claude Code writes inline code.
 */
function row(text: string, cols: number, opts: { bold?: [number, number][]; color?: [number, number][]; italic?: boolean } = {}): PieceLine {
	const chars = [...text.padEnd(cols)];
	const within = (ranges: [number, number][] | undefined, x: number) => (ranges ?? []).some(([a, b]) => x >= a && x < b);
	return {
		chars,
		bold: chars.map((_, x) => within(opts.bold, x)),
		fg: chars.map((_, x) => (within(opts.color, x) ? CODE : 0))
	};
}

/** A row whose text after `from` is all inline code. */
const code = (text: string, cols: number, from = 2) => row(text, cols, { color: [[from, text.length]] });
const blankRow = (cols: number) => row('', cols);
const BASH: [number, number][] = [[2, 6]];

/** The words of a piece's tokens with their kinds, read back from the rows. */
function words(lines: PieceLine[], line: number, tokens: { row: number; start: number; end: number; kind: string }[]) {
	return tokens.map((t) => [lines[line + t.row].chars.slice(t.start, t.end).join(''), t.kind]);
}

const only = <K extends Piece['kind']>(pieces: Piece[], kind: K) => pieces.filter((p): p is Extract<Piece, { kind: K }> => p.kind === kind);

describe('a Bash call', () => {
	test('one row: its words by kind, and the box from the column after the mark', () => {
		const lines = [row('⏺ Bash(git -C ~/x pull)', 40, { bold: BASH }), row('  ⎿  feito', 40)];
		const [call] = only(recognize(lines), 'call');
		expect(call).toMatchObject({ kind: 'call', line: 0, rows: 1, box: [{ row: 0, start: 1, end: 40 }] });
		expect(words(lines, 0, call.tokens)).toEqual([
			['git', 'program'],
			['-C', 'option'],
			['~/x', 'path'],
			['pull', 'plain']
		]);
		expect(call.tokens[0]).toEqual({ row: 0, start: 7, end: 10, kind: 'program' });
	});

	test('a row broken because the next word did not fit goes on, inside its quote', () => {
		const first = '⏺ Bash(echo "um dois tres';
		const cols = first.length + 2;
		const lines = [row(first, cols, { bold: BASH }), row('      quatro" && ls)', cols)];
		const [call] = only(recognize(lines), 'call');
		expect(call.rows).toBe(2);
		expect(words(lines, 0, call.tokens)).toEqual([
			['echo', 'program'],
			['"um dois tres', 'string'],
			['quatro"', 'string'],
			['&&', 'operator'],
			['ls', 'program']
		]);
	});

	test('a row broken where the next word fit is a new line of the command', () => {
		const lines = [row('⏺ Bash(printf a', 40, { bold: BASH }), row('      printf b)', 40)];
		const [call] = only(recognize(lines), 'call');
		expect(words(lines, 0, call.tokens).filter(([, kind]) => kind === 'program')).toEqual([
			['printf', 'program'],
			['printf', 'program']
		]);
	});

	test('the ellipsis of a cut command and the closing parenthesis are no words', () => {
		const lines = [row("⏺ Bash(printf 'a'", 40, { bold: BASH }), row("      printf 'b'…)", 40)];
		const [call] = only(recognize(lines), 'call');
		expect(words(lines, 0, call.tokens).map(([w]) => w)).toEqual(['printf', "'a'", 'printf', "'b'"]);
	});

	test('another tool, a Bash not bold, or a call with no end is no piece', () => {
		expect(only(recognize([row('⏺ Read(src/a.ts)', 40, { bold: [[2, 6]] })]), 'call')).toEqual([]);
		expect(only(recognize([row('⏺ Bash(ls)', 40)]), 'call')).toEqual([]);
		expect(only(recognize([row('⏺ Bash(ls', 40, { bold: BASH }), row('  ⎿  a', 40)]), 'call')).toEqual([]);
	});
});

describe('a command alone on its rows', () => {
	test('one row between blank rows: copy, words, box and the button at the end', () => {
		const lines = [blankRow(40), code('  make -C ~/x install', 40), blankRow(40)];
		const [piece] = only(recognize(lines), 'command');
		expect(piece).toMatchObject({ kind: 'command', line: 1, rows: 1 });
		const command: Command = piece.command;
		expect(command).toMatchObject({
			row: 0,
			rows: 1,
			copy: 'make -C ~/x install',
			box: [{ row: 0, start: 1, end: 40 }],
			button: { row: 0, x: 40 - COPY_CELLS }
		});
		expect(words(lines, 1, command.tokens)).toEqual([
			['make', 'program'],
			['-C', 'option'],
			['~/x', 'path'],
			['install', 'plain']
		]);
	});

	test('a command broken by the width ends its row on a space of its color, and copies whole', () => {
		const lines = [blankRow(30), code('  gh pr merge 7 --squash ', 30), code('  && git pull', 30), blankRow(30)];
		const [piece] = only(recognize(lines), 'command');
		expect(piece.command.copy).toBe('gh pr merge 7 --squash && git pull');
		expect(words(lines, 1, piece.command.tokens).filter(([, kind]) => kind === 'program')).toEqual([
			['gh', 'program'],
			['git', 'program']
		]);
	});

	test('rows that end without that space are lines of a block', () => {
		const lines = [blankRow(30), code('  make build', 30), code('  make install', 30), blankRow(30)];
		const [piece] = only(recognize(lines), 'command');
		expect(piece.command.copy).toBe('make build\nmake install');
		expect(piece.rows).toBe(2);
	});

	test('a row with the button where its text leaves room, from the last row up', () => {
		const full = '  ' + 'x'.repeat(26) + ' ';
		const lines = [blankRow(30), code('  ls -la ', 30), code(full, 30), blankRow(30)];
		expect(only(recognize(lines), 'command')[0].command.button).toEqual({ row: 0, x: 30 - COPY_CELLS });
		const tight = [blankRow(30), code(full, 30), code(full.trimEnd(), 30), blankRow(30)];
		expect(only(recognize(tight), 'command')[0].command.button).toBeNull();
	});

	test('inline code inside a paragraph, a code row that follows text, a bold or default row: no command', () => {
		const cols = 40;
		const mixed = row('  Rode make test antes.', cols, { color: [[7, 16]] });
		expect(recognize([blankRow(cols), mixed, blankRow(cols)])).toEqual([]);
		const afterText = [blankRow(cols), row('  Rode isto:', cols), code('  make test', cols), blankRow(cols)];
		expect(only(recognize(afterText), 'command')).toEqual([]);
		const bold = row('  make test', cols, { color: [[2, 11]], bold: [[2, 11]] });
		expect(only(recognize([blankRow(cols), bold, blankRow(cols)]), 'command')).toEqual([]);
		expect(recognize([blankRow(cols), row('  make test', cols), blankRow(cols)])).toEqual([]);
	});
});

/** The background Claude Code prints his message on, as a cell says it: the Leitura theme's #36332f. */
const HIS_BACK = (3 << 24) | 0x36332f;
/** The color of his message's text, the Leitura theme's #d4cdbe: a color, as inline code's is. */
const HIS_TEXT = (3 << 24) | 0xd4cdbe;

/**
 * His message as Claude Code 2.1 prints it above its answer (read off a live screen on 13/11): every
 * row on a background of its own to the last cell, the first paragraph after `❯ ` and the others at
 * column 2, each broken at the width, a row of the background between paragraphs, a line he broke
 * (`\n`) on the next row at column 2, the text in a color and never bold.
 */
function hisMessage(paragraphs: string[], cols: number): PieceLine[] {
	const texts: string[] = [];
	paragraphs.forEach((paragraph, i) => {
		if (i > 0) texts.push('');
		paragraph.split('\n').forEach((line, j) => {
			let current = i === 0 && j === 0 ? '❯' : ' ';
			for (const word of line.split(' ')) {
				if (current.length + 1 + word.length > cols) {
					texts.push(current);
					current = ' ';
				}
				current += ' ' + word;
			}
			texts.push(current);
		});
	});
	return texts.map((text) => {
		const chars = [...text.padEnd(cols)];
		return {
			chars,
			bold: chars.map(() => false),
			fg: chars.map((_, x) => (x >= 2 && x < text.length ? HIS_TEXT : 0)),
			bg: chars.map(() => HIS_BACK)
		};
	});
}

describe('his message is no piece of the answer (13/11)', () => {
	// His screen of 13/11, in invented words: the first paragraph after the `❯` was drawn as text,
	// the three under it, each its own paragraph at column 2, as inline code with copiar.
	const PARAGRAPHS = [
		'Vamos lá, um passo de cada vez. Sobre ter poucos itens, use os acessos para baixar tudo da história.',
		'sobre o fluxo começar com a pessoa aplicando à mão e o app registrando, não, a ideia é começarmos o fluxo semiautomático, com botões e aprovações, assim as ações já começam a ser executadas com a aprovação',
		'o modelo mira resultado por real gasto, concordo, melhor',
		'e pode agendar para segunda às 9h no Slack sim. Somente me repassa a mensagem para eu aprovar'
	];

	test('his paragraphs, in a color on the background of his message, are no command, whatever their first letter', () => {
		const cols = 110;
		const lines = [...hisMessage(PARAGRAPHS, cols), blankRow(cols), row('⏺ Feito.', cols)];
		expect(recognize(lines)).toEqual([]);
	});

	test('nor a command he typed in it: the box and copiar are for the answer', () => {
		const lines = [...hisMessage(['Rode isto:', 'make -C ~/x install', 'rodar src/app.py'], 40), blankRow(40)];
		expect(recognize(lines)).toEqual([]);
	});

	test('nor a seal he typed: a stamp, alone or on rows in a row, is the answer\'s too', () => {
		// Mutation: only inline code asks for the background -> "- [feito] …" of his comes out a
		// stamp (the review of #64). Claude Code prints his words as he typed them, seals included.
		const cols = 40;
		const own = [...hisMessage(['Hoje:', '- [feito] passo um'], cols), blankRow(cols)];
		expect(recognize(own)).toEqual([]);
		// His lines of one paragraph, each with a seal, on rows in a row: a list, had the answer printed it.
		const list = [...hisMessage(['Hoje:\n- [feito] passo um\n- [aberto] passo dois'], cols), blankRow(cols)];
		expect(list.map((l) => l.chars.join('').trimEnd())).toEqual(['❯ Hoje:', '  - [feito] passo um', '  - [aberto] passo dois', '']);
		expect(recognize(list)).toEqual([]);
	});

	test("a row of the answer whose blank cells kept a background is still the answer's", () => {
		// Mutation: any cell on a background makes a row his -> an erase with a background still on
		// (Claude Code's own, or the terminal's after a scroll) takes a piece off the answer (the
		// review of #66). Only a written cell says whose row it is.
		const cols = 40;
		const kept = (l: PieceLine): PieceLine => ({ ...l, bg: l.chars.map((c) => (c === ' ' ? HIS_BACK : 0)) });
		const lines = [blankRow(cols), kept(code('  make test', cols)), blankRow(cols)];
		expect(only(recognize(lines), 'command').map((p) => p.command.copy)).toEqual(['make test']);
	});

	test("the answer's inline code alone under it reads as it did: a command, and a text with a date", () => {
		const cols = 40;
		const lines = [
			...hisMessage(['Rode o teste.', 'e me diga a data'], cols),
			blankRow(cols),
			row('⏺ Pronto.', cols),
			blankRow(cols),
			code('  rodar src/app.py', cols),
			blankRow(cols),
			code('  pagar a fatura até 15/11', cols),
			blankRow(cols)
		];
		expect(only(recognize(lines), 'command').map((p) => [p.command.copy, p.command.reads])).toEqual([
			['rodar src/app.py', 'command'],
			['pagar a fatura até 15/11', 'text']
		]);
	});
});

describe('inline code alone that is no command (10/11)', () => {
	test('a file path keeps the box and the copy, and is one path, never a program', () => {
		// Mutation: every lone code a command -> the path's first cells take the program's color.
		const lines = [blankRow(60), code('  /tmp/entrega/relatorio-final.pdf', 60), blankRow(60)];
		const [piece] = only(recognize(lines), 'command');
		expect(piece.command).toMatchObject({
			reads: 'file',
			copy: '/tmp/entrega/relatorio-final.pdf',
			box: [{ row: 0, start: 1, end: 60 }],
			button: { row: 0, x: 60 - COPY_CELLS }
		});
		expect(words(lines, 1, piece.command.tokens)).toEqual([['/tmp/entrega/relatorio-final.pdf', 'path']]);
	});

	test('a file has the Finder button before the copy button, and says its path without the line', () => {
		// Mutation: no button -> he asks an agent to show the file in the Finder, as on 10/11.
		const cols = 60;
		const lines = [blankRow(cols), code('  /tmp/entrega/relatorio-final.pdf', cols), blankRow(cols)];
		const { command } = only(recognize(lines), 'command')[0];
		expect(command.file).toBe('/tmp/entrega/relatorio-final.pdf');
		expect(command.button).toEqual({ row: 0, x: cols - COPY_CELLS });
		expect(command.second).toEqual({ row: 0, x: cols - COPY_CELLS - ACT_CELLS });
		const lined = [blankRow(cols), code('  src/lib/links.ts:42', cols), blankRow(cols)];
		expect(only(recognize(lined), 'command')[0].command).toMatchObject({ file: 'src/lib/links.ts', copy: 'src/lib/links.ts:42' });
	});

	test('the two buttons go on one row: the last one with room for both, else the copy alone', () => {
		const cols = 40;
		const path = '/tmp/entrega/um-nome-bem-comprido.pdf';
		// 37 cells of path: room for the copy button's 8? No: 2 + 37 + 1 + 8 > 40.
		const none = [blankRow(cols), code(`  ${path}`, cols), blankRow(cols)];
		expect(only(recognize(none), 'command')[0].command).toMatchObject({ button: null, second: null, file: path });
		// Room for the copy button and not for both.
		const short = '/tmp/entrega/relatorio.pdf';
		const one = [blankRow(cols), code(`  ${short}`, cols), blankRow(cols)];
		expect(2 + short.length + 1 + COPY_CELLS).toBeLessThanOrEqual(cols);
		expect(2 + short.length + 1 + COPY_CELLS + ACT_CELLS).toBeGreaterThan(cols);
		expect(only(recognize(one), 'command')[0].command).toMatchObject({ button: { row: 0, x: cols - COPY_CELLS }, second: null });
	});

	test('a command and a text have no file and no open', () => {
		for (const text of ['make -C ~/x install', 'Rua das Flores, 120']) {
			const lines = [blankRow(60), code(`  ${text}`, 60), blankRow(60)];
			expect(only(recognize(lines), 'command')[0].command, text).toMatchObject({ file: null, open: null });
		}
	});

	test('an open of one target says its target and what the click will do, with the button before copiar', () => {
		// Mutation: no button -> he copies the command and runs it himself, as on 10/11.
		const cols = 70;
		const pdf = [blankRow(cols), code('  open ~/entrega/relatorio-final.pdf', cols), blankRow(cols)];
		expect(only(recognize(pdf), 'command')[0].command).toMatchObject({
			reads: 'command',
			copy: 'open ~/entrega/relatorio-final.pdf',
			open: { target: '~/entrega/relatorio-final.pdf', as: 'document' },
			file: null,
			button: { row: 0, x: cols - COPY_CELLS },
			second: { row: 0, x: cols - COPY_CELLS - ACT_CELLS }
		});
		const web = [blankRow(cols), code('  ! open "https://exemplo.com/novo?a=1&b=2"', cols), blankRow(cols)];
		expect(only(recognize(web), 'command')[0].command.open).toEqual({ target: 'https://exemplo.com/novo?a=1&b=2', as: 'web' });
		const script = [blankRow(cols), code('  open /tmp/instalar.command', cols), blankRow(cols)];
		expect(only(recognize(script), 'command')[0].command.open).toEqual({ target: '/tmp/instalar.command', as: 'finder' });
	});

	test('an open with anything else on its line has no button that opens: it is a command the terminal takes', () => {
		const cols = 70;
		for (const text of ['open -a Terminal /tmp/x.command', 'open ~/a.pdf && rm -rf ~/b', 'open ~/a.pdf ~/b.pdf']) {
			const lines = [blankRow(cols), code(`  ${text}`, cols), blankRow(cols)];
			expect(only(recognize(lines), 'command')[0].command, text).toMatchObject({
				reads: 'command',
				open: null,
				take: text,
				second: { row: 0, x: cols - COPY_CELLS - ACT_CELLS }
			});
		}
	});

	test('a text to copy keeps the box and the copy, in plain words', () => {
		const lines = [blankRow(60), code('  Rua das Flores, 120, Sala 3, Centro', 60), blankRow(60)];
		const [piece] = only(recognize(lines), 'command');
		expect(piece.command).toMatchObject({ reads: 'text', copy: 'Rua das Flores, 120, Sala 3, Centro', button: { row: 0, x: 60 - COPY_CELLS } });
		expect(words(lines, 1, piece.command.tokens)).toEqual([['Rua das Flores, 120, Sala 3, Centro', 'plain']]);
	});

	test('a text over two rows is plain on each of them', () => {
		const cols = 30;
		const lines = [blankRow(cols), code('  A entrega muda hoje às 22:10 ', cols), code('  e ninguém precisa fazer nada', cols), blankRow(cols)];
		const [piece] = only(recognize(lines), 'command');
		expect(piece.command.reads).toBe('text');
		expect(piece.command.tokens.map((t) => [t.row, t.kind])).toEqual([
			[0, 'plain'],
			[1, 'plain']
		]);
	});

	test('a command says it is one', () => {
		const lines = [blankRow(40), code('  make -C ~/x install', 40), blankRow(40)];
		expect(only(recognize(lines), 'command')[0].command.reads).toBe('command');
	});

	test('inside a callout too: the file is a path, the text plain', () => {
		const cols = 60;
		const lines = [
			row('  ▎ Para você: Mandar o arquivo.', cols, { bold: [[4, 14]] }),
			row('  ▎', cols),
			code('  ▎ ~/entrega/relatorio-final.pdf', cols, 4),
			row('  ▎', cols),
			code('  ▎ Rua das Flores, 120', cols, 4),
			blankRow(cols)
		];
		const [callout] = only(recognize(lines), 'callout');
		expect(callout.commands.map((c) => c.reads)).toEqual(['file', 'text']);
		expect(words(lines, 0, callout.commands[0].tokens)).toEqual([['~/entrega/relatorio-final.pdf', 'path']]);
		expect(words(lines, 0, callout.commands[1].tokens)).toEqual([['Rua das Flores, 120', 'plain']]);
	});
});

// Slice C: a command's text for the column terminal (`takeText`), and the place of the terminal's
// word beside copiar, the same as a file's Finder and an open's abrir. Nothing is drawn here.
describe("the terminal's place beside copiar (slice C)", () => {
	const MAKE = 'make -C ~/x install';
	const alone = (text: string, cols: number) => only(recognize([blankRow(cols), code(`  ${text}`, cols), blankRow(cols)]), 'command')[0].command;

	test('a command of one row with 16 cells free takes its text and has the second button before copiar', () => {
		// Mutation: `both` only for a file or an open -> the terminal's word has no place to go.
		const cols = 2 + MAKE.length + 1 + COPY_CELLS + ACT_CELLS;
		expect(cols - (2 + MAKE.length + 1)).toBe(16);
		expect(alone(MAKE, cols)).toMatchObject({
			reads: 'command',
			take: MAKE,
			file: null,
			open: null,
			button: { row: 0, x: cols - COPY_CELLS },
			second: { row: 0, x: cols - COPY_CELLS - ACT_CELLS }
		});
	});

	test('with 8 cells free, the copy button alone, and the text taken all the same', () => {
		// Mutation: `take` only where there is room -> C3 cannot tell a command without room from one that takes nothing.
		const cols = 2 + MAKE.length + 1 + COPY_CELLS;
		expect(cols - (2 + MAKE.length + 1)).toBe(8);
		expect(alone(MAKE, cols)).toMatchObject({ take: MAKE, button: { row: 0, x: cols - COPY_CELLS }, second: null });
	});

	test('an open of one target keeps its own button and takes nothing', () => {
		// Mutation: `take` from the copy alone -> an open would have two second buttons for one place.
		const cols = 70;
		expect(alone('open ~/entrega/relatorio-final.pdf', cols)).toMatchObject({
			open: { target: '~/entrega/relatorio-final.pdf', as: 'document' },
			take: null,
			button: { row: 0, x: cols - COPY_CELLS },
			second: { row: 0, x: cols - COPY_CELLS - ACT_CELLS }
		});
	});

	test('a file keeps its Finder and takes nothing', () => {
		const cols = 60;
		expect(alone('/tmp/entrega/relatorio-final.pdf', cols)).toMatchObject({
			reads: 'file',
			file: '/tmp/entrega/relatorio-final.pdf',
			take: null,
			button: { row: 0, x: cols - COPY_CELLS },
			second: { row: 0, x: cols - COPY_CELLS - ACT_CELLS }
		});
	});

	test('a text, a slash command and a block of two lines take nothing and have the copy button alone', () => {
		const cols = 60;
		for (const text of ['Rua das Flores, 120', '/model opus'])
			expect(alone(text, cols), text).toMatchObject({ take: null, file: null, open: null, button: { row: 0, x: cols - COPY_CELLS }, second: null });
		const block = [blankRow(cols), code('  make build', cols), code('  make install', cols), blankRow(cols)];
		expect(only(recognize(block), 'command')[0].command).toMatchObject({
			copy: 'make build\nmake install',
			take: null,
			button: { row: 1, x: cols - COPY_CELLS },
			second: null
		});
	});

	test('a command over two rows has both buttons on the last row with room for both', () => {
		// Both rows have room for both; the last one takes them, as the copy button alone goes.
		const cols = 41;
		const lines = [blankRow(cols), code('  gh pr merge 7 --squash ', cols), code('  && git pull', cols), blankRow(cols)];
		expect(only(recognize(lines), 'command')[0].command).toMatchObject({
			rows: 2,
			take: 'gh pr merge 7 --squash && git pull',
			button: { row: 1, x: cols - COPY_CELLS },
			second: { row: 1, x: cols - COPY_CELLS - ACT_CELLS }
		});
	});

	test('copiar of a takeable command goes with the second button, on the last row with room for both, shown or not', () => {
		// On purpose, as with Finder and abrir: copiar leaves a last row with room for it alone, whether or not the word is shown.
		const cols = 40;
		const first = '  make -C ~/x ';
		const last = '  install PREFIX=/tmp/destino';
		expect(first.trimEnd().length + 1 + COPY_CELLS + ACT_CELLS).toBeLessThanOrEqual(cols);
		expect(last.length + 1 + COPY_CELLS).toBeLessThanOrEqual(cols);
		expect(last.length + 1 + COPY_CELLS + ACT_CELLS).toBeGreaterThan(cols);
		const lines = [blankRow(cols), code(first, cols), code(last, cols), blankRow(cols)];
		expect(only(recognize(lines), 'command')[0].command).toMatchObject({
			rows: 2,
			take: 'make -C ~/x install PREFIX=/tmp/destino',
			button: { row: 0, x: cols - COPY_CELLS },
			second: { row: 0, x: cols - COPY_CELLS - ACT_CELLS }
		});
	});

	test('the take is the line the shell gets, not the copy: a `!` in front stays in copiar and leaves the take', () => {
		// Mutation: `take` = `copy` whenever `takeText` gives one -> the click would send what copiar copies.
		expect(alone('! make test', 40)).toMatchObject({ copy: '! make test', take: 'make test' });
	});
});

describe('a command inside a callout', () => {
	test('goes with the callout, after its blank bar row, with its box from the column after the bar', () => {
		const cols = 50;
		const lines = [
			row('  ▎ Para você: Reiniciar o hub.', cols, { bold: [[4, 14]] }),
			row('  ▎', cols),
			code('  ▎ make -C ~/x restart', cols, 4),
			blankRow(cols)
		];
		const found = recognize(lines);
		expect(found.map((p) => p.kind)).toEqual(['callout']);
		const callout = only(found, 'callout')[0];
		expect(callout.commands).toHaveLength(1);
		expect(callout.commands[0]).toMatchObject({
			row: 2,
			rows: 1,
			copy: 'make -C ~/x restart',
			take: 'make -C ~/x restart',
			box: [{ row: 2, start: 3, end: cols }],
			button: { row: 2, x: cols - COPY_CELLS }
		});
		expect(words(lines, 0, callout.commands[0].tokens)[0]).toEqual(['make', 'program']);
	});

	test('a callout with no command has none', () => {
		const lines = [row('  ▎ Atenção: nada aqui.', 40, { bold: [[4, 12]] })];
		expect(only(recognize(lines), 'callout')[0].commands).toEqual([]);
	});
});

/** A row from cells given one by one: a character two cells wide is followed by its '' right half. */
function cells(parts: string[], cols: number, opts: { bold?: [number, number][]; color?: [number, number][] } = {}): PieceLine {
	const chars = [...parts, ...Array(Math.max(0, cols - parts.length)).fill(' ')];
	const within = (ranges: [number, number][] | undefined, x: number) => (ranges ?? []).some(([a, b]) => x >= a && x < b);
	return { chars, bold: chars.map((_, x) => within(opts.bold, x)), fg: chars.map((_, x) => (within(opts.color, x) ? CODE : 0)) };
}

describe('the review of 05/11', () => {
	test('a character two code units long leaves the words after it on their own cells', () => {
		const lines = [cells([...'⏺ Bash(echo ', '🚀', '', ...' ok)'], 40, { bold: BASH })];
		const [call] = only(recognize(lines), 'call');
		expect(words(lines, 0, call.tokens)).toEqual([
			['echo', 'program'],
			['🚀', 'plain'],
			['ok', 'plain']
		]);
	});

	test('a character two cells wide counts as two cells where a row ends', () => {
		const lines = [cells([...'⏺ Bash(echo ', '界', '', ...' ok)'], 40, { bold: BASH })];
		const [call] = only(recognize(lines), 'call');
		expect(words(lines, 0, call.tokens).map(([w]) => w)).toEqual(['echo', '界', 'ok']);
		// Seven characters over nine cells: by the characters there would be room for the button at 16.
		const wide = [blankRow(16), cells([' ', ' ', '界', '', '界', '', ' ', 'l', 's'], 16, { color: [[2, 9]] }), blankRow(16)];
		expect(only(recognize(wide), 'command')[0].command.button).toBeNull();
	});

	test('a web address alone on its row is no command, nor a row that opens a block', () => {
		const url = 'http://localhost:3200/wiki/open?path=/tmp/a.md';
		expect(only(recognize([blankRow(60), code('  ' + url, 60), blankRow(60)]), 'command')).toEqual([]);
		expect(only(recognize([blankRow(60), code('  ⎿  Interrupted', 60), blankRow(60)]), 'command')).toEqual([]);
	});

	test('inline code broken in the middle of a word, at the full width, joins with nothing', () => {
		const lines = [blankRow(12), code('  /tmp/a/b/c', 12), code('  /d.txt', 12), blankRow(12)];
		expect(only(recognize(lines), 'command')[0].command.copy).toBe('/tmp/a/b/c/d.txt');
	});

	// The window of 10/11: prose printed 88 cells wide on a terminal of 112, and a path longer than a row.
	const LONG = 'bash /private/tmp/exemplo-501/-Users-fulano-de-tal-workspace-apps-exemplo/11111111-2222-3333-4444-555555555555/scratchpad/exemplo-rodada-b.sh';
	const prose = (cols: number) => row('  ' + 'palavra '.repeat(11).trimEnd(), cols);

	test('a word longer than a row, broken at the printed width after other words, joins with nothing', () => {
		const cols = 112;
		expect(prose(cols).chars.join('').trimEnd().length).toBeLessThanOrEqual(90);
		const lines = [prose(cols), blankRow(cols), code('  ' + LONG.slice(0, 88), cols), code('  ' + LONG.slice(88), cols), blankRow(cols)];
		expect(only(recognize(lines), 'command')[0].command.copy).toBe(LONG);
	});

	test('the same word inside a callout joins with nothing too', () => {
		const cols = 112;
		const lines = [
			prose(cols),
			blankRow(cols),
			row('  ▎ Para você: Rodar o roteiro.', cols, { bold: [[4, 14]] }),
			row('  ▎', cols),
			code('  ▎ ' + LONG.slice(0, 86), cols, 4),
			code('  ▎ ' + LONG.slice(86), cols, 4),
			blankRow(cols)
		];
		expect(only(recognize(lines), 'callout')[0].commands.map((c) => c.copy)).toEqual([LONG]);
	});

	test('a row short of the printed width, whose next long word did not fit, still joins with a space', () => {
		const cols = 112;
		const first = 'bash /um/caminho/comprido/de/verdade/ate/um/roteiro.sh';
		const second = '--saida=/outro/caminho/comprido/de/verdade/ate/uma/pasta';
		const wide = row('  ' + 'palavra '.repeat(11).trimEnd(), cols);
		const lines = [wide, blankRow(cols), code('  ' + first, cols), code('  ' + second, cols), blankRow(cols)];
		expect(first.length + 1 + second.length).toBeGreaterThan(88);
		expect(only(recognize(lines), 'command')[0].command.copy).toBe(`${first} ${second}`);
	});

	test('a row of short words that ends at the printed width goes on after a space', () => {
		const cols = 112;
		const first = 'echo ' + 'palavra '.repeat(10) + 'fim';
		expect(first.length).toBe(88);
		const lines = [prose(cols), blankRow(cols), code('  ' + first, cols), code('  depois', cols), blankRow(cols)];
		expect(only(recognize(lines), 'command')[0].command.copy).toBe(`${first} depois`);
	});

	test('a command needs a blank row below it, not the end of what was read', () => {
		expect(only(recognize([blankRow(30), code('  make build', 30), code('  make install', 30)]), 'command')).toEqual([]);
	});
});

test('a web address alone inside a callout is no command either', () => {
	const cols = 70;
	const lines = [
		row('  ▎ Para você: Ler a página.', cols, { bold: [[4, 14]] }),
		row('  ▎', cols),
		code('  ▎ http://localhost:3200/wiki/open?path=/tmp/a.md', cols, 4)
	];
	expect(only(recognize(lines), 'callout')[0].commands).toEqual([]);
});

/** A row whose written cells after `from` are inline code and whose spaces keep the terminal's color, as a redraw leaves them. */
function redrawn(text: string, cols: number, from = 2): PieceLine {
	const r = row(text, cols);
	return { ...r, fg: r.chars.map((c, x) => (x >= from && x < text.length && c !== ' ' ? CODE : 0)) };
}

describe('the window of 05/11', () => {
	test('a command whose spaces kept the terminal color, as a redraw leaves them, is still one', () => {
		const lines = [blankRow(40), redrawn('  make -C ~/x install', 40), blankRow(40)];
		expect(only(recognize(lines), 'command').map((p) => p.command.copy)).toEqual(['make -C ~/x install']);
		const callout = [
			row('  ▎ Para você: Reiniciar o hub.', 50, { bold: [[4, 14]] }),
			row('  ▎', 50),
			redrawn('  ▎ make -C ~/x restart', 50, 4)
		];
		expect(only(recognize(callout), 'callout')[0].commands.map((c) => c.copy)).toEqual(['make -C ~/x restart']);
	});

	test('rows a narrower screen broke, with no space left at their ends, join as one command', () => {
		// Printed about 30 cells wide and read 60 wide: the rows around the command say how wide it was.
		const cols = 60;
		const lines = [
			row('  Um texto de antes, que quebrou', cols),
			row('  perto das trinta colunas.', cols),
			blankRow(cols),
			row('  ▎ Para você: Instalar o app', cols, { bold: [[4, 14]] }),
			row('  ▎', cols),
			redrawn('  ▎ make -C', cols, 4),
			redrawn('  ▎ ~/x/um/caminho/comprido', cols, 4),
			redrawn('  ▎ install', cols, 4),
			blankRow(cols)
		];
		expect(only(recognize(lines), 'callout')[0].commands.map((c) => c.copy)).toEqual(['make -C ~/x/um/caminho/comprido install']);
	});

	test('short lines of a block under wide text stay lines', () => {
		const cols = 60;
		const prose = '  Um paragrafo largo que chega quase ao fim da linha toda.';
		const lines = [row(prose, cols), blankRow(cols), redrawn('  make build', cols), redrawn('  make install', cols), blankRow(cols), row(prose, cols)];
		expect(only(recognize(lines), 'command')[0].command.copy).toBe('make build\nmake install');
	});

	test('a notice of Claude Code after its mark, in one color, is no command', () => {
		const cols = 60;
		const gray = (text: string) => row(text, cols, { color: [[2, text.length]] });
		const lines = [blankRow(cols), gray('⏺ Compactado enquanto parado, antes de o cache expirar'), gray('  em settings.json'), blankRow(cols)];
		expect(only(recognize(lines), 'command')).toEqual([]);
	});
});

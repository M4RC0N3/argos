// The real Claude Code, recorded against a stub API (`make record-claude`, the version in
// tests/fixtures/claude/version.txt), read the way the window reads it: the live bytes, and the
// screen the background process gives back when a window attaches again. When a new Claude Code
// prints markdown another way, this is the test that says so (spec 2026-11-04, "Guarda").

import { Unicode11Addon } from '@xterm/addon-unicode11';
import { Terminal } from '@xterm/headless';
import { describe, expect, test } from 'vitest';

import { CONTEXT_ROWS, readLine, recognize, recognizeFrom, type Piece, type PieceLine } from '../src/lib/pieces';
// What Claude Code writes is UTF-8 text, so the recording reads as text.
import live from './fixtures/claude/pieces.live.bin?raw';
import replay from './fixtures/claude/pieces.replay.bin?raw';
import leituraLive from './fixtures/claude/pieces-leitura.live.bin?raw';
import leituraReplay from './fixtures/claude/pieces-leitura.replay.bin?raw';
import listLive from './fixtures/claude/list-callout.live.bin?raw';
import listReplay from './fixtures/claude/list-callout.replay.bin?raw';
import { LIST_QUOTE, LIST_QUOTE_AT_WIDTH, LIST_RECOMMENDATION, words } from './rows';

/** The rows of a terminal of the recording's size after it wrote `bytes`. */
async function linesOf(bytes: string): Promise<PieceLine[]> {
	const term = new Terminal({ cols: 110, rows: 30, scrollback: 10000, allowProposedApi: true });
	term.loadAddon(new Unicode11Addon());
	term.unicode.activeVersion = '11';
	await new Promise<void>((done) => term.write(bytes, done));
	const buffer = term.buffer.active;
	const lines = Array.from({ length: buffer.length }, (_, y) => readLine(buffer.getLine(y), term.cols));
	term.dispose();
	return lines;
}

/** The pieces of a terminal of the recording's size, the window's widths, after it wrote `bytes`. */
async function piecesOf(bytes: string): Promise<Piece[]> {
	const term = new Terminal({ cols: 110, rows: 30, scrollback: 10000, allowProposedApi: true });
	term.loadAddon(new Unicode11Addon());
	term.unicode.activeVersion = '11';
	await new Promise<void>((done) => term.write(bytes, done));
	const buffer = term.buffer.active;
	const lines = Array.from({ length: buffer.length }, (_, y) => readLine(buffer.getLine(y), term.cols));
	term.dispose();
	return recognize(lines);
}

const summary = (pieces: Piece[]) =>
	pieces.map((p) =>
		p.kind === 'callout'
			? [p.kind, p.label, p.tone, p.rows]
			: p.kind === 'stamp'
				? [p.kind, p.items.map((i) => i.stamp), p.rows]
				: p.kind === 'timeline'
					? [p.kind, p.rows, p.items.map((i) => i.when)]
				: p.kind === 'mermaid'
					? [p.kind, p.rows, p.source.split('\n')[0]]
					: p.kind === 'chart'
						? [p.kind, p.rows]
					: p.kind === 'call'
						? [p.kind, p.rows]
						: p.kind === 'command'
							? [p.kind, p.command.copy]
							: p.kind === 'table'
								? [p.kind, p.rows, p.rec]
								: [p.kind, p.values.length]
	);

/** The calls of the stub, then answer.md, in its order: what is a piece and what only looks like one. */
const EXPECTED = [
	['call', 1],
	['call', 2],
	['call', 2],
	['call', 2],
	['call', 2],
	['call', 1],
	['callout', 'Atenção', 'attention', 2],
	['stamp', ['feito', 'aberto', 'bloqueado', 'aberto'], 5],
	['timeline', 4, ['10:37', '10:52', '29/10']],
	['numbers', 3],
	['mermaid', 6, 'flowchart LR'],
	['command', 'make test'],
	['callout', 'Para você', 'yours', 3],
	['callout', 'Para você', 'yours', 4],
	['command', 'git -C ~/workspace/apps/argos log --oneline -5 --decorate --graph --all --since=yesterday --author=ninguem --no-merges'],
	['callout', 'Para você', 'yours', 3],
	['command', 'make build\nmake install'],
	['callout', 'Decisão sua', 'decision', 1],
	['command', '/tmp/exemplo/uma/pasta/muito/funda/com/um/nome/longo/demais/para/caber/numa/linha/so/do/terminal/de/teste.txt'],
	['table', 7, 2],
	['table', 7, null],
	['table', 10, null],
	['chart', 6],
	['chart', 7],
	['callout', 'Decisão sua', 'decision', 2],
	['callout', 'Estado', 'state', 1]
];

// The two themes the sessions use: the base's dark, and the workspace profile's Leitura.
describe.each([
	['live', live],
	['replay', replay],
	['Leitura live', leituraLive],
	['Leitura replay', leituraReplay]
])('the recorded Claude Code, %s', (_, bytes) => {
	test('every piece of the canned answer, in its order', async () => {
		expect(summary(await piecesOf(bytes))).toEqual(EXPECTED);
	});

	test('nothing that only looks like a piece', async () => {
		const texts = (await piecesOf(bytes)).map((p) => p.text).join('\n');
		const not = ['http://', 'Veja', 'saida 1', 'só uma citação', 'no meio', 'Nota', "printf 'ola", 'Rode', 'def soma', 'git push -u', 'ls -la'];
		for (const text of not) expect(texts).not.toContain(text);
	});

	test('the recorded tables read as answer.md wrote them, the code in its own run', async () => {
		const tables = (await piecesOf(bytes)).filter((p) => p.kind === 'table');
		const text = (cell: { text: string }[]) => cell.map((r) => r.text).join('');
		expect(tables.map((t) => [t.head.map(text), ...t.body.map((r) => r.map(text))])).toEqual([
			[
				['', 'OVH', 'Hetzner'],
				['Preço', 'R$ 40 por mês', 'R$ 30 por mês'],
				['Disco', '80 GB em ~/dados', '160 GB']
			],
			[
				['Sessão', 'Estado', 'Pasta'],
				['monca', 'trabalhando', '~/workspace/apps/monca-app'],
				['argos', 'esperando', '~/workspace/apps/argos']
			],
			[
				['Parte', 'O que muda', 'Por quê'],
				[
					'Reconhecimento',
					'a tabela e o gráfico passam a ser lidos nas células do terminal, linha por linha, com a moldura inteira',
					'o Claude Code imprime a moldura com caracteres de caixa e o cabeçalho em negrito'
				],
				['Desenho', 'a tabela da leitura por cima das linhas', 'a mesma letra e as mesmas cores da coluna']
			]
		]);
		expect(tables[0].body[1][1].filter((r) => r.code).map((r) => r.text)).toEqual(['~/dados']);
	});

	test('a window read from any row gives each piece the room the whole read gives it', async () => {
		const lines = await linesOf(bytes);
		const whole = new Map(recognize(lines).map((p) => [`${p.kind}@${p.line}`, JSON.stringify(p.room ?? null)]));
		const wrong: string[] = [];
		for (let from = 1; from < lines.length; from++) {
			const before = Math.min(from, CONTEXT_ROWS);
			for (const p of recognizeFrom(lines.slice(from - before), before)) {
				const key = `${p.kind}@${p.line - before + from}`;
				if (whole.has(key) && whole.get(key) !== JSON.stringify(p.room ?? null)) wrong.push(`${key} from ${from}`);
			}
		}
		expect(wrong.slice(0, 5)).toEqual([]);
	});

	test('the commands inside the callouts, whole as answer.md has them', async () => {
		const callouts = (await piecesOf(bytes)).filter((p) => p.kind === 'callout');
		expect(callouts.map((p) => p.commands.map((c) => c.copy))).toEqual([
			[],
			['make -C ~/workspace/infra/mcp-hub restart'],
			[
				'gh pr merge 7 --repo exemplo/argos --squash --match-head-commit a1ee79fa9d2c58796aa1490b5450cb885fc63cb6 && git -C ~/workspace/apps/argos pull --ff-only'
			],
			['gh pr view 9 --repo exemplo/argos --web'],
			[],
			[],
			[]
		]);
	});

	test('the second line of a call of two is a command of its own, the cut word one word', async () => {
		const calls = (await piecesOf(bytes)).filter((p) => p.kind === 'call');
		expect(calls[2].tokens.filter((t) => t.kind === 'program').map((t) => t.row)).toEqual([0, 1]);
		expect(calls[4].tokens.filter((t) => t.row === 1)[0]).toMatchObject({ start: 6, kind: 'plain' });
		expect(calls[4].tokens.filter((t) => t.kind === 'plain')).toHaveLength(2);
	});
});

test('the recording carries nothing of the machine it was made on', () => {
	for (const bytes of [live, replay, leituraLive, leituraReplay]) {
		expect(bytes).not.toMatch(/\/var\/folders\/|\/Users\//);
		expect(bytes).not.toContain('ANTHROPIC_API_KEY');
	}
});

// Claude Code 2.1.322 (list-callout.version.txt), Leitura theme, answering answer-list-callout.md: a
// callout inside item 1 of a numbered list, another inside item 3 whose first row ends at the
// terminal's last cell, a Decisão sua inside item 5 whose first line fits a row and whose second
// wraps, then the first one outside the list, and a quote outside it with a heading right under it.
// Inside a list, Claude Code gives each line of a quote its bar, and the rows it wraps go on at the
// margin with none.
describe.each([
	['live', listLive],
	['replay', listReplay]
])('the recorded callout inside a list item, %s', (_, bytes) => {
	const callouts = async () => (await piecesOf(bytes)).filter((p): p is Extract<Piece, { kind: 'callout' }> => p.kind === 'callout');
	const textOf = (l: PieceLine) => l.chars.join('').trimEnd();

	test('holds its whole quote, as the same callout outside the list does', async () => {
		expect((await callouts()).map((p) => [p.label, p.rows, p.room, p.paragraphs.map(words)])).toEqual([
			['Atenção', 2, { above: 1, below: 0 }, [LIST_QUOTE]],
			['Atenção', 2, { above: 1, below: 0 }, [LIST_QUOTE_AT_WIDTH]],
			['Decisão sua', 3, { above: 1, below: 0 }, [LIST_RECOMMENDATION]],
			['Atenção', 2, { above: 1, below: 1 }, [LIST_QUOTE]],
			['Atenção', 1, { above: 1, below: 1 }, ['a horta fica sem rega no domingo.']]
		]);
	});

	test('takes nothing around it: not the item, its code, the next items or the text after', async () => {
		const texts = (await piecesOf(bytes)).map((p) => p.text).join('\n');
		for (const text of [
			'Primeiro passo',
			'sem dúvida',
			'bash /tmp/exemplo',
			'Segundo passo',
			'Terceiro passo',
			'Quarto passo',
			'Quinto passo',
			'Sexto passo',
			'A mesma citação',
			'Uma citação fora da lista',
			'Título inventado',
			'Fim da resposta'
		])
			expect(texts).not.toContain(text);
	});

	test("item 5's Decisão sua holds its three rows: the bar on each line, the wrapped rest with none, and item 6 right after", async () => {
		const lines = await linesOf(bytes);
		const decision = (await callouts()).find((c) => c.label === 'Decisão sua')!;
		const [first, second, rest] = lines.slice(decision.line, decision.line + 3).map(textOf);
		expect([first.startsWith('  ▎ Decisão sua:'), second.startsWith('  ▎ Recomendo hoje'), rest]).toEqual([
			true,
			true,
			'  esperar é maior que o de regar agora.'
		]);
		expect([decision.rows, words(decision.title), decision.paragraphs.map(words)]).toEqual([3, 'A rega fica para amanhã?', [LIST_RECOMMENDATION]]);
		expect(textOf(lines[decision.line + decision.rows])).toBe('  6. Sexto passo, logo depois da decisão.');
	});

	test('a heading right under a quote outside a list comes after a blank row, and stays out of the box', async () => {
		const lines = await linesOf(bytes);
		const sunday = (await callouts()).at(-1)!;
		expect([sunday.rows, textOf(lines[sunday.line + 1]), textOf(lines[sunday.line + 2])]).toEqual([1, '', '  Título inventado']);
	});

	test("item 3's quote ends its first row at the last cell, its rest starts with the word at the margin, and item 4 stays out", async () => {
		const lines = await linesOf(bytes);
		const [, atWidth] = await callouts();
		const [head, tail] = lines.slice(atWidth.line, atWidth.line + 2);
		expect(textOf(head)).toHaveLength(110);
		expect(textOf(tail).startsWith('  mesmos dias')).toBe(true);
		expect(textOf(lines[atWidth.line + atWidth.rows])).toBe('  4. Quarto passo, logo depois da citação.');
	});

	test('a window read over any rows finds whole every piece it holds whole, and only those', async () => {
		const lines = await linesOf(bytes);
		const shape = (p: Piece, line: number) => JSON.stringify([p.kind, line, p.rows, p.room ?? null]);
		const whole = recognize(lines);
		const wrong: string[] = [];
		const compared = new Map<string, number>();
		for (let from = 1; from < lines.length; from++) {
			const before = Math.min(from, CONTEXT_ROWS);
			for (let to = from + 1; to <= lines.length; to++) {
				// Held whole: from its first row to the row that ends it, which the window must read too.
				const holds = (line: number, rows: number) => line >= from && line + rows < to;
				const expected = whole.filter((p) => holds(p.line, p.rows)).map((p) => shape(p, p.line));
				const found = recognizeFrom(lines.slice(from - before, to), before)
					.map((p) => ({ p, line: p.line - before + from }))
					.filter(({ p, line }) => holds(line, p.rows))
					.map(({ p, line }) => shape(p, line));
				if (JSON.stringify(found) !== JSON.stringify(expected)) wrong.push(`[${from}, ${to}): ${found.length} found, ${expected.length} expected`);
				for (const key of expected) compared.set(key, (compared.get(key) ?? 0) + 1);
			}
		}
		expect(wrong.slice(0, 5)).toEqual([]);
		// Every callout was held whole by some window, and found there as the whole read finds it.
		for (const c of await callouts()) expect(compared.get(shape(c, c.line)) ?? 0).toBeGreaterThan(0);
	});

	test('carries nothing of the machine it was made on', () => {
		expect(bytes).not.toMatch(/\/var\/folders\/|\/Users\//);
		expect(bytes).not.toContain('ANTHROPIC_API_KEY');
	});
});

test('while Claude Code writes them, the callouts inside the list items only grow, to their whole quote', async () => {
	const term = new Terminal({ cols: 110, rows: 30, scrollback: 10000, allowProposedApi: true });
	term.loadAddon(new Unicode11Addon());
	term.unicode.activeVersion = '11';
	// One frame per synchronized update Claude Code ends.
	const END = '\x1b[?2026l';
	const frames = listLive.split(END).map((f, i, all) => (i < all.length - 1 ? f + END : f));
	const seen: Record<string, number[]> = { 'roteiro.sh': [], 'Terceiro passo': [], 'Quinto passo': [] };
	for (const frame of frames) {
		await new Promise<void>((done) => term.write(frame, done));
		const buffer = term.buffer.active;
		const lines = Array.from({ length: buffer.length }, (_, y) => readLine(buffer.getLine(y), term.cols));
		const found = recognize(lines);
		for (const [above, rows] of Object.entries(seen)) {
			const at = lines.findIndex((l) => l.chars.join('').includes(above));
			const c = at < 0 ? undefined : found.find((p) => p.kind === 'callout' && p.line > at);
			if (c && rows.at(-1) !== c.rows) rows.push(c.rows);
		}
	}
	term.dispose();
	// None is ever seen with fewer rows than before; a frame may bring one whole at once, so it is
	// enough that some are seen growing.
	for (const rows of Object.values(seen)) expect([...rows].sort((a, b) => a - b)).toEqual(rows);
	expect(Object.values(seen).filter((rows) => rows.length > 1).length).toBeGreaterThan(0);
	expect(Object.fromEntries(Object.entries(seen).map(([k, rows]) => [k, rows.at(-1)]))).toEqual({
		'roteiro.sh': 2,
		'Terceiro passo': 2,
		'Quinto passo': 3
	});
});

test('his message, in the bytes a live screen of 13/11 gave back, holds no piece; the inline code of the answer under it does', async () => {
	// The colors and the background of the workspace profile's Leitura theme, as the screen of a
	// session gave them back on 13/11: the `❯` grey, his text #d4cdbe, all of it on #36332f to the
	// last cell; the answer's inline code in the theme's color for it (`permission`, #9ebde0) on the
	// terminal's own background. The words are invented, the shape is his: a capital first
	// paragraph, then paragraphs of lowercase prose.
	const COLS = 110;
	const BACK = '\x1b[38;2;163;155;141;48;2;54;51;47;22;23m';
	const TEXT = '\x1b[38;2;212;205;190m';
	const CODE = '\x1b[38;2;158;189;224m';
	const his = [
		'Vamos lá, um passo de cada vez. Sobre ter poucos itens, use os acessos para baixar tudo da história.',
		'sobre o fluxo começar com a pessoa aplicando à mão e o app registrando, não, a ideia é começarmos o fluxo semiautomático, com botões e aprovações, assim as ações já começam a ser executadas com a aprovação',
		'o modelo mira resultado por real gasto, concordo, melhor',
		'e pode agendar para segunda às 9h no Slack sim. Somente me repassa a mensagem para eu aprovar'
	];
	const rows: string[] = [];
	his.forEach((paragraph, i) => {
		if (i > 0) rows.push('');
		let current = i === 0 ? '❯' : ' ';
		for (const word of paragraph.split(' ')) {
			if (current.length + 1 + word.length > COLS) {
				rows.push(current);
				current = ' ';
			}
			current += ' ' + word;
		}
		rows.push(current);
	});
	// Each row to the last cell on his background: the marks in grey, the text in its color.
	const message = rows
		.map((text) => BACK + text.slice(0, 2) + TEXT + text.slice(2) + ' '.repeat(COLS - [...text].length) + '\x1b[39m\r\n')
		.join('');
	const answer = `\x1b[m\r\n⏺ Pronto.\r\n\r\n  ${CODE}rodar src/app.py\x1b[m\r\n\r\n  ${CODE}pagar a fatura até 15/11\x1b[m\r\n\r\n`;
	const commands = (await piecesOf(message + answer)).filter((p) => p.kind === 'command');
	expect(commands.map((p) => [p.command.copy, p.command.reads])).toEqual([
		['rodar src/app.py', 'command'],
		['pagar a fatura até 15/11', 'text']
	]);
});

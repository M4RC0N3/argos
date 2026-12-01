// The decision that follows its recommendation (the gates plan of 11/11): a Decisão sua may carry a
// third line, "Sem resposta em 2 h: sigo a recomendada. Desfaz: …". The reading plugin and this
// window read that block from one shared example, whose source of truth is the duck-os repository:
// backend/tests/fixtures/terminal/answers/decision-follows.md, at commit
// 644f15256e490e15317d523869f8a7291eba10c0. A change there is copied here byte for byte, together
// with its new digest in DIGEST: a change on one side alone turns a test red on the side that moved.

import { describe, expect, test } from 'vitest';

import { recognize, type PieceLine } from '../src/lib/pieces';
import { blank, CODE } from './rows';

// The window runs no Node, so the project has no Node types (no @types/node): the two modules come
// in by a name TypeScript does not resolve, each with the one signature this file uses.
const builtin = (name: string) => import(/* @vite-ignore */ name);
const { readFileSync }: { readFileSync(path: URL): Uint8Array } = await builtin('node:fs');
const { createHash }: { createHash(algorithm: 'sha256'): { update(data: Uint8Array): { digest(encoding: 'hex'): string } } } =
	await builtin('node:crypto');

const FIXTURE = new URL('./fixtures/duck-os/decision-follows.md', import.meta.url);
/** The sha256 of the example's bytes, the one duck-os pins for it. */
const DIGEST = '0e8d52355270ce778ade3fa8c1cc80e25ffee006130021aa01a14be765e4bb87';
/** The width of the recording's terminal (tests/fixtures/claude). */
const COLS = 110;

/**
 * The rows Claude Code 2.1.318 prints for this markdown, by what the recording shows of answer.md
 * (tests/fixtures/claude): the answer's first row after `⏺ `, any other after two spaces; each line
 * of a quote on a row of its own after `▎ `, the bar dim; `**…**` bold and `` `…` `` in the code's
 * color, without their marks; a blank line a blank row. The file's last newline ends its last line.
 * Every line fits the width, as the example's do: Claude Code would break a wider one.
 */
function printed(markdown: string): PieceLine[] {
	return markdown
		.replace(/\n$/, '')
		.split('\n')
		.map((source, i) => {
			const quoted = source.startsWith('> ');
			const chars = [...(quoted ? '  ▎ ' : i === 0 ? '⏺ ' : '  ')];
			const bold = chars.map(() => false);
			const code = chars.map(() => false);
			const text = quoted ? source.slice(2) : source;
			let inBold = false;
			let inCode = false;
			for (let k = 0; k < text.length; k++) {
				if (!inCode && text.startsWith('**', k)) {
					inBold = !inBold;
					k++;
				} else if (text[k] === '`') inCode = !inCode;
				else {
					chars.push(text[k]);
					bold.push(inBold);
					code.push(inCode);
				}
			}
			if (chars.length > COLS) throw new Error(`a line wider than the terminal: ${source}`);
			while (chars.length < COLS) {
				chars.push(' ');
				bold.push(false);
				code.push(false);
			}
			const dim = chars.map((c, x) => quoted && x === 2 && c === '▎');
			return { chars, bold, dim, fg: code.map((c) => (c ? CODE : 0)), wrapped: false };
		});
}

/** The rows of an answer, then the blank row Claude Code leaves under it, above its prompt (the recording). */
const answer = (markdown: string) => [...printed(markdown), blank()];

/**
 * The same rows after the terminal narrows to `cols`, as xterm reflows them: a row whose text runs
 * past them goes on in rows of `cols` cells, each `wrapped`, every cell with its marks.
 */
function narrowed(lines: readonly PieceLine[], cols: number): PieceLine[] {
	return lines.flatMap((l) => {
		let end = l.chars.length;
		while (end > 0 && l.chars[end - 1] === ' ') end--;
		const out: PieceLine[] = [];
		for (let x = 0; x === 0 || x < end; x += cols) {
			const cells = <T>(of: readonly T[] | undefined, none: T) =>
				Array.from({ length: cols }, (_, k) => (x + k < end ? of?.[x + k] : undefined) ?? none);
			out.push({ chars: cells(l.chars, ' '), bold: cells(l.bold, false), dim: cells(l.dim, false), fg: cells(l.fg, 0), wrapped: x > 0 });
		}
		return out;
	});
}

const textOf = (l: PieceLine | undefined) => (l?.chars ?? []).join('').trimEnd();

/** The example's bytes as they are on disk, never through a text import. */
const bytes = readFileSync(FIXTURE);
const example = new TextDecoder().decode(bytes);
const THIRD = '> Sem resposta em 2 h: sigo a recomendada. Desfaz: `git revert abc1234`';

const plain = (text: string) => ({ text, bold: false, code: false });
const bar = (row: number) => ({ row, start: 2, end: 3 });
const QUESTION = '  ▎ Decisão sua: Trocar o provedor agora ou no fim do mês?';
const RECOMMENDATION = '  ▎ Recomendo no fim do mês, porque o custo é igual.';
const UNDO = { text: 'git revert abc1234', bold: false, code: true };
/** The example with its question and its recommendation on one line. */
const ONE_LINE = example.replace('mês?\n> Recomendo', 'mês? Recomendo');
/** How the example reads with the third line in the recommendation's paragraph. */
const IN_THE_RECOMMENDATION = [plain('Recomendo no fim do mês, porque o custo é igual. Sem resposta em 2 h: sigo a recomendada. Desfaz: '), UNDO];

test('the copy of the shared example is the one duck-os pins', () => {
	expect(createHash('sha256').update(bytes).digest('hex')).toBe(DIGEST);
});

describe('a Decisão sua and the line that follows its recommendation', () => {
	test('the third line is a paragraph of the same callout, after the recommendation, its undo in code', () => {
		expect(recognize(answer(example))).toEqual([
			{
				kind: 'callout',
				line: 2,
				rows: 3,
				text: [QUESTION, RECOMMENDATION, '  ▎ Sem resposta em 2 h: sigo a recomendada. Desfaz: git revert abc1234'].join('\n'),
				room: { above: 1, below: 1 },
				label: 'Decisão sua',
				tone: 'decision',
				// The width is the callouts' own test (tests/pieces.test.ts); here, the follows line.
				width: expect.any(Number),
				cols: expect.any(Number),
				labelSpan: { row: 0, start: 4, end: 16 },
				bars: [bar(0), bar(1), bar(2)],
				commands: [],
				title: [plain('Trocar o provedor agora ou no fim do mês?')],
				paragraphs: [
					[plain('Recomendo no fim do mês, porque o custo é igual.')],
					[plain('Sem resposta em 2 h: sigo a recomendada. Desfaz: '), { text: 'git revert abc1234', bold: false, code: true }]
				],
				state: null
			}
		]);
	});

	test('the line in other words is part of the recommendation, as the reading has it', () => {
		const other = example.replace('Sem resposta em 2 h:', 'Sem resposta em 2 horas:');
		expect(other).not.toBe(example);
		const [c] = recognize(answer(other));
		expect(c.kind === 'callout' && [c.rows, c.title, c.paragraphs, c.commands]).toEqual([
			3,
			[plain('Trocar o provedor agora ou no fim do mês?')],
			[
				[
					plain('Recomendo no fim do mês, porque o custo é igual. Sem resposta em 2 horas: sigo a recomendada. Desfaz: '),
					{ text: 'git revert abc1234', bold: false, code: true }
				]
			],
			[]
		]);
	});

	test('without the third line, the block reads as it always did', () => {
		const lines = example.split('\n');
		const without = lines.filter((l) => l !== THIRD).join('\n');
		expect(lines.length - without.split('\n').length).toBe(1);
		expect(recognize(answer(without))).toEqual([
			{
				kind: 'callout',
				line: 2,
				rows: 2,
				text: [QUESTION, RECOMMENDATION].join('\n'),
				room: { above: 1, below: 1 },
				label: 'Decisão sua',
				tone: 'decision',
				// The width is the callouts' own test (tests/pieces.test.ts); here, the follows line.
				width: expect.any(Number),
				cols: expect.any(Number),
				labelSpan: { row: 0, start: 4, end: 16 },
				bars: [bar(0), bar(1)],
				commands: [],
				title: [plain('Trocar o provedor agora ou no fim do mês?')],
				paragraphs: [[plain('Recomendo no fim do mês, porque o custo é igual.')]],
				state: null
			}
		]);
	});

	test('under a question with its recommendation on one line, the third line follows nothing, as duck-os reads it', () => {
		// duck-os reads the line only as the last of two lines of advice or more, and the question's line
		// is none: here the line stays in the advice (duck-os puts the recommendation in the title).
		expect(ONE_LINE).not.toBe(example);
		const [c] = recognize(answer(ONE_LINE));
		expect(c.kind === 'callout' && [c.rows, c.title, c.paragraphs]).toEqual([
			2,
			[plain('Trocar o provedor agora ou no fim do mês?')],
			[IN_THE_RECOMMENDATION]
		]);
	});

	test('a third line Claude Code broke itself before its undo stays in the recommendation', () => {
		// Claude Code breaks a quote's line too wide for its width on a new row with its own bar, one the
		// terminal never marks as wrapped. Rows cannot tell that row from a line of its own: a sentence
		// that ends a row, and a row under it that opens with "Desfaz:". So the line is not read here,
		// while duck-os, which reads the markdown, reads it whole. Pinned, not fixed.
		const broken = example.replace('recomendada. Desfaz:', 'recomendada.\n> Desfaz:');
		expect(broken).not.toBe(example);
		const [c] = recognize(answer(broken));
		expect(c.kind === 'callout' && [c.rows, c.paragraphs]).toEqual([4, [IN_THE_RECOMMENDATION]]);
	});
});

describe('the third line in the rarer blocks, against duck-os reading the markdown', () => {
	/** What each paragraph says, its runs joined: where the paragraphs break is what is read here. */
	const said = (lines: PieceLine[]) => {
		const [c] = recognize(lines);
		return c.kind === 'callout' ? [c.title, c.paragraphs.map((p) => p.map((r) => r.text).join(''))] : null;
	};
	const TITLE = [plain('Trocar o provedor agora ou no fim do mês?')];
	const LINE = 'Sem resposta em 2 h: sigo a recomendada. Desfaz: git revert abc1234';

	test('a third line Claude Code broke itself after its undo still splits off, as duck-os reads it', () => {
		// An undo wider than the window (a gh line, a script's path): Claude Code goes on in a row of its
		// own with its own bar, never marked as wrapped, the code colored on both rows.
		// Mutation: the line split off only when nothing but an empty row or the end follows it -> here it
		// stays in the recommendation, while duck-os, which reads the markdown, reads it whole.
		const long = example.replace(THIRD, `${THIRD.replace('git revert abc1234`', 'gh pr close 12 -R exemplo/app`')}\n> \`&& git push origin --delete feat/x\``);
		expect(long).not.toBe(example);
		expect(said(answer(long))).toEqual([
			TITLE,
			[
				'Recomendo no fim do mês, porque o custo é igual.',
				'Sem resposta em 2 h: sigo a recomendada. Desfaz: gh pr close 12 -R exemplo/app && git push origin --delete feat/x'
			]
		]);
	});

	test('a line under the third splits off with it: rows cannot tell it from the third line Claude Code broke', () => {
		// duck-os reads the follows line only as the last of the advice, so there the whole block is the
		// recommendation. The rows here are those of the test above, a long undo, the likelier of the two
		// (the line closes the decision by its own spelling): the window reads both the same way. Pinned,
		// not fixed; only where a paragraph breaks differs, never what the request says.
		const more = example.replace(THIRD, `${THIRD}\n> Depois, aviso a central.`);
		expect(more).not.toBe(example);
		expect(said(answer(more))).toEqual([TITLE, ['Recomendo no fim do mês, porque o custo é igual.', `${LINE} Depois, aviso a central.`]]);
	});

	test('a row with the bar alone under the question leaves no advice, so the third line follows nothing', () => {
		// duck-os reads the advice only right under the question, up to its first empty line: here there
		// is none, and the recommendation and the line are the block's body, one paragraph.
		// Mutation: any row of advice in the open paragraph -> the line split off the recommendation.
		const apart = example.replace('mês?\n> Recomendo', 'mês?\n> \n> Recomendo');
		expect(apart).not.toBe(example);
		expect(said(answer(apart))).toEqual([TITLE, [`Recomendo no fim do mês, porque o custo é igual. ${LINE}`]]);
	});

	test('the third line closing the recommendation, with an empty line under it, is still its own paragraph', () => {
		const after = example.replace(THIRD, `${THIRD}\n> \n> Depois, aviso a central.`);
		expect(after).not.toBe(example);
		expect(said(answer(after))).toEqual([
			TITLE,
			['Recomendo no fim do mês, porque o custo é igual.', LINE, 'Depois, aviso a central.']
		]);
	});
});

describe('after a narrowing, rows the terminal broke', () => {
	const read = (lines: PieceLine[]) => {
		const c = recognize(lines).find((p) => p.kind === 'callout');
		return c?.kind === 'callout' ? [c.title, c.paragraphs, c.commands] : null;
	};

	test('the third line the terminal broke before its undo is still a paragraph of its own', () => {
		const rows = narrowed(answer(example), 45);
		// The terminal broke the line at the space before "Desfaz:": its own row carries no undo.
		const at = rows.findIndex((l) => textOf(l) === '  ▎ Sem resposta em 2 h: sigo a recomendada.');
		expect([rows[at + 1]?.wrapped, textOf(rows[at + 1])]).toEqual([true, 'Desfaz: git revert abc1234']);
		expect(read(rows)).toEqual([
			[plain('Trocar o provedor agora ou no fim do mês?')],
			[[plain('Recomendo no fim do mês, porque o custo é igual.')], [plain('Sem resposta em 2 h: sigo a recomendada. Desfaz: '), UNDO]],
			[]
		]);
	});

	test('a question the terminal broke is still one line, and the third line under it follows nothing', () => {
		const rows = narrowed(answer(ONE_LINE), 60);
		const at = rows.findIndex((l) => textOf(l).startsWith('  ▎ Decisão sua:'));
		expect(rows[at + 1]?.wrapped).toBe(true);
		expect(read(rows)).toEqual([[plain('Trocar o provedor agora ou no fim do mês?')], [IN_THE_RECOMMENDATION], []]);
	});
});

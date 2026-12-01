// The reading pieces that are prose (spec 2026-11-04, peças ricas, slice 4), read in full from the
// cells as Claude Code 2.1.318 prints them:
// - an item goes on at its text's column (`    de cento e dez colunas`);
// - the stamps and the timeline come out as one list with no blank row between them, so each item
//   is read by its own form, never by "the list": the seals in a row are one piece up to the first
//   item that has none;
// - a callout's empty line is a row with `▎` alone, and the second line of a Decisão sua keeps its
//   own row, as its third does (`Sem resposta em 2 h: …`, read as a paragraph of its own).

import type { Cell, Command, Piece, PieceLine, Run } from './pieces';
import { paragraphText } from './runs';

const MARGIN = 2;
/** Where the text of an item of a list starts, after `- `. */
export const ITEM = MARGIN + 2;
/** The times and dates of a timeline, as the reading reads them (duck-os `WHEN`). */
const WHEN = /^\d{1,2}[:/]\d{2}$/;
/** The callouts that open with a title, as the reading's convention: the action, or the question. */
const TITLED = new Set(['Para você', 'Decisão sua']);
/**
 * The line a Decisão sua may close with, after its recommendation (the gates plan of 11/11), in its
 * one spelling, as the reading reads it (duck-os `FOLLOWS`): a paragraph of its own.
 */
const FOLLOWS = /^Sem resposta em [1-9]\d? h: sigo a recomendada\. Desfaz: \S/;

const blank = (c: string | undefined) => c === undefined || c === ' ' || c === '';
const at = (l: PieceLine, x: number) => l.chars[x] ?? ' ';
const textOf = (l: PieceLine) => l.chars.join('').trimEnd();

/** The rows an item of a list takes from `y`: its own, then those that go on at its text's column or that the terminal broke from it. */
export function itemRows(lines: readonly PieceLine[], y: number): number {
	let rows = 1;
	while (y + rows < lines.length) {
		const l = lines[y + rows];
		const goesOn = (l.wrapped ?? false) || ([0, 1, 2, 3].every((x) => blank(at(l, x))) && !blank(at(l, ITEM)));
		if (!goesOn) break;
		rows++;
	}
	return rows;
}

/** The text of an item, from `from` on its first row. */
export const itemText = (lines: readonly PieceLine[], y: number, rows: number, from: number): Cell =>
	paragraphText(lines, y, rows, from, ITEM);

/** The time or date that opens an item (`  - **10:37** …`), and where its text starts; null for another item. */
function whenOf(l: PieceLine): { when: string; from: number } | null {
	if (!(blank(at(l, 0)) || at(l, 0) === '⏺') || !blank(at(l, 1))) return null;
	if (!['-', '•'].includes(at(l, MARGIN)) || !blank(at(l, MARGIN + 1)) || !l.bold[ITEM]) return null;
	let end = ITEM;
	while (end < l.chars.length && l.bold[end] && !blank(at(l, end))) end++;
	const when = l.chars.slice(ITEM, end).join('');
	return WHEN.test(when) && blank(at(l, end)) ? { when, from: end + 1 } : null;
}

/** Two items or more in a row, each opening with a time or a date in bold. */
export function timeline(lines: readonly PieceLine[], y: number): Piece | null {
	const items: Extract<Piece, { kind: 'timeline' }>['items'] = [];
	let rows = 0;
	while (y + rows < lines.length) {
		const opens = whenOf(lines[y + rows]);
		if (!opens) break;
		const n = itemRows(lines, y + rows);
		items.push({ when: opens.when, body: itemText(lines, y + rows, n, opens.from), row: rows, rows: n });
		rows += n;
	}
	if (items.length < 2) return null;
	const text = lines
		.slice(y, y + rows)
		.map(textOf)
		.join('\n');
	return { kind: 'timeline', line: y, rows, text, items };
}

/**
 * A cell cut after its first sentence: up to a `.`, `?` or `!` followed by a space or by the end,
 * outside inline code. The whole cell when no sentence ends in it.
 */
function firstSentence(cell: Cell): [Cell, Cell] {
	const flat = cell.map((r) => r.text).join('');
	let offset = 0;
	for (const run of cell) {
		if (!run.code)
			for (const m of run.text.matchAll(/[.?!]/g)) {
				const end = offset + (m.index ?? 0) + 1;
				if (end === flat.length || /\s/.test(flat[end])) return [cut(cell, 0, end), cut(cell, end, flat.length)];
			}
		offset += run.text.length;
	}
	return [cell, []];
}

/** The runs of `cell` between the offsets `[from, to)` of its text, the spaces at the ends dropped. */
function cut(cell: Cell, from: number, to: number): Cell {
	const out: Run[] = [];
	let offset = 0;
	for (const r of cell) {
		const a = Math.max(from, offset);
		const b = Math.min(to, offset + r.text.length);
		if (a < b) out.push({ ...r, text: r.text.slice(a - offset, b - offset) });
		offset += r.text.length;
	}
	if (out.length) out[0] = { ...out[0], text: out[0].text.trimStart() };
	if (out.length) out[out.length - 1] = { ...out[out.length - 1], text: out[out.length - 1].text.trimEnd() };
	return out.filter((r) => r.text);
}

const written = (cell: Cell) => cell.some((r) => r.text.trim());

/**
 * What a callout says besides its label and its commands: its paragraphs (split by its `▎` alone
 * rows, and in a Decisão sua before the follows line), the first sentence as the title of a Para
 * você or a Decisão sua, and the word and fields of an Estado.
 */
export function calloutParts(
	lines: readonly PieceLine[],
	y: number,
	rows: number,
	label: string,
	labelEnd: number,
	commands: readonly Command[]
): { title: Cell | null; paragraphs: Cell[]; state: { word: string; fields: string[] } | null } {
	const inCommand = (r: number) => commands.some((c) => r >= c.row && r < c.row + c.rows);
	const barOnly = (l: PieceLine) => !l.wrapped && textOf(l) === ' '.repeat(MARGIN) + '▎';
	const wrapped = (r: number) => lines[y + r].wrapped ?? false;
	/** Row `r` with the rows the terminal broke from it: the line as Claude Code printed it. */
	const printed = (r: number) => {
		let text = lines[y + r].chars.join('');
		for (let k = r + 1; k < rows && wrapped(k); k++) text += lines[y + k].chars.join('');
		return text.trimEnd();
	};
	// The follows line opens a row of its own, never one the terminal broke.
	const follows = (r: number) => label === 'Decisão sua' && !wrapped(r) && FOLLOWS.test(printed(r).slice(MARGIN + 2));
	// A row of advice: past the label's, which is the question's, never one the terminal broke.
	const advice = (r: number) => r > 0 && !wrapped(r);
	// A row that ends a paragraph: a command's, or the bar alone.
	const apart = (r: number) => inCommand(r) || barOnly(lines[y + r]);
	// duck-os reads the follows line only in the advice, the question's own paragraph, below a line of it
	// (`_piece`): anywhere else it stays where it is. duck-os also wants it the advice's last line, which
	// rows cannot tell: a row of its own under it may be its undo, which Claude Code broke at the
	// window's width, the likelier, so a line under it splits off with it.
	const splits = (r: number, open: readonly number[]) => follows(r) && open[0] === 0 && open.some(advice);
	const groups: number[][] = [];
	let open: number[] = [];
	for (let r = 0; r < rows; r++) {
		if ((apart(r) || splits(r, open)) && open.length) {
			groups.push(open);
			open = [];
		}
		if (!apart(r)) open.push(r);
	}
	if (open.length) groups.push(open);
	// A row with the bar has its text after it; the rest of a quote inside a list item, at the margin.
	const rest = (l: PieceLine) => (at(l, MARGIN) === '▎' ? MARGIN + 2 : MARGIN);
	const read = groups.map((g) => paragraphText(lines, y + g[0], g.length, g[0] === 0 ? labelEnd : rest, rest)).filter(written);
	let title: Cell | null = null;
	let paragraphs = read;
	if (TITLED.has(label) && read.length) {
		const [head, rest] = firstSentence(read[0]);
		title = head;
		paragraphs = [...(written(rest) ? [rest] : []), ...read.slice(1)];
	}
	let state: { word: string; fields: string[] } | null = null;
	if (label === 'Estado') {
		const [word = '', ...fields] = read
			.map((p) => p.map((r) => r.text).join(''))
			.join(' ')
			.split(' · ')
			.map((part) => part.trim());
		state = { word, fields: fields.filter(Boolean) };
	}
	return { title, paragraphs, state };
}

// The box table Claude Code prints for a markdown table (spec 2026-11-04, peças ricas, slice 3),
// read from the cells as version 2.1.318 prints it: the frame from the answer's margin, `┌┬┐` on
// top, `│` between the cells of a content row, `├┼┤` after the head and between the rows of the
// body, `└┴┘` at the end. The head comes centered and plain; only what the answer put in `**…**` is
// bold, which is how the recommended column of a comparison shows. A long cell breaks inside its
// own column, over as many rows as it needs.

import type { Cell, Piece, PieceLine } from './pieces';
import { joinRows, runsOf } from './runs';

const MARGIN = 2;

const at = (l: PieceLine, x: number) => l.chars[x] ?? ' ';
const space = (c: string) => c === ' ' || c === '';
/** The frame is in the terminal's own color: a box inside a block with no language comes in the color of code. */
const plain = (l: PieceLine, x: number) => (l.fg?.[x] ?? 0) === 0;

/** The kind of row the frame has at `l`, its columns at `edges`; null for a row that is no part of it. */
function rowKind(l: PieceLine, edges: readonly number[]): 'content' | 'rule' | 'bottom' | null {
	if (l.wrapped) return null;
	for (let x = 0; x < MARGIN; x++) if (!space(at(l, x))) return null;
	const end = edges[edges.length - 1];
	for (let x = end + 1; x < l.chars.length; x++) if (!space(at(l, x))) return null;
	const kinds = [
		['content', '│', '│', '│', null],
		['rule', '├', '┼', '┤', '─'],
		['bottom', '└', '┴', '┘', '─']
	] as const;
	for (const [kind, left, inner, right, fill] of kinds) {
		if (at(l, edges[0]) !== left || at(l, end) !== right) continue;
		if (!edges.slice(1, -1).every((x) => at(l, x) === inner)) continue;
		if (!edges.every((x) => plain(l, x))) continue;
		if (fill && !Array.from({ length: end - edges[0] - 1 }, (_, i) => edges[0] + 1 + i).every((x) => edges.includes(x) || (at(l, x) === fill && plain(l, x))))
			continue;
		return kind;
	}
	return null;
}

/** The written cells of a cell's text, bold: a head cell all in bold is the recommended column. */
const allBold = (cell: Cell) => cell.some((r) => r.text.trim()) && cell.every((r) => r.bold || !r.text.trim());

/** The box table whose top border is the row `y`, or null. */
export function table(lines: readonly PieceLine[], y: number): Piece | null {
	const top = lines[y];
	if (top.wrapped || at(top, MARGIN) !== '┌' || !plain(top, MARGIN)) return null;
	for (let x = 0; x < MARGIN; x++) if (!space(at(top, x))) return null;
	const edges = [MARGIN];
	for (let x = MARGIN + 1; x < top.chars.length; x++) {
		const c = at(top, x);
		if (!plain(top, x)) return null;
		if (c === '─') continue;
		if (c === '┬' || c === '┐') edges.push(x);
		if (c === '┐') break;
		if (c !== '┬') return null;
	}
	const end = edges[edges.length - 1];
	if (edges.length < 2 || at(top, end) !== '┐') return null;
	for (let x = end + 1; x < top.chars.length; x++) if (!space(at(top, x))) return null;

	// The rows of each line of the table, from the head down, until the bottom border.
	const groups: number[][] = [[]];
	let rows = 1;
	for (;;) {
		const l = lines[y + rows];
		if (!l) return null;
		const kind = rowKind(l, edges);
		if (!kind) return null;
		rows++;
		if (kind === 'content') groups[groups.length - 1].push(y + rows - 1);
		else if (!groups[groups.length - 1].length) return null;
		else if (kind === 'rule') groups.push([]);
		else break;
	}
	const cells = groups.map((g) =>
		edges.slice(0, -1).map((left, c) => joinRows(g.map((r) => runsOf(lines[r], left + 1, edges[c + 1]))))
	);
	const [head, ...body] = cells;
	const bold = head.flatMap((cell, c) => (allBold(cell) ? [c] : []));
	return {
		kind: 'table',
		line: y,
		rows,
		text: lines
			.slice(y, y + rows)
			.map((l) => l.chars.join('').trimEnd())
			.join('\n'),
		head,
		body,
		rec: bold.length === 1 ? bold[0] : null
	};
}

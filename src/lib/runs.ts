// The written text of some rows of an answer, in runs of the same bold and inline code: what a
// drawing shows of a table's cell (slice 3) or of a callout, a seal and a timeline item (slice 4).

import type { Cell, PieceLine, Run } from './pieces';

const space = (c: string) => c === ' ' || c === '';
const at = (l: PieceLine, x: number) => l.chars[x] ?? ' ';

/**
 * The written text of the cells `[from, to)` of a row, in runs of the same bold and code; a space
 * takes the run it is in. The spaces at its ends go, unless `trim` keeps one end: a row the
 * terminal broke keeps the space it broke at.
 */
export function runsOf(l: PieceLine, from: number, to: number, trim = { start: true, end: true }): Run[] {
	let start = from;
	let end = to;
	while (trim.start && start < end && space(at(l, start))) start++;
	while (trim.end && end > start && space(at(l, end - 1))) end--;
	const runs: Run[] = [];
	for (let x = start; x < end; x++) {
		const c = at(l, x);
		if (c === '') continue;
		const last = runs[runs.length - 1];
		if (c === ' ' && last) {
			last.text += c;
			continue;
		}
		const bold = l.bold[x];
		const code = (l.fg?.[x] ?? 0) !== 0;
		if (last && last.bold === bold && last.code === code) last.text += c;
		else runs.push({ text: c, bold, code });
	}
	return runs;
}

/** The runs of `b` after those of `a`, with nothing between: the same marks make one run. */
function glued(a: Run[], b: Run[]): Run[] {
	const out = a.map((r) => ({ ...r }));
	for (const r of b) {
		const last = out[out.length - 1];
		if (last && last.bold === r.bold && last.code === r.code) last.text += r.text;
		else out.push({ ...r });
	}
	return out;
}

/**
 * A run ends where the next one starts, so a space between them belongs to the first: it moves to
 * the plain text around, and the runs join one row to the next with one space.
 */
export function joinRows(rows: Run[][]): Cell {
	const cell: Cell = [];
	const add = (p: Run) => {
		const last = cell[cell.length - 1];
		if (last && last.bold === p.bold && last.code === p.code) last.text += p.text;
		else if (p.text) cell.push({ ...p });
	};
	for (const runs of rows) {
		if (!runs.length) continue;
		if (cell.length) add({ text: ' ', bold: false, code: false });
		for (const r of runs) {
			const trail = r.text.length - r.text.trimEnd().length;
			add({ ...r, text: r.text.trimEnd() });
			if (trail) add({ text: ' '.repeat(trail), bold: false, code: false });
		}
	}
	return cell;
}

/**
 * The text of the rows `[y, y + rows)` as one paragraph: the first from `first`, the others from
 * `rest` (a column, or the column of each row), one space between them. A row the terminal broke
 * (after a narrowing) goes on the one above from its first cell, with nothing between.
 */
export function paragraphText(
	lines: readonly PieceLine[],
	y: number,
	rows: number,
	first: number | ((l: PieceLine) => number),
	rest: number | ((l: PieceLine) => number)
): Cell {
	const parts: Run[][] = [];
	const column = (from: number | ((l: PieceLine) => number), l: PieceLine) => (typeof from === 'number' ? from : from(l));
	for (let r = 0; r < rows; r++) {
		const l = lines[y + r];
		const broken = r + 1 < rows && (lines[y + r + 1].wrapped ?? false);
		const wrapped = r > 0 && (l.wrapped ?? false);
		const runs = runsOf(l, wrapped ? 0 : column(r === 0 ? first : rest, l), l.chars.length, { start: !wrapped, end: !broken });
		if (wrapped && parts.length) parts[parts.length - 1] = glued(parts[parts.length - 1], runs);
		else parts.push(runs);
	}
	return joinRows(parts);
}

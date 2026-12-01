// The reading's pieces, found in the terminal itself (spec 2026-11-04, his call: path A, the text in
// place). Claude Code prints each piece in rows of its own, and the window paints them where they
// are: it reads the rows cell by cell (the character and whether it is bold) and says which rows are
// a callout, a stamp or a number strip, and in which cells. Pure: rows in, pieces out. What it reads
// comes from how Claude Code 2.1.318 prints markdown (the probe of 04/11, the fixture in
// tests/fixtures/claude): an answer's text starts at column 2, after two spaces or the answer's `⏺`.

import { linkAt } from './links';
import { loneTokens, openTarget, opensAs, readsAs, shellTokens, takeText, type OpensAs, type Reads, type ShellKind } from './shell';
import { calloutParts, itemRows, itemText, timeline } from './prose';
import { table } from './tables';
import type { Activity } from './types';

/** Off, the terminal draws nothing over what Claude Code printed. */
export const TERMINAL_PIECES = true;

/**
 * One row of the terminal, cell by cell: the character of each cell ('' for the right half of a
 * wide one), whether it is bold, whether it is dim (missing reads as not dim), and its color.
 */
export interface PieceLine {
	chars: string[];
	bold: boolean[];
	dim?: boolean[];
	/** The color of each cell: 0 for the terminal's own, else its mode (as xterm shifts it) and color. Missing reads as 0. */
	fg?: number[];
	/**
	 * The background of each cell, as `fg` says a color, on a row that has one; missing reads as 0.
	 * Claude Code prints his message on a background of its own, and the answer on the terminal's.
	 */
	bg?: number[];
	/** The row goes on the one above: the terminal broke a row too wide for it (missing reads as not). */
	wrapped?: boolean;
	/** Whether each cell is italic, on a row that has an italic cell; missing reads as not. */
	italic?: boolean[];
}

/** What a piece reads of one cell of an xterm buffer. */
export interface CellLike {
	getChars(): string;
	getWidth(): number;
	isBold(): number;
	isDim(): number;
	isItalic?(): number;
	getFgColorMode?(): number;
	getFgColor?(): number;
	getBgColorMode?(): number;
	getBgColor?(): number;
}

/** What a piece reads of one row of an xterm buffer. */
export interface LineLike {
	readonly length: number;
	readonly isWrapped?: boolean;
	getCell(x: number): CellLike | undefined;
}

/** A row of `cols` cells; a cell Claude Code never wrote is a space. */
export function readLine(line: LineLike | undefined, cols: number): PieceLine {
	const chars: string[] = [];
	const bold: boolean[] = [];
	const dim: boolean[] = [];
	const fg: number[] = [];
	const bg: number[] = [];
	const italic: boolean[] = [];
	for (let x = 0; x < cols; x++) {
		const cell = x < (line?.length ?? 0) ? line?.getCell(x) : undefined;
		if (!cell) {
			chars.push(' ');
			bold.push(false);
			dim.push(false);
			fg.push(0);
			bg.push(0);
			italic.push(false);
			continue;
		}
		const half = cell.getWidth() === 0;
		chars.push(half ? '' : cell.getChars() || ' ');
		bold.push(!half && cell.isBold() !== 0);
		dim.push(!half && cell.isDim() !== 0);
		italic.push(!half && (cell.isItalic?.() ?? 0) !== 0);
		const mode = cell.getFgColorMode?.() ?? 0;
		// The right half of a wide character is the color of its left.
		fg.push(half && x > 0 ? fg[x - 1] : mode === 0 ? 0 : mode | (cell.getFgColor?.() ?? 0));
		const back = cell.getBgColorMode?.() ?? 0;
		bg.push(half && x > 0 ? bg[x - 1] : back === 0 ? 0 : back | (cell.getBgColor?.() ?? 0));
	}
	return {
		chars,
		bold,
		dim,
		fg,
		...(bg.some((b) => b !== 0) ? { bg } : {}),
		...(italic.includes(true) ? { italic } : {}),
		wrapped: line?.isWrapped ?? false
	};
}

/** Whose a callout is: a warning, a decision that is his, an action that is his, any other label, Estado. */
export type Tone = 'attention' | 'decision' | 'yours' | 'note' | 'state';
export type Stamp = 'feito' | 'aberto' | 'bloqueado';

/** Cells of a piece: `row` from the piece's first row, `end` past the last cell. */
export interface Span {
	row: number;
	start: number;
	end: number;
}

interface Rows {
	/** Its first row, as an index of the rows read. */
	line: number;
	rows: number;
	/** Its rows, without the spaces at their ends, one per line. */
	text: string;
	/** The blank rows right above and below it that its drawing takes too (a callout, a strip). */
	room?: { above: 0 | 1; below: 0 | 1 };
}

/** A word of a command, in the cells of one row. */
export interface Token extends Span {
	kind: ShellKind;
}

/**
 * Inline code alone on its rows (a callout's, or its own paragraph's): rows from the piece's first
 * one, what it reads as (a command, a file's path or a text to copy), its words by that reading,
 * the box behind it, what the copy button writes, and where the button goes (null where no row
 * leaves it room).
 */
export interface Command {
	row: number;
	rows: number;
	reads: Reads;
	tokens: Token[];
	box: Span[];
	copy: string;
	button: { row: number; x: number } | null;
	/** The path of a file, without its line; null for a command or a text. */
	file: string | null;
	/** The one target of an `open` command and what a click on it will do; null for anything else. */
	open: { target: string; as: OpensAs } | null;
	/**
	 * What the column terminal's button places at the row shell's prompt (`takeText` of `copy`),
	 * whatever room the rows have; null for a file, a text, a slash command, an `open` of one target
	 * and anything else `takeText` refuses. A command alone on its rows draws the terminal's word only
	 * where `second` is not null; a callout draws it for each of its commands with a take. A take puts
	 * the copy button on `second`'s row, whether or not the window shows the terminal's word.
	 */
	take: string | null;
	/**
	 * Where the second button goes (a file's Finder, an open's abrir, a command's terminal): before
	 * the copy button, on a row with room for both. One at most: `take` is null for a file and an open.
	 * The copy button goes with it, as with Finder and abrir: for a takeable command, on the last row
	 * with room for both, even above a row with room for the copy button alone, and this holds whether
	 * or not the window shows the terminal's word. A callout's drawing places neither.
	 */
	second: { row: number; x: number } | null;
}

export type Piece =
	| (Rows & {
			kind: 'callout';
			label: string;
			tone: Tone;
			/** The columns Claude Code printed the answer at, read in its rows and the ones around them. */
			width: number;
			/** The terminal's columns when it was read. */
			cols: number;
			labelSpan: Span;
			bars: Span[];
			commands: Command[];
			/** The first sentence of a Para você or a Decisão sua. */
			title: Cell | null;
			/** Its paragraphs besides the title and the commands. */
			paragraphs: Cell[];
			/** The word and the fields of an Estado. */
			state: { word: string; fields: string[] } | null;
	  })
	/** Seals on consecutive rows, one drawing; each item's rows from the piece's first one. */
	| (Rows & { kind: 'stamp'; items: { stamp: Stamp; body: Cell; row: number; rows: number }[] })
	| (Rows & { kind: 'timeline'; items: { when: string; body: Cell; row: number; rows: number }[] })
	| (Rows & { kind: 'numbers'; values: Span[]; dots: Span[]; parts: { value: string; label: string }[] })
	| (Rows & { kind: 'mermaid'; source: string })
	| (Rows & { kind: 'chart'; source: string })
	| (Rows & { kind: 'call'; tokens: Token[]; box: Span[] })
	| (Rows & { kind: 'command'; command: Command })
	| (Rows & { kind: 'table'; head: Cell[]; body: Cell[][]; rec: number | null });

/** Text of a table's cell with one look: bold, or inline code (a color not the terminal's own). */
export interface Run {
	text: string;
	bold: boolean;
	code: boolean;
}

/** A table's cell: its runs, its rows joined by one space. */
export type Cell = Run[];

/** The columns the copy button takes at the end of a command's row. */
export const COPY_CELLS = 8;
/** The columns the second button takes (a file's Finder, an open's abrir, a command's terminal), before the copy button. */
export const ACT_CELLS = 8;

/** Where an answer's text starts. */
const MARGIN = 2;
const STAMPS: readonly Stamp[] = ['feito', 'aberto', 'bloqueado'];
const MAX_LABEL_WORDS = 4;
const STRIP_PARTS = [2, 4] as const;
/** The language Claude Code prints, dim, on the row above a mermaid block's code. */
/** The language word Claude Code prints over a fenced block, and the piece each one makes. */
const BLOCKS = { mermaid: 'mermaid', grafico: 'chart' } as const;
/** Where the rows of a `⏺ Bash(…)` call after its first one start. */
const CALL_INDENT = 6;
/** What opens a row of Claude Code's own (a tool's output, a quote, an answer), never a command. */
const NOT_COMMAND = new Set(['▎', '⏺', '⎿', '•']);
/** How many rows each way `printWidth` looks at, at most. */
const PRINT_ROWS = 40;
/** A web address, which Claude Code paints like inline code. */
const WEB = /^[a-z][a-z0-9+.-]*:\/\//i;
/** What opens a block that is not a paragraph. */
const OPENS = new Set(['▎', '-', '•', '⏺', '⎿']);

const blank = (c: string | undefined) => c === undefined || c === ' ' || c === '';
const at = (l: PieceLine, x: number) => l.chars[x] ?? ' ';
const textOf = (l: PieceLine) => l.chars.join('').trimEnd();
/** The cell past the last one written: a character two cells wide counts two, as on the screen. */
function cellEnd(l: PieceLine): number {
	let x = l.chars.length;
	while (x > 0 && blank(l.chars[x - 1])) x--;
	// A wide character's '' right half is blank to `blank`: take it back with its left half.
	return x < l.chars.length && l.chars[x] === '' && x > 0 ? x + 1 : x;
}

/**
 * A row of his message: a written cell on a background. Claude Code prints his message, as he typed
 * it, on a background of its own, and the answer on the terminal's; no piece of the answer opens
 * there, whatever his words look like (13/11: his prose came out as inline code, a seal of his as a
 * stamp).
 */
const his = (l: PieceLine) => l.bg?.some((b, x) => b !== 0 && !blank(l.chars[x])) ?? false;

/** The answer's margin: two spaces, or the answer's mark and a space. */
const inMargin = (l: PieceLine) => (blank(at(l, 0)) || at(l, 0) === '⏺') && blank(at(l, 1));
/** A row that goes on a block: two spaces, never the answer's mark. */
const goesOn = (l: PieceLine) => blank(at(l, 0)) && blank(at(l, 1));

/**
 * The bold run that opens at `x`: over bold cells and the spaces between them (cells Claude Code
 * never wrote), to the last bold cell before the first plain one, or to a bold `:`. Null when `x`
 * is not bold.
 */
function boldRun(l: PieceLine, x: number, to = l.chars.length): { start: number; end: number } | null {
	if (!l.bold[x]) return null;
	let last = x;
	for (let i = x; i < to; i++) {
		if (l.bold[i]) {
			last = i;
			if (at(l, i) === ':') break;
		} else if (!blank(at(l, i))) break;
	}
	return { start: x, end: last + 1 };
}

const rowsOf = (lines: readonly PieceLine[], line: number, rows: number): Rows => ({
	line,
	rows,
	text: lines
		.slice(line, line + rows)
		.map(textOf)
		.join('\n')
});

function callout(lines: readonly PieceLine[], y: number): Piece | null {
	const first = lines[y];
	if (!inMargin(first) || at(first, MARGIN) !== '▎' || !blank(at(first, MARGIN + 1))) return null;
	const run = boldRun(first, MARGIN + 2);
	if (!run) return null;
	const words = first.chars.slice(run.start, run.end).join('').trim();
	let label: string;
	let end = run.end;
	if (words.endsWith(':')) label = words.slice(0, -1).trim();
	else if (at(first, run.end) === ':') {
		label = words;
		end = run.end + 1;
	} else return null;
	const count = label.split(/\s+/).filter(Boolean).length;
	if (count < 1 || count > MAX_LABEL_WORDS) return null;
	let rows = 1;
	// Inside a list item Claude Code 2.1.322 gives each line of a quote its bar, and the rows it wraps
	// go on at the margin with none, italic as the quote's text (the recording of 11/11), the word one
	// cell further when a break leaves its space at the start. Such a row goes on after any row of the
	// callout: Claude Code prints nothing else italic at the margin right under a quote.
	const rest = (l: PieceLine) => {
		const x = blank(at(l, MARGIN)) ? MARGIN + 1 : MARGIN;
		return goesOn(l) && !blank(at(l, x)) && (l.italic?.[x] ?? false);
	};
	// A row the terminal broke (after a narrowing) goes on the callout, with no bar of its own.
	const goesOnCallout = (l: PieceLine) => (l.wrapped ?? false) || (goesOn(l) && at(l, MARGIN) === '▎') || rest(l);
	while (y + rows < lines.length && goesOnCallout(lines[y + rows])) rows++;
	const commands = calloutCommands(lines, y, rows);
	let own = 0;
	for (let r = 0; r < rows; r++) own = Math.max(own, cellEnd(lines[y + r]));
	return {
		kind: 'callout',
		...rowsOf(lines, y, rows),
		label,
		tone: toneOf(label),
		width: Math.max(widestAround(lines, y, rows), own),
		cols: lines[y].chars.length,
		labelSpan: { row: 0, start: run.start, end },
		bars: Array.from({ length: rows }, (_, row) => row).flatMap((row) =>
			at(lines[y + row], MARGIN) === '▎' ? [{ row, start: MARGIN, end: MARGIN + 1 }] : []
		),
		commands,
		...calloutParts(lines, y, rows, label, end, commands)
	};
}

function toneOf(label: string): Tone {
	if (/^aten/i.test(label)) return 'attention';
	if (label === 'Estado') return 'state';
	if (label === 'Decisão sua') return 'decision';
	if (label === 'Para você') return 'yours';
	return 'note';
}

/** The seal that opens an item (`  - [feito] …`), and where its text starts; null for another row. */
function sealOf(l: PieceLine): { stamp: Stamp; from: number } | null {
	if (!inMargin(l) || !['-', '•'].includes(at(l, MARGIN)) || !blank(at(l, MARGIN + 1)) || at(l, MARGIN + 2) !== '[') return null;
	const open = MARGIN + 2;
	for (const word of STAMPS) {
		const close = open + 1 + word.length;
		if (l.chars.slice(open + 1, close).join('') === word && at(l, close) === ']' && blank(at(l, close + 1)))
			return { stamp: word, from: close + 2 };
	}
	return null;
}

/**
 * The items with a seal on consecutive rows, each with the rows that go on it: one piece, so a drag
 * crosses them and a copy takes them all (05/11). A blank row, another item or another piece ends it.
 */
function stamp(lines: readonly PieceLine[], y: number): Piece | null {
	const items: Extract<Piece, { kind: 'stamp' }>['items'] = [];
	let rows = 0;
	while (y + rows < lines.length) {
		const opens = sealOf(lines[y + rows]);
		if (!opens) break;
		const n = itemRows(lines, y + rows);
		items.push({ stamp: opens.stamp, body: itemText(lines, y + rows, n, opens.from), row: rows, rows: n });
		rows += n;
	}
	return items.length ? { kind: 'stamp', ...rowsOf(lines, y, rows), items } : null;
}

/** How many rows the paragraph that opens at `y` has; 0 when no paragraph opens there. */
function paragraph(lines: readonly PieceLine[], y: number): number {
	const opens = (l: PieceLine) => !blank(at(l, MARGIN)) && !OPENS.has(at(l, MARGIN));
	if (!inMargin(lines[y]) || !opens(lines[y])) return 0;
	let rows = 1;
	// A row the terminal broke (after a narrowing) goes on the paragraph.
	const goesOnParagraph = (l: PieceLine) => (l.wrapped ?? false) || (goesOn(l) && opens(l));
	while (y + rows < lines.length && goesOnParagraph(lines[y + rows])) rows++;
	return rows;
}

/** A paragraph of 2 to 4 parts split by ` · `, each opening with a bold value and some words after it. */
function numbers(lines: readonly PieceLine[], y: number, rows: number): Piece | null {
	type Cell = { row: number; x: number };
	const parts: Cell[][] = [[]];
	const dots: Span[] = [];
	for (let row = 0; row < rows; row++) {
		const l = lines[y + row];
		for (let x = row && l.wrapped ? 0 : MARGIN; x < l.chars.length; x++) {
			if (at(l, x) === '·' && blank(at(l, x - 1)) && blank(at(l, x + 1))) {
				dots.push({ row, start: x, end: x + 1 });
				parts.push([]);
			} else if (!blank(at(l, x))) parts[parts.length - 1].push({ row, x });
		}
	}
	if (parts.length < STRIP_PARTS[0] || parts.length > STRIP_PARTS[1]) return null;
	const values: Span[] = [];
	for (const part of parts) {
		const head = part[0];
		if (!head) return null;
		const l = lines[y + head.row];
		const run = boldRun(l, head.x);
		if (!run) return null;
		const rest = part.some((c) => c.row !== head.row || c.x >= run.end);
		if (!rest) return null;
		values.push({ row: head.row, start: run.start, end: run.end });
	}
	// What each part says: its value as written, and the words after it.
	const said = lines
		.slice(y, y + rows)
		.map((l, row) => (row && l.wrapped ? '' : ' ') + l.chars.slice(row && l.wrapped ? 0 : MARGIN).join('').trimEnd())
		.join('')
		.split(' · ');
	const told = values.map((v, i) => {
		const value = lines[y + v.row].chars.slice(v.start, v.end).join('').trim();
		return { value, label: (said[i] ?? '').trim().slice(value.length).trim() };
	});
	return { kind: 'numbers', ...rowsOf(lines, y, rows), values, dots, parts: told };
}

/**
 * A mermaid or grafico block, as Claude Code 2.1.318 prints it: the word of its language, dim, at the margin; then
 * the code, after the margin, up to the first blank row (the code has no color of its own, so a
 * blank row is its only end); then that blank row, which the drawing also takes.
 */
function diagram(lines: readonly PieceLine[], y: number): Piece | null {
	const head = lines[y];
	const word = textOf(head).slice(MARGIN);
	if (textOf(head) !== ' '.repeat(MARGIN) + word || !Object.hasOwn(BLOCKS, word)) return null;
	for (let x = MARGIN; x < MARGIN + word.length; x++) if (!head.dim?.[x]) return null;
	let rows = 1;
	const goesOnCode = (l: PieceLine) => textOf(l) !== '' && (goesOn(l) || (l.wrapped ?? false));
	while (y + rows < lines.length && goesOnCode(lines[y + rows])) rows++;
	if (rows === 1) return null;
	// A row the terminal broke when it narrowed goes back on the one above, whole and as it is.
	const code: string[] = [];
	for (const l of lines.slice(y + 1, y + rows)) {
		if (l.wrapped && code.length) code[code.length - 1] += l.chars.join('');
		else code.push(l.chars.slice(MARGIN).join(''));
	}
	const source = code.map((row) => row.trimEnd()).join('\n');
	if (y + rows < lines.length && textOf(lines[y + rows]) === '') rows++;
	return { kind: BLOCKS[word as keyof typeof BLOCKS], ...rowsOf(lines, y, rows), source };
}

/**
 * The inline code that opens at `from` and runs over the rest of the row: every written cell in its
 * color, never bold or dim, on the terminal's own background. A space shows no color, so its own is
 * not asked: a redraw of Claude Code, or the screen the background process gives back, leaves a
 * space between words the terminal's (05/11). `spaced` says a space of its color follows its last
 * letter. His message is no code (13/11): Claude Code prints it in a color too, the paragraphs after
 * the first at the answer's column, but on a background of its own, and inline code never has one.
 */
function codeRow(l: PieceLine, from: number): { color: number; end: number; spaced: boolean } | null {
	const color = l.fg?.[from] ?? 0;
	if (!color || blank(at(l, from))) return null;
	let end = from;
	for (let x = from; x < l.chars.length; x++) {
		if (at(l, x) === ' ') continue;
		if ((l.fg?.[x] ?? 0) !== color || l.bold[x] || l.dim?.[x] || (l.bg?.[x] ?? 0) !== 0) return null;
		end = x + 1;
	}
	return { color, end, spaced: at(l, end) === ' ' && (l.fg?.[end] ?? 0) === color };
}

/**
 * How wide the rows around `[y, y + rows)` were printed, at least: the widest row of the block
 * they are in and of the next one each way, never past a second blank row; `cols` with none.
 * A history printed narrower than the terminal is now keeps its own width (05/11).
 */
function printWidth(lines: readonly PieceLine[], y: number, rows: number, cols: number): number {
	return widestAround(lines, y, rows) || cols;
}

/** The widest row of the block around `[y, y + rows)` and of the next one each way; 0 with none. */
function widestAround(lines: readonly PieceLine[], y: number, rows: number): number {
	let widest = 0;
	for (const [start, step] of [
		[y - 1, -1],
		[y + rows, 1]
	] as const) {
		let blanks = 0;
		for (let i = start; i >= 0 && i < lines.length && Math.abs(i - start) < PRINT_ROWS; i += step) {
			if (textOf(lines[i]) === '') {
				if (++blanks === 2) break;
				continue;
			}
			widest = Math.max(widest, cellEnd(lines[i]));
		}
	}
	return widest;
}

/** A command's text over cells: the text, and the cell of each of its characters (null for a joint). */
interface Cells {
	text: string;
	at: ({ row: number; x: number; wide: boolean } | null)[];
}

/** The text of the cells `[start, end)` of each part, joined by the joint before each part. */
function cellsOf(lines: readonly PieceLine[], y: number, parts: { row: number; start: number; end: number; joint: string }[]): Cells {
	const out: Cells = { text: '', at: [] };
	for (const part of parts) {
		for (const c of part.joint) {
			out.text += c;
			out.at.push(null);
		}
		const l = lines[y + part.row];
		for (let x = part.start; x < part.end; x++) {
			const c = at(l, x);
			if (c === '') continue;
			out.text += c;
			// A character of two code units (an emoji) is two places of the text on one cell.
			for (let unit = 0; unit < c.length; unit++) out.at.push({ row: part.row, x, wide: l.chars[x + 1] === '' });
		}
	}
	return out;
}

/** The words of a text over cells (a command's, unless given), cut where its rows break, with the rows counted from `row0`. */
function tokensOf(cells: Cells, row0 = 0, words = shellTokens(cells.text)): Token[] {
	const out: Token[] = [];
	for (const t of words) {
		let cur: Token | null = null;
		for (let i = t.start; i < t.end; i++) {
			const c = cells.at[i];
			if (!c) continue;
			const end = c.x + (c.wide ? 2 : 1);
			if (cur && cur.row === c.row + row0) cur.end = end;
			else {
				cur = { row: c.row + row0, start: c.x, end, kind: t.kind };
				out.push(cur);
			}
		}
	}
	return out;
}

/** How long the word at `x` is, to the first blank cell. */
function wordAt(l: PieceLine, x: number): number {
	let n = 0;
	while (x + n < l.chars.length && !blank(at(l, x + n))) n++;
	return n;
}

/**
 * The command of a `⏺ Bash(…)` call, as Claude Code 2.1.318 prints it: "Bash" bold after the mark,
 * the command from the column after `(`, its next rows from column 6, and `)` closing the last one
 * (after `…` when Claude Code cut it at two rows).
 */
function call(lines: readonly PieceLine[], y: number): Piece | null {
	const head = lines[y];
	if (at(head, 0) !== '⏺' || !blank(at(head, 1)) || head.chars.slice(2, 6).join('') !== 'Bash' || at(head, 6) !== '(') return null;
	for (let x = 2; x < 6; x++) if (!head.bold[x]) return null;
	const goesOnCall = (l: PieceLine) => l.chars.slice(0, CALL_INDENT).every(blank) && !blank(at(l, CALL_INDENT));
	let rows = 1;
	while (y + rows < lines.length && goesOnCall(lines[y + rows])) rows++;
	const last = textOf(lines[y + rows - 1]);
	if (!last.endsWith(')')) return null;
	const cols = head.chars.length;
	const parts = Array.from({ length: rows }, (_, row) => {
		const l = lines[y + row];
		const start = row === 0 ? CALL_INDENT + 1 : CALL_INDENT;
		let end = cellEnd(l);
		if (row === rows - 1) {
			end -= 1;
			if (at(l, end - 1) === '…') end -= 1;
		}
		let joint = '';
		if (row > 0) {
			// A full row broke a word; a row whose next word would not fit wrapped it; else a new line.
			const above = cellEnd(lines[y + row - 1]);
			joint = above >= cols ? '' : above + 1 + wordAt(l, start) > cols ? ' ' : '\n';
		}
		return { row, start, end, joint };
	});
	return {
		kind: 'call',
		...rowsOf(lines, y, rows),
		tokens: tokensOf(cellsOf(lines, y, parts)),
		box: Array.from({ length: rows }, (_, row) => ({ row, start: 1, end: cols }))
	};
}

/**
 * The command over the rows `[y, y + rows)` whose inline code starts at `from`, its rows counted
 * from `row0`. A row that ends on a space of the code's color was broken by the width, and goes on
 * the next one; one that ends without it is a line of its own.
 */
function command(lines: readonly PieceLine[], y: number, rows: number, from: number, row0: number): Command {
	const cols = lines[y].chars.length;
	/** Where a row's code starts: a row the terminal broke goes on from its first cell. */
	const startOf = (row: number) => (row > 0 && lines[y + row].wrapped ? 0 : from);
	const codes = Array.from({ length: rows }, (_, row) => codeRow(lines[y + row], startOf(row))!);
	const width = Math.max(printWidth(lines, y, rows, cols), ...codes.map((c) => c.end));
	// How a row goes on the one above: as Claude Code broke it by the width, or on a new line.
	const joint = (row: number) => {
		if (startOf(row) === 0) return '';
		const above = codes[row - 1];
		// A space of its color, or a row of code to the full width: broken by the width.
		if (above.spaced) return ' ';
		if (above.end >= cols) return '';
		const next = wordAt(lines[y + row], from);
		// A row to the width it was printed at, whose last word and the next row's first are longer
		// together than a row: one word, broken in the middle, since a word that fits a row is never cut.
		const last = above.end - Math.max(from, lines[y + row - 1].chars.lastIndexOf(' ', above.end - 1) + 1);
		if (above.end >= width && last + next > width - from) return '';
		// The next word did not fit after it: broken by the width, at the space it took.
		return above.end + 1 + next > width ? ' ' : '\n';
	};
	// A row the terminal broke is full to its last cell, a space at the break included.
	const endOf = (row: number) => (row + 1 < rows && startOf(row + 1) === 0 ? cols : codes[row].end);
	const parts = codes.map((_, row) => ({ row, start: startOf(row), end: endOf(row), joint: row > 0 ? joint(row) : '' }));
	const cells = cellsOf(lines, y, parts);
	const reads = readsAs(cells.text);
	const link = reads === 'file' ? linkAt(cells.text.trim(), 0) : null;
	const file = link?.kind === 'path' ? link.path : null;
	/** The last row whose text leaves `cells` columns free at its end. */
	const rowWith = (free: number) => {
		for (let row = rows - 1; row >= 0; row--) if (cellEnd(lines[y + row]) + 1 + free <= cols) return row;
		return null;
	};
	const target = reads === 'command' ? openTarget(cells.text) : null;
	const open = target === null ? null : { target, as: opensAs(target) };
	const copy = cells.text.trimEnd();
	const take = takeText(copy);
	// The two buttons go on one row; with room for one only, the copy button goes alone.
	const both = file === null && open === null && take === null ? null : rowWith(COPY_CELLS + ACT_CELLS);
	const at = both ?? rowWith(COPY_CELLS);
	const button: Command['button'] = at === null ? null : { row: row0 + at, x: cols - COPY_CELLS };
	const second: Command['second'] = both === null ? null : { row: row0 + both, x: cols - COPY_CELLS - ACT_CELLS };
	return {
		row: row0,
		rows,
		reads,
		tokens: tokensOf(cells, row0, loneTokens(cells.text, reads)),
		box: Array.from({ length: rows }, (_, row) => ({ row: row0 + row, start: Math.max(0, startOf(row) - 1), end: cols })),
		copy,
		button,
		file,
		open,
		take,
		second
	};
}

/** How many rows from `y` go on one command of inline code at `from`, in one color; 0 when none opens there. */
function codeRun(lines: readonly PieceLine[], y: number, from: number, to: number, fits: (l: PieceLine) => boolean): number {
	const first = fits(lines[y]) ? codeRow(lines[y], from) : null;
	if (!first) return 0;
	let rows = 1;
	// A row the terminal broke (after a narrowing) goes on the code from its first cell.
	const goesOnCode = (l: PieceLine) => (l.wrapped ? codeRow(l, 0) : fits(l) ? codeRow(l, from) : null)?.color === first.color;
	while (y + rows < to && goesOnCode(lines[y + rows])) rows++;
	return rows;
}

/**
 * A command that is its own paragraph: inline code alone, with a blank row above and a blank row
 * below. Never on the answer's mark: Claude Code writes its notices there in one color (05/11).
 */
function ownCommand(lines: readonly PieceLine[], y: number): Piece | null {
	if (y === 0 || textOf(lines[y - 1]) !== '' || !goesOn(lines[y]) || NOT_COMMAND.has(at(lines[y], MARGIN))) return null;
	const rows = codeRun(lines, y, MARGIN, lines.length, (l) => l === lines[y] || goesOn(l));
	// The end of the rows read is no end of a block: the block may go on past it.
	if (!rows || y + rows >= lines.length || textOf(lines[y + rows]) !== '') return null;
	const found = command(lines, y, rows, MARGIN, 0);
	// Claude Code paints a web address alone in its paragraph as it paints inline code.
	if (WEB.test(found.copy)) return null;
	return { kind: 'command', ...rowsOf(lines, y, rows), command: found };
}

/** The commands in a callout's rows: inline code alone after the bar, between bar-only rows or the callout's ends. */
function calloutCommands(lines: readonly PieceLine[], y: number, rows: number): Command[] {
	const from = MARGIN + 2;
	const barOnly = (row: number) => row < 0 || row >= rows || textOf(lines[y + row]) === ' '.repeat(MARGIN) + '▎';
	const found: Command[] = [];
	for (let row = 1; row < rows; row++) {
		if (!barOnly(row - 1)) continue;
		const n = codeRun(lines, y + row, from, y + rows, (l) => at(l, MARGIN) === '▎' && blank(at(l, MARGIN + 1)));
		if (!n || !barOnly(row + n)) continue;
		const made = command(lines, y + row, n, from, row);
		if (!WEB.test(made.copy)) found.push(made);
		row += n;
	}
	return found;
}

/** The rows a window also reads before its start, for what took the rows above a piece there. */
export const CONTEXT_ROWS = 40;

/** The pieces that start at or after the row `first`; the rows before it are read for the room they took. */
export const recognizeFrom = (lines: readonly PieceLine[], first: number): Piece[] =>
	recognize(lines).filter((p) => p.line >= first);

/** The pieces in these rows, in their order; a row is part of one piece at most (a callout holds its commands). */
export function recognize(lines: readonly PieceLine[]): Piece[] {
	const found: Piece[] = [];
	let y = 0;
	/** Past the last row a piece took, its room included: no other piece takes it as room. */
	let taken = 0;
	const emptyRow = (r: number) => r >= 0 && r < lines.length && !lines[r].wrapped && textOf(lines[r]) === '';
	/** A callout or a strip takes the blank rows around it, as the mockup's drawings do; says where the next row is. */
	const place = (piece: Piece) => {
		found.push(piece);
		let next = piece.line + piece.rows;
		if (piece.kind === 'callout' || piece.kind === 'numbers') {
			const room = { above: piece.line - 1 >= taken && emptyRow(piece.line - 1) ? 1 : 0, below: emptyRow(next) ? 1 : 0 } as const;
			piece.room = room;
			next += room.below;
		}
		taken = next;
		return next;
	};
	while (y < lines.length) {
		if (his(lines[y])) {
			y++;
			continue;
		}
		const piece =
			call(lines, y) ??
			callout(lines, y) ??
			timeline(lines, y) ??
			stamp(lines, y) ??
			diagram(lines, y) ??
			table(lines, y) ??
			ownCommand(lines, y);
		if (piece) {
			y = place(piece);
			continue;
		}
		const rows = paragraph(lines, y);
		if (rows) {
			const strip = numbers(lines, y, rows);
			y = strip ? place(strip) : y + rows;
			continue;
		}
		y++;
	}
	return found;
}

/** With no Janus to say the session stopped, how long the terminal goes without output before its screen counts as ready. */
export const QUIET_MS = 1500;

/**
 * Whether the rows on screen are done, by what the session is doing: Claude Code redraws the foot
 * of the screen while it works (5 to 20 rows in the probe), and only there. Null where nothing
 * says yet, and `QUIET_MS` without output decides: with no Janus, and while the session opens,
 * which is a session with no Janus record. Janus writes none before his first message, so a
 * session resumed after the background process restarted stays opening at its prompt.
 */
export function screenSettled(activity: Activity | null): boolean | null {
	if (activity === 'idle' || activity === 'waiting' || activity === 'background') return true;
	if (activity === 'working') return false;
	return null;
}

/** A piece is ready when all its rows went up into the history (which nothing rewrites), or when the screen is settled. */
export const isReady = (piece: Piece, historyEnd: number, screenReady: boolean) =>
	piece.line + piece.rows <= historyEnd || screenReady;

/** Its rows still hold what they held when it was found. */
export const stillThere = (piece: Piece, lines: readonly PieceLine[]) =>
	piece.line + piece.rows <= lines.length && rowsOf(lines, piece.line, piece.rows).text === piece.text;

/** A piece as it is drawn: where, and what. */
export interface Drawn {
	line: number;
	key: string;
}

/**
 * What a drawn piece is known by. A callout's commands and a table's runs come from colors and bold
 * its text does not show: a piece read before they had them is drawn again.
 */
export const pieceKey = (p: Piece) =>
	`${p.kind}\n${p.text}${p.kind === 'callout' ? p.commands.map((c) => `\n${c.row}:${c.copy}`).join('') : ''}${
		// What a drawing shows from bold, color and the rows around, which its text does not.
		p.kind === 'table'
			? `\n${JSON.stringify([p.rec, p.head, p.body])}`
			: p.kind === 'callout'
				? `\n${JSON.stringify([p.room, p.title, p.paragraphs])}`
				: p.kind === 'stamp'
					? `\n${JSON.stringify(p.items)}`
					: p.kind === 'timeline'
						? `\n${JSON.stringify(p.items)}`
						: p.kind === 'numbers'
							? `\n${JSON.stringify(p.room)}`
							: ''
	}`;

/**
 * What changes in the window `[from, to)` of rows read again: a drawn piece no found one matches
 * (same row, same key) goes, by its index in `drawn`; a found piece no drawn one matches comes.
 * What is drawn outside the window stays.
 */
export function reconcile(
	drawn: readonly Drawn[],
	found: readonly Piece[],
	from: number,
	to: number
): { add: Piece[]; remove: number[] } {
	const same = (d: Drawn, p: Piece) => d.line === p.line && d.key === pieceKey(p);
	const remove = drawn.flatMap((d, i) => (d.line >= from && d.line < to && !found.some((p) => same(d, p)) ? [i] : []));
	const add = found.filter((p) => !drawn.some((d) => same(d, p)));
	return { add, remove };
}

// The text of a drawn piece (a table, a chart), selected and opened as the terminal's own (spec
// 2026-11-04, peças ricas, "Interação dentro da peça"). A drag inside the drawing marks its text in
// a highlight of its own (CSS Custom Highlight API), not the browser's selection: the press keeps
// the focus with the terminal, so the next key he types reaches the session, and xterm starts no
// selection of the rows under the drawing. A copy writes what is marked; a press anywhere else
// takes the mark away. Cmd+click finds the link in the drawn text, by the rules of links.ts.

import { linkHeld } from './platform';
import { linkAt, type Link } from './links';
import { INNER } from './proseView';

const NAME = 'piece-selection';
/** The drawings whose text is selected and opened: a table, a chart. */
export const DRAWN = '.piece-drawn';

let marked: { root: Element; range: Range } | null = null;
const listening = new WeakSet<Document>();

const registry = () => (typeof CSS !== 'undefined' && 'highlights' in CSS ? CSS.highlights : null);

/** The place in the text under a point: WebKit and Chromium say it by a range, Firefox by a position. */
function caret(doc: Document, x: number, y: number): { node: Node; offset: number } | null {
	const range = doc.caretRangeFromPoint?.(x, y);
	if (range) return { node: range.startContainer, offset: range.startOffset };
	const at = (doc as Document & { caretPositionFromPoint?(x: number, y: number): { offsetNode: Node; offset: number } | null })
		.caretPositionFromPoint?.(x, y);
	return at ? { node: at.offsetNode, offset: at.offset } : null;
}

/** A point held to `root`: inside, as it is; outside, the start of `root` when above or left of it, else its end. */
function within(root: Element, point: { node: Node; offset: number } | null, x: number, y: number) {
	if (point && root.contains(point.node)) return point;
	const box = root.getBoundingClientRect();
	const before = y < box.top || (y <= box.bottom && x < box.left);
	return { node: root, offset: before ? 0 : root.childNodes.length };
}

/** The rows of a table or a chart, whose cells copy with a tab between them. */
const CELLS = 'tr, .bar-i, .head';
/** The rows of a timeline, a seal or Estado, whose parts copy with a space between them, as he reads them. */
const WORDS = '.tl-i, .seal-i, .state-line';
const ROW = `${CELLS}, ${WORDS}`;
/** The lines of a callout: its label, title, paragraphs and commands, one per line. */
const LINES = '.lbl, h3, p, .cmd-text';

/**
 * The cells of a row, a tab between them: an empty one keeps its place, the bar of a chart has
 * none. The parts of a timeline, a seal or a strip, a space between them, and the dot of the
 * timeline none.
 */
function cellsOf(row: ParentNode, spaced: boolean): string {
	// A row of words keeps its parts in the box that centers them in its height.
	const cells = [...row.children].flatMap((c) => (c.classList.contains(INNER) ? [...c.children] : [c]));
	const parts = cells.filter((c) => !c.classList.contains('track')).map((c) => c.textContent?.trim() ?? '');
	return spaced ? parts.filter(Boolean).join(' ') : parts.join('\t');
}
const spacedRow = (row: Element) => row.matches(WORDS);

/**
 * The marked text as he would paste it: a tab between the cells of a row (a table's, a chart's
 * label and value), a new line between rows; the text alone inside one cell.
 */
function plain(range: Range): string {
	const part = range.cloneContents();
	// A button's word is no text of the piece.
	for (const button of part.querySelectorAll('button')) button.remove();
	// The parts of a strip, as he wrote them.
	const parts = [...part.querySelectorAll('.part')];
	if (parts.length) return parts.map((p) => cellsOf(p, true)).join(' · ');
	const rows = [...part.querySelectorAll(ROW)];
	if (rows.length) return rows.map((r) => cellsOf(r, spacedRow(r))).join('\n');
	const lines = [...part.querySelectorAll(LINES)];
	if (lines.length)
		return lines
			.map((l) => l.textContent?.trim() ?? '')
			.filter(Boolean)
			.join('\n');
	// Inside one row the copy holds its cells, not the row: in the row, or in the box that centers them.
	const common = range.commonAncestorContainer;
	const row = common instanceof Element ? (common.classList.contains(INNER) ? common.parentElement : common) : null;
	if (row?.matches(ROW)) return cellsOf(part, spacedRow(row));
	return part.textContent ?? '';
}

function unmark() {
	registry()?.delete(NAME);
	marked = null;
}

function listen(doc: Document) {
	if (listening.has(doc)) return;
	listening.add(doc);
	// Before xterm's own copy, which writes its selection: what a drawing marks is what was asked for.
	doc.addEventListener(
		'copy',
		(e) => {
			// Only a copy from the terminal the drawing is in: a mark left behind (its drawing gone, or
			// the keys taken somewhere else without a press) is not what was asked for.
			if (!marked?.root.isConnected) return;
			if (!(e.target instanceof Node && marked.root.closest('.xterm')?.contains(e.target))) return;
			const text = plain(marked.range);
			if (!text) return;
			e.clipboardData?.setData('text/plain', text);
			e.preventDefault();
			e.stopImmediatePropagation();
		},
		true
	);
	doc.addEventListener(
		'mousedown',
		(e) => {
			if (marked && !(e.target instanceof Node && marked.root.contains(e.target))) unmark();
		},
		true
	);
}

/** A drag inside `el` marks its text; `started` runs when one starts (the terminal drops its own selection). */
export function selectable(el: HTMLElement, started: () => void = () => {}) {
	const doc = el.ownerDocument;
	listen(doc);
	el.addEventListener('mousedown', (e) => {
		if (e.button !== 0 || linkHeld(e)) return;
		e.preventDefault();
		e.stopPropagation();
		unmark();
		started();
		const start = caret(doc, e.clientX, e.clientY);
		if (!start || !el.contains(start.node)) return;
		const move = (m: MouseEvent) => {
			const end = within(el, caret(doc, m.clientX, m.clientY), m.clientX, m.clientY);
			const range = doc.createRange();
			range.setStart(start.node, start.offset);
			if (range.comparePoint(end.node, end.offset) < 0) {
				range.setStart(end.node, end.offset);
				range.setEnd(start.node, start.offset);
			} else range.setEnd(end.node, end.offset);
			if (range.collapsed) return unmark();
			marked = { root: el, range };
			registry()?.set(NAME, new Highlight(range));
		};
		const up = () => {
			doc.removeEventListener('mousemove', move, true);
			doc.removeEventListener('mouseup', up, true);
		};
		doc.addEventListener('mousemove', move, true);
		doc.addEventListener('mouseup', up, true);
	});
}

/** Whether `target` is in a drawing that takes its text. */
export const inDrawing = (target: EventTarget | null) => target instanceof Element && target.closest(DRAWN) !== null;

/** The link in the drawn text under the point, or null; only inside a drawing. */
export function linkInDrawing(target: EventTarget | null, x: number, y: number): Link | null {
	if (!(target instanceof Element) || !inDrawing(target)) return null;
	const at = caret(target.ownerDocument, x, y);
	if (!at || at.node.nodeType !== Node.TEXT_NODE || !target.closest(DRAWN)?.contains(at.node)) return null;
	const text = at.node.textContent ?? '';
	return linkAt(text, Math.min(at.offset, text.length - 1));
}

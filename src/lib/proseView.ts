// The reading pieces of slice 4 drawn over their rows, as the rich pieces mockup draws them:
// - the timeline (`.tl`), a time in the terminal's letters and a dot per item;
// - the seals of a list (a `.seal-i` per item), each word in a box;
// - the numbers strip (`.strip`), big values in the letters of titles;
// - a callout (`.callout`), a card of its owner: the icon and the label, the title of a Para você
//   or a Decisão sua, the text, and each command in its own row with its copy button;
// - Estado (`.state-line`), a quiet line.
// A callout, the strip and Estado use the blank rows around them; with none, they are `tight`.
// An item of the timeline or of the seals, and Estado, center their text in the rows they cover, in
// a box of their own (`.in`): their letters may need fewer lines than the terminal took rows (05/11).

import { actButton, actOf, copyButton, type Act, type Take } from './commandView';
import type { Link } from './links';
import type { OverlayItem } from './overlay';
import type { Cell, Piece } from './pieces';
import { loneTokens } from './shell';

type Of<K extends Piece['kind']> = Extract<Piece, { kind: K }>;
type Write = (text: string) => Promise<void>;

function part(doc: Document, tag: string, className = '', text?: string): HTMLElement {
	const node = doc.createElement(tag);
	if (className) node.className = className;
	if (text !== undefined) node.textContent = text;
	return node;
}

/** The runs of a cell as nodes: inline code and bold in elements of their own, the rest as text. */
function runs(doc: Document, cell: Cell): Node[] {
	return cell.map((run) => {
		if (!run.code && !run.bold) return doc.createTextNode(run.text);
		return part(doc, run.code ? 'code' : 'strong', '', run.text);
	});
}

/** The box inside an item that centers its parts in the item's rows (`margin-block: auto`). */
export const INNER = 'in';

/** An item over `rows` rows of the terminal, its parts in the box that centers them. */
function item(doc: Document, className: string, rows: number, ...parts: Node[]): HTMLElement {
	const line = part(doc, 'div', className);
	line.style.height = `calc(var(--row) * ${rows})`;
	const inner = part(doc, 'div', INNER);
	inner.append(...parts);
	line.append(inner);
	return line;
}

/** With no blank row above or below, the drawing has only the piece's own rows. */
const tight = (piece: Piece) => !piece.room || piece.room.above === 0 || piece.room.below === 0;

/** The element marked as a drawing of its kind; one that takes room is `tight` without it. */
function begin(el: HTMLElement, kind: string, piece: Piece, roomy = false) {
	el.classList.add('piece-drawn', `piece-${kind}`);
	if (roomy && tight(piece)) el.classList.add('tight');
	return el.ownerDocument;
}

export function buildTimeline(piece: Of<'timeline'>) {
	const build = (el: HTMLElement, _item?: OverlayItem) => {
		const doc = begin(el, 'timeline', piece);
		const box = part(doc, 'div', 'tl');
		for (const one of piece.items) {
			const text = part(doc, 'span');
			text.append(...runs(doc, one.body));
			box.append(item(doc, 'tl-i', one.rows, part(doc, 'time', '', one.when), part(doc, 'i'), text));
		}
		el.append(box);
	};
	return Object.assign(build, { kind: 'timeline' as const });
}

export function buildSeal(piece: Of<'stamp'>) {
	const build = (el: HTMLElement, _item?: OverlayItem) => {
		const doc = begin(el, 'seal', piece);
		for (const one of piece.items) {
			const text = part(doc, 'span', 'text');
			text.append(...runs(doc, one.body));
			el.append(item(doc, 'seal-i', one.rows, part(doc, 'span', `seal ${one.stamp}`, one.stamp), text));
		}
	};
	return Object.assign(build, { kind: 'seal' as const });
}

export function buildStrip(piece: Of<'numbers'>) {
	const build = (el: HTMLElement, _item?: OverlayItem) => {
		const doc = begin(el, 'strip', piece, true);
		const box = part(doc, 'div', 'strip');
		for (const p of piece.parts) {
			const one = part(doc, 'div', 'part');
			one.append(part(doc, 'b', '', p.value), part(doc, 'span', '', p.label));
			box.append(one);
		}
		el.append(box);
	};
	return Object.assign(build, { kind: 'strip' as const });
}

/**
 * A lone inline code in one row, its words in the colors of what it reads as, with the copy button
 * that writes it whole and, before it, its act: Finder, abrir or the terminal's word.
 */
function commandRow(doc: Document, copy: string, write?: Write, act?: Act | null): HTMLElement {
	const row = part(doc, 'div', 'cmd');
	const code = part(doc, 'code', 'cmd-text');
	// The card cuts a long code with "…": under the pointer it shows whole, before any click on it.
	code.title = copy;
	let at = 0;
	// The tokens leave out the blanks between words: those go as they are.
	for (const t of loneTokens(copy)) {
		if (t.start > at) code.append(doc.createTextNode(copy.slice(at, t.start)));
		code.append(part(doc, 'span', `w-${t.kind}`, copy.slice(t.start, t.end)));
		at = t.end;
	}
	if (at < copy.length) code.append(doc.createTextNode(copy.slice(at)));
	row.append(code);
	if (act) row.append(actButton(doc, act));
	row.append(copyButton(doc, copy, write));
	return row;
}

function buildState(piece: Of<'callout'>, state: NonNullable<Of<'callout'>['state']>) {
	const build = (el: HTMLElement, _item?: OverlayItem) => {
		const doc = begin(el, 'state', piece, true);
		const line = part(doc, 'div', 'state-line');
		const fields = part(doc, 'span', 'fields');
		state.fields.forEach((field, i) => {
			if (i) fields.append(doc.createTextNode(' '), part(doc, 'em', '', '·'), doc.createTextNode(' '));
			fields.append(doc.createTextNode(field));
		});
		// One line of text: the fields go on right after the word and wrap as text does, never under it.
		const inner = part(doc, 'div', INNER);
		const space = () => doc.createTextNode(' ');
		inner.append(part(doc, 'span', 'k', piece.label), space(), part(doc, 'span', 'v', state.word), space(), fields);
		line.append(inner);
		el.append(line);
	};
	return Object.assign(build, { kind: 'state' as const });
}

/** The columns of a card's label, beside its text when the terminal has room for them (16/11). */
export const LABEL_CELLS = 13;
/**
 * Where a card of a callout printed at `width` columns goes in a terminal of `cols`, in cells: its
 * left, its padding, its width and the most it may take (`cap`), and whether its label has a column
 * beside the text. The text box (the card held to its cap, less its padding and the label's column)
 * is never narrower than the `width - 4` cells Claude Code's text took after its margin and bar, up to
 * an answer printed at the terminal's full width, so a line never breaks sooner than the terminal's;
 * one cell to spare when the cap leaves it. The card never passes the terminal's right edge.
 */
export function cardBox(width: number, cols: number) {
	const text = width - 4 + 1;
	const beside = { left: 1, padLeft: 1.5, padRight: 2 };
	const besideCells = beside.padLeft + LABEL_CELLS + 1 + text + beside.padRight;
	const besideCap = cols - beside.left - 1;
	if (besideCells <= besideCap) return { side: true, ...beside, cells: besideCells, cap: besideCap };
	const over = { left: 0.5, padLeft: 1.5, padRight: 1.5 };
	return { side: false, ...over, cells: over.padLeft + text + over.padRight, cap: cols - over.left - 0.5 };
}

/** How far a card reaches into a blank row it takes, leaving the rest as space (16/11). */
const INTO_ROOM = 'calc(var(--row) - 12px)';

/**
 * A card held to its rows (16/11): the text breaks as the terminal's did, but a title on a line of
 * its own and the padding can still take more than the rows and the blank ones give. Over its height,
 * it draws its parts closer (`snug`); still over, it takes its blank rows whole.
 */
export function fitCard(box: HTMLElement, room: { above: number; below: number } | undefined) {
	const over = () => box.scrollHeight > box.clientHeight + 1;
	box.classList.remove('snug');
	box.style.top = room?.above ? INTO_ROOM : '2px';
	box.style.bottom = room?.below ? INTO_ROOM : '2px';
	if (!over()) return;
	box.classList.add('snug');
	if (!over()) return;
	box.style.top = '1px';
	box.style.bottom = '1px';
}

/**
 * A callout: Estado as its quiet line, any other as a card of its owner (16/11). The card's text is as
 * wide as Claude Code printed it, so it breaks where the terminal's did and fills the same rows; the
 * owner's icon and the label stand in a column beside it, or over it in a terminal with no room for
 * the column, and the blank rows the piece takes are space around it. With `ask`, a file among its
 * commands has the Finder button and an `open` of one target the button for what it will do; each
 * asks for a link, never for a command to be run. With `take`, every other command whose `take` is a
 * text has the terminal's word before copiar, whatever room its rows have: the card lays its buttons
 * out itself.
 */
export function buildCallout(piece: Of<'callout'>, write?: Write, ask?: (link: Link) => void, take?: Take) {
	if (piece.state) return buildState(piece, piece.state);
	// Made once, out of the build: a take on its way holds its button whatever draws the card again.
	const acts = piece.commands.map((c) => actOf(c, ask, take));
	// The card starts a cell in: beside its text only when it then ends inside the terminal.
	const g = cardBox(piece.width, piece.cols);
	const build = (el: HTMLElement, _item?: OverlayItem) => {
		const doc = begin(el, 'callout', piece, true);
		const box = part(doc, 'div', `callout ${piece.tone} ${g.side ? 'side' : 'top'}`);
		const cells = (n: number) => `calc(var(--cell) * ${n})`;
		box.style.left = cells(g.left);
		box.style.paddingLeft = cells(g.padLeft);
		box.style.paddingRight = cells(g.padRight);
		box.style.width = cells(Math.min(g.cells, g.cap));
		if (g.side) box.style.gridTemplateColumns = `${cells(LABEL_CELLS)} minmax(0, 1fr)`;
		fitCard(box, piece.room);
		const head = part(doc, 'div', 'owner');
		head.append(part(doc, 'i', 'ico'), part(doc, 'span', 'lbl', piece.label));
		const body = part(doc, 'div', 'body');
		if (piece.title) {
			const h3 = part(doc, 'h3');
			h3.append(...runs(doc, piece.title));
			body.append(h3);
		}
		for (const paragraph of piece.paragraphs) {
			const p = part(doc, 'p');
			p.append(...runs(doc, paragraph));
			body.append(p);
		}
		piece.commands.forEach((c, i) => body.append(commandRow(doc, c.copy, write, acts[i])));
		box.append(head, body);
		el.append(box);
		// The layer gives the item its height right after the build: measured in the next frame.
		if (typeof requestAnimationFrame === 'function') requestAnimationFrame(() => fitCard(box, piece.room));
	};
	return Object.assign(build, { kind: 'callout' as const });
}

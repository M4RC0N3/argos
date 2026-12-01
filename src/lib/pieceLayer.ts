// The reading's pieces painted in one terminal, with the text in place (spec 2026-11-04, his call).
// Each piece hangs on a marker of its first row and is drawn by xterm decorations: the background
// of its rows and the color of its letters, under the selection, and a border element that never
// covers a letter. What `pieces.ts` decides (which rows, when they are ready, what to redraw) this
// carries out against the buffer:
// - a write: the drawn pieces on the screen are checked at once, and one that changed goes; one that
//   only moved (Claude Code scrolling its screen) is found again on its new rows in the same write;
//   the new history is read once the writes pause, the screen too when it is settled;
// - the session stops (`scan`): the screen is read; a screen from the background process (`scan(true)`,
//   after its reset) is read whole;
// - a figure (a chart, a table, a diagram) his scrolling cuts at the screen's top, its rows past the
//   edge no longer in the terminal (Claude Code's own screen): taken off whole or cut in this same
//   scroll, it is drawn cut from the rows it had, while the screen opens with them as they were;
// - a resize: the pieces on the screen go, and the screen is read again once the size holds;
// - the alternate buffer: nothing is read or drawn; coming back, the buffer is read whole.

import type { IBufferCell, IDecoration, IDecorationOptions, IDisposable, IMarker, Terminal } from '@xterm/xterm';

import { buildChart } from './chartView';
import { actOf, buildCopy, type Take } from './commandView';
import type { Link } from './links';
import { buildDiagram } from './diagramView';
import { buildCallout, buildSeal, buildStrip, buildTimeline } from './proseView';
import { selectable } from './drawnText';
import { SETTLE_MS } from './layout';
import { createOverlay, type Overlay, type OverlayItem } from './overlay';
import { type Callout, isRequest } from './pending';
import {
	CONTEXT_ROWS,
	QUIET_MS,
	isReady,
	pieceKey,
	readLine,
	recognize,
	reconcile,
	recognizeFrom,
	screenSettled,
	stillThere,
	type Command,
	type Piece,
	type PieceLine,
	type Span,
	type Token
} from './pieces';
import { buildTable } from './tableView';
import { PATH_LINE, PIECE_COLORS, WORD_COLORS } from './theme';
import type { Activity } from './types';

export interface PieceLayer {
	/** Reads the screen again (the session stopped), or the whole buffer (`full`: a screen came from the background process). */
	scan(full?: boolean): void;
	/** How many pieces are drawn now, for the page's counts (`pageStats.ts`). */
	painted(): number;
	dispose(): void;
}

/** How long the writes pause before the new history is read. */
const WRITE_PAUSE_MS = 150;
/** The longest the new history waits while the writes never pause (a spinner redraws all turn long). */
const WRITE_WAIT_MS = 1000;
/** How far above what was read a new read starts, so a piece cut by the edge is read whole. */
const LOOKBACK = 12;

/** Where a piece stood, and how many rows it took. */
interface Moved {
	line: number;
	rows: number;
	key: string;
}

/** The pieces a scroll may leave cut by the screen's edge and that are still drawn so: the figures. */
const CUTTABLE = new Set<Piece['kind']>(['chart', 'table', 'mermaid']);
/** The fewest rows of a figure, written ones, that the screen shows for it to be drawn cut. */
const CUT_ROWS = 2;
/** How many figures taken off are kept, with their rows, to be found cut by the edge. */
const RECENT = 16;

/** A row as one string: its cells, their colors and their marks. Two rows alike read the same. */
const rowSig = (l: PieceLine) => JSON.stringify(l);
const written = (l: PieceLine) => l.chars.some((c) => c && c !== ' ');

/** A figure's rows as they were when it was last seen whole, to find it cut by the screen's top. */
interface Figure {
	rows: string[];
	written: boolean[];
	/** The row that followed it, when the buffer had one. */
	after?: string;
}

/** A figure the screen's top cuts: the rows that show, from its row `from`, under one drawing. */
interface Clip {
	key: string;
	marker: IMarker;
	from: number;
	/** The text of the rows that show: what each write checks, cheaply, for a tall one sitting at the top. */
	texts: string[];
	item: OverlayItem;
}

/** The pieces drawn over their rows, with nothing painted under them. */
const DRAWN = new Set<Piece['kind']>(['mermaid', 'table', 'chart', 'timeline', 'stamp', 'numbers', 'callout']);

/**
 * The drawing of a reading piece of slice 4, or null for another piece. `ask` is what the second
 * button of a callout's file or open asks, `take` what the terminal's word of its commands calls.
 */
function proseOf(piece: Piece, ask?: (link: Link) => void, take?: Take) {
	if (piece.kind === 'timeline') return buildTimeline(piece);
	if (piece.kind === 'stamp') return buildSeal(piece);
	if (piece.kind === 'numbers') return buildStrip(piece);
	if (piece.kind === 'callout') return buildCallout(piece, undefined, ask, take);
	return null;
}

interface Painted {
	key: string;
	piece: Piece;
	/** One per row of the piece; the first says where it is now. */
	markers: IMarker[];
	/** None while the alternate buffer shows: a decoration knows a row, not a buffer. */
	decorations: IDecoration[];
	/** The drawings over its rows: a diagram, or the copy buttons of its commands. Made the first time it is decorated. */
	items?: OverlayItem[];
	/** The blank row above it that its drawing takes too (a callout, a strip). */
	above?: IMarker;
	/** A figure's rows, to find it cut by the screen's top later. */
	figure?: Figure;
}

const TONE: Record<string, string> = {
	attention: PIECE_COLORS.attention,
	decision: PIECE_COLORS.label,
	yours: PIECE_COLORS.label,
	note: PIECE_COLORS.label,
	state: PIECE_COLORS.state
};

/**
 * The pieces of one terminal. `ask` is what the second button of a lone code asks the window: a
 * file's path to show in the Finder, or the target of an `open` to open; with none (a terminal
 * with no window behind it), a file and an open have the copy button alone. `take` is what the
 * terminal's word of any other command calls, with the text `takeText` gave; with none, it has
 * no such word. The word is always built with `take`, and CSS shows it only under `.takes`: the
 * items are made once. `onRequest` hears each Para você and Decisão sua once it is drawn, once per
 * piece key in the life of the layer (a callout drawn again with more in it is heard again).
 */
export function createPieceLayer(
	term: Terminal,
	activity: () => Activity | null,
	overlay: Overlay | null = createOverlay(term),
	ask?: (link: Link) => void,
	take?: Take,
	onRequest?: (piece: Callout) => void
): PieceLayer {
	/** The keys of the requests heard, so a redraw is not heard again. */
	const heard = new Set<string>();
	let painted: Painted[] = [];
	/** The first row of the history not read yet. */
	let frontier: IMarker | null = null;
	/** The first row of the earliest piece found that waited to be ready. */
	let pending: IMarker | null = null;
	/** Pieces a resize took off, to read again once the size holds. */
	let rescan: { marker: IMarker; rows: number }[] = [];
	/**
	 * The keys of the drawn pieces taken off while the session worked (a resize, rows Claude Code
	 * rewrote): one found again with the same key is no news, since its whole text was once ready,
	 * and does not wait for the session to stop (10/11). Forgotten once the screen is settled.
	 */
	const known = new Set<string>();
	/** The figures drawn whole and then taken off, with their rows, oldest first: what a scroll may show cut. */
	const recent = new Map<string, { piece: Piece; figure: Figure }>();
	let clips: Clip[] = [];
	/**
	 * The drawn pieces a write took off, whole or cut, by key, with the line each left, until it is
	 * drawn whole again or the writes pause.
	 */
	const away = new Map<string, { line: number; count: number }>();
	let lastWrite = 0;
	let waitingSince = 0;
	let cols = term.cols;
	/** The columns changed while the alternate buffer showed: the normal one reflowed unseen. */
	let reflowedUnseen = false;
	let writePause: ReturnType<typeof setTimeout> | undefined;
	let quiet: ReturnType<typeof setTimeout> | undefined;
	let resizing: ReturnType<typeof setTimeout> | undefined;

	const buffer = () => term.buffer.active;
	const normal = () => buffer().type === 'normal';
	let cell: IBufferCell | undefined;
	function read(from: number, to: number): PieceLine[] {
		cell ??= buffer().getNullCell();
		const lines: PieceLine[] = [];
		for (let y = from; y < to; y++) {
			const line = buffer().getLine(y);
			lines.push(
				readLine(line && { length: line.length, isWrapped: line.isWrapped, getCell: (x) => line.getCell(x, cell) }, term.cols)
			);
		}
		return lines;
	}
	const markerAt = (line: number): IMarker | undefined =>
		term.registerMarker(line - (buffer().baseY + buffer().cursorY)) ?? undefined;
	const screenReady = () => {
		const settled = screenSettled(activity());
		return settled ?? Date.now() - lastWrite >= QUIET_MS;
	};

	function undecorate(p: Painted) {
		for (const d of p.decorations) d.dispose();
		p.decorations = [];
		for (const item of p.items ?? []) item.hide();
	}

	function unpaint(p: Painted) {
		painted = painted.filter((q) => q !== p);
		undecorate(p);
		for (const item of p.items ?? []) item.remove();
		p.items = undefined;
		for (const m of p.markers) m.dispose();
		p.above?.dispose();
	}

	/**
	 * A drawing whose text is selected inside it, as the terminal's: a drag there drops the
	 * terminal's selection and gives it the keys, as a press on its rows would.
	 */
	const withText = <B extends (el: HTMLElement, item: OverlayItem) => void>(build: B): B =>
		Object.assign((el: HTMLElement, item: OverlayItem) => {
			build(el, item);
			selectable(el, () => {
				term.clearSelection();
				term.focus();
			});
		}, build);

	/** The drawing of a figure, the same whole or cut; null for another piece. */
	function figureOf(piece: Piece) {
		if (piece.kind === 'mermaid') return buildDiagram(piece.source);
		if (piece.kind === 'table') return withText(buildTable(piece));
		if (piece.kind === 'chart') return withText(buildChart(piece.source));
		return null;
	}

	/** The drawings a piece takes over its rows, made once. */
	function itemsOf(p: Painted): OverlayItem[] {
		const { piece, markers } = p;
		if (!overlay) return [];
		const figure = figureOf(piece);
		if (figure) return [overlay.add(markers[0], piece.rows, figure)];
		const prose = proseOf(piece, ask, take);
		if (prose) {
			// From the blank row above when it takes it, down past the one below.
			const rows = piece.rows + (piece.room?.above ?? 0) + (piece.room?.below ?? 0);
			return [overlay.add(p.above ?? markers[0], rows, withText(prose))];
		}
		if (piece.kind !== 'command') return [];
		const c = piece.command;
		if (!c.button) return [];
		// The second button only where its row has room for both, made once with the item.
		const act = c.second ? actOf(c, ask, take) : null;
		const second = act && c.second ? { ...act, x: c.second.x } : undefined;
		return [overlay.add(markers[c.button.row], 1, buildCopy(c.copy, c.button.x, undefined, second))];
	}

	function decorate(p: Painted) {
		const { piece, markers } = p;
		if (p.items) for (const item of p.items) item.show();
		else p.items = itemsOf(p);
		// A drawing covers its rows whole: nothing is painted under it.
		if (DRAWN.has(piece.kind)) return;
		const add = (span: Span, options: Omit<IDecorationOptions, 'marker' | 'x' | 'width'>, style?: (el: HTMLElement) => void) => {
			const d = term.registerDecoration({ marker: markers[span.row], x: span.start, width: span.end - span.start, ...options });
			if (!d) return;
			if (style)
				d.onRender((el) => {
					el.style.pointerEvents = 'none';
					el.style.boxSizing = 'border-box';
					style(el);
				});
			p.decorations.push(d);
		};
		// The text stays in place: the words take their colors, the box its background, under the selection.
		const words = (tokens: Token[], plain: boolean) => {
			for (const t of tokens) {
				if (t.kind === 'plain' && !plain) continue;
				add(t, { foregroundColor: WORD_COLORS[t.kind], layer: 'bottom' });
				if (t.kind === 'path') add(t, {}, (el) => (el.style.borderBottom = `1px solid ${PATH_LINE}`));
			}
		};
		// Inline code keeps its own color unless painted over, so its plain words take the terminal's.
		const command = (c: Command) => {
			for (const b of c.box) add(b, { backgroundColor: PIECE_COLORS.box, layer: 'bottom' });
			words(c.tokens, true);
		};
		if (piece.kind === 'call') {
			for (const b of piece.box) add(b, { backgroundColor: PIECE_COLORS.box, layer: 'bottom' });
			words(piece.tokens, false);
		} else if (piece.kind === 'command') command(piece.command);
		else if (piece.kind === 'callout') {
			// xterm colors only the marker's row, whatever the height: one background per row, up to a command's box.
			const boxes = new Map(piece.commands.flatMap((c) => c.box.map((b) => [b.row, b.start] as const)));
			for (let row = 0; row < piece.rows; row++)
				add({ row, start: 0, end: boxes.get(row) ?? term.cols }, { backgroundColor: PIECE_COLORS.surface, layer: 'bottom' });
			add(piece.labelSpan, { foregroundColor: TONE[piece.tone], layer: 'bottom' });
			for (const bar of piece.bars) add(bar, { foregroundColor: PIECE_COLORS.surface, layer: 'bottom' });
			for (const c of piece.commands) command(c);
		} else if (piece.kind === 'numbers') {
			for (const v of piece.values) add(v, { foregroundColor: PIECE_COLORS.attention, layer: 'bottom' });
			for (const d of piece.dots) add(d, { foregroundColor: PIECE_COLORS.dot, layer: 'bottom' });
			add({ row: 0, start: 2, end: term.cols }, { height: piece.rows }, (el) => {
				el.style.borderTop = `1px solid ${PIECE_COLORS.rule}`;
				el.style.borderBottom = `1px solid ${PIECE_COLORS.rule}`;
			});
		}
	}

	function paint(piece: Piece) {
		const markers: IMarker[] = [];
		for (let row = 0; row < piece.rows; row++) {
			const m = markerAt(piece.line + row);
			if (!m) {
				for (const made of markers) made.dispose();
				return;
			}
			markers.push(m);
		}
		const p: Painted = { key: pieceKey(piece), piece, markers, decorations: [] };
		if (onRequest && isRequest(piece) && !heard.has(p.key)) {
			heard.add(p.key);
			onRequest(piece);
		}
		if (piece.room?.above) {
			p.above = markerAt(piece.line - 1);
			p.above?.onDispose(() => {
				if (painted.includes(p)) unpaint(p);
			});
		}
		decorate(p);
		// A row that left the buffer takes its piece along.
		markers[0].onDispose(() => {
			if (painted.includes(p)) unpaint(p);
		});
		painted.push(p);
		if (CUTTABLE.has(piece.kind)) {
			const rows = read(piece.line, piece.line + piece.rows + 1);
			p.figure = { rows: rows.slice(0, piece.rows).map(rowSig), written: rows.slice(0, piece.rows).map(written) };
			follow(p, rows);
			// Whole again: its cut drawing goes.
			for (const c of clips.filter((c) => c.key === p.key)) dropClip(c);
		}
	}

	function dropClip(c: Clip) {
		clips = clips.filter((x) => x !== c);
		c.item.remove();
		c.marker.dispose();
	}

	/** The row after a figure seen whole, read with its rows (`rows` holds one more), when the buffer has it. */
	function follow(p: Painted, rows: PieceLine[]) {
		if (!p.figure) return;
		const end = p.markers[0].line + p.piece.rows;
		p.figure.after = end < buffer().length && rows.length > p.piece.rows ? rowSig(rows[p.piece.rows]) : undefined;
	}

	/** A figure taken off, kept with its rows to be found cut by the screen's top, the newest last. */
	function keep(p: Painted) {
		if (!p.figure) return;
		recent.delete(p.key);
		recent.set(p.key, { piece: p.piece, figure: p.figure });
		for (const key of recent.keys()) if (recent.size > RECENT) recent.delete(key);
	}

	/** The text of a row of the buffer. */
	const textAt = (y: number) => buffer().getLine(y)?.translateToString(true) ?? '';

	/**
	 * The cut drawings whose rows changed go: says the key of each and the line it stood on. A row is
	 * checked by its text, not its cells: a write that leaves the figure alone (a spinner) costs that.
	 */
	function recheckClips(): { key: string; line: number }[] {
		const went: { key: string; line: number }[] = [];
		for (const c of [...clips]) {
			const at = c.marker.line;
			if (!c.marker.isDisposed && c.texts.every((t, i) => textAt(at + i) === t)) continue;
			went.push({ key: c.key, line: c.marker.isDisposed ? buffer().baseY : c.marker.line });
			dropClip(c);
		}
		return went;
	}

	/**
	 * A figure this scroll took off, whole or cut, found cut by the screen's top: the screen opens
	 * with its last rows, at least CUT_ROWS of them written, and goes on with the row that followed
	 * it. A figure taken off before the writes paused is not looked for, and two figures that end
	 * alike are neither drawn: the screen does not say which one shows. One cut drawing at a time.
	 */
	function cutFigures() {
		if (!overlay || !normal()) return;
		const top = buffer().baseY;
		if (clips.some((c) => !c.marker.isDisposed && c.marker.line === top)) return;
		const waiting = [...away.keys()].flatMap((key) => {
			const kept = recent.get(key);
			return kept && !painted.some((p) => p.key === key) ? [{ key, ...kept }] : [];
		});
		if (!waiting.length) return;
		// The screen's rows are read as they are asked for: most writes stop at the first.
		const screen: string[] = [];
		const row = (i: number) => {
			while (screen.length <= i) screen.push(rowSig(read(top + screen.length, top + screen.length + 1)[0]));
			return screen[i];
		};
		const found: { key: string; piece: Piece; from: number; shown: string[] }[] = [];
		for (const { key, piece, figure } of waiting) {
			for (let from = 1; from < figure.rows.length; from++) {
				if (figure.rows[from] !== row(0)) continue;
				if (figure.written.slice(from).filter(Boolean).length < CUT_ROWS) continue;
				// A figure taller than the screen shows as many rows as the screen has.
				const shown = figure.rows.slice(from, from + term.rows);
				if (!shown.every((r, i) => row(i) === r)) continue;
				const next = from + shown.length === figure.rows.length && shown.length < term.rows;
				if (next && figure.after !== undefined && row(shown.length) !== figure.after) continue;
				found.push({ key, piece, from, shown });
			}
		}
		if (found.length !== 1) return;
		const [{ key, piece, from, shown }] = found;
		const marker = markerAt(top);
		const drawing = figureOf(piece);
		if (!marker || !drawing) {
			marker?.dispose();
			return;
		}
		const c: Clip = {
			key,
			marker,
			from,
			texts: shown.map((_, i) => textAt(top + i)),
			item: overlay.add(marker, shown.length, drawing, { from, rows: piece.rows })
		};
		marker.onDispose(() => {
			if (clips.includes(c)) dropClip(c);
		});
		clips.push(c);
	}

	/**
	 * Reads the rows `[from, to)` and makes what is drawn there match what is found and ready. Says
	 * the first row of the earliest piece found there that waits, or null.
	 */
	function scanRange(from: number, to: number, ready = screenReady(), back: ReadonlySet<string> = known): number | null {
		if (!normal() || to <= from) return null;
		const end = buffer().baseY;
		const drawn = painted.map((p) => ({ line: p.markers[0].line, key: p.key }));
		// Rows before the window, for what took the rows above a piece at its start: a piece that
		// starts there is the business of the window that holds it.
		const before = Math.min(from, CONTEXT_ROWS);
		const all = recognizeFrom(read(from - before, to), before).map((p) => ({ ...p, line: p.line - before + from }) as Piece);
		// What is drawn and still found stays while the session works, and what was drawn and taken
		// off comes back as it was; what is new waits for it.
		const found = all.filter(
			(p) => isReady(p, end, ready) || back.has(pieceKey(p)) || drawn.some((d) => d.line === p.line && d.key === pieceKey(p))
		);
		const { add, remove } = reconcile(drawn, found, from, to);
		const going = remove.map((i) => painted[i]);
		for (const p of going) unpaint(p);
		for (const p of add) paint(p);
		// A settled screen has everything drawn: nothing is left to remember.
		if (ready) known.clear();
		const waiting = all.filter((p) => !found.includes(p)).map((p) => p.line);
		return waiting.length ? Math.min(...waiting) : null;
	}

	/** Reads go back to the earliest piece that waited, however far up a tall one starts. */
	function remember(line: number | null) {
		pending?.dispose();
		pending = line === null ? null : (markerAt(line) ?? null);
	}
	const pendingLine = () => (pending && !pending.isDisposed ? pending.line : Infinity);

	/**
	 * The drawn pieces whose rows changed go at once: those on the screen after a write, every one
	 * after the columns changed (xterm reflows the history too). Says the rows each one stood on.
	 */
	function check(all = false): Moved[] {
		const top = buffer().baseY;
		const gone: Moved[] = [];
		for (const p of [...painted]) {
			const line = p.markers[0].line;
			if (!all && line + p.piece.rows <= top) continue;
			const rows = read(line, line + p.piece.rows + (p.figure ? 1 : 0));
			if (stillThere({ ...p.piece, line: 0 } as Piece, rows)) {
				// Still whole: what follows it may have changed below it (an answer that goes on).
				follow(p, rows);
				continue;
			}
			gone.push({ line, rows: p.piece.rows, key: p.key });
			known.add(p.key);
			keep(p);
			unpaint(p);
		}
		return gone;
	}

	function readNew() {
		away.clear();
		if (!normal()) return;
		const start = Math.min(frontier && !frontier.isDisposed ? frontier.line : 0, pendingLine());
		remember(scanRange(Math.max(0, start - LOOKBACK), buffer().length));
		frontier?.dispose();
		frontier = markerAt(buffer().baseY) ?? null;
	}

	function scan(full = false, ready = screenReady()) {
		if (!normal()) return;
		if (full) {
			for (const p of [...painted]) unpaint(p);
			for (const c of [...clips]) dropClip(c);
			recent.clear();
			known.clear();
			frontier?.dispose();
			frontier = null;
			remember(null);
			readNew();
			return;
		}
		remember(scanRange(Math.max(0, Math.min(buffer().baseY - LOOKBACK, pendingLine())), buffer().length, ready));
	}

	const listeners: IDisposable[] = [
		term.onWriteParsed(() => {
			if (!normal()) return;
			const now = Date.now();
			lastWrite = now;
			// By key, with how many of it went at once: two alike figures on the screen are looked for until both are back.
			const went = [...check(), ...recheckClips()];
			for (const g of went) {
				const was = away.get(g.key);
				const count = went.filter((w) => w.key === g.key).length;
				away.set(g.key, { line: Math.min(g.line, was?.line ?? g.line), count: Math.max(count, was?.count ?? 0) });
			}
			// A drawn piece whose rows changed may only have moved. With the screen whole on Claude
			// Code's side (CLAUDE_CODE_NO_FLICKER), his wheel scrolls by writing the screen again, every
			// row a few up or down: found whole on its new rows, the piece is drawn there at once, and
			// the frame never shows its raw text (his chart, 10/11). A frame comes in several writes (the
			// PTY hands it over 1024 bytes at a time), so the screen is read again at every write until
			// the piece is back or the writes pause. Only what was drawn comes back here (not `ready`),
			// whole or cut before: a new piece waits as below.
			if (away.size) {
				scanRange(
					Math.max(0, Math.min(buffer().baseY, ...[...away.values()].map((a) => a.line)) - LOOKBACK),
					buffer().length,
					false,
					new Set([...known, ...recent.keys()])
				);
				for (const [key, a] of [...away]) if (painted.filter((p) => p.key === key).length >= a.count) away.delete(key);
			}
			// Not whole on the screen, a figure drawn before may be cut by its edge.
			cutFigures();
			// The new history is read once the writes pause, and never later than WRITE_WAIT_MS.
			if (!writePause) waitingSince = now;
			clearTimeout(writePause);
			writePause = setTimeout(
				() => {
					writePause = undefined;
					readNew();
				},
				Math.max(0, Math.min(WRITE_PAUSE_MS, waitingSince + WRITE_WAIT_MS - now))
			);
			if (screenSettled(activity()) === null) {
				clearTimeout(quiet);
				// With nothing said yet, QUIET_MS without output is the session at rest, whatever the clock
				// reads, unless a record came in the meantime: a session that opened and now works is not.
				quiet = setTimeout(() => {
					if (screenSettled(activity()) !== false) scan(false, true);
				}, QUIET_MS);
			}
		}),
		term.onResize((size) => {
			// A cut drawing stood by the rows the screen had: they move.
			for (const c of [...clips]) dropClip(c);
			if (!normal()) {
				reflowedUnseen ||= size.cols !== cols;
				cols = size.cols;
				return;
			}
			const top = buffer().baseY;
			const moved = size.cols !== cols ? check(true) : [];
			cols = size.cols;
			for (const p of [...painted]) {
				if (p.markers[0].line + p.piece.rows <= top) continue;
				moved.push({ line: p.markers[0].line, rows: p.piece.rows, key: p.key });
				known.add(p.key);
				unpaint(p);
			}
			// Kept across the resizes of one drag, by markers, for the output that comes meanwhile.
			for (const m of moved) {
				const marker = markerAt(m.line);
				if (marker) rescan.push({ marker, rows: m.rows });
			}
			clearTimeout(resizing);
			resizing = setTimeout(() => {
				let first = Infinity;
				for (const { marker, rows } of rescan.splice(0)) {
					// A piece the narrowing reflowed takes more rows: up to a third of the width, three times as many.
					if (!marker.isDisposed) {
						const line = marker.line;
						const waits = scanRange(Math.max(0, line - LOOKBACK), Math.min(buffer().length, line + 3 * rows + LOOKBACK));
						if (waits !== null) first = Math.min(first, waits);
					}
					marker.dispose();
				}
				scan();
				if (first < pendingLine()) remember(first);
			}, SETTLE_MS);
		}),
		term.buffer.onBufferChange((b) => {
			// The normal buffer does not change under the alternate one: its pieces wait undrawn, and
			// come back at once; only the screen is read again, out of the parser.
			if (b.type === 'alternate') {
				for (const p of painted) undecorate(p);
				for (const c of [...clips]) dropClip(c);
				return;
			}
			if (reflowedUnseen) {
				// Its rows may have moved: read it whole, out of the parser.
				reflowedUnseen = false;
				setTimeout(() => scan(true), 0);
				return;
			}
			for (const p of painted) decorate(p);
			setTimeout(() => scan(), 0);
		})
	];

	return {
		scan,
		painted: () => painted.length,
		dispose() {
			clearTimeout(writePause);
			clearTimeout(quiet);
			clearTimeout(resizing);
			for (const l of listeners) l.dispose();
			for (const p of [...painted]) unpaint(p);
			for (const c of [...clips]) dropClip(c);
			frontier?.dispose();
			pending?.dispose();
			for (const { marker } of rescan) marker.dispose();
			overlay?.dispose();
		}
	};
}

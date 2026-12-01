// The layer that paints the pieces, on a headless xterm with the recorded Claude Code: the
// headless build has markers, resizes with reflow, trimming and the alternate buffer, but no
// decorations, so a wrapper records each decoration the layer asks for and drops it with its marker.
// As in xterm, a decoration's colors reach the cells of its marker's row only: `height` sizes its
// element, never the colored rows.

import { Unicode11Addon } from '@xterm/addon-unicode11';
import { Terminal as Headless } from '@xterm/headless';
import type { IDecorationOptions, IMarker, Terminal } from '@xterm/xterm';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { SETTLE_MS } from '../src/lib/layout';
import type { Overlay } from '../src/lib/overlay';
import { createPieceLayer } from '../src/lib/pieceLayer';
import { QUIET_MS, readLine, recognize } from '../src/lib/pieces';
import type { Piece } from '../src/lib/pieces';
import { PIECE_COLORS, WORD_COLORS } from '../src/lib/theme';
import { all, element } from './standIn';

const ITEM = { hide() {}, show() {}, resize() {}, remove() {} };
import type { Activity } from '../src/lib/types';
import live from './fixtures/claude/pieces.live.bin?raw';

interface Recorded {
	marker: IMarker;
	options: IDecorationOptions;
	disposed: boolean;
}

/** An item the layer asked the overlay for: a drawing over `rows` rows from its marker's. */
interface Drawing {
	marker: IMarker;
	rows: number;
	hidden: boolean;
	removed: boolean;
	/** What a copy button writes; none for a diagram. */
	copy?: string;
	/** A table's or a chart's drawing says which; none for a diagram or a button. */
	kind?: string;
	/** What draws it, to draw it again on a stand-in. */
	build: (el: HTMLElement, item: { hide(): void; show(): void; resize(n: number): void; remove(): void }) => void;
	/** A piece the screen's edge cuts: how tall it is, and its first row that shows. */
	cut?: { from: number; rows: number };
}

/** A take's answer: null when the line was placed, or the refusal's phrase. */
type Answer = Promise<string | null>;

/** `hand` leaves out what the window hands the layer: the ask of Finder and abrir, the terminal's take. */
function harness(activity: Activity | null, cols = 110, rows = 30, scrollback = 10000, hand: { ask?: false; take?: false } = {}) {
	const real = new Headless({ cols, rows, scrollback, allowProposedApi: true });
	real.loadAddon(new Unicode11Addon());
	real.unicode.activeVersion = '11';
	const decorations: Recorded[] = [];
	let reads = 0;
	const bind = <T extends object>(target: T, p: string | symbol) => {
		const value = Reflect.get(target, p);
		return typeof value === 'function' ? value.bind(target) : value;
	};
	const buffer = {
		get active() {
			const b = real.buffer.active;
			return new Proxy(b, {
				get: (t, p) => (p === 'getLine' ? (y: number) => (reads++, t.getLine(y)) : bind(t, p))
			});
		},
		onBufferChange: real.buffer.onBufferChange
	};
	const register = (options: IDecorationOptions) => {
		const d: Recorded = { marker: options.marker, options, disposed: false };
		decorations.push(d);
		options.marker.onDispose(() => (d.disposed = true));
		return {
			marker: options.marker,
			options,
			element: undefined,
			onRender: () => ({ dispose() {} }),
			onDispose: () => ({ dispose() {} }),
			get isDisposed() {
				return d.disposed;
			},
			dispose: () => (d.disposed = true)
		};
	};
	const term = new Proxy(real, {
		get: (t, p) => (p === 'registerDecoration' ? register : p === 'buffer' ? buffer : bind(t, p))
	}) as unknown as Terminal;
	const drawings: Drawing[] = [];
	const overlay: Overlay = {
		add(marker, rows, build, cut) {
			const d: Drawing = { marker, rows, hidden: false, removed: false, copy: (build as { copy?: string }).copy, kind: (build as { kind?: string }).kind, build, cut };
			drawings.push(d);
			return {
				hide: () => (d.hidden = true),
				show: () => (d.hidden = false),
				resize: (n: number) => (d.rows = n),
				remove: () => (d.removed = true)
			};
		},
		dispose() {}
	};
	/** The links the second button of a lone code asked the window for. */
	const asked: object[] = [];
	/** The texts the terminal's word asked the column to place, and how the column answers. */
	const taken: string[] = [];
	let answer = (): Answer => Promise.resolve(null);
	/** The Para você and Decisão sua the layer reported, in order. */
	const requests: { tone: string; title: string; commands: string[] }[] = [];
	const layer = createPieceLayer(
		term,
		() => activity,
		overlay,
		hand.ask === false ? undefined : (link) => asked.push(link),
		hand.take === false
			? undefined
			: (text) => {
					taken.push(text);
					return answer();
				},
		(piece) => {
			if (piece.kind === 'callout')
				requests.push({
					tone: piece.tone,
					title: (piece.title ?? []).map((r) => r.text).join(''),
					commands: piece.commands.map((c) => c.copy)
				});
		}
	);
	const write = async (data: string) => {
		real.write(data);
		await vi.advanceTimersByTimeAsync(0);
	};
	const text = (y: number) => real.buffer.active.getLine(y)?.translateToString(true) ?? '';
	const alive = () => decorations.filter((d) => !d.disposed && !d.marker.isDisposed);
	/** The rows of the pieces found afresh in the buffer as it is now. */
	const pieceRows = () => {
		const b = real.buffer.active;
		const lines = Array.from({ length: b.length }, (_, y) => readLine(b.getLine(y), real.cols));
		return new Set(recognize(lines).flatMap((p) => Array.from({ length: p.rows }, (_, r) => p.line + r)));
	};
	const rowOf = (needle: string) => {
		for (let y = real.buffer.active.length - 1; y >= 0; y--) if (text(y).includes(needle)) return y;
		return -1;
	};
	/** The piece on row `y` shows: painted with its background, or drawn over (slices 1 to 4). */
	const paintedAt = (y: number) =>
		alive().some((d) => d.options.backgroundColor && d.marker.line === y) ||
		drawings.some((d) => !d.removed && !d.hidden && d.marker.line <= y && y < d.marker.line + d.rows);
	return {
		real,
		layer,
		write,
		requests,
		alive,
		pieceRows,
		rowOf,
		paintedAt,
		/** The diagrams drawn. */
		drawings: () => drawings.filter((d) => !d.removed && d.copy === undefined && d.kind === undefined),
		/** The tables or charts drawn. */
		figures: (kind: string) => drawings.filter((d) => !d.removed && d.kind === kind),
		/** The copy buttons of the commands. */
		drawingsWithCopy: () => drawings.filter((d) => !d.removed && d.copy !== undefined),
		/** The commands each drawn callout shows, drawn again on a stand-in. */
		drawnCommands: () =>
			drawings
				.filter((d) => !d.removed && d.kind === 'callout')
				.map((d) => {
					const el = element('div');
					d.build(el as unknown as HTMLElement, ITEM);
					return all(el, 'code').map((c) => c.textContent);
				}),
		buttons: () => drawings.filter((d) => !d.removed && d.copy !== undefined),
		asked,
		taken,
		/** How the column answers the takes from now on. */
		answers: (next: () => Answer) => (answer = next),
		allDrawings: drawings,
		text,
		reads: () => reads,
		resetReads: () => (reads = 0),
		/** What the session does from now on, as a new Janus record says. */
		becomes: (next: Activity | null) => (activity = next)
	};
}

/** Longer than the layer's pause after the writes. */
const WRITE_PAUSE = 200;

beforeEach(() => {
	vi.useFakeTimers();
});
afterEach(() => {
	vi.useRealTimers();
});

test('after the width narrows, no decoration sits on a row that is no piece', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	// The pieces are up in the history, which the narrowing reflows.
	expect(h.rowOf('Atenção')).toBeLessThan(h.real.buffer.active.baseY);
	expect(h.alive().length).toBeGreaterThan(0);
	h.real.resize(80, 30);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	const rows = h.pieceRows();
	for (const d of h.alive()) {
		for (let r = 0; r < (d.options.height ?? 1); r++) expect(rows.has(d.marker.line + r), `row ${d.marker.line + r}`).toBe(true);
	}
	expect(h.paintedAt(h.rowOf('Atenção'))).toBe(true);
});

test('a callout read before its command took its color is drawn again with the command when it does', async () => {
	const h = harness('idle', 60, 20);
	await h.write('\r\n  \x1b[2m▎ \x1b[1;3mPara você:\x1b[22m Reiniciar o hub.\r\n  \x1b[2;23m▎\r\n  ▎ \x1b[22mmake -C ~/x restart\x1b[m\r\n\r\n');
	h.layer.scan();
	const y = h.rowOf('make -C ~/x restart');
	expect(h.paintedAt(y)).toBe(true);
	expect(h.drawnCommands()).toEqual([[]]);
	// Claude Code draws the same cells again, now in the color of inline code.
	await h.write(`\x1b[${y + 1};5H\x1b[94mmake -C ~/x restart\x1b[39m\x1b[${y + 3};1H`);
	h.layer.scan();
	expect(h.drawnCommands()).toEqual([['make -C ~/x restart']]);
	expect(h.buttons()).toHaveLength(0);
});

test('a callout of two rows has its background on both', async () => {
	const h = harness('idle');
	await h.write(live);
	h.layer.scan(true);
	const atencao = h.rowOf('Atenção');
	expect(h.paintedAt(atencao)).toBe(true);
	expect(h.paintedAt(atencao + 1)).toBe(true);
});

test('leaving the alternate buffer paints again at once, reading only around the screen', async () => {
	const h = harness('idle');
	await h.write(Array.from({ length: 3000 }, (_, i) => `linha ${i}`).join('\r\n') + '\r\n');
	await h.write(live);
	h.layer.scan(true);
	const painted = h.alive().length;
	expect(painted).toBeGreaterThan(0);
	await h.write('\x1b[?1049h');
	expect(h.alive().length).toBe(0);
	h.resetReads();
	await h.write('\x1b[?1049l');
	expect(h.alive().length).toBe(painted);
	await vi.advanceTimersByTimeAsync(0);
	expect(h.reads()).toBeLessThan(200);
});

test('a piece whose rows left the history goes with them', async () => {
	const h = harness('idle', 110, 30, 80);
	await h.write(live);
	h.layer.scan(true);
	expect(h.alive().length).toBeGreaterThan(0);
	await h.write(Array.from({ length: 200 }, (_, i) => `depois ${i}`).join('\r\n'));
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	for (const d of h.alive()) expect(d.marker.line).toBeGreaterThanOrEqual(0);
	expect(h.alive().length).toBe(0);
});

test('pieces in the history are painted while the session keeps writing', async () => {
	const h = harness('working');
	await h.write(live + '\r\n'.repeat(30));
	expect(h.rowOf('Atenção')).toBeLessThan(h.real.buffer.active.baseY);
	for (let i = 0; i < 15; i++) {
		await h.write('\x1b[2K\r✻ trabalhando');
		await vi.advanceTimersByTimeAsync(100);
	}
	expect(h.paintedAt(h.rowOf('Atenção'))).toBe(true);
});

test('with no Janus, a screen quiet for QUIET_MS is painted even when the clock reads a millisecond short', async () => {
	const h = harness(null);
	await h.write(live);
	const estado = h.rowOf('Estado:');
	expect(estado).toBeGreaterThanOrEqual(h.real.buffer.active.baseY);
	await vi.advanceTimersByTimeAsync(QUIET_MS - 1);
	vi.setSystemTime(Date.now() - 1);
	await vi.advanceTimersByTimeAsync(1);
	expect(h.paintedAt(estado)).toBe(true);
});

test('a session still opening, as one resumed with no Janus record yet, is painted once quiet for QUIET_MS', async () => {
	const h = harness('starting');
	await h.write(live);
	const estado = h.rowOf('Estado:');
	expect(estado).toBeGreaterThanOrEqual(h.real.buffer.active.baseY);
	await vi.advanceTimersByTimeAsync(QUIET_MS - 100);
	expect(h.paintedAt(estado)).toBe(false);
	await vi.advanceTimersByTimeAsync(200);
	expect(h.paintedAt(estado)).toBe(true);
});

test('an opening session that starts to work before the quiet ends keeps its screen unpainted', async () => {
	const h = harness('starting');
	await h.write(live);
	const estado = h.rowOf('Estado:');
	await vi.advanceTimersByTimeAsync(QUIET_MS / 2);
	h.becomes('working');
	await vi.advanceTimersByTimeAsync(QUIET_MS);
	expect(h.paintedAt(estado)).toBe(false);
});

test('a width change under the alternate buffer keeps the pieces of the history', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	const atencao = h.rowOf('Atenção');
	expect(h.paintedAt(atencao)).toBe(true);
	await h.write('\x1b[?1049h');
	h.real.resize(120, 30);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	await h.write('\x1b[?1049l');
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.paintedAt(h.rowOf('Atenção'))).toBe(true);
});

test('a mermaid block in the history gets one overlay item over its rows', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	expect(h.rowOf('mermaid')).toBeLessThan(h.real.buffer.active.baseY);
	expect(h.drawings()).toHaveLength(1);
	expect(h.drawings()[0].marker.line).toBe(h.rowOf('mermaid'));
	expect(h.drawings()[0].rows).toBe(6);
});

test('the overlay item goes with the rows that left the history', async () => {
	const h = harness('idle', 110, 30, 80);
	await h.write(live);
	h.layer.scan(true);
	expect(h.drawings()).toHaveLength(1);
	await h.write(Array.from({ length: 200 }, (_, i) => `depois ${i}`).join('\r\n'));
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.drawings()).toHaveLength(0);
	expect(h.allDrawings.every((d) => d.removed)).toBe(true);
});

test('a table and a chart in the history get one overlay item each over their rows', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	const b = h.real.buffer.active;
	const lines = Array.from({ length: b.length }, (_, y) => readLine(b.getLine(y), h.real.cols));
	const where = (kind: string) =>
		recognize(lines)
			.filter((p) => p.kind === kind)
			.map((p) => [p.line, p.rows]);
	const over = (kind: string) => h.figures(kind).map((d) => [d.marker.line, d.rows]);
	expect(over('table')).toEqual(where('table'));
	expect(over('table')).toHaveLength(3);
	expect(over('chart')).toEqual(where('chart'));
	expect(over('chart')).toHaveLength(2);
	// The drawing covers the text: no color or background is painted under it.
	const rows = new Set(h.figures('table').flatMap((d) => Array.from({ length: d.rows }, (_, r) => d.marker.line + r)));
	expect(h.alive().filter((d) => rows.has(d.marker.line))).toEqual([]);
});

test('the timeline, the seals, the strip, the callouts and Estado get one overlay item each, over their rows and their room', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	const b = h.real.buffer.active;
	const lines = Array.from({ length: b.length }, (_, y) => readLine(b.getLine(y), h.real.cols));
	const found = recognize(lines);
	const room = (p: Piece) => [p.line - (p.room?.above ?? 0), p.rows + (p.room?.above ?? 0) + (p.room?.below ?? 0)];
	const where = (test: (p: Piece) => boolean) => found.filter(test).map(room);
	const over = (kind: string) => h.figures(kind).map((d) => [d.marker.line, d.rows]);
	expect(over('timeline')).toEqual(where((p) => p.kind === 'timeline'));
	expect(over('seal')).toEqual(where((p) => p.kind === 'stamp'));
	// The four seals of the recording, on consecutive rows: one drawing, which a drag crosses whole.
	expect(over('seal')).toHaveLength(1);
	expect(over('strip')).toEqual(where((p) => p.kind === 'numbers'));
	expect(over('callout')).toEqual(where((p) => p.kind === 'callout' && !p.state));
	expect(over('callout')).toHaveLength(6);
	expect(over('state')).toEqual(where((p) => p.kind === 'callout' && !!p.state));
	// The drawn callout has its own copy buttons: the slice 2 ones are only for the commands alone.
	const alone = found.flatMap((p) => (p.kind === 'command' && p.command.button ? [p.command.copy] : []));
	expect(h.drawingsWithCopy().map((d) => d.copy)).toEqual(alone);
	// The drawing covers the text: no color or background is painted under it.
	const covered = new Set(
		['timeline', 'seal', 'strip', 'callout', 'state'].flatMap((k) =>
			h.figures(k).flatMap((d) => Array.from({ length: d.rows }, (_, r) => d.marker.line + r))
		)
	);
	expect(h.alive().filter((d) => covered.has(d.marker.line))).toEqual([]);
});

test('after narrowing, a callout drawing follows its rows', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	h.real.resize(80, 30);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	const b = h.real.buffer.active;
	const lines = Array.from({ length: b.length }, (_, y) => readLine(b.getLine(y), h.real.cols));
	const callouts = recognize(lines).filter((p): p is Extract<Piece, { kind: 'callout' }> => p.kind === 'callout' && !p.state);
	expect(callouts.some((p) => p.rows > 2 && p.label === 'Atenção')).toBe(true);
	// Each drawing over its rows and its room, whatever window read it again: by row, as drawn in any order.
	const byRow = (a: number[], b: number[]) => a[0] - b[0];
	expect(h.figures('callout').map((d) => [d.marker.line, d.rows]).sort(byRow)).toEqual(
		callouts.map((p) => [p.line - (p.room?.above ?? 0), p.rows + (p.room?.above ?? 0) + (p.room?.below ?? 0)])
	);
});

test('after narrowing, the list of seals the terminal broke is still one drawing over all its rows', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	const [wide] = h.figures('seal').map((d) => d.rows);
	h.real.resize(60, 30);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	const b = h.real.buffer.active;
	const lines = Array.from({ length: b.length }, (_, y) => readLine(b.getLine(y), h.real.cols));
	const seals = recognize(lines).filter((p) => p.kind === 'stamp');
	expect(seals.map((p) => [p.line, p.rows])).toEqual(h.figures('seal').map((d) => [d.marker.line, d.rows]));
	expect(seals).toHaveLength(1);
	expect(seals[0].rows).toBeGreaterThan(wide);
});

test('after narrowing past the width of a table, its drawing goes and the text stays', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	expect(h.figures('table')).toHaveLength(3);
	h.real.resize(40, 30);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.figures('table')).toHaveLength(0);
	expect(h.figures('chart')).toHaveLength(2);
});

test('the alternate buffer hides the diagram and the way back shows it', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	await h.write('\x1b[?1049h');
	expect(h.drawings().map((d) => d.hidden)).toEqual([true]);
	await h.write('\x1b[?1049l');
	await vi.advanceTimersByTimeAsync(0);
	expect(h.drawings().map((d) => d.hidden)).toEqual([false]);
});

test('after narrowing, the diagram is still over its block', async () => {
	const h = harness('idle');
	await h.write(live + '\r\n'.repeat(30));
	h.layer.scan(true);
	h.real.resize(80, 30);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.drawings().map((d) => d.marker.line)).toEqual([h.rowOf('mermaid')]);
});

/** A mermaid block as Claude Code prints it, `code` rows tall: the dim word, the code, a blank row. */
const tall = (code: number) =>
	'  \x1b[2mmermaid\x1b[22m\r\n  flowchart TD\r\n' +
	Array.from({ length: code - 1 }, (_, i) => `    N${i} --> N${i + 1}\r\n`).join('') +
	'\r\n';
const lines = (word: string, n: number) => Array.from({ length: n }, (_, i) => `${word} ${i}`).join('\r\n') + '\r\n';

test('a tall diagram that crossed into the history while the session worked is drawn once it is all there', async () => {
	const h = harness('working');
	await h.write(lines('antes', 40) + tall(45));
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	// Read once with its first row well up in the history and its last on the screen: not ready yet.
	expect(h.rowOf('mermaid')).toBeLessThan(h.real.buffer.active.baseY - 12);
	expect(h.drawings()).toHaveLength(0);
	await h.write(lines('depois', 40));
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	expect(h.drawings().map((d) => d.marker.line)).toEqual([h.rowOf('mermaid')]);
});

test('a drawn tall diagram across the top of the screen survives a width change', async () => {
	const h = harness('idle');
	await h.write(lines('antes', 40) + tall(45) + lines('depois', 5));
	h.layer.scan(true);
	const head = h.rowOf('mermaid');
	expect(head).toBeLessThan(h.real.buffer.active.baseY - 12);
	expect(h.drawings()).toHaveLength(1);
	h.real.resize(100, 30);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.drawings().map((d) => d.marker.line)).toEqual([h.rowOf('mermaid')]);
});

/** A grafico block as Claude Code prints it: the dim word, the bars, a blank row. */
const chart =
	'  \x1b[2mgrafico\x1b[22m\r\n  barras min · Tempo de fila por guichê\r\n  Guichê A: 12\r\n  Guichê B: 7,5\r\n  Guichê C: 19\r\n\r\n';

test('a chart drawn on the last screen stays drawn when the terminal changes size while the session works', async () => {
	const h = harness('idle');
	await h.write(lines('antes', 10) + chart + lines('depois', 3));
	h.layer.scan(true);
	expect(h.rowOf('grafico')).toBeGreaterThanOrEqual(h.real.buffer.active.baseY);
	expect(h.figures('chart')).toHaveLength(1);
	// The session goes back to work, and the window changes size: its rows hold what they held.
	h.becomes('working');
	h.real.resize(110, 28);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([h.rowOf('grafico')]);
});

test('a drawn tall diagram across the top of the screen stays drawn through a size change while the session works', async () => {
	const h = harness('idle');
	await h.write(lines('antes', 40) + tall(45) + lines('depois', 5));
	h.layer.scan(true);
	expect(h.drawings()).toHaveLength(1);
	h.becomes('working');
	h.real.resize(110, 29);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.drawings().map((d) => d.marker.line)).toEqual([h.rowOf('mermaid')]);
});

test('a drawn piece whose rows Claude Code rewrote and wrote back while it works is drawn again', async () => {
	const h = harness('idle');
	await h.write(lines('antes', 10) + chart + lines('depois', 3));
	h.layer.scan(true);
	expect(h.figures('chart')).toHaveLength(1);
	h.becomes('working');
	const b = h.real.buffer.active;
	const up = b.baseY + b.cursorY - h.rowOf('Guichê A');
	const row = (text: string) => `\x1b[${up}A\r${text}\x1b[K\x1b[${up}B\r`;
	// A frame cut in two: the row is gone for a moment, then holds what it held.
	await h.write(row(''));
	expect(h.figures('chart')).toHaveLength(0);
	await h.write(row('  Guichê A: 12'));
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([h.rowOf('grafico')]);
});

// His scrolling (10/11): with CLAUDE_CODE_NO_FLICKER the terminal keeps no history of the
// conversation, and Claude Code scrolls its view by writing the whole screen again, each row a
// few rows up or down. The chart's rows change under it at every step of the wheel.
const chartRows = chart.split('\r\n').slice(0, -1);
/** The screen Claude Code writes: every row of the harness's 30, each in place and its end erased. */
const screenOf = (rows: string[], height = 30) =>
	Array.from({ length: height }, (_, r) => `\x1b[${r + 1};1H${rows[r] ?? ''}\x1b[K`).join('');
/** The conversation as Claude Code's view holds it, and the screen it writes when its view starts at `top`. */
const view = [...Array.from({ length: 20 }, (_, i) => `antes ${i}`), ...chartRows, ...Array.from({ length: 30 }, (_, i) => `depois ${i}`)];
const frame = (top: number) => screenOf(view.slice(top, top + 30));

test('a chart his scrolling moves a row up stays drawn through the write, on its new row', async () => {
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([h.rowOf('grafico')]);
	const before = h.rowOf('grafico');
	// One step of the wheel: the same conversation, a row further down.
	await h.write(frame(11));
	expect(h.rowOf('grafico')).toBe(before - 1);
	// No pause in between: the frame never shows the chart's raw text.
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([before - 1]);
	// And then it holds.
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([before - 1]);
});

test('a chart stays drawn through a run of wheel steps, both ways', async () => {
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	for (const top of [11, 12, 13, 12, 11, 10, 9, 8]) {
		await h.write(frame(top));
		expect(h.figures('chart').map((d) => d.marker.line), `view from ${top}`).toEqual([h.rowOf('grafico')]);
	}
});

test('a chart stays drawn through a wheel step whose screen comes in two writes', async () => {
	// The PTY hands a frame over in reads of 1024 bytes at most, and the window writes each one on
	// its own: the write that takes the chart off may not hold all its new rows yet.
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	const before = h.rowOf('grafico');
	const f = frame(11);
	// Cut in the chart's new rows: its label and title come in the first write, its bars in the second.
	const cut = f.indexOf(`\x1b[${before - 1 - h.real.buffer.active.baseY + 4};1H`);
	expect(cut).toBeGreaterThan(0);
	await h.write(f.slice(0, cut));
	await h.write(f.slice(cut));
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([before - 1]);
});

test('a chart a long wheel step moves far up the screen is found there in the write', async () => {
	// 25 rows up on a screen of 60: past the rows just above where it was.
	const tall = [...Array.from({ length: 40 }, (_, i) => `antes ${i}`), ...chartRows, ...Array.from({ length: 60 }, (_, i) => `depois ${i}`)];
	const h = harness('idle', 110, 60);
	await h.write(screenOf(tall.slice(0, 60), 60));
	h.layer.scan(true);
	const before = h.rowOf('grafico');
	await h.write(screenOf(tall.slice(25, 85), 60));
	expect(h.rowOf('grafico')).toBe(before - 25);
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([before - 25]);
});

test('a new chart that comes in the same write as a drawn one moves still waits while the session works', async () => {
	// Only a piece drawn before comes back at once: one never drawn waits for the session, as always.
	const other = ['  \x1b[2mgrafico\x1b[22m', '  barras h · Horas por dia', '  Segunda: 6', '  Terça: 7', ''];
	const conversation = [...Array.from({ length: 6 }, (_, i) => `antes ${i}`), ...chartRows];
	const h = harness('idle');
	await h.write(screenOf(conversation));
	h.layer.scan(true);
	const before = h.rowOf('grafico');
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([before]);
	h.becomes('working');
	// The view goes a row down while the answer goes on: the drawn chart moves, a new one comes in.
	await h.write(screenOf([...conversation.slice(1), 'meio 0', 'meio 1', ...other]));
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([before - 1]);
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([before - 1]);
});

// The other half of his report (10/11): scrolled down until the screen's top cuts the chart, the
// rows past the edge are not in the terminal at all, so the chart cannot be read whole there. A
// chart this scroll took off is drawn cut by the edge, from the rows it had.
test('a chart his scrolling pushes past the top of the screen stays drawn, cut by the edge', async () => {
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	const [whole] = h.figures('chart');
	expect(whole.cut).toBeUndefined();
	// Its first two rows go past the screen's top.
	await h.write(frame(22));
	const drawn = h.figures('chart');
	expect(drawn).toHaveLength(1);
	expect(drawn[0].cut).toEqual({ from: 2, rows: whole.rows });
	expect(drawn[0].rows).toBe(whole.rows - 2);
	expect(drawn[0].marker.line).toBe(h.real.buffer.active.baseY);
	expect(h.text(drawn[0].marker.line)).toContain('Guichê A');
	// Scrolled back, it is whole again, and the cut drawing went.
	await h.write(frame(10));
	expect(h.figures('chart').map((d) => [d.marker.line, d.cut])).toEqual([[h.rowOf('grafico'), undefined]]);
	// With one written row of it left on the screen, nothing is drawn: its text shows.
	await h.write(frame(24));
	expect(h.figures('chart')).toHaveLength(0);
	// Cut again, and then the screen holds something else: the cut drawing goes with its rows.
	await h.write(frame(22));
	expect(h.figures('chart')).toHaveLength(1);
	await h.write(screenOf(Array.from({ length: 30 }, (_, i) => `outro ${i}`)));
	expect(h.figures('chart')).toHaveLength(0);
});

test('a chart stays drawn, whole or cut, at every wheel step across the top edge', async () => {
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	const rows = h.figures('chart')[0].rows;
	for (const top of [18, 19, 20, 21, 22, 23, 22, 21, 20, 19]) {
		await h.write(frame(top));
		const drawn = h.figures('chart');
		expect(drawn, `view from ${top}`).toHaveLength(1);
		// The chart's label is row 20 of the conversation.
		expect(drawn[0].cut, `view from ${top}`).toEqual(top > 20 ? { from: top - 20, rows } : undefined);
	}
});

test('a cut chart scrolled back whole through a screen that comes in two writes is drawn whole in the write', async () => {
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	await h.write(frame(22));
	expect(h.figures('chart').map((d) => d.cut?.from)).toEqual([2]);
	// He stops there: the writes pause, and the cut drawing holds.
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	expect(h.figures('chart').map((d) => d.cut?.from)).toEqual([2]);
	// Back to whole, its label on the screen's first row. The first write holds its label, title and
	// first bar, over what was the cut drawing; the second, the rest.
	const f = frame(20);
	const cut = f.indexOf(`\x1b[4;1H`);
	await h.write(f.slice(0, cut));
	await h.write(f.slice(cut));
	expect(h.figures('chart').map((d) => [d.marker.line, d.cut])).toEqual([[h.rowOf('grafico'), undefined]]);
});

test('a chart that left the screen before the writes paused is not drawn cut when its last rows come back', async () => {
	// In the same scroll it is: past the top and back at once.
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	const rows = h.figures('chart')[0].rows;
	await h.write(frame(40));
	expect(h.figures('chart')).toHaveLength(0);
	await h.write(frame(23));
	expect(h.figures('chart').map((d) => d.cut)).toEqual([{ from: 3, rows }]);
	// After a pause, only what this scroll took off is looked for: its rows are text.
	const later = harness('idle');
	await later.write(frame(10));
	later.layer.scan(true);
	await later.write(frame(40));
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	await later.write(frame(23));
	expect(later.figures('chart')).toHaveLength(0);
});

test('rows at the top that end like a drawn chart and go on with other text are not drawn as it', async () => {
	// Another chart with the same last bars: drawing the old one there would show its numbers, and
	// its bars as shares of its own largest.
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	await h.write(screenOf([chartRows[3], chartRows[4], chartRows[5], 'outra resposta', ...Array.from({ length: 26 }, (_, i) => `outro ${i}`)]));
	expect(h.figures('chart')).toHaveLength(0);
});

test('two drawn charts that end alike, the row after them too, are neither drawn cut', async () => {
	const twin = [chartRows[0], chartRows[1], '  Guichê A: 99', ...chartRows.slice(3)];
	const conversation = ['antes 0', 'antes 1', ...chartRows, 'fim', 'meio 0', 'meio 1', ...twin, 'fim'];
	const h = harness('idle');
	await h.write(screenOf(conversation));
	h.layer.scan(true);
	expect(h.figures('chart')).toHaveLength(2);
	// The screen opens with the bars and blank row both end with, and the row both had after them.
	await h.write(screenOf([chartRows[3], chartRows[4], chartRows[5], 'fim', ...Array.from({ length: 26 }, (_, i) => `depois ${i}`)]));
	expect(h.figures('chart')).toHaveLength(0);
});

test('a chart an answer goes on under is found cut with the row the answer wrote after it', async () => {
	// Drawn when nothing followed it yet; then the answer goes on below, and he scrolls it up.
	const above = Array.from({ length: 20 }, (_, i) => `antes ${i}`);
	const more = Array.from({ length: 30 }, (_, i) => `mais ${i}`);
	const h = harness('idle');
	await h.write(screenOf([...above, ...chartRows]));
	h.layer.scan(true);
	expect(h.figures('chart')).toHaveLength(1);
	await h.write(screenOf([...above, ...chartRows, ...more]));
	expect(h.figures('chart')).toHaveLength(1);
	await h.write(screenOf([chartRows[3], chartRows[4], chartRows[5], ...more]));
	expect(h.figures('chart').map((d) => d.cut?.from)).toEqual([3]);
});

test('a chart never drawn whole is not drawn cut', async () => {
	// One whose last rows the screen opens with while the answer is written: nothing of it was drawn.
	const h = harness('working');
	await h.write(frame(23));
	await vi.advanceTimersByTimeAsync(WRITE_PAUSE);
	expect(h.figures('chart')).toHaveLength(0);
});

test("writes that leave the screen's top alone keep one cut drawing", async () => {
	// A spinner at the screen's bottom writes all along while the chart sits cut at the top.
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	await h.write(frame(22));
	for (let i = 0; i < 5; i++) await h.write(`\x1b[30;1Hspinner ${i}\x1b[K`);
	expect(h.figures('chart').map((d) => d.cut?.from)).toEqual([2]);
});

test('two alike charts a wheel step moves through a screen in two writes are both drawn in the write', async () => {
	// The same chart twice on the screen: the first one found again does not end the look for the second.
	const conversation = ['antes 0', 'antes 1', 'antes 2', ...chartRows, ...Array.from({ length: 6 }, (_, i) => `meio ${i}`), ...chartRows, ...Array.from({ length: 20 }, (_, i) => `depois ${i}`)];
	const h = harness('idle');
	await h.write(screenOf(conversation));
	h.layer.scan(true);
	const before = h.figures('chart').map((d) => d.marker.line);
	expect(before).toHaveLength(2);
	const f = screenOf(conversation.slice(1));
	// Cut in the second chart's new rows: the first one is whole in the first write, the second in the second.
	const cut = f.indexOf(`\x1b[${before[1] - 1 - h.real.buffer.active.baseY + 4};1H`);
	expect(cut).toBeGreaterThan(0);
	await h.write(f.slice(0, cut));
	await h.write(f.slice(cut));
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual(before.map((l) => l - 1));
});

test('a size change takes a cut chart off', async () => {
	const h = harness('idle');
	await h.write(frame(10));
	h.layer.scan(true);
	await h.write(frame(22));
	expect(h.figures('chart').map((d) => d.cut?.from)).toEqual([2]);
	h.real.resize(110, 28);
	expect(h.figures('chart')).toHaveLength(0);
});

test('a piece a size change took off whose rows changed since waits for the session to stop', async () => {
	const h = harness('idle');
	await h.write(lines('antes', 10) + chart + lines('depois', 3));
	h.layer.scan(true);
	expect(h.figures('chart')).toHaveLength(1);
	h.becomes('working');
	h.real.resize(110, 28);
	// Claude Code redraws the screen at the new size: the chart's rows hold another chart now.
	const b = h.real.buffer.active;
	const up = b.baseY + b.cursorY - h.rowOf('Guichê A');
	await h.write(`\x1b[${up}A\r  Guichê Z: 99\x1b[K\x1b[${up}B\r`);
	await vi.advanceTimersByTimeAsync(SETTLE_MS + 200);
	expect(h.figures('chart')).toHaveLength(0);
	h.becomes('idle');
	h.layer.scan();
	expect(h.figures('chart').map((d) => d.marker.line)).toEqual([h.rowOf('grafico')]);
});

test('a Bash call has its box on every row and its words in color, a program after its new line', async () => {
	const h = harness('idle');
	await h.write(live);
	h.layer.scan(true);
	const y = h.rowOf("Bash(printf 'um");
	const at = (row: number) => h.alive().filter((d) => d.marker.line === row);
	for (const row of [y, y + 1])
		expect(at(row).filter((d) => d.options.backgroundColor === PIECE_COLORS.box).map((d) => [d.options.x, d.options.width])).toEqual([[1, 109]]);
	const programs = (row: number) => at(row).filter((d) => d.options.foregroundColor === WORD_COLORS.program).map((d) => d.options.x);
	expect(programs(y)).toEqual([7]);
	expect(programs(y + 1)).toEqual([6]);
});

test('a command inside a callout is drawn in it with the terminal word and its own copy button, and nothing is over or under its row', async () => {
	const h = harness('idle');
	await h.write(live);
	h.layer.scan(true);
	const y = h.rowOf('mcp-hub restart');
	const over = h.figures('callout').filter((d) => d.marker.line <= y && y < d.marker.line + d.rows);
	expect(over).toHaveLength(1);
	const el = element('div');
	over[0].build(el as unknown as HTMLElement, ITEM);
	expect(all(el, 'code').map((c) => c.textContent)).toEqual(['make -C ~/workspace/infra/mcp-hub restart']);
	const buttons = all(el, 'button');
	// Mutation: the layer hands the callout no take -> the card's command has copiar alone.
	expect(buttons.map((b) => b.textContent)).toEqual(['terminal', 'copiar']);
	expect([...buttons[0].classes]).toEqual(['copy', 'act', 'take']);
	buttons[0].listeners.click[0]({ stopPropagation() {} });
	// The fixture's own command, as the card drew it, with no `!` to take off.
	expect(h.taken).toEqual([all(el, 'code')[0].textContent]);
	expect(h.buttons().filter((b) => b.marker.line === y)).toEqual([]);
	expect(h.alive().filter((d) => d.marker.line === y)).toEqual([]);
	// With no take handed, the card's command has copiar alone, as before.
	const bare = harness('idle', 110, 30, 10000, { take: false });
	await bare.write(live);
	bare.layer.scan(true);
	const card = element('div');
	bare.figures('callout').find((d) => d.marker.line <= y && y < d.marker.line + d.rows)!.build(card as unknown as HTMLElement, ITEM);
	expect(all(card, 'button').map((b) => b.textContent)).toEqual(['copiar']);
});

test('no two decorations give one cell the same color or background', async () => {
	const h = harness('idle');
	await h.write(live);
	h.layer.scan(true);
	const seen = new Set<string>();
	for (const d of h.alive())
		for (const prop of ['foregroundColor', 'backgroundColor'] as const) {
			if (!d.options[prop]) continue;
			for (let x = d.options.x ?? 0; x < (d.options.x ?? 0) + (d.options.width ?? 1); x++) {
				const key = `${prop} ${d.marker.line} ${x}`;
				expect(seen.has(key), key).toBe(false);
				seen.add(key);
			}
		}
});

test('a file alone on its row has Finder and copiar over it, and Finder asks the window for its path (10/11)', async () => {
	const h = harness('idle', 80);
	// Inline code in the palette's 12, as the Leitura theme paints it, between blank rows.
	await h.write('\r\n  \x1b[94m/tmp/entrega/relatorio-final.pdf\x1b[39m\r\n\r\n  depois\r\n');
	h.layer.scan(true);
	const [over] = h.buttons();
	expect(over.copy).toBe('/tmp/entrega/relatorio-final.pdf');
	const el = element('div');
	over.build(el as unknown as HTMLElement, ITEM);
	const buttons = all(el, 'button');
	expect(buttons.map((b) => b.textContent)).toEqual(['Finder', 'copiar']);
	buttons[0].listeners.click[0]({ stopPropagation() {} });
	expect(h.asked).toEqual([{ kind: 'reveal', path: '/tmp/entrega/relatorio-final.pdf' }]);
});

test('a command alone on its row has terminal and copiar, and terminal takes its text', async () => {
	const h = harness('idle', 80);
	await h.write('\r\n  \x1b[94mmake -C ~/x install\x1b[39m\r\n\r\n  depois\r\n');
	h.layer.scan(true);
	const [over] = h.buttons();
	const el = element('div');
	over.build(el as unknown as HTMLElement, ITEM);
	const buttons = all(el, 'button');
	expect(buttons.map((b) => b.textContent)).toEqual(['terminal', 'copiar']);
	expect(buttons.map((b) => [...b.classes])).toEqual([['copy', 'act', 'take'], ['copy']]);
	// At the second button's place, before copiar's (80 columns: 64 and 72).
	expect(buttons.map((b) => b.style.left)).toEqual(['calc(var(--cell) * 64)', 'calc(var(--cell) * 72)']);
	buttons[0].listeners.click[0]({ stopPropagation() {} });
	expect(h.taken).toEqual(['make -C ~/x install']);
	expect(h.asked).toEqual([]);
});

test('the terminal word takes the text takeText gives, never the copy', async () => {
	const h = harness('idle', 80);
	await h.write('\r\n  \x1b[94m! make -C ~/x install\x1b[39m\r\n\r\n  depois\r\n');
	h.layer.scan(true);
	const [over] = h.buttons();
	expect(over.copy).toBe('! make -C ~/x install');
	const el = element('div');
	over.build(el as unknown as HTMLElement, ITEM);
	all(el, 'button')[0].listeners.click[0]({ stopPropagation() {} });
	// Mutation: the click takes `c.copy` -> the `!` reaches zsh, which reads it as history.
	expect(h.taken).toEqual(['make -C ~/x install']);
});

test('with no take handed, a command alone on its row has copiar alone', async () => {
	const h = harness('idle', 80, 30, 10000, { take: false });
	await h.write('\r\n  \x1b[94mmake -C ~/x install\x1b[39m\r\n\r\n  depois\r\n');
	h.layer.scan(true);
	const [over] = h.buttons();
	const el = element('div');
	over.build(el as unknown as HTMLElement, ITEM);
	expect(all(el, 'button').map((b) => b.textContent)).toEqual(['copiar']);
	expect(h.taken).toEqual([]);
});

test('a layer handed a take and no ask still has the terminal word, and a file there has copiar alone', async () => {
	const h = harness('idle', 80, 30, 10000, { ask: false });
	await h.write('\r\n  \x1b[94mmake -C ~/x install\x1b[39m\r\n\r\n  \x1b[94m/tmp/entrega/relatorio-final.pdf\x1b[39m\r\n\r\n  depois\r\n');
	h.layer.scan(true);
	const words = h.buttons().map((over) => {
		const el = element('div');
		over.build(el as unknown as HTMLElement, ITEM);
		return all(el, 'button').map((b) => b.textContent);
	});
	// Mutation: the second button only with an ask -> the terminal's word needs a Finder to show.
	expect(words).toEqual([['terminal', 'copiar'], ['copiar']]);
});

test('the terminal word of an item built once takes nothing more until the answer, through a hide and a show', async () => {
	const h = harness('idle', 80);
	let answer: (v: string | null) => void = () => {};
	h.answers(() => new Promise((resolve) => (answer = resolve)));
	await h.write('\r\n  \x1b[94mmake -C ~/x install\x1b[39m\r\n\r\n  depois\r\n' + '\r\n'.repeat(30));
	h.layer.scan(true);
	const [over] = h.buttons();
	const el = element('div');
	over.build(el as unknown as HTMLElement, ITEM);
	const first = all(el, 'button')[0].listeners.click[0]({ stopPropagation() {} });
	await h.write('\x1b[?1049h');
	expect(h.buttons().map((d) => d.hidden)).toEqual([true]);
	await h.write('\x1b[?1049l');
	await vi.advanceTimersByTimeAsync(0);
	// The same item, shown again: nothing was made anew.
	expect(h.buttons()).toHaveLength(1);
	expect(h.buttons()[0]).toBe(over);
	expect(over.hidden).toBe(false);
	all(el, 'button')[0].listeners.click[0]({ stopPropagation() {} });
	// Its build drawn again on another element shares the act, and the act's guard.
	const again = element('div');
	over.build(again as unknown as HTMLElement, ITEM);
	all(again, 'button')[0].listeners.click[0]({ stopPropagation() {} });
	expect(h.taken).toEqual(['make -C ~/x install']);
	answer('O terminal está ocupado.');
	await first;
	all(el, 'button')[0].listeners.click[0]({ stopPropagation() {} });
	expect(h.taken).toEqual(['make -C ~/x install', 'make -C ~/x install']);
});

test('an open of one target has abrir and copiar over it, and abrir asks the window for the target, never the text', async () => {
	const h = harness('idle', 80);
	await h.write('\r\n  \x1b[94mopen ~/entrega/relatorio-final.pdf\x1b[39m\r\n\r\n  depois\r\n');
	h.layer.scan(true);
	const [over] = h.buttons();
	const el = element('div');
	over.build(el as unknown as HTMLElement, ITEM);
	const buttons = all(el, 'button');
	expect(buttons.map((b) => b.textContent)).toEqual(['abrir', 'copiar']);
	buttons[0].listeners.click[0]({ stopPropagation() {} });
	expect(h.asked).toEqual([{ kind: 'open', target: '~/entrega/relatorio-final.pdf' }]);
});

test('a Para você drawn is reported once, and not again when its rows are written again', async () => {
	const h = harness('idle', 60, 20);
	const yours = '\r\n  \x1b[2m▎ \x1b[1;3mPara você:\x1b[22m Reiniciar o hub.\r\n  \x1b[2;23m▎\r\n  ▎ \x1b[22m\x1b[94mmake -C ~/x restart\x1b[39m\x1b[m\r\n\r\n';
	await h.write(yours);
	h.layer.scan();
	expect(h.requests).toEqual([{ tone: 'yours', title: 'Reiniciar o hub.', commands: ['make -C ~/x restart'] }]);
	// The same rows written again, as the screen a reconnect redraws.
	const y = h.rowOf('Para você');
	await h.write(`\x1b[${y + 1};1H\x1b[2K  \x1b[2m▎ \x1b[1;3mPara você:\x1b[22m Reiniciar o hub.\x1b[m\x1b[${y + 5};1H`);
	h.layer.scan();
	expect(h.requests).toHaveLength(1);
});

test('a callout drawn again with its command in color is reported again, with the command', async () => {
	const h = harness('idle', 60, 20);
	await h.write('\r\n  \x1b[2m▎ \x1b[1;3mPara você:\x1b[22m Reiniciar o hub.\r\n  \x1b[2;23m▎\r\n  ▎ \x1b[22mmake -C ~/x restart\x1b[m\r\n\r\n');
	h.layer.scan();
	const y = h.rowOf('make -C ~/x restart');
	await h.write(`\x1b[${y + 1};5H\x1b[94mmake -C ~/x restart\x1b[39m\x1b[${y + 3};1H`);
	h.layer.scan();
	expect(h.requests.map((r) => r.commands)).toEqual([[], ['make -C ~/x restart']]);
});

test('an Atenção is drawn and never reported as a request by the window', async () => {
	const h = harness('idle', 60, 20);
	await h.write('\r\n  \x1b[2m▎ \x1b[1;3mAtenção:\x1b[22m O disco está quase cheio.\x1b[m\r\n\r\n');
	h.layer.scan();
	expect(h.requests.filter((r) => r.tone === 'yours' || r.tone === 'decision')).toEqual([]);
});

test('a callout not drawn yet, its session at work, is not reported', async () => {
	const h = harness('working', 60, 20);
	await h.write('\r\n  \x1b[2m▎ \x1b[1;3mPara você:\x1b[22m Reiniciar o hub.\x1b[m\r\n\r\n');
	h.layer.scan();
	expect(h.requests).toEqual([]);
});


// The terminal and the reading scroll as one (his call of 01/11, path B: the session keeps its
// history in the xterm). Each turn of the reading is found in the terminal by the line of his
// message (never the input box at the foot, which may hold an old question as a suggestion), and
// the two scrolls are one line of points through those anchors: piecewise linear between them, from
// the turn before the first (the terminal keeps only the end of a long conversation) and to the end
// after the last. With no anchor, all the terminal holds lies on the last turn.
// The pane under the pointer leads and the other follows; what the follower does in return is
// its echo, and is ignored. A full screen (the alternate buffer) keeps no history, so it never
// syncs, and neither does a session with no page in the column.
// Only the Conversa told its turns, and it left the column on 06/11 (his call): with no page that
// tells them, nothing here runs until one does.

import type { PageTurn, PageView } from './column';

/** How much of his message, from its start, finds its line in the terminal. */
export const ANCHOR_CHARS = 24;
/** The prompt mark Claude Code puts before his message, and the spaces after it. */
const PROMPT = /^\s*[>❯]\s*/;
/**
 * The input box at the foot of the buffer: the mark and a no-break space, where a sent message has
 * the mark and a plain space. What stands in it is a draft, or an old question of his greyed in as a
 * suggestion, never a turn (all the sessions of 02/11).
 */
const INPUT_BOX = /^\s*[>❯] /;

/** What the sync reads of an xterm buffer. */
export interface BufferLike {
	length: number;
	getLine(y: number): { translateToString(trimRight?: boolean): string } | undefined;
}

/**
 * Every line of a buffer, whole, for `anchors`: his messages and the blocks of the answers are most
 * of them. The sync reads the buffer again only when it changed.
 */
export function bufferLines(buffer: BufferLike): string[] {
	const lines: string[] = [];
	for (let y = 0; y < buffer.length; y++) lines.push(buffer.getLine(y)?.translateToString(true) ?? '');
	return lines;
}

const collapse = (text: string) => text.replace(/\s+/g, ' ').trim();
const squash = (text: string) => text.replace(/\s+/g, '');

/**
 * A place found in the terminal: the line of his message with the turn's top in the page, or the
 * start or the end of a block of the agent's text (`block`) with where it starts or ends in the page.
 */
export interface Anchor {
	id: string;
	line: number;
	top: number;
	block?: true;
}

/** What starts a block in the terminal: the answer's mark, a list's marker or a quote's bar. */
const BLOCK_LEAD = /^\s*(?:⏺\s*)?(?:[-*•]\s+|\d+[.)]\s+|[│▎>]\s*)?/;
/** A line that ends the block above it: blank, or another start (a mark, a list item, a step's result, a turn's end, his message). */
const BLOCK_END = /^\s*$|^\s*(?:[⏺⎿✻❯]|[-*•]\s|\d+[.)]\s)/;

/** Where the block that starts at `y` ends: the first line after it that ends it, or `to`. */
function blockEnd(lines: readonly string[], y: number, to: number): number {
	let end = y + 1;
	while (end < to && !BLOCK_END.test(lines[end])) end++;
	return end;
}

/** How much of a block, read without spaces from the line it may start on, the search keeps. */
const BLOCK_READ = 120;

/**
 * Everything the page told, in its order, found in the terminal from the newest and only upward: for
 * each turn its message and then the blocks of its answers (a paragraph, a heading, a list item). His
 * message is the line whose text after the prompt mark starts with the first `ANCHOR_CHARS` of it; a
 * shorter one ("feito", "siga") must be the whole line, or it would take the line of a longer one
 * that starts with it. A block is the line its text starts on, read to the block's end without the
 * spaces (a history written at another width comes back cut inside words), and gives two places: its
 * start and its end. From the newest, because the terminal keeps the end of the conversation: what it
 * holds is the newest of what the page has, and a message he asked again is its newest turn there.
 * What is not found (compacted, older than what the terminal was given back, or never typed in it,
 * like a message sent from the page) is skipped, and what comes before it is looked for above the
 * last found. The anchors come back in the buffer's order.
 */
export function anchors(lines: readonly string[], turns: readonly PageTurn[]): Anchor[] {
	// Each line's block, read once: the search tries every line for every block.
	const read = lines.map((line, y) =>
		line.trim() ? squash([line.replace(BLOCK_LEAD, ''), ...lines.slice(y + 1, blockEnd(lines, y, lines.length))].join('')).slice(0, BLOCK_READ) : ''
	);
	const found: Anchor[] = [];
	let below = lines.length;
	for (let i = turns.length - 1; i >= 0; i--) {
		const turn = turns[i];
		const blocks = turn.blocks ?? [];
		for (let j = blocks.length - 1; j >= 0; j--) {
			const whole = squash(blocks[j].text);
			const start = whole.slice(0, ANCHOR_CHARS);
			if (!start) continue;
			const short = whole.length <= ANCHOR_CHARS;
			for (let y = below - 1; y >= 0; y--) {
				if (!read[y] || (short ? read[y] !== whole : !read[y].startsWith(start))) continue;
				const end = blockEnd(lines, y, below);
				found.unshift(
					{ id: turn.id, line: y, top: blocks[j].top, block: true },
					{ id: turn.id, line: end, top: blocks[j].top + blocks[j].height, block: true }
				);
				below = y;
				break;
			}
		}
		const whole = collapse(turn.ask);
		const start = whole.slice(0, ANCHOR_CHARS).trimEnd();
		if (!start) continue;
		const short = whole.length <= ANCHOR_CHARS;
		for (let y = below - 1; y >= 0; y--) {
			const mark = PROMPT.exec(lines[y]);
			if (!mark || INPUT_BOX.test(lines[y])) continue;
			const text = collapse(lines[y].slice(mark[0].length));
			if (short ? text !== whole : !text.startsWith(start)) continue;
			found.unshift({ id: turn.id, line: y, top: turn.top });
			below = y;
			break;
		}
	}
	// A block's end is often where the next one starts: one place, not two.
	return found.filter((a, k) => k === 0 || a.line !== found[k - 1].line || a.top !== found[k - 1].top);
}

/** How far each side can scroll: the buffer and the screen, the page and its window on screen. */
export interface Extent {
	/** Lines in the buffer, history and screen, and the rows on screen. */
	lines: number;
	rows: number;
	/** The page's scroll height, its height on screen and what its sticky top covers. */
	height: number;
	view: number;
	covered: number;
}

/** A place of the terminal's scroll (its first line on screen) and the page's (its scrollTop) at once. */
export interface Point {
	line: number;
	top: number;
}

/**
 * The scroll of the two as one line: through each anchor with its turn on top of both (in the page,
 * under the sticky top), to both ends. The terminal keeps only the end of a long conversation, so
 * its first line is not the page's: before the first anchor it is the end of the turn before that
 * one, and with no anchor at all, all of it came after the last turn the page has. Each point is held
 * inside both ends and never before the one before it, so the map never folds back. With no turn
 * there is no map.
 */
export function syncPoints(found: readonly Anchor[], extent: Extent, turns: readonly PageTurn[]): Point[] {
	if (!turns.length) return [];
	const lastLine = Math.max(0, extent.lines - extent.rows);
	const lastTop = Math.max(0, extent.height - extent.view);
	const under = (top: number) => Math.max(0, Math.min(lastTop, top - extent.covered));
	// Before his message the terminal holds the turn before it; before a block, the block's own turn.
	const first = found[0];
	const at = first ? turns.findIndex((t) => t.id === first.id) : turns.length;
	const from = first?.block ? at : at - 1;
	const start = from >= 0 && from < turns.length ? under(turns[from].top) : 0;
	const points: Point[] = [{ line: 0, top: start }];
	for (const a of found) {
		const before = points[points.length - 1];
		points.push({
			line: Math.max(before.line, Math.min(lastLine, a.line)),
			top: Math.max(before.top, under(a.top))
		});
	}
	points.push({ line: lastLine, top: Math.max(points[points.length - 1].top, lastTop) });
	// Two places on one line (a block's end and the next one's start, a margin apart): the later one,
	// so the block that starts there is on top. Two lines on one place stay: there the reading waits.
	return points.filter((p, k) => k === points.length - 1 || points[k + 1].line !== p.line);
}

/**
 * The joint scroll, at one place. Off from 02/11 16:40 until the blocks: with his messages alone the
 * two did not move as one ("aqui vai mais rápido do que na leitura"), because between two of them the
 * terminal holds every tool call the reading folds into "os passos". On again with every block of the
 * agent's text as a place, and only for a page that tells its blocks (duck-os #149).
 */
export const JOINT_SCROLL = true;

/** What the sheet says over a terminal in full screen, which keeps no history to follow. */
export const FULL_SCREEN_LINE =
	'Em tela cheia, a leitura não acompanha a rolagem. Encerre e retome a sessão para sair dela.';

/** The line for a wheel over the terminal: only when it is in full screen and the page told turns to follow. */
export const fullScreenLine = (normal: boolean | null, told: boolean) =>
	normal === false && told ? FULL_SCREEN_LINE : null;

function along(points: readonly Point[], from: keyof Point, to: keyof Point, value: number): number {
	const first = points[0];
	const last = points[points.length - 1];
	if (!first || value <= first[from]) return first?.[to] ?? 0;
	if (value >= last[from]) return last[to];
	for (let i = 1; i < points.length; i++) {
		const [a, b] = [points[i - 1], points[i]];
		if (value > b[from]) continue;
		const span = b[from] - a[from];
		return span > 0 ? a[to] + ((b[to] - a[to]) * (value - a[from])) / span : a[to];
	}
	return last[to];
}

/** The page's scrollTop for the terminal's first line on screen. */
export const pageTopFor = (line: number, points: readonly Point[]) => along(points, 'line', 'top', line);

/** The terminal's first line on screen for the page's scrollTop. */
export const lineFor = (top: number, points: readonly Point[]) => along(points, 'top', 'line', top);

export type Side = 'terminal' | 'column';

/** The chosen session's terminal, as the sync reads and moves it; read again at each use. */
export interface TerminalPort {
	/** Whether this is the normal buffer: a full screen (the alternate one) keeps no history. */
	normal: boolean;
	/** Lines in the buffer, history and screen; the rows and columns on screen. */
	length: number;
	rows: number;
	cols: number;
	/** The buffer line at the top of the screen. */
	top: number;
	/** The first line kept: when the history is trimmed it changes, and the anchors with it. */
	first: string;
	/** Every line of the buffer; one that cannot start his message may come back empty. */
	lines(): string[];
	scrollToLine(line: number): void;
}

export interface SyncDeps {
	/** The chosen session's terminal, or none. */
	terminal(): TerminalPort | null;
	/** Puts the page at a place of its scroll. */
	scrollPage(top: number): void;
	/** Runs on the next frame; tests run it at once. */
	frame?(run: () => void): void;
}

export function createSync(deps: SyncDeps) {
	const frame = deps.frame ?? ((run: () => void) => void requestAnimationFrame(run));
	let leader: Side | null = null;
	let turns: readonly PageTurn[] | null = null;
	let height = 0;
	/** Where the page stands, told after its turns: a view from before them is from another page. */
	let view: PageView | null = null;
	/**
	 * The page's scrollTop as last told, kept across its re-measures: a view at the same place says the
	 * page did not move, so the terminal stays where he took it (typing takes it to its end).
	 */
	let told: number | null = null;
	let found: { turns: readonly PageTurn[]; key: string; anchors: Anchor[] } | null = null;
	let waiting = false;
	/**
	 * A page that has not stood anywhere yet: a session chosen again, whose terminal kept its place
	 * while the page opens at its end. Its first view goes where the terminal stands, whoever leads.
	 */
	let fresh = true;

	/**
	 * The terminal, if both sides have told enough to sync and it keeps a history. A page from before
	 * the blocks tells only his messages, and that scroll is the one he refused: it is not synced.
	 */
	function port(): TerminalPort | null {
		if (!turns || !view || !turns.some((t) => t.blocks)) return null;
		const terminal = deps.terminal();
		return terminal?.normal ? terminal : null;
	}

	function extent(terminal: TerminalPort, page: PageView): Extent {
		return { lines: terminal.length, rows: terminal.rows, height, view: page.height, covered: page.covered };
	}

	/** The points through the anchors; the buffer is read again only when it or the turns changed. */
	function points(terminal: TerminalPort, page: PageView): Point[] {
		const key = `${terminal.length}:${terminal.cols}:${terminal.first}`;
		if (!found || found.turns !== turns || found.key !== key) {
			found = { turns: turns ?? [], key, anchors: anchors(terminal.lines(), turns ?? []) };
		}
		return syncPoints(found.anchors, extent(terminal, page), turns ?? []);
	}

	/** Where the page stands for the terminal's place; null with no anchor to go by. */
	function pageTop(terminal: TerminalPort, page: PageView): number | null {
		const end = Math.max(0, terminal.length - terminal.rows);
		// At its end (an answer streaming in) the page goes to its end, with no anchor to find.
		const map = terminal.top >= end ? null : points(terminal, page);
		if (map && !map.length) return null;
		return Math.round(map ? pageTopFor(terminal.top, map) : Math.max(0, height - page.height));
	}

	function followTerminal() {
		waiting = false;
		const terminal = port();
		if (leader !== 'terminal' || !terminal || !view) return;
		const top = pageTop(terminal, view);
		if (top !== null && top !== Math.round(view.top)) deps.scrollPage(top);
	}

	/**
	 * A new page's first view: it goes where the terminal stands, when the terminal kept a place above
	 * its end; at its end, the page stays where it opened (the duck-os opens it at its end). False until
	 * both sides told.
	 */
	function settle(page: PageView): boolean {
		const terminal = port();
		if (!terminal) return false;
		if (terminal.top >= Math.max(0, terminal.length - terminal.rows)) return true;
		const top = pageTop(terminal, page);
		if (top !== null && top !== Math.round(page.top)) {
			deps.scrollPage(top);
			// The page answers from there: that is not a move of its own, and it is not sent again.
			told = top;
			view = { ...page, top };
		}
		return true;
	}

	function followPage(page: PageView) {
		const terminal = port();
		const last = height - page.height;
		// A page that fits on screen has no place to say.
		if (leader !== 'column' || !terminal || last <= 0) return;
		const end = Math.max(0, terminal.length - terminal.rows);
		// At its end (a pixel short of it, on a fractional scroll) the terminal goes to its end too.
		const map = page.top >= last - 1 ? null : points(terminal, page);
		if (map && !map.length) return;
		const line = map ? Math.round(lineFor(page.top, map)) : end;
		if (line !== terminal.top) terminal.scrollToLine(line);
	}

	return {
		/** The pointer went into a pane: that one leads. */
		lead(side: Side) {
			leader = side;
		},
		/** A go was sent: the page moves, and the terminal follows it until the pointer says otherwise. */
		went() {
			leader = 'column';
		},
		/** Another page, or none: nothing syncs until the new one tells its turns and where it stands. */
		reset() {
			turns = null;
			view = null;
			told = null;
			height = 0;
			found = null;
			fresh = true;
		},
		turns(list: readonly PageTurn[], scrollHeight: number) {
			turns = list;
			height = scrollHeight;
			view = null;
		},
		/** Where the page stands: the terminal follows it only when it moved. */
		view(page: PageView) {
			const moved = page.top !== told;
			told = page.top;
			view = page;
			if (fresh) {
				fresh = !settle(page);
				return;
			}
			if (moved) followPage(page);
		},
		/** The chosen terminal scrolled: the page follows once a frame, where it ended. */
		terminalScrolled() {
			if (leader !== 'terminal' || waiting) return;
			waiting = true;
			frame(followTerminal);
		}
	};
}

export type Sync = ReturnType<typeof createSync>;

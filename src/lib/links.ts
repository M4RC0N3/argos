// What Cmd+click on a terminal line opens. Claude Code writes its links as plain text here (it marks
// them with OSC 8 only for the terminals it knows by TERM_PROGRAM), so the window finds them in the
// line itself: a web address, or a file path with an optional `:line`. Where a path opens is the
// shell's to decide (`argos_core::link`).

export type Link =
	| { kind: 'url'; url: string }
	| { kind: 'path'; path: string; line: number | null }
	/** A path to show where it is, selected in the Finder and never opened. */
	| { kind: 'reveal'; path: string }
	/** The one target of an `open` command of an answer, as written: the shell decides what opens. */
	| { kind: 'open'; target: string }
	/** A picture's path to show in a tab of the reading column (its "ver"): the shell decides whether it may. */
	| { kind: 'picture'; path: string };

const WEB_ADDRESS = /https?:\/\/[^\s<>"'`│┃]+/g;
/** What ends a sentence and is never the last character of a link. */
const TRAILING = /[.,;:!?)\]}'"]+$/;
/** What a path never spans: blanks, quotes, brackets and the box drawing Claude Code frames with. */
const BREAK = /[\s"'`<>()[\]{}│┃|,;]/u;
const PATH_CHARS = /^[\p{L}\p{N}_.@+~\-/]+$/u;
const EXTENSION = /\.[\p{L}\p{N}]{1,8}$/u;

/** A link and where it is in its line: `start` to `end`, exclusive. */
export type LinkSpan = { link: Link; start: number; end: number };

/** The link that covers `index` in a line of text, or null. */
export function linkAt(text: string, index: number): Link | null {
	return linkSpanAt(text, index)?.link ?? null;
}

/** The link that covers `index` in a line of text, with where it starts and ends. */
export function linkSpanAt(text: string, index: number): LinkSpan | null {
	if (index < 0 || index >= text.length) return null;
	for (const m of text.matchAll(WEB_ADDRESS)) {
		const url = m[0].replace(TRAILING, '');
		const start = m.index ?? 0;
		if (index >= start && index < start + url.length)
			return { link: { kind: 'url', url }, start, end: start + url.length };
	}
	return pathAt(text, index);
}

function pathAt(text: string, index: number): LinkSpan | null {
	if (BREAK.test(text[index])) return null;
	let start = index;
	while (start > 0 && !BREAK.test(text[start - 1])) start--;
	let end = index + 1;
	while (end < text.length && !BREAK.test(text[end])) end++;
	const token = text.slice(start, end).replace(TRAILING, '');
	if (index >= start + token.length) return null;
	const m = /^(.*?)(?::(\d+)(?::\d+)?)?$/u.exec(token);
	const path = m?.[1] ?? '';
	if (!isPath(path)) return null;
	const link: Link = { kind: 'path', path, line: m?.[2] ? Number(m[2]) : null };
	return { link, start, end: start + token.length };
}

/**
 * Absolute, from the home or from `./` and `../` counts as is; a bare relative path only with an
 * extension on its last part, so "e/ou" and "3/4" stay words.
 */
export function isPath(path: string): boolean {
	if (!PATH_CHARS.test(path) || !/[\p{L}\p{N}]/u.test(path)) return false;
	if (path.startsWith('/') || path.startsWith('~/') || path.startsWith('./') || path.startsWith('../'))
		return true;
	return path.includes('/') && EXTENSION.test(path.replace(/\/+$/, ''));
}

/** The rows of a terminal buffer, as xterm.js gives them. */
export interface BufferRows {
	getLine(y: number): { isWrapped: boolean; translateToString(trimRight?: boolean): string } | undefined;
}

/**
 * The whole line row `y` belongs to (a long line wraps over several rows, each marked as the
 * continuation of the one above), the row it starts on and where cell `col` of row `y` falls in it.
 */
export function lineAround(
	buffer: BufferRows,
	y: number,
	col: number,
	cols: number
): { text: string; index: number; first: number } {
	let first = y;
	while (first > 0 && buffer.getLine(first)?.isWrapped) first--;
	let text = '';
	for (let row = first; ; row++) {
		const line = buffer.getLine(row);
		if (!line || (row > first && !line.isWrapped)) break;
		text += line.translateToString(false);
	}
	return { text, index: (y - first) * cols + col, first };
}

/** The cells a span of a line covers, row by row, counted from the line's first row. */
export function spanRows(start: number, end: number, cols: number): { row: number; col: number; length: number }[] {
	const rows: { row: number; col: number; length: number }[] = [];
	for (let at = start; at < end; ) {
		const row = Math.floor(at / cols);
		const col = at % cols;
		const length = Math.min(end - at, cols - col);
		rows.push({ row, col, length });
		at += length;
	}
	return rows;
}

/** A link Claude Code marked (OSC 8): a file URL of this machine as its path, a web address as is. */
export function oscLink(uri: string): Link | null {
	let url: URL;
	try {
		url = new URL(uri);
	} catch {
		return null;
	}
	if (url.protocol === 'http:' || url.protocol === 'https:') return { kind: 'url', url: uri };
	if (url.protocol === 'file:' && (url.hostname === '' || url.hostname === 'localhost'))
		return { kind: 'path', path: decodeURIComponent(url.pathname), line: null };
	return null;
}

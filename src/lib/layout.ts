// The window's arrangement: the rail hidden or not and where the divider stands, remembered per
// Mac. A convenience, never state of a session: whatever goes wrong with it costs only the memory.

export interface Layout {
	railHidden: boolean;
	/** The terminal's width as a share of the window; null is the default of the page's grid. */
	terminalShare: number | null;
}

export const DEFAULT_LAYOUT: Layout = { railHidden: false, terminalShare: null };
export const LAYOUT_KEY = 'argos.layout';

/** The floors of the two columns; the grid in `+page.svelte` holds the same two at any window size. */
export const TERMINAL_MIN = 480;
export const READING_MIN = 360;
/** The spine between them, and the window's margin; `+page.svelte` draws the same two. */
export const SPINE_WIDTH = 52;
export const WINDOW_MARGIN = 10;
/** How far an arrow key moves the divider. */
export const NUDGE_PX = 24;
/** How long a resize has to stop before the sessions hear of it. */
export const SETTLE_MS = 120;

export type LayoutStore = Pick<Storage, 'getItem' | 'setItem'>;

/** The terminal's width for a place of the divider: `left` is where the terminal starts. */
export function clampTerminal(width: number, left: number, windowWidth: number): number {
	const ceiling = windowWidth - left - SPINE_WIDTH - READING_MIN - WINDOW_MARGIN;
	return Math.max(TERMINAL_MIN, Math.min(width, ceiling));
}

export const shareOf = (width: number, windowWidth: number) => width / windowWidth;

export function loadLayout(store: LayoutStore): Layout {
	try {
		const kept = JSON.parse(store.getItem(LAYOUT_KEY) ?? 'null');
		if (typeof kept !== 'object' || kept === null) return DEFAULT_LAYOUT;
		const { railHidden, terminalShare } = kept;
		if (typeof railHidden !== 'boolean') return DEFAULT_LAYOUT;
		if (terminalShare === null) return { railHidden, terminalShare };
		const share = typeof terminalShare === 'number' && terminalShare > 0 && terminalShare < 1;
		return share ? { railHidden, terminalShare } : DEFAULT_LAYOUT;
	} catch {
		return DEFAULT_LAYOUT;
	}
}

export function saveLayout(layout: Layout, store: LayoutStore): void {
	try {
		store.setItem(LAYOUT_KEY, JSON.stringify(layout));
	} catch {
		// A storage that refuses: the arrangement lasts until the window closes.
	}
}

/** The rail comes back by itself while it has a line nothing else says (spec §8.10). */
export const railShown = (hidden: boolean, railHasNews: boolean) => !hidden || railHasNews;

/** `fn` once, when the calls have stopped for `ms`: each step of a drag would resize the PTY. */
export function settled(fn: () => void, ms: number) {
	let timer: ReturnType<typeof setTimeout> | undefined;
	return {
		call() {
			clearTimeout(timer);
			timer = setTimeout(fn, ms);
		},
		cancel() {
			clearTimeout(timer);
		}
	};
}

// The page's counts of itself, every few minutes, for the memory measurement (plan
// 2026-11-22-contagens-da-pagina): numbers only, never text. The shell writes them to
// ~/.argos/page-stats.json (`page_stats`), and scripts/memcheck.py reads that file at each round.

/** How often the page counts. */
export const PAGE_STATS_MS = 5 * 60_000;

/** What the shell keeps, as `argos_core::page_stats::PageStats` names it. */
export interface PageStats {
	dom_nodes: number;
	live: number;
	screens: number;
	lines: number;
	pieces: number;
	tabs: number;
	/** The old pages open in the band over the terminal (a page that left counts none). */
	pages: number;
}

/** What the page has, as numbers and lists only. */
export interface PageParts {
	/** The page's elements. */
	nodes: number;
	/** Each live xterm: the lines in its normal buffer and the pieces drawn in it. */
	live: { lines: number; pieces: number }[];
	/** Each other session's screen: the lines in its normal buffer. */
	screens: { lines: number }[];
	/** Each session's tabs in the column. */
	tabs: Record<string, { list: unknown[] }>;
	/** The old pages open in the band, with their entries. */
	pages: number;
}

export function countPage(parts: PageParts): PageStats {
	const sum = (xs: number[]) => xs.reduce((a, b) => a + b, 0);
	return {
		dom_nodes: parts.nodes,
		live: parts.live.length,
		screens: parts.screens.length,
		lines: sum(parts.live.map((l) => l.lines)) + sum(parts.screens.map((s) => s.lines)),
		pieces: sum(parts.live.map((l) => l.pieces)),
		tabs: sum(Object.values(parts.tabs).map((t) => t.list.length)),
		pages: parts.pages
	};
}

/**
 * Counts every `PAGE_STATS_MS` and sends it; a count that fails skips that round, and a shell
 * without the command, or one that fails, only leaves the file unwritten. Gives back the stop.
 */
export function startPageStats(count: () => PageStats, send: (stats: PageStats) => Promise<void> | undefined): () => void {
	const timer = setInterval(() => {
		let stats: PageStats;
		try {
			stats = count();
		} catch {
			return; // a round lost, never an error thrown in the timer every 5 minutes
		}
		void send(stats)?.catch(() => {});
	}, PAGE_STATS_MS);
	return () => clearInterval(timer);
}

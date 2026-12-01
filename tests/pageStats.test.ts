import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { PAGE_STATS_MS, countPage, startPageStats } from '../src/lib/pageStats';

// The page's counts of itself for the memory measurement (plan 2026-11-22-contagens-da-pagina): numbers only.

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

test('the count sums the lines of the live ones and the screens, the pieces and the tabs', () => {
	// Mutation: the screens left out of lines -> 1800 instead of 1830.
	const stats = countPage({
		nodes: 5120,
		live: [
			{ lines: 1000, pieces: 3 },
			{ lines: 800, pieces: 0 }
		],
		screens: [{ lines: 24 }, { lines: 6 }],
		tabs: { a: { list: [{}, {}] }, b: { list: [] }, c: { list: [{}] } },
		pages: 3
	});
	expect(stats).toEqual({ dom_nodes: 5120, live: 2, screens: 2, lines: 1830, pieces: 3, tabs: 3, pages: 3 });
});

test('the page sends its count every 5 minutes, and not before', async () => {
	// Mutation: a first send at once -> two sends by 5 minutes.
	const sent: number[] = [];
	let nodes = 10;
	const stop = startPageStats(
		() => countPage({ nodes: nodes++, live: [], screens: [], tabs: {}, pages: 0 }),
		async (s) => {
			sent.push(s.dom_nodes);
		}
	);
	expect(PAGE_STATS_MS).toBe(5 * 60_000);
	await vi.advanceTimersByTimeAsync(PAGE_STATS_MS - 1);
	expect(sent).toEqual([]);
	await vi.advanceTimersByTimeAsync(1);
	expect(sent).toEqual([10]);
	await vi.advanceTimersByTimeAsync(PAGE_STATS_MS);
	expect(sent).toEqual([10, 11]);
	stop();
	await vi.advanceTimersByTimeAsync(PAGE_STATS_MS * 3);
	expect(sent).toEqual([10, 11]);
});

test('a shell without the command, or one that fails, breaks nothing', async () => {
	const count = () => countPage({ nodes: 1, live: [], screens: [], tabs: {}, pages: 0 });
	const none = startPageStats(count, () => undefined);
	const failing = startPageStats(count, () => Promise.reject(new Error('unknown command')));
	await vi.advanceTimersByTimeAsync(PAGE_STATS_MS * 2);
	none();
	failing();
});

test('a count that fails skips that round quietly, and the next one still goes', async () => {
	// Mutation: the count outside the catch -> the round throws inside the timer.
	const sent: number[] = [];
	let round = 0;
	const stop = startPageStats(
		() => {
			round += 1;
			if (round === 1) throw new Error('a disposed xterm');
			return countPage({ nodes: round, live: [], screens: [], tabs: {}, pages: 0 });
		},
		async (s) => {
			sent.push(s.dom_nodes);
		}
	);
	await vi.advanceTimersByTimeAsync(PAGE_STATS_MS * 2);
	expect(sent).toEqual([2]);
	stop();
});

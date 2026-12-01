// The terminals' glyph atlas drawn again once the page's fonts settle (16/11, 23:52: right after the
// window opened, some letters of the terminal came out of another face, smaller, lighter and off
// the baseline, until the window was reopened). The WebGL renderer draws a letter once, the first
// time it shows, and keeps it: a letter drawn while the fonts were still settling stays wrong.

import { expect, test, vi } from 'vitest';

import { redrawOnFonts, SETTLE_AFTER_OPEN_MS } from '../src/lib/atlas';

function fonts() {
	let ready!: () => void;
	const listeners: (() => void)[] = [];
	return {
		ready: new Promise<void>((r) => (ready = r)),
		addEventListener: (_: 'loadingdone', f: () => void) => listeners.push(f),
		removeEventListener: (_: 'loadingdone', f: () => void) => listeners.splice(listeners.indexOf(f), 1),
		settle: () => ready(),
		loaded: () => listeners.forEach((f) => f()),
		listeners
	};
}

test('the atlas is drawn again when the fonts are ready, and after each font that loads later (16/11)', async () => {
	vi.useFakeTimers();
	const f = fonts();
	const redraw = vi.fn();
	redrawOnFonts(f, redraw);
	expect(redraw).not.toHaveBeenCalled();
	f.settle();
	await vi.advanceTimersByTimeAsync(0);
	expect(redraw).toHaveBeenCalledTimes(1);
	f.loaded();
	expect(redraw).toHaveBeenCalledTimes(2);
	vi.useRealTimers();
});

test('and once more after the opening settles, whatever the fonts say (16/11)', async () => {
	vi.useFakeTimers();
	const f = fonts();
	const redraw = vi.fn();
	redrawOnFonts(f, redraw);
	await vi.advanceTimersByTimeAsync(SETTLE_AFTER_OPEN_MS - 1);
	expect(redraw).not.toHaveBeenCalled();
	await vi.advanceTimersByTimeAsync(1);
	expect(redraw).toHaveBeenCalledTimes(1);
	vi.useRealTimers();
});

test('gone, it draws nothing again: no listener, no timer, a late ready ignored (16/11)', async () => {
	vi.useFakeTimers();
	const f = fonts();
	const redraw = vi.fn();
	const stop = redrawOnFonts(f, redraw);
	stop();
	expect(f.listeners).toEqual([]);
	f.settle();
	await vi.advanceTimersByTimeAsync(SETTLE_AFTER_OPEN_MS * 2);
	expect(redraw).not.toHaveBeenCalled();
	vi.useRealTimers();
});

test('with no font set (a page without document.fonts), only the settle redraw (16/11)', async () => {
	vi.useFakeTimers();
	const redraw = vi.fn();
	redrawOnFonts(undefined, redraw);
	await vi.advanceTimersByTimeAsync(SETTLE_AFTER_OPEN_MS);
	expect(redraw).toHaveBeenCalledTimes(1);
	vi.useRealTimers();
});

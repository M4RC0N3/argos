// The overlay's items in a DOM (jsdom), on a stand-in terminal: a whole drawing, and one the
// screen's edge cuts, whose item covers the rows that show and clips the whole drawing inside it.

import { afterEach, expect, test } from 'vitest';
import type { IMarker, Terminal } from '@xterm/xterm';

import { createOverlay } from '../src/lib/overlay';

const ROWS = 30;
const ROW = 20;

afterEach(() => document.body.replaceChildren());

/** A terminal of 30 rows of 20 px, its view on the screen (the first row of the view is 100). */
function stand() {
	const element = document.createElement('div');
	const screen = document.createElement('div');
	screen.className = 'xterm-screen';
	Object.defineProperty(screen, 'clientHeight', { value: ROWS * ROW });
	Object.defineProperty(screen, 'clientWidth', { value: 880 });
	element.append(screen);
	document.body.append(element);
	const none = () => ({ dispose() {} });
	const term = {
		element,
		rows: ROWS,
		cols: 110,
		buffer: { active: { type: 'normal', viewportY: 100 }, onBufferChange: none },
		onRender: none,
		onScroll: none
	} as unknown as Terminal;
	const marker = (line: number) => ({ line, isDisposed: false }) as IMarker;
	return { term, screen, marker };
}

test('a whole drawing is its item, over its rows', () => {
	const { term, screen, marker } = stand();
	const overlay = createOverlay(term)!;
	let into: HTMLElement | null = null;
	overlay.add(marker(105), 4, (el) => (into = el));
	const item = screen.querySelector<HTMLElement>('.pieces-overlay-item')!;
	expect(into).toBe(item);
	expect(item.style.top).toBe('100px');
	expect(item.style.height).toBe('80px');
	expect(item.style.overflow).toBe('');
});

test('a drawing the edge cuts is built inside its item, as tall as the whole piece, moved up by the rows it lost', () => {
	const { term, screen, marker } = stand();
	const overlay = createOverlay(term)!;
	let into: HTMLElement | null = null;
	// The screen's first row shows the piece's third: 4 of its 6 rows show.
	overlay.add(marker(100), 4, (el) => (into = el), { from: 2, rows: 6 });
	const item = screen.querySelector<HTMLElement>('.pieces-overlay-item')!;
	const inner = item.querySelector<HTMLElement>('.pieces-overlay-cut')!;
	expect(into).toBe(inner);
	expect(item.style.top).toBe('0px');
	expect(item.style.height).toBe('80px');
	expect(item.style.overflow).toBe('hidden');
	expect(inner.style.top).toBe('-40px');
	expect(inner.style.height).toBe('120px');
});

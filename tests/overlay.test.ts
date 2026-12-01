// Where a drawing over the terminal's rows sits: placed by its first row, clipped row by row,
// unlike an xterm decoration element, which xterm hides whole once its first row leaves the view.

import { expect, test } from 'vitest';

import { cutBox, overlayBox } from '../src/lib/overlay';

const CELL = 22.4;
const VIEW = 30;

test('rows on the screen are placed from the top of the view', () => {
	const box = overlayBox(105, 4, 100, VIEW, CELL);
	expect(box.top).toBeCloseTo(112);
	expect(box.height).toBeCloseTo(89.6);
	expect(box.shown).toBe(true);
});

test('a piece whose first row went above the view is still shown, clipped', () => {
	const box = overlayBox(98, 5, 100, VIEW, CELL);
	expect(box.top).toBeCloseTo(-44.8);
	expect(box.shown).toBe(true);
});

test('a piece wholly above or below the view is not shown', () => {
	expect(overlayBox(90, 5, 100, VIEW, CELL).shown).toBe(false);
	expect(overlayBox(130, 5, 100, VIEW, CELL).shown).toBe(false);
	expect(overlayBox(129, 5, 100, VIEW, CELL).shown).toBe(true);
});

test('a drawing the screen cuts is drawn whole inside its rows, moved up by the rows it lost', () => {
	// A chart of 6 rows whose first 2 went past the screen's top: its item covers the 4 that show,
	// and the drawing inside is the whole chart's height, 2 rows above the item.
	const inner = cutBox({ from: 2, rows: 6 }, CELL);
	expect(inner.top).toBeCloseTo(-44.8);
	expect(inner.height).toBeCloseTo(134.4);
	// Cut at the bottom, it starts with the item.
	expect(cutBox({ from: 0, rows: 6 }, CELL).top).toBeCloseTo(0);
});

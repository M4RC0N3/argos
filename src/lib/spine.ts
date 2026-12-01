// The spine of the sheet: a tick for each turn of the reading at the height of the "você" it marks,
// moving with the text (his call of 02/11, over the approved mockup's map, which no text beside it
// ever lined up with), the turns off screen stacked at the two ends; the tick of the turn he is
// reading; and the opening under the pointer, as the Dock does. The page tells the turns and where
// it stands (`column.ts`); with nothing told, the spine is a plain axis.

import type { PageTurn, PageView } from './column';

/** Where the ticks begin and end on the spine: the axis fades over these. */
export const SPINE_TOP = 8;
export const SPINE_BOTTOM = 18;
/** A press that moves at most this far is a click, which goes to the nearest turn. */
export const CLICK_SLOP = 4;
/** How far from the pointer a tick still opens, and how much it opens right under it. */
const DOCK_REACH = 84;
const DOCK_GROWTH = 3.4;
/** How open a tick is when it lights up. */
const DOCK_LIT = 0.3;
/**
 * Where the first line of his message has its middle, under the turn's top: the sheet's type of his
 * message, 27 px at 1.24 (`argos-sheet.scss` in the duck-os), which the "você" beside it shares.
 */
export const ASK_MIDDLE = (27 * 1.24) / 2;
/** The room the page leaves above a turn it goes to, inside what it says its sticky top covers. */
export const STICKY_GAP = 24;
/** How far apart stacked ticks stand, at most, and the band a stack keeps at the foot. */
export const STACK_GAP = 4;
export const STACK_BAND = 28;

const between = (v: number, low: number, high: number) => Math.max(low, Math.min(high, v));

/** `count` ticks spread from `from` to `to`, at most `STACK_GAP` apart, packed at the `from` end. */
function stack(count: number, from: number, to: number): number[] {
	if (count <= 0) return [];
	const step = count > 1 ? Math.min(STACK_GAP, Math.abs(to - from) / (count - 1)) : 0;
	const sign = to >= from ? 1 : -1;
	return Array.from({ length: count }, (_, i) => from + sign * i * step);
}

/**
 * Each turn's tick, in px from the top of a spine that tall, with the reading's frame standing
 * `frameTop` px below the spine's top: on screen, at the middle of the first line of his message;
 * above the screen (under the page's sticky top included) stacked from the top end; below it,
 * stacked to the bottom end. A stack keeps a band of its own, and a turn on screen inside it joins
 * it, so a tick on the text never sits on a stacked one. None until the page said where it stands.
 */
export function textTicks(
	turns: readonly PageTurn[],
	view: PageView | null,
	frameTop: number,
	spineHeight: number
): number[] {
	const low = SPINE_TOP;
	const high = spineHeight - SPINE_BOTTOM;
	if (!view || !turns.length || !(high > low)) return [];
	const at = turns.map((t) => frameTop + t.top - view.top + ASK_MIDDLE);
	const shownTop = frameTop + Math.max(0, view.covered - STICKY_GAP);
	const shownBottom = frameTop + view.height;
	const offTop = at.filter((y) => y < shownTop).length > 0;
	const offBottom = at.filter((y) => y > shownBottom).length > 0;
	const top = Math.max(shownTop, offTop ? low + STACK_BAND + STACK_GAP : low);
	const bottom = Math.min(shownBottom, offBottom ? high - STACK_BAND - STACK_GAP : high);
	let above = 0;
	while (above < at.length && at[above] < top) above++;
	let below = 0;
	while (below < at.length - above && at[at.length - 1 - below] > bottom) below++;
	const shown = at.slice(above, at.length - below).map((y) => between(y, low, high));
	const upper = stack(above, low, Math.max(low, top - STACK_GAP));
	const lower = stack(below, high, Math.min(high, bottom + STACK_GAP)).reverse();
	return [...upper, ...shown, ...lower];
}

/** The turn he is reading: the last whose top is at the sticky top or above it; -1 for none. */
export function hereTurn(turns: readonly PageTurn[], view: PageView | null): number {
	if (!view) return -1;
	const edge = view.top + view.covered + 1;
	let here = -1;
	for (let i = 0; i < turns.length && turns[i].top <= edge; i++) here = i;
	return here;
}

/** How much a tick `dy` px from the pointer opens, and whether it lights up. */
export function dock(dy: number): { scale: number; lit: boolean } {
	const k = Math.max(0, 1 - Math.abs(dy) / DOCK_REACH);
	return { scale: 1 + k * k * DOCK_GROWTH, lit: k > DOCK_LIT };
}

/** The tick nearest a point of the spine; -1 with none. */
export function nearestTick(ys: readonly number[], y: number): number {
	let best = -1;
	for (let i = 0; i < ys.length; i++) {
		if (best < 0 || Math.abs(ys[i] - y) < Math.abs(ys[best] - y)) best = i;
	}
	return best;
}

/** Whether a press that moved this far is a click rather than a drag. */
export const isClick = (dx: number, dy: number) => Math.hypot(dx, dy) <= CLICK_SLOP;

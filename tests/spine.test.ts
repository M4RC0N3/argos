import { describe, expect, test } from 'vitest';

import {
	ASK_MIDDLE,
	CLICK_SLOP,
	SPINE_BOTTOM,
	SPINE_TOP,
	STACK_BAND,
	STACK_GAP,
	dock,
	hereTurn,
	isClick,
	nearestTick,
	textTicks
} from '../src/lib/spine';

const turn = (top: number, id = `t${top}`) => ({ id, ask: `pergunta ${id}`, top });
const view = (top: number, height = 800, covered = 60) => ({ top, height, covered });

describe('the ticks, on the text', () => {
	// His call of 02/11: each tick at the height of the "você" it marks, moving with the text, and
	// the turns off screen stacked at the ends. 800 px of spine stands from 8 to 782.
	const spine = 800;

	test('the insets of the approved mockup', () => {
		expect(SPINE_TOP).toBe(8);
		expect(SPINE_BOTTOM).toBe(18);
	});

	test('a turn on screen stands at the middle of the first line of his message', () => {
		// Mutation: the turn's top with no line -> the tick sits 17 px above "você" (his report).
		// 27 px type at 1.24: the first line's middle is 16.74 under the turn's top.
		expect(ASK_MIDDLE).toBeCloseTo(16.74);
		expect(textTicks([turn(1200)], view(900, 800, 170), 0, spine)).toEqual([1200 - 900 + 16.74]);
	});

	test('the frame stands where it stands beside the spine', () => {
		expect(textTicks([turn(1200)], view(900, 800, 170), 40, spine)).toEqual([40 + 300 + 16.74]);
	});

	test('it moves with the text', () => {
		const at = (top: number) => textTicks([turn(1200)], view(top, 800, 170), 0, spine)[0];
		expect(at(800) - at(900)).toBeCloseTo(100);
	});

	test('the turns above the screen stack at the top end, in order', () => {
		// Mutation: no stack -> ticks drawn above the spine, nowhere to see or click.
		const ys = textTicks([turn(0), turn(300), turn(1200)], view(900, 800, 170), 0, spine);
		expect(ys).toEqual([8, 8 + STACK_GAP, 316.74]);
	});

	test('a turn under the sticky top is not on screen: it joins the stack', () => {
		// 170 covered, 24 of them the room the page leaves above a turn it goes to: the screen starts at 146.
		const ys = textTicks([turn(980), turn(1200)], view(900, 800, 170), 0, spine);
		expect(ys[0]).toBe(8);
		expect(ys[1]).toBeCloseTo(316.74);
	});

	test('the turns below the screen stack at the bottom end, in order', () => {
		const ys = textTicks([turn(1200), turn(2500), turn(3000)], view(900, 800, 170), 0, spine);
		expect(ys).toEqual([316.74, 782 - STACK_GAP, 782]);
	});

	test('a crowd shares its end, in order, and never leaves the spine', () => {
		const many = Array.from({ length: 120 }, (_, i) => turn(i * 50, `t${i}`));
		const ys = textTicks([...many, turn(9000, 'on')], view(8700, 800, 170), 0, spine);
		for (let i = 1; i < ys.length; i++) expect(ys[i]).toBeGreaterThanOrEqual(ys[i - 1]);
		expect(ys[0]).toBe(8);
		expect(ys[119]).toBeLessThan(ys[120]);
		expect(ys[120]).toBeCloseTo(300 + 16.74);
	});

	test('a turn near an end with others stacked there joins them, so the two never overlap', () => {
		// The bottom stack keeps its band: a turn on screen inside it is part of it.
		const ys = textTicks([turn(1200), turn(1660), turn(3000)], view(900, 800, 170), 0, spine);
		expect(ys[1]).toBeLessThanOrEqual(782 - STACK_GAP);
		expect(ys[1]).toBeGreaterThanOrEqual(782 - STACK_BAND);
	});

	test('nothing told of where the page stands, no tick', () => {
		expect(textTicks([turn(0)], null, 0, spine)).toEqual([]);
		expect(textTicks([], view(0), 0, spine)).toEqual([]);
	});

	test('a spine shorter than its insets has no tick, and never divides by zero', () => {
		expect(textTicks([turn(0), turn(10)], view(0), 0, 20)).toEqual([]);
	});
});

describe('the turn he is reading', () => {
	const turns = [turn(0), turn(500), turn(1500)];

	test('the last whose top is at the sticky top, or above it', () => {
		expect(hereTurn(turns, view(0))).toBe(0);
		expect(hereTurn(turns, view(438))).toBe(0);
		// 440 + 60 covered: the second turn's top sits right under the sticky top.
		expect(hereTurn(turns, view(440))).toBe(1);
		expect(hereTurn(turns, view(1438))).toBe(1);
		expect(hereTurn(turns, view(1440))).toBe(2);
	});

	test('a pixel of rounding still counts as there', () => {
		// Mutation: no +1 -> after a go the page lands at 439.6 and the tick before stays lit.
		expect(hereTurn(turns, view(439.2))).toBe(1);
	});

	test('with no view or no turn there is none', () => {
		expect(hereTurn(turns, null)).toBe(-1);
		expect(hereTurn([], view(0))).toBe(-1);
	});

	test('above the first turn there is none', () => {
		expect(hereTurn([turn(300)], view(0))).toBe(-1);
	});
});

describe('the opening, as the Dock does', () => {
	test('right under the pointer it opens the most', () => {
		expect(dock(0)).toEqual({ scale: 4.4, lit: true });
	});

	test('it closes as the pointer goes away, and is shut past 84 px', () => {
		// k = 1 - 42/84 = 0.5: 1 + 0.25 × 3.4.
		expect(dock(42).scale).toBeCloseTo(1.85);
		expect(dock(-42).scale).toBeCloseTo(1.85);
		expect(dock(84)).toEqual({ scale: 1, lit: false });
		expect(dock(300)).toEqual({ scale: 1, lit: false });
	});

	test('only the ticks close to the pointer light up', () => {
		expect(dock(58).lit).toBe(true);
		expect(dock(59).lit).toBe(false);
	});
});

describe('the hand on the spine', () => {
	test('the nearest tick to the pointer', () => {
		expect(nearestTick([10, 100, 300], 0)).toBe(0);
		expect(nearestTick([10, 100, 300], 190)).toBe(1);
		expect(nearestTick([10, 100, 300], 220)).toBe(2);
		expect(nearestTick([10, 100, 300], 9000)).toBe(2);
	});

	test('with no tick there is none', () => {
		expect(nearestTick([], 100)).toBe(-1);
	});

	test('a press that moves at most 4 px is a click', () => {
		expect(CLICK_SLOP).toBe(4);
		expect(isClick(0, 0)).toBe(true);
		expect(isClick(4, 0)).toBe(true);
		expect(isClick(0, -4)).toBe(true);
		expect(isClick(3, 3)).toBe(false);
		expect(isClick(5, 0)).toBe(false);
	});
});

import { expect, test } from 'vitest';

import { renderSky, skyColours, starField } from '../src/lib/sky';

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

test('colours follow the stops of the mockup', () => {
	expect(skyColours(18)).toEqual(['#191f3c', '#463758', '#ae5c4e', '#f09259'].map(rgb));
});

test('colours between two stops are between them', () => {
	const [top] = skyColours(17.25);
	const [from] = skyColours(16.5);
	const [to] = skyColours(18);
	expect(top[0]).toBeCloseTo((from[0] + to[0]) / 2, 5);
});

test('the day closes where it opens', () => {
	expect(skyColours(0)).toEqual(skyColours(24));
});

test('the same hour and seed give the same sky', () => {
	const a = renderSky(10, 64, 36, 7);
	const b = renderSky(10, 64, 36, 7);
	expect(a.base.length).toBe(64 * 36 * 4);
	expect(a.clouds.length).toBe(64 * 36 * 4);
	expect(a.base).toEqual(b.base);
	expect(a.clouds).toEqual(b.clouds);
});

test('another seed gives other clouds', () => {
	expect(renderSky(10, 64, 36, 7).clouds).not.toEqual(renderSky(10, 64, 36, 8).clouds);
});

test('the sky is opaque and the clouds are not', () => {
	const { base, clouds } = renderSky(18, 64, 36, 7);
	for (let i = 3; i < base.length; i += 4) expect(base[i]).toBe(255);
	const alphas = [...clouds].filter((_, i) => i % 4 === 3);
	expect(Math.max(...alphas)).toBeGreaterThan(20);
	expect(Math.min(...alphas)).toBeLessThan(255);
});

test('the clouds join their own start when they slide', () => {
	const width = 96;
	const height = 54;
	const { clouds } = renderSky(10, width, height, 7);
	const alpha = (x: number, y: number) => clouds[(y * width + x) * 4 + 3];
	const gap = (a: number, b: number) => {
		let sum = 0;
		for (let y = 0; y < height; y++) sum += Math.abs(alpha(a, y) - alpha(b, y));
		return sum / height;
	};
	expect(gap(0, width - 1)).toBeLessThan(gap(0, width / 2) / 2);
});

test('stars come out only at night', () => {
	const stars = starField(1, 800, 450, 7);
	expect(stars.length).toBeGreaterThan(50);
	expect(starField(13, 800, 450, 7)).toEqual([]);
});

test('stars stay inside the sky and fade toward the horizon', () => {
	const stars = starField(1, 800, 450, 7);
	for (const s of stars) {
		expect(s.x).toBeGreaterThanOrEqual(0);
		expect(s.x).toBeLessThan(800);
		expect(s.y).toBeGreaterThanOrEqual(0);
		expect(s.y).toBeLessThan(450);
		expect(s.a).toBeGreaterThanOrEqual(0);
		expect(s.a).toBeLessThanOrEqual(1);
	}
	const low = stars.filter((s) => s.y > 400);
	expect(low.every((s) => s.a === 0)).toBe(true);
});

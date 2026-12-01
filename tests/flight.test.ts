import { expect, test } from 'vitest';

import { FLIGHT_MS, LAND_AT, landingGoal, pinchProgress, stepProgress, wheelProgress } from '../src/lib/flight';

test('the flight keeps the numbers of the approved mockup', () => {
	expect(FLIGHT_MS).toBe(800);
	expect(LAND_AT).toBe(0.42);
});

test('one time constant closes most of the way', () => {
	expect(stepProgress(0, 1, 125, true)).toBeCloseTo(1 - 1 / Math.E, 5);
});

test('going back works the same way', () => {
	expect(stepProgress(1, 0, 125, true)).toBeCloseTo(1 / Math.E, 5);
});

test('almost there is there', () => {
	expect(stepProgress(0.999, 1, 16, true)).toBe(1);
});

test('a clock that steps back does not move it', () => {
	expect(stepProgress(0.5, 1, -20, true)).toBe(0.5);
});

test('a long frame counts as a short one, so a pause never jumps to the end', () => {
	expect(stepProgress(0, 1, 5000, true)).toBe(stepProgress(0, 1, 160, true));
});

test('with reduced motion it arrives at once', () => {
	expect(stepProgress(0, 1, 16, false)).toBe(1);
});

test('a pinch moves it with the fingers, from where it began', () => {
	expect(pinchProgress(0, 0.5)).toBeCloseTo(0.8);
	expect(pinchProgress(1, 1.5)).toBeCloseTo(0.2);
});

test('a pinch stays between closed and open', () => {
	expect(pinchProgress(0, 0.01)).toBe(1);
	expect(pinchProgress(0, 3)).toBe(0);
});

test('the wheel of a pinch moves it too', () => {
	expect(wheelProgress(0.5, 24)).toBeCloseTo(0.6);
	expect(wheelProgress(0.9, 240)).toBe(1);
	expect(wheelProgress(0.1, -240)).toBe(0);
});

test('let go, it lands on the nearer side', () => {
	expect(landingGoal(0.41)).toBe(0);
	expect(landingGoal(0.43)).toBe(1);
});

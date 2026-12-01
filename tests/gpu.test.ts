import { describe, expect, test, vi } from 'vitest';
import { GPU_MAX, gpuKeys, gpuMax, touch } from '../src/lib/gpu';

// WebKit gives a page a handful of WebGL contexts; past them a terminal falls to the DOM renderer
// and never came back (redesign spec, "Achado à parte"). Only the last chosen terminals draw with
// WebGL now, and one chosen again gets it back.

test('the chosen session moves to the front, once', () => {
	expect(touch(['a', 'b', 'c'], 'c')).toEqual(['c', 'a', 'b']);
	expect(touch(['a', 'b'], 'z')).toEqual(['z', 'a', 'b']);
	expect(touch([], 'a')).toEqual(['a']);
});

test('the chosen session always draws with WebGL, and the last chosen ones up to the cap', () => {
	const alive = Array.from({ length: 20 }, (_, i) => `s${i}`);
	const recent = alive.slice(0, 12);
	const keys = gpuKeys(recent, 's15', alive);
	expect(keys).toHaveLength(GPU_MAX);
	expect(keys[0]).toBe('s15');
	expect(keys.slice(1)).toEqual(recent.slice(0, GPU_MAX - 1));
});

test('a session gone never holds a context', () => {
	expect(gpuKeys(['gone', 'a'], 'b', ['a', 'b'])).toEqual(['b', 'a']);
	expect(gpuKeys(['a'], null, [])).toEqual([]);
});

test('loseContext gives back the context of every canvas, and is quiet without one', async () => {
	const { loseContext } = await import('../src/lib/gpu');
	const lost = vi.fn();
	const withContext = { getContext: () => ({ getExtension: () => ({ loseContext: lost }) }) };
	const without = { getContext: () => null };
	const element = { querySelectorAll: () => [withContext, without, withContext] } as unknown as HTMLElement;
	loseContext(element);
	expect(lost).toHaveBeenCalledTimes(2);
	expect(() => loseContext(undefined)).not.toThrow();
	const broken = { querySelectorAll: () => { throw new Error('gone'); } } as unknown as HTMLElement;
	expect(() => loseContext(broken)).not.toThrow();
});

describe('the DOM renderer, for a measurement (21/11, slice 1.2)', () => {
	test('with the DOM renderer no terminal holds a WebGL context, in any order of choice', () => {
		// Mutation: gpuMax ignoring the renderer -> the chosen one and the last one keep WebGL.
		expect(gpuMax('dom')).toBe(0);
		expect(gpuKeys(['a', 'b', 'c'], 'b', ['a', 'b', 'c'], gpuMax('dom'))).toEqual([]);
		expect(gpuKeys([], 'a', ['a'], gpuMax('dom'))).toEqual([]);
	});

	test('with WebGL, as today: the chosen one and the last one', () => {
		expect(gpuMax('webgl')).toBe(GPU_MAX);
		expect(gpuKeys(['a', 'b', 'c'], 'c', ['a', 'b', 'c'], gpuMax('webgl'))).toEqual(['c', 'a']);
	});
});

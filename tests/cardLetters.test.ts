// The letters of a callout's card, the timeline and the seals: each as wide as a cell of the
// terminal (review of #74, 16/11). The terminal's cell is not the font's advance: the WebGL renderer
// floors it to whole device pixels (9.5 px at 2x, 9.0 px at 1x for JetBrains Mono 16), so a card's
// letter at a fixed 9.6 px broke a full line sooner than the terminal did.

import { expect, test } from 'vitest';

// The node module through a dynamic import, as tests/decision-follows.test.ts reads its fixture.
const builtin = (name: string) => import(/* @vite-ignore */ name);
const { readFileSync }: { readFileSync(path: URL): Uint8Array } = await builtin('node:fs');
const scss = new TextDecoder().decode(readFileSync(new URL('../src/app.scss', import.meta.url)));

/** The declarations of the first `head {` after `within`, up to its first `}`. */
function block(within: string, head: string): string {
	const from = scss.indexOf(within);
	expect(from, within).toBeGreaterThanOrEqual(0);
	const at = scss.indexOf(`${head} {`, from);
	expect(at, `${within} … ${head}`).toBeGreaterThanOrEqual(0);
	return scss.slice(at, scss.indexOf('}', at));
}

/** JetBrains Mono's advance is 600 of 1000, 0.6em at any size: the tracking makes up the rest of a cell. */
const TO_THE_CELL = 'letter-spacing: calc(var(--cell) - 0.6em);';

test("a card's text, a timeline's and a seal's take the terminal's cell, not a fixed width (16/11)", () => {
	expect(block('.piece-callout {', '\n\tp')).toContain(TO_THE_CELL);
	expect(block('.piece-timeline .tl-i {', '\tspan')).toContain(TO_THE_CELL);
	expect(block('', '.piece-seal .seal-i')).toContain(TO_THE_CELL);
	expect(scss).not.toMatch(/letter-spacing: 0\.3px/);
});

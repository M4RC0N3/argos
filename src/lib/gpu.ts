// Which terminals draw with WebGL. WebKit gives a page a handful of WebGL contexts; past them a
// terminal falls back to the DOM renderer, and it never came back (redesign spec, "Achado à
// parte"). Only one terminal is on screen at a time, so only the last chosen ones keep a context,
// and one chosen again gets it back.

/** How many terminals hold a WebGL context at once: the one on screen and the last one, since each
 * context keeps its own drawing buffer and glyph textures (18/11: the window's WebKit at 1.7 GB). */
export const GPU_MAX = 2;

/** How the terminals draw, as the shell reads `~/.argos/renderer` (plan 2026-11-21, slice 1.2). */
export type Renderer = 'webgl' | 'dom';

/** How many terminals hold a WebGL context with this renderer: none with the DOM's. */
export const gpuMax = (renderer: Renderer): number => (renderer === 'dom' ? 0 : GPU_MAX);

/** The sessions in the order they were last chosen, `key` first, once. */
export const touch = (recent: string[], key: string): string[] => [key, ...recent.filter((k) => k !== key)];

/** The sessions whose terminal draws with WebGL: the chosen one, then the last chosen, alive only. */
export function gpuKeys(recent: string[], chosen: string | null, alive: string[], max = GPU_MAX): string[] {
	const living = new Set(alive);
	const order = chosen ? touch(recent, chosen) : recent;
	return order.filter((k) => living.has(k)).slice(0, max);
}

/** Gives back the WebGL context of the terminal drawn in `element` now, not at a later collection. */
export function loseContext(element: HTMLElement | undefined): void {
	try {
		for (const canvas of element?.querySelectorAll('canvas') ?? []) {
			const gl = canvas.getContext('webgl2');
			gl?.getExtension('WEBGL_lose_context')?.loseContext();
		}
	} catch {
		// A canvas that never had a context, or no WebGL here: nothing to give back.
	}
}

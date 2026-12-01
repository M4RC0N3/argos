// The terminals' glyph atlas, drawn again once the page's fonts settle (16/11, 23:52: right after the
// window opened, some letters of the terminal came out of another face, smaller, lighter and off the
// baseline, until the window was reopened). The WebGL renderer draws each letter once, the first
// time it shows, and keeps it; a letter drawn while the fonts were still settling (the reading's
// faces load as the window opens, and the drawn pieces ask for the terminal's face at other sizes)
// stays wrong. Drawing the atlas again costs one frame and fixes every letter.

/** The part of `document.fonts` this needs. */
export interface FontsLike {
	ready: Promise<unknown>;
	addEventListener(type: 'loadingdone', listener: () => void): void;
	removeEventListener(type: 'loadingdone', listener: () => void): void;
}

/** After the window opens, how long until the atlas is drawn again whatever the fonts say. */
export const SETTLE_AFTER_OPEN_MS = 2500;

/**
 * Calls `redraw` when the fonts are ready, after each font that loads later, and once when the
 * opening has settled. Returns what stops it.
 */
export function redrawOnFonts(fonts: FontsLike | undefined, redraw: () => void): () => void {
	let live = true;
	const again = () => {
		if (live) redraw();
	};
	fonts?.addEventListener('loadingdone', again);
	void fonts?.ready.then(again);
	const timer = setTimeout(again, SETTLE_AFTER_OPEN_MS);
	return () => {
		live = false;
		fonts?.removeEventListener('loadingdone', again);
		clearTimeout(timer);
	};
}

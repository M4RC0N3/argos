// The drawings laid over a terminal's rows (spec 2026-11-04, peças ricas, the correction). xterm
// hides a decoration's element whole as soon as its first row leaves the view, which would show a
// tall drawing's raw rows under it; so the piece layer keeps its own layer over `.xterm-screen`,
// each item placed by the marker of its first row and clipped row by row by the layer's edge. A
// piece whose rows past the screen's edge are not in the terminal at all (Claude Code's own screen,
// scrolled) is drawn whole inside an item over the rows that show, clipped to it.

import type { IDisposable, IMarker, Terminal } from '@xterm/xterm';

/** Where a drawing over `rows` rows from `line` sits in the view, in pixels, and whether any of it shows. */
export function overlayBox(line: number, rows: number, ydisp: number, viewRows: number, cellHeight: number) {
	return {
		top: (line - ydisp) * cellHeight,
		height: rows * cellHeight,
		shown: line + rows > ydisp && line < ydisp + viewRows
	};
}

/** A drawing the screen's edge cuts: it is `rows` rows tall, and its rows from `from` show. */
export interface Cut {
	from: number;
	rows: number;
}

/** Where the whole drawing sits inside the item over the rows that show: as tall as all its rows, moved up by those lost. */
export const cutBox = (cut: Cut, cellHeight: number) => ({ top: -cut.from * cellHeight, height: cut.rows * cellHeight });

export interface OverlayItem {
	hide(): void;
	show(): void;
	/** Covers `rows` rows from the first one, instead of the rows it was added with. */
	resize(rows: number): void;
	remove(): void;
}

export interface Overlay {
	/**
	 * A drawing over `rows` rows from `marker`'s; `build` runs once, the first time it shows. With
	 * `cut`, the drawing is a piece the screen's edge cuts: `rows` are the rows that show, and the
	 * drawing inside is the whole piece's, clipped to them.
	 */
	add(marker: IMarker, rows: number, build: (el: HTMLElement, item: OverlayItem) => void, cut?: Cut): OverlayItem;
	dispose(): void;
}

interface Entry {
	marker: IMarker;
	rows: number;
	build: (el: HTMLElement, item: OverlayItem) => void;
	item: OverlayItem;
	hidden: boolean;
	el?: HTMLElement;
	cut?: Cut;
	/** The whole drawing of a cut piece, inside `el`. */
	inner?: HTMLElement;
}

/** The overlay of a terminal already opened; null for one with no element (the headless one of the tests). */
export function createOverlay(term: Terminal): Overlay | null {
	const screen = term.element?.querySelector<HTMLElement>('.xterm-screen');
	if (!screen) return null;
	const layer = document.createElement('div');
	layer.className = 'pieces-overlay';
	screen.append(layer);
	const entries = new Set<Entry>();

	function place() {
		const buffer = term.buffer.active;
		const normal = buffer.type === 'normal';
		const cell = screen!.clientHeight / term.rows;
		// A drawing lines up with the text by the width of one cell and the height of one row.
		layer.style.setProperty('--cell', `${screen!.clientWidth / term.cols}px`);
		layer.style.setProperty('--row', `${cell}px`);
		for (const e of entries) {
			const box = overlayBox(e.marker.line, e.rows, buffer.viewportY, term.rows, cell);
			if (!normal || e.hidden || e.marker.isDisposed || !box.shown) {
				if (e.el) e.el.style.display = 'none';
				continue;
			}
			if (!e.el) {
				e.el = document.createElement('div');
				e.el.className = 'pieces-overlay-item';
				layer.append(e.el);
				if (e.cut) {
					e.el.style.overflow = 'hidden';
					e.inner = document.createElement('div');
					e.inner.className = 'pieces-overlay-cut';
					e.el.append(e.inner);
				}
				e.build(e.inner ?? e.el, e.item);
			}
			e.el.style.display = '';
			e.el.style.top = `${box.top}px`;
			e.el.style.height = `${box.height}px`;
			if (e.cut && e.inner) {
				const inner = cutBox(e.cut, cell);
				e.inner.style.top = `${inner.top}px`;
				e.inner.style.height = `${inner.height}px`;
			}
		}
	}

	const listeners: IDisposable[] = [term.onRender(place), term.onScroll(place), term.buffer.onBufferChange(place)];

	return {
		add(marker, rows, build, cut) {
			const entry = { marker, rows, build, hidden: false, cut } as Entry;
			entry.item = {
				hide: () => {
					entry.hidden = true;
					place();
				},
				show: () => {
					entry.hidden = false;
					place();
				},
				resize: (n) => {
					entry.rows = n;
					place();
				},
				remove: () => {
					entries.delete(entry);
					entry.el?.remove();
				}
			};
			entries.add(entry);
			place();
			return entry.item;
		},
		dispose() {
			for (const l of listeners) l.dispose();
			entries.clear();
			layer.remove();
		}
	};
}

// A row of the rail on its way to another place. By pointer events, as the divider: `dragDropEnabled`,
// which the file drop needs, swallows HTML5 drag in WebKit. This part holds no DOM.

export interface RowDrag {
	/** A press on row `from`; `tops` has each row's top and, last, the bottom of the list. */
	down(y: number, tops: number[], from: number): void;
	/** The gap the line stands in (0 is above the first row); null while it is still a click. */
	move(y: number): number | null;
	up(): void;
	/** Capture lost, or the press undone: nothing moves. */
	cancel(): void;
	readonly dragging: boolean;
	/** True once after a drag, for the click its release leaves on the row. */
	justDragged(): boolean;
}

export function rowDrag(opts: { threshold: number; onDrop(toIndex: number): void }): RowDrag {
	let tops: number[] = [];
	let from = -1;
	let startY = 0;
	let pressed = false;
	let gap: number | null = null;
	let dropped = false;

	const gapAt = (y: number) => {
		const row = tops.slice(0, -1).findIndex((top, i) => y < (top + tops[i + 1]) / 2);
		return row < 0 ? tops.length - 1 : row;
	};
	const reset = () => {
		pressed = false;
		gap = null;
	};

	return {
		down(y, rowTops, row) {
			tops = rowTops;
			from = row;
			startY = y;
			pressed = true;
			gap = null;
			dropped = false;
		},
		move(y) {
			if (!pressed || (gap === null && Math.abs(y - startY) < opts.threshold)) return null;
			gap = gapAt(y);
			return gap;
		},
		up() {
			if (gap !== null) {
				dropped = true;
				opts.onDrop(gap > from ? gap - 1 : gap);
			}
			reset();
		},
		cancel: reset,
		get dragging() {
			return gap !== null;
		},
		justDragged() {
			const was = dropped;
			dropped = false;
			return was;
		}
	};
}

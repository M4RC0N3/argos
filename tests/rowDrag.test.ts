import { describe, expect, test, vi } from 'vitest';

import { rowDrag } from '../src/lib/rowDrag';

/** Four rows of 40 px, from the top of the list. */
const TOPS = [0, 40, 80, 120, 160];

function pressed(from: number, y: number) {
	const onDrop = vi.fn();
	const drag = rowDrag({ threshold: 4, onDrop });
	drag.down(y, TOPS, from);
	return { drag, onDrop };
}

describe('dragging a row', () => {
	test('under the threshold it is a click', () => {
		const { drag, onDrop } = pressed(1, 60);
		expect(drag.move(63)).toBeNull();
		expect(drag.dragging).toBe(false);
		drag.up();
		expect(onDrop).not.toHaveBeenCalled();
	});

	test('the line is the gap the pointer is nearest', () => {
		const { drag } = pressed(1, 60);
		expect(drag.move(5)).toBe(0);
		expect(drag.move(25)).toBe(1);
		expect(drag.move(70)).toBe(2);
		expect(drag.move(150)).toBe(4);
		expect(drag.dragging).toBe(true);
	});

	test('it lands where the line was, counted without the row itself', () => {
		const down = pressed(1, 60);
		down.drag.move(150);
		down.drag.up();
		expect(down.onDrop).toHaveBeenCalledExactlyOnceWith(3);

		const up = pressed(3, 140);
		up.drag.move(45);
		up.drag.up();
		expect(up.onDrop).toHaveBeenCalledExactlyOnceWith(1);
	});

	test('capture lost in the middle drops nothing and leaves nothing behind', () => {
		const { drag, onDrop } = pressed(1, 60);
		drag.move(150);
		drag.cancel();
		expect(drag.dragging).toBe(false);
		drag.up();
		expect(onDrop).not.toHaveBeenCalled();
		expect(drag.move(30)).toBeNull();
	});

	test('it says a drag happened once, for the click the release leaves behind', () => {
		const { drag } = pressed(1, 60);
		drag.move(150);
		drag.up();
		expect(drag.justDragged()).toBe(true);
		expect(drag.justDragged()).toBe(false);
	});
});

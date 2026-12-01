// The spine's drag, on the mounted component (his call of 19/11, after the Mac froze, the mouse
// pointer too, at each drag of the divider): while it moves, only a line follows the hand, and the
// terminal and the reading column take their widths once, when he lets go. Each step used to lay
// out the whole window and the reading column's page anew, many times a second.

import { afterEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import Spine from '../src/lib/components/Spine.svelte';
import { NO_READING } from '../src/lib/column';

// jsdom has no ResizeObserver, which the spine's bind:clientHeight uses.
globalThis.ResizeObserver ??= class {
	observe() {}
	unobserve() {}
	disconnect() {}
} as unknown as typeof ResizeObserver;

let component: ReturnType<typeof mount> | null = null;

afterEach(() => {
	if (component) unmount(component);
	component = null;
	document.body.replaceChildren();
});

/** The terminal from 100 to 700 px, the spine after it, the reading column after that, in a 1600 px window. */
function stand() {
	Object.defineProperty(window, 'innerWidth', { value: 1600, configurable: true });
	const sheet = document.createElement('div');
	const terminal = document.createElement('section');
	terminal.getBoundingClientRect = () => ({ left: 100, right: 700, width: 600, top: 0, bottom: 800, height: 800, x: 100, y: 0 }) as DOMRect;
	sheet.append(terminal);
	document.body.append(sheet);
	const onMove = vi.fn();
	const onCommit = vi.fn();
	const onDragging = vi.fn();
	component = mount(Spine, {
		target: sheet,
		props: { reading: NO_READING, waiting: false, onMove, onDragging, onCommit, onReset: () => {}, onGo: () => {} }
	});
	flushSync();
	const column = document.createElement('section');
	sheet.append(column);
	const spine = sheet.querySelector<HTMLElement>('.spine')!;
	let captured = false;
	spine.setPointerCapture = () => (captured = true);
	spine.hasPointerCapture = () => captured;
	spine.releasePointerCapture = () => (captured = false);
	const pointer = (type: string, clientX: number) => {
		const e = new MouseEvent(type, { clientX, clientY: 300, button: 0, bubbles: true, cancelable: true });
		Object.defineProperty(e, 'pointerId', { value: 1 });
		spine.dispatchEvent(e);
		flushSync();
	};
	const ghost = () => spine.querySelector<HTMLElement>('.ghost');
	return { spine, pointer, ghost, onMove, onCommit, onDragging };
}

test('while the spine is dragged, only its line moves: the terminal keeps its width', () => {
	const { pointer, ghost, onMove } = stand();
	pointer('pointerdown', 700);
	pointer('pointermove', 760);
	pointer('pointermove', 800);
	expect(onMove).not.toHaveBeenCalled();
	expect(ghost()).not.toBeNull();
	expect(ghost()!.style.transform).toBe('translateX(100px)');
});

test('letting go gives the terminal its new width once, then keeps the place', () => {
	const { pointer, ghost, onMove, onCommit } = stand();
	pointer('pointerdown', 700);
	pointer('pointermove', 800);
	pointer('pointermove', 820);
	pointer('pointerup', 820);
	expect(onMove).toHaveBeenCalledTimes(1);
	expect(onMove).toHaveBeenCalledWith(720);
	expect(onCommit).toHaveBeenCalledTimes(1);
	expect(onMove.mock.invocationCallOrder[0]).toBeLessThan(onCommit.mock.invocationCallOrder[0]);
	expect(ghost()).toBeNull();
});

test('the line stops where the columns would stop: at the reading column\'s floor', () => {
	// 1600 - 100 - 52 - 360 - 10: past 1078 px the reading column would be under its floor.
	const { pointer, ghost, onMove } = stand();
	pointer('pointerdown', 700);
	pointer('pointermove', 1500);
	expect(ghost()!.style.transform).toBe('translateX(478px)');
	pointer('pointerup', 1500);
	expect(onMove).toHaveBeenCalledWith(1078);
});

test('a press that does not move is no drag: no line and no new width', () => {
	const { pointer, ghost, onMove } = stand();
	pointer('pointerdown', 700);
	expect(ghost()).toBeNull();
	pointer('pointerup', 701);
	expect(onMove).not.toHaveBeenCalled();
});

test('a drag the system takes away (pointercancel) leaves the width as it was', () => {
	const { pointer, ghost, onMove, onDragging } = stand();
	pointer('pointerdown', 700);
	pointer('pointermove', 800);
	pointer('pointercancel', 800);
	expect(onMove).not.toHaveBeenCalled();
	expect(ghost()).toBeNull();
	expect(onDragging).toHaveBeenLastCalledWith(false);
});

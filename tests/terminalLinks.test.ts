// @vitest-environment jsdom
// The links of a terminal, on a stand-in with a screen of 20 x 3 cells of 10 x 10 px at the host's origin.
import type { Terminal } from '@xterm/xterm';
import { afterEach, beforeEach, expect, test } from 'vitest';

import type { Link } from '../src/lib/links';
import { attachLinks, type TerminalLinks } from '../src/lib/terminalLinks';

const COLS = 20;
const ROWS = 3;
const LINES = ['see https://a.test/x ok', ''.padEnd(COLS), ''.padEnd(COLS)];

let host: HTMLElement;
let links: TerminalLinks;
let opened: Link[];
let term: Terminal;
let rows: string[];
let viewportY: number;

beforeEach(() => {
	// jsdom has no hit testing: the pointer is never over a drawing here.
	document.elementFromPoint = () => null;
	host = document.createElement('div');
	document.body.appendChild(host);
	const screen = document.createElement('div');
	screen.className = 'xterm-screen';
	screen.getBoundingClientRect = () => ({ left: 0, top: 0, width: COLS * 10, height: ROWS * 10 }) as DOMRect;
	host.appendChild(screen);
	viewportY = 0;
	// One 20-column line wrapped over rows 0 and 1 ("see https://a.test/x ok" is 23 characters).
	rows = [LINES[0].slice(0, COLS), LINES[0].slice(COLS).padEnd(COLS), ''.padEnd(COLS)];
	term = {
		cols: COLS,
		rows: ROWS,
		element: host,
		options: {},
		buffer: {
			active: {
				get viewportY() {
					return viewportY;
				},
				getLine: (y: number) => (y < rows.length ? { isWrapped: y === 1, translateToString: () => rows[y] } : undefined)
			}
		}
	} as unknown as Terminal;
	opened = [];
	links = attachLinks(term, host, (link) => opened.push(link));
});

afterEach(() => {
	links.dispose();
	host.remove();
});

const click = (x: number, y: number, init: MouseEventInit = {}) => {
	const e = new MouseEvent('mousedown', { clientX: x, clientY: y, button: 0, bubbles: true, cancelable: true, ...init });
	host.dispatchEvent(e);
	return e;
};

test('Cmd+click on a link opens it and the click goes no further', () => {
	const e = click(55, 5, { metaKey: true });
	expect(opened).toEqual([{ kind: 'url', url: 'https://a.test/x' }]);
	expect(e.defaultPrevented).toBe(true);
});

test('a click without Cmd, or off a link, opens nothing and is left to the terminal', () => {
	expect(click(55, 5).defaultPrevented).toBe(false);
	expect(click(5, 5, { metaKey: true }).defaultPrevented).toBe(false);
	expect(opened).toEqual([]);
});

test('with Cmd held the link under the pointer is underlined, row by row, and cleared with the pointer', () => {
	host.dispatchEvent(new MouseEvent('mousemove', { clientX: 55, clientY: 5, metaKey: true }));
	expect(host.classList.contains('on-link')).toBe(true);
	const marks = [...host.querySelectorAll<HTMLElement>('.underline > span')];
	expect(marks.map((m) => [m.style.left, m.style.top, m.style.width])).toEqual([['40px', '8px', '160px']]);
	links.clear();
	expect(host.classList.contains('on-link')).toBe(false);
	expect(host.querySelectorAll('.underline > span')).toHaveLength(0);
});

const marksOf = () => [...host.querySelectorAll<HTMLElement>('.underline > span')].map((m) => [m.style.left, m.style.top, m.style.width]);
const hover = () => host.dispatchEvent(new MouseEvent('mousemove', { clientX: 55, clientY: 5, metaKey: true }));

test('a link that wraps is underlined on each row it covers', () => {
	// 'xx https://a.test/xyz' is 21 cells: 17 on row 0 (from col 3) and 1 on row 1.
	rows = ['xx https://a.test/xy', 'z'.padEnd(COLS), ''.padEnd(COLS)];
	hover();
	expect(marksOf()).toEqual([
		['30px', '8px', '170px'],
		['0px', '18px', '10px']
	]);
});

test('the rows of a link that start above the screen are not drawn', () => {
	// The line starts on buffer row 0, scrolled out; its tail is on screen row 0.
	rows = ['xx https://a.test/xy', 'z'.padEnd(COLS), ''.padEnd(COLS), ''.padEnd(COLS)];
	viewportY = 1;
	host.dispatchEvent(new MouseEvent('mousemove', { clientX: 5, clientY: 5, metaKey: true }));
	expect(marksOf()).toEqual([['0px', '8px', '10px']]);
});

test('the underline follows the Meta key: off when it is released, back when it is pressed, not for other keys', () => {
	hover();
	expect(marksOf()).toHaveLength(1);
	window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Shift', metaKey: true }));
	expect(marksOf()).toHaveLength(1);
	window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Meta', metaKey: false }));
	expect(host.classList.contains('on-link')).toBe(false);
	expect(marksOf()).toEqual([]);
	window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Meta', metaKey: true }));
	expect(host.classList.contains('on-link')).toBe(true);
	expect(marksOf()).toHaveLength(1);
});

test('the window blurred takes the underline off', () => {
	hover();
	window.dispatchEvent(new Event('blur'));
	expect(host.classList.contains('on-link')).toBe(false);
	expect(marksOf()).toEqual([]);
});

test('an OSC 8 link opens on Cmd+click only', () => {
	const handler = term.options.linkHandler!;
	handler.activate({ metaKey: false } as MouseEvent, 'https://b.test/', { start: { x: 1, y: 1 }, end: { x: 1, y: 1 } });
	handler.activate({ metaKey: true } as MouseEvent, 'https://b.test/', { start: { x: 1, y: 1 }, end: { x: 1, y: 1 } });
	handler.activate({ metaKey: true } as MouseEvent, 'ftp://b.test/', { start: { x: 1, y: 1 }, end: { x: 1, y: 1 } });
	expect(opened).toEqual([{ kind: 'url', url: 'https://b.test/' }]);
});

test('after dispose the host listens to nothing', () => {
	links.dispose();
	click(55, 5, { metaKey: true });
	expect(opened).toEqual([]);
});

test('on Linux a link opens on Ctrl+click, and Super (Meta) is left alone', () => {
	links.dispose();
	links = attachLinks(term, host, (link) => opened.push(link), true);
	expect(click(55, 5, { metaKey: true }).defaultPrevented).toBe(false);
	expect(opened).toEqual([]);
	const e = click(55, 5, { ctrlKey: true });
	expect(opened).toEqual([{ kind: 'url', url: 'https://a.test/x' }]);
	expect(e.defaultPrevented).toBe(true);
	const handler = term.options.linkHandler!;
	handler.activate({ metaKey: true, ctrlKey: false } as MouseEvent, 'https://b.test/', { start: { x: 1, y: 1 }, end: { x: 1, y: 1 } });
	handler.activate({ metaKey: false, ctrlKey: true } as MouseEvent, 'https://c.test/', { start: { x: 1, y: 1 }, end: { x: 1, y: 1 } });
	expect(opened).toEqual([
		{ kind: 'url', url: 'https://a.test/x' },
		{ kind: 'url', url: 'https://c.test/' }
	]);
});

test('on Linux the underline follows the Control key', () => {
	links.dispose();
	links = attachLinks(term, host, (link) => opened.push(link), true);
	host.dispatchEvent(new MouseEvent('mousemove', { clientX: 55, clientY: 5, metaKey: true }));
	expect(host.classList.contains('on-link')).toBe(false);
	host.dispatchEvent(new MouseEvent('mousemove', { clientX: 55, clientY: 5, ctrlKey: true }));
	expect(marksOf()).toHaveLength(1);
	window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Control', ctrlKey: false }));
	expect(marksOf()).toEqual([]);
	window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Control', ctrlKey: true }));
	expect(marksOf()).toHaveLength(1);
});

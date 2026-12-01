// The links of a terminal, whatever it shows: Cmd+click opens the one under the pointer, the one
// under it is underlined while Cmd is held, and a link a program marked (OSC 8) opens on Cmd+click
// too. What a link opens, and where an error goes, is the caller's (`open`). On Linux the key is
// Ctrl, the desktop taking Super (`linkKey` in platform.ts).
import type { Terminal } from '@xterm/xterm';
import { linkHeld, linkKey, onLinux } from '$lib/platform';
import { inDrawing, linkInDrawing } from '$lib/drawnText';
import { lineAround, linkSpanAt, oscLink, spanRows, type Link, type LinkSpan } from '$lib/links';

/**
 * The link under a point of the screen: its cell from the screen's size, in the line it wraps
 * with, and the visible row that line starts on (negative when it starts above the screen).
 */
function linkUnder(term: Terminal, x: number, y: number): (LinkSpan & { top: number; screen: DOMRect }) | null {
	const screenElement = term.element?.querySelector('.xterm-screen');
	if (!screenElement) return null;
	const screen = screenElement.getBoundingClientRect();
	const col = Math.floor(((x - screen.left) / screen.width) * term.cols);
	const row = Math.floor(((y - screen.top) / screen.height) * term.rows);
	if (col < 0 || col >= term.cols || row < 0 || row >= term.rows) return null;
	const buffer = term.buffer.active;
	const { text, index, first } = lineAround(buffer, buffer.viewportY + row, col, term.cols);
	const span = linkSpanAt(text, index);
	return span && { ...span, top: first - buffer.viewportY, screen };
}

export interface TerminalLinks {
	/** Takes the underline and the pointer off: what scrolls under a still mouse moves the link away from it. */
	clear(): void;
	/** Removes the listeners it added to the host and the window; the underline element, the `linkHandler` and the `on-link` class stay with the terminal and its host. */
	dispose(): void;
}

/** Wires the links of a terminal open on `host`; `open` gets the link a Cmd+click (Ctrl+click on Linux) chose. */
export function attachLinks(term: Terminal, host: HTMLElement, open: (link: Link) => void, linux = onLinux): TerminalLinks {
	const held = (e: { metaKey: boolean; ctrlKey: boolean }) => linkHeld(e, linux);
	const key = linkKey(linux);
	// Cmd+click opens the link under it, as in iTerm, before xterm sees the click: it never
	// reaches the program, which takes every other click of the mouse.
	const onLink = (e: MouseEvent) => {
		if (!held(e) || e.button !== 0) return;
		// Over a drawing, the link is in its text: the rows under it hold the frame, somewhere else.
		const link = inDrawing(e.target) ? linkInDrawing(e.target, e.clientX, e.clientY) : linkUnder(term, e.clientX, e.clientY)?.link;
		if (!link) return;
		e.preventDefault();
		e.stopPropagation();
		open(link);
	};
	host.addEventListener('mousedown', onLink, true);
	// A link a program marked (OSC 8: the sessions have FORCE_HYPERLINK) opens on Cmd+click too,
	// whatever its text says; a plain click stays the program's.
	term.options.linkHandler = {
		allowNonHttpProtocols: true,
		activate: (e, uri) => {
			const link = held(e) ? oscLink(uri) : null;
			if (link) open(link);
		}
	};
	// With Cmd held, the link under the mouse is underlined and the pointer says it opens, as in
	// iTerm. The underline is drawn over the screen, cell by cell, row by row when it wraps.
	const underline = document.createElement('div');
	underline.className = 'underline';
	host.appendChild(underline);
	let pointer: { x: number; y: number } | null = null;
	let cmd = false;
	const paint = () => {
		const over = pointer && inDrawing(document.elementFromPoint(pointer.x, pointer.y));
		const under = cmd && pointer && !over ? linkUnder(term, pointer.x, pointer.y) : null;
		host.classList.toggle('on-link', under !== null);
		if (!under) {
			underline.replaceChildren();
			return;
		}
		const origin = host.getBoundingClientRect();
		const width = under.screen.width / term.cols;
		const height = under.screen.height / term.rows;
		const marks: HTMLElement[] = [];
		for (const part of spanRows(under.start, under.end, term.cols)) {
			const row = under.top + part.row;
			if (row < 0 || row >= term.rows) continue;
			const mark = document.createElement('span');
			mark.style.left = `${under.screen.left - origin.left + part.col * width}px`;
			mark.style.top = `${under.screen.top - origin.top + (row + 1) * height - 2}px`;
			mark.style.width = `${part.length * width}px`;
			marks.push(mark);
		}
		underline.replaceChildren(...marks);
	};
	const onMove = (e: MouseEvent) => {
		pointer = { x: e.clientX, y: e.clientY };
		cmd = held(e);
		paint();
	};
	const clear = () => {
		pointer = null;
		paint();
	};
	const onCmd = (e: KeyboardEvent) => {
		if (e.key !== key || cmd === held(e)) return;
		cmd = held(e);
		paint();
	};
	const onBlur = () => {
		cmd = false;
		paint();
	};
	host.addEventListener('mousemove', onMove);
	host.addEventListener('mouseleave', clear);
	window.addEventListener('keydown', onCmd, true);
	window.addEventListener('keyup', onCmd, true);
	window.addEventListener('blur', onBlur);
	return {
		clear,
		dispose() {
			host.removeEventListener('mousedown', onLink, true);
			host.removeEventListener('mousemove', onMove);
			host.removeEventListener('mouseleave', clear);
			window.removeEventListener('keydown', onCmd, true);
			window.removeEventListener('keyup', onCmd, true);
			window.removeEventListener('blur', onBlur);
		}
	};
}

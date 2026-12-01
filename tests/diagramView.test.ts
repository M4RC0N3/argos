// The drawing of a diagram, on stand-ins for its element: the vitest environment has no DOM.

import { expect, test, vi } from 'vitest';

vi.mock('../src/lib/diagram', () => ({ diagrams: { render: async () => ({ error: true }) } }));

import { buildDiagram, unlink } from '../src/lib/diagramView';

test('a press on the diagram keeps the keyboard with the terminal', () => {
	const on: Record<string, (e: Event) => void> = {};
	const el = {
		classList: { add() {} },
		addEventListener: (type: string, handler: (e: Event) => void) => (on[type] = handler),
		replaceChildren() {},
		textContent: ''
	} as unknown as HTMLElement;
	buildDiagram('flowchart LR\n  A --> B')(el, { hide() {}, show() {}, resize() {}, remove() {} });
	const press = { preventDefault: vi.fn(), stopPropagation: vi.fn() } as unknown as Event;
	on.mousedown(press);
	// No selection of the rows under the drawing, and the focus stays where it was.
	expect(press.stopPropagation).toHaveBeenCalled();
	expect(press.preventDefault).toHaveBeenCalled();
});

test('a link the diagram\'s author put in it is no link in the window', () => {
	const svg = '<svg><g><a xlink:href="https://example.test/x"><g class="node"><text>A</text></g></a></g><animate/></svg>';
	expect(unlink(svg)).toBe('<svg><g><g class="node"><text>A</text></g></g><animate/></svg>');
});

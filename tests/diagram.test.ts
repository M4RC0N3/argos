// The diagram renderer, on a stand-in for mermaid: mermaid itself needs a browser's layout to
// measure its labels, so what is tested here is what the renderer adds around it.

import { expect, test, vi } from 'vitest';

import { createDiagrams, KEEP, type MermaidLike } from '../src/lib/diagram';

function fake(fail = (_: string) => false) {
	const ids: string[] = [];
	const mermaid: MermaidLike = {
		initialize: vi.fn(),
		render: vi.fn(async (id: string, text: string) => {
			ids.push(id);
			if (fail(text)) throw new Error('Parse error');
			return { svg: `<svg data-text="${text}"></svg>` };
		})
	};
	return { mermaid, ids, load: vi.fn(async () => mermaid) };
}

test('a source is rendered once, however many times it is asked', async () => {
	const f = fake();
	const diagrams = createDiagrams(f.load);
	const [a, b] = await Promise.all([diagrams.render('graph LR\n  A --> B'), diagrams.render('graph LR\n  A --> B')]);
	expect(a).toEqual(b);
	expect(a).toEqual({ svg: '<svg data-text="graph LR\n  A --> B"></svg>' });
	expect(f.mermaid.render).toHaveBeenCalledTimes(1);
});

test('mermaid starts strict, once', async () => {
	const f = fake();
	const diagrams = createDiagrams(f.load);
	await diagrams.render('graph LR\n  A --> B');
	await diagrams.render('graph TD\n  C --> D');
	expect(f.load).toHaveBeenCalledTimes(1);
	expect(f.mermaid.initialize).toHaveBeenCalledTimes(1);
	expect(f.mermaid.initialize).toHaveBeenCalledWith(
		expect.objectContaining({ securityLevel: 'strict', startOnLoad: false, theme: 'base' })
	);
});

test('a source mermaid refuses is a diagram with an error', async () => {
	const f = fake((text) => text.includes('???'));
	const diagrams = createDiagrams(f.load);
	expect(await diagrams.render('graph ???')).toEqual({ error: true });
	expect(await diagrams.render('graph ???')).toEqual({ error: true });
	expect(f.mermaid.render).toHaveBeenCalledTimes(1);
});

test('each render gets an id of its own', async () => {
	const f = fake();
	const diagrams = createDiagrams(f.load);
	await diagrams.render('graph LR\n  A --> B');
	await diagrams.render('graph TD\n  C --> D');
	expect(new Set(f.ids).size).toBe(2);
});

test('a code row Claude Code broke at the width is joined back when the source as printed does not draw', async () => {
	const f = fake((text) => text.includes('as\ncélulas'));
	const diagrams = createDiagrams(f.load);
	const printed = 'flowchart LR\n  A[escreve] --> B[lê as\ncélulas]\n  B --> C';
	expect(await diagrams.render(printed)).toEqual({
		svg: '<svg data-text="flowchart LR\n  A[escreve] --> B[lê as células]\n  B --> C"></svg>'
	});
});

test('a source that draws neither way is one error, after two tries', async () => {
	const f = fake(() => true);
	const diagrams = createDiagrams(f.load);
	expect(await diagrams.render('flowchart LR\n  A --> B[x\ny]')).toEqual({ error: true });
	expect(f.mermaid.render).toHaveBeenCalledTimes(2);
});

test('a source with no row to join is tried once', async () => {
	const f = fake(() => true);
	const diagrams = createDiagrams(f.load);
	expect(await diagrams.render('flowchart LR\n  A --> B')).toEqual({ error: true });
	expect(f.mermaid.render).toHaveBeenCalledTimes(1);
});

test('only the last KEEP diagrams stay drawn, the one asked again counting as new', async () => {
	const f = fake();
	const diagrams = createDiagrams(f.load);
	const source = (i: number) => `graph LR\n  A${i} --> B`;
	for (let i = 0; i < KEEP; i++) await diagrams.render(source(i));
	await diagrams.render(source(0)); // asked again: now the newest
	await diagrams.render(source(KEEP)); // one past the limit: the oldest, source(1), goes
	expect(f.mermaid.render).toHaveBeenCalledTimes(KEEP + 1);
	await diagrams.render(source(0));
	expect(f.mermaid.render).toHaveBeenCalledTimes(KEEP + 1);
	await diagrams.render(source(1));
	expect(f.mermaid.render).toHaveBeenCalledTimes(KEEP + 2);
});

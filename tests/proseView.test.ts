// The drawings of the reading pieces of slice 4, on stand-ins for their elements.

import { expect, test, vi } from 'vitest';

import { buildCallout, buildSeal, buildStrip, buildTimeline, cardBox, fitCard, LABEL_CELLS } from '../src/lib/proseView';
import { ATTENTION, blank, only, quote, row, STATE, STRIP, TIMELINE } from './rows';
import { all, element, withClass, type StandIn } from './standIn';

const ITEM = { hide() {}, show() {}, resize() {}, remove() {} };
function drawn(build: (el: HTMLElement, item: typeof ITEM) => void) {
	const root = element('div');
	build(root as unknown as HTMLElement, ITEM);
	return root;
}
const texts = (nodes: StandIn[]) => nodes.map((n) => n.textContent);

const PARA_VOCE = [
	blank(),
	quote('Para você: Reiniciar o hub do MCP.', { bold: ['Para você:'] }),
	quote(''),
	quote('make -C ~/workspace/infra/mcp-hub restart', { code: ['make -C ~/workspace/infra/mcp-hub restart'] }),
	blank()
];

test('the timeline draws a time, a dot and the text per item, each at its rows height', () => {
	const [tl] = only([blank(), ...TIMELINE, blank()], 'timeline');
	const build = buildTimeline(tl);
	const root = drawn(build);
	expect(build.kind).toBe('timeline');
	expect([...root.classes]).toEqual(['piece-drawn', 'piece-timeline']);
	const items = withClass(root, 'tl-i');
	// One box inside each item, which centers the time, the dot and the text in the item's rows.
	expect(items.map((i) => i.children.map((c) => [...c.classes]))).toEqual([[['in']], [['in']], [['in']]]);
	expect(items.map((i) => texts(i.children[0].children))).toEqual([
		['10:37', '', 'a primeira coisa aconteceu'],
		['10:52', '', 'a segunda, com texto bastante para quebrar numa segunda linha do terminal de teste de cento e dez colunas'],
		['29/10', '', 'a terceira, numa data']
	]);
	expect(items.map((i) => i.style.height)).toEqual(['calc(var(--row) * 1)', 'calc(var(--row) * 2)', 'calc(var(--row) * 1)']);
});

test('a seal draws its word in its box and the text with its bold', () => {
	const [seal] = only([row('  - [aberto] Merge do PR: espera você', { bold: ['Merge do PR: '] }), blank()], 'stamp');
	const root = drawn(buildSeal(seal));
	const word = withClass(root, 'seal')[0];
	expect([word.textContent, word.classes.has('aberto')]).toEqual(['aberto', true]);
	expect(texts(all(root, 'strong'))).toEqual(['Merge do PR:']);
	expect(withClass(root, 'seal-i')[0].textContent).toBe('abertoMerge do PR: espera você');
});

test('a list of seals is one drawing: a row per item at its rows height, the word and the text in a box that centers them', () => {
	const [seals] = only(
		[
			row('  - [feito] a primeira coisa'),
			row('  - [aberto] Merge do PR: espera você, com texto bastante para quebrar numa segunda linha do terminal de teste', {
				bold: ['Merge do PR: ']
			}),
			row('    de cento e dez colunas'),
			blank()
		],
		'stamp'
	);
	const build = buildSeal(seals);
	const root = drawn(build);
	expect(build.kind).toBe('seal');
	expect([...root.classes]).toEqual(['piece-drawn', 'piece-seal']);
	const items = withClass(root, 'seal-i');
	expect(items.map((i) => i.style.height)).toEqual(['calc(var(--row) * 1)', 'calc(var(--row) * 2)']);
	expect(items.map((i) => i.children.map((c) => [...c.classes]))).toEqual([[['in']], [['in']]]);
	expect(items.map((i) => texts(i.children[0].children))).toEqual([
		['feito', 'a primeira coisa'],
		['aberto', 'Merge do PR: espera você, com texto bastante para quebrar numa segunda linha do terminal de teste de cento e dez colunas']
	]);
	expect(withClass(root, 'seal').map((s) => [...s.classes])).toEqual([
		['seal', 'feito'],
		['seal', 'aberto']
	]);
});

test('the strip draws the big value and its label per part, tight with no room', () => {
	const [strip] = only([blank(), STRIP, blank()], 'numbers');
	const root = drawn(buildStrip(strip));
	expect(texts(all(root, 'b'))).toEqual(['1609', '3,5 s', '0']);
	expect(texts(all(root, 'span'))).toEqual(['testes', 'de suíte', 'falhas']);
	expect(root.classes.has('tight')).toBe(false);
	const [bare] = only([STRIP], 'numbers');
	expect(drawn(buildStrip(bare)).classes.has('tight')).toBe(true);
});

test('Para você draws its head, the title, and the command with its copy button', async () => {
	const [c] = only(PARA_VOCE, 'callout');
	const write = vi.fn(async () => {});
	const build = buildCallout(c, write);
	const root = drawn(build);
	expect(build.kind).toBe('callout');
	expect([...root.classes]).toEqual(['piece-drawn', 'piece-callout']);
	expect(texts(withClass(root, 'lbl'))).toEqual(['Para você']);
	expect(texts(all(root, 'h3'))).toEqual(['Reiniciar o hub do MCP.']);
	expect(all(root, 'p')).toEqual([]);
	const code = all(root, 'code')[0];
	expect(code.textContent).toBe('make -C ~/workspace/infra/mcp-hub restart');
	expect(code.children.map((t) => [...t.classes][0])).toContain('w-program');
	const button = all(root, 'button')[0];
	expect(button.textContent).toBe('copiar');
	await button.listeners.click[0]({ stopPropagation() {} });
	expect(write).toHaveBeenCalledWith('make -C ~/workspace/infra/mcp-hub restart');
});

test('in a card, a file is one path and a text one plain run, never a program (10/11)', () => {
	const path = '~/entrega/relatorio-final.pdf';
	const address = 'Rua das Flores, 120, Sala 3';
	const [c] = only(
		[
			blank(),
			quote('Para você: Mandar o arquivo para este endereço.', { bold: ['Para você:'] }),
			quote(''),
			quote(path, { code: [path] }),
			quote(''),
			quote(address, { code: [address] }),
			blank()
		],
		'callout'
	);
	const codes = all(drawn(buildCallout(c)), 'code');
	expect(codes.map((code) => code.textContent)).toEqual([path, address]);
	expect(codes.map((code) => code.children.map((t) => [...t.classes][0]))).toEqual([['w-path'], ['w-plain']]);
});

test('in a card, a file has Finder before copiar, and a click shows its path; a text has copiar alone', () => {
	const path = '~/entrega/relatorio-final.pdf';
	const address = 'Rua das Flores, 120, Sala 3';
	const [c] = only(
		[
			blank(),
			quote('Para você: Mandar o arquivo para este endereço.', { bold: ['Para você:'] }),
			quote(''),
			quote(path, { code: [path] }),
			quote(''),
			quote(address, { code: [address] }),
			blank()
		],
		'callout'
	);
	const show = vi.fn();
	const root = drawn(buildCallout(c, async () => {}, show));
	const buttons = all(root, 'button');
	expect(buttons.map((b) => b.textContent)).toEqual(['Finder', 'copiar', 'copiar']);
	buttons[0].listeners.click[0]({ stopPropagation() {} });
	expect(show).toHaveBeenCalledWith({ kind: 'reveal', path });
	// With nobody to show it (a drawing made with no window), the file has the copy button alone.
	expect(all(drawn(buildCallout(c)), 'button').map((b) => b.textContent)).toEqual(['copiar', 'copiar']);
});

test('in a card, an open of one target has abrir before copiar, and the click sends the target', () => {
	const open = 'open ~/entrega/relatorio-final.pdf';
	const merge = 'gh pr merge 12 --squash';
	const [c] = only(
		[
			blank(),
			quote('Para você: Conferir o relatório e mesclar.', { bold: ['Para você:'] }),
			quote(''),
			quote(open, { code: [open] }),
			quote(''),
			quote(merge, { code: [merge] }),
			blank()
		],
		'callout'
	);
	const ask = vi.fn();
	const buttons = all(drawn(buildCallout(c, async () => {}, ask)), 'button');
	// Mutation: a button for every command -> a click runs a merge.
	expect(buttons.map((b) => b.textContent)).toEqual(['abrir', 'copiar', 'copiar']);
	buttons[0].listeners.click[0]({ stopPropagation() {} });
	expect(ask).toHaveBeenCalledWith({ kind: 'open', target: '~/entrega/relatorio-final.pdf' });
});

test('in a card, a command has the terminal word before copiar, and the click takes the text takeText gives', () => {
	const bang = '! make -C ~/x install';
	const [c] = only(
		[
			blank(),
			quote('Para você: Instalar de novo.', { bold: ['Para você:'] }),
			quote(''),
			quote(bang, { code: [bang] }),
			blank()
		],
		'callout'
	);
	const take = vi.fn(async (_text: string) => null);
	const card = drawn(buildCallout(c, async () => {}, undefined, take));
	// Final review, M2: a code the card cuts with "…" shows whole under the pointer, before the click.
	expect(all(card, 'code')[0]).toMatchObject({ title: bang });
	const buttons = all(card, 'button');
	expect(buttons.map((b) => b.textContent)).toEqual(['terminal', 'copiar']);
	expect(buttons.map((b) => [...b.classes])).toEqual([['copy', 'act', 'take'], ['copy']]);
	expect(buttons[0]).toMatchObject({ title: 'Levar ao terminal da coluna' });
	buttons[0].listeners.click[0]({ stopPropagation() {} });
	// Mutation: the click takes the copy -> the `!` reaches zsh, which reads it as history.
	expect(take.mock.calls).toEqual([['make -C ~/x install']]);
	// With no take handed (a drawing made with no column), copiar alone, as before.
	expect(all(drawn(buildCallout(c)), 'button').map((b) => b.textContent)).toEqual(['copiar']);
});

test('in a card, every command takes the terminal word, and a file, an open and a text keep their own buttons', () => {
	const codes = [
		'~/entrega/relatorio-final.pdf',
		'open ~/entrega/relatorio-final.pdf',
		'gh pr merge 12 --squash',
		'Rua das Flores, 120, Sala 3',
		'make -C ~/x install'
	];
	const [c] = only(
		[
			blank(),
			quote('Para você: Conferir, mesclar e mandar.', { bold: ['Para você:'] }),
			...codes.flatMap((code) => [quote(''), quote(code, { code: [code] })]),
			blank()
		],
		'callout'
	);
	expect(c.commands.map((one) => one.copy)).toEqual(codes);
	const take = vi.fn(async (_text: string) => null);
	const words = all(drawn(buildCallout(c, async () => {}, vi.fn(), take)), 'button').map((b) => b.textContent);
	// Mutation: the terminal's word only for the first command -> the merge has copiar alone.
	expect(words).toEqual(['Finder', 'copiar', 'abrir', 'copiar', 'terminal', 'copiar', 'copiar', 'terminal', 'copiar']);
	// With a take and no ask: the commands keep the terminal's word, the file and the open copiar alone.
	expect(all(drawn(buildCallout(c, async () => {}, undefined, take)), 'button').map((b) => b.textContent)).toEqual([
		'copiar',
		'copiar',
		'terminal',
		'copiar',
		'copiar',
		'terminal',
		'copiar'
	]);
});

test('a card drawn again keeps the take on its way: a second click before the answer takes nothing', async () => {
	const [c] = only(PARA_VOCE, 'callout');
	let answer: (v: string | null) => void = () => {};
	const take = vi.fn((_text: string) => new Promise<string | null>((resolve) => (answer = resolve)));
	const build = buildCallout(c, async () => {}, undefined, take);
	const word = () => all(drawn(build), 'button')[0];
	const first = word().listeners.click[0]({ stopPropagation() {} });
	// Mutation: the acts made inside the build -> each drawing has a guard of its own.
	word().listeners.click[0]({ stopPropagation() {} });
	expect(take).toHaveBeenCalledTimes(1);
	answer(null);
	await first;
	word().listeners.click[0]({ stopPropagation() {} });
	expect(take).toHaveBeenCalledTimes(2);
});

test('Atenção draws label and text with no title', () => {
	const [c] = only([blank(), ...ATTENTION, blank()], 'callout');
	const root = drawn(buildCallout(c));
	expect(all(root, 'h3')).toEqual([]);
	expect(texts(all(root, 'p'))).toEqual([
		'um destaque que não pode passar batido, com texto suficiente para ocupar duas linhas no terminal de teste.'
	]);
	expect(withClass(root, 'callout')[0].classes.has('attention')).toBe(true);
	expect(root.classes.has('tight')).toBe(false);
	const [bare] = only([...ATTENTION, blank()], 'callout');
	expect(drawn(buildCallout(bare)).classes.has('tight')).toBe(true);
});

test('Estado draws the label, the word, and the fields with their dots', () => {
	const [c] = only([blank(), STATE, blank()], 'callout');
	const build = buildCallout(c);
	const root = drawn(build);
	expect(build.kind).toBe('state');
	expect([...root.classes]).toEqual(['piece-drawn', 'piece-state']);
	expect(texts(withClass(root, 'k'))).toEqual(['Estado']);
	expect(texts(withClass(root, 'v'))).toEqual(['esperando']);
	expect(withClass(root, 'fields')[0].textContent).toBe('frente: teste · próximo: nada · espera: ele · prova: vi');
	expect(all(root, 'em').length).toBe(3);
	// One line of text: the fields go on right after the word, in the box that centers the line.
	const [line] = withClass(root, 'state-line');
	expect(line.children.map((c) => [...c.classes])).toEqual([['in']]);
	expect(line.children[0].children.map((c) => [c.tag, c.textContent])).toEqual([
		['span', 'Estado'],
		['#text', ' '],
		['span', 'esperando'],
		['#text', ' '],
		['span', 'frente: teste · próximo: nada · espera: ele · prova: vi']
	]);
});

/** The card of a callout: its head (the owner's icon and the label) and its body. */
function card(lines: ReturnType<typeof blank>[]) {
	const [c] = only(lines, 'callout');
	const root = drawn(buildCallout(c));
	const [box] = withClass(root, 'callout');
	const [head] = withClass(box, 'owner');
	const [body] = withClass(box, 'body');
	return { c, box, head, body };
}

const ATENCAO = [blank(), quote('Atenção: não há volta limpa.', { bold: ['Atenção:'] }), blank()];

test("a card says whose it is: the owner's tone, then a head with the icon and the label (16/11)", () => {
	const owners = [
		[ATENCAO, 'attention'],
		[[blank(), quote('Decisão sua: Trocar agora?', { bold: ['Decisão', 'sua:'] }), quote('Recomendo no fim do mês.'), blank()], 'decision'],
		[PARA_VOCE, 'yours'],
		[[blank(), quote('Causa: o cache velho.', { bold: ['Causa:'] }), blank()], 'note']
	] as const;
	for (const [lines, tone] of owners) {
		const { box, head, body } = card([...lines]);
		expect([...box.classes]).toEqual(['callout', tone, 'side']);
		expect(box.children).toEqual([head, body]);
		expect(head.children.map((n) => [n.tag, [...n.classes]])).toEqual([
			['i', ['ico']],
			['span', ['lbl']]
		]);
	}
});

test('a card keeps the text as wide as Claude Code printed it, the label in a column beside it (16/11)', () => {
	const { c, box } = card(ATENCAO);
	const g = cardBox(c.width, c.cols);
	expect(g.side).toBe(true);
	expect([box.style.left, box.style.paddingLeft, box.style.paddingRight]).toEqual(
		[g.left, g.padLeft, g.padRight].map((n) => `calc(var(--cell) * ${n})`)
	);
	expect(box.style.width).toBe(`calc(var(--cell) * ${Math.min(g.cells, g.cap)})`);
	expect(box.style.gridTemplateColumns).toBe(`calc(var(--cell) * ${LABEL_CELLS}) minmax(0, 1fr)`);
});

test('in a terminal with no room beside the text, the label goes back over it (16/11)', () => {
	const { c, box } = card([row('x'.repeat(100)), blank(), quote('Atenção: não há volta limpa.', { bold: ['Atenção:'] }), blank()]);
	expect(c.width).toBe(100);
	expect(cardBox(c.width, c.cols).side).toBe(false);
	expect([...box.classes]).toEqual(['callout', 'attention', 'top']);
});

test('the text never breaks sooner than the terminal did, up to an answer printed at its full width (16/11)', () => {
	// The text box: the card held to its cap, less its padding, and less the label's column beside it.
	const text = (width: number, cols: number) => {
		const g = cardBox(width, cols);
		return Math.min(g.cells, g.cap) - g.padLeft - g.padRight - (g.side ? LABEL_CELLS + 1 : 0);
	};
	for (const cols of [60, 80, 110, 160])
		for (let width = 12; width <= cols; width++) {
			// Claude Code's text sits after 4 cells of margin and bar.
			expect(text(width, cols), `${width} of ${cols}`).toBeGreaterThanOrEqual(width - 4);
			const g = cardBox(width, cols);
			expect(g.left + Math.min(g.cells, g.cap), `${width} of ${cols}`).toBeLessThanOrEqual(cols);
		}
});

test("a card reaches into the blank rows it takes, and keeps off another piece's (16/11)", () => {
	const roomy = card(ATENCAO).box;
	expect([roomy.style.top, roomy.style.bottom]).toEqual(['calc(var(--row) - 12px)', 'calc(var(--row) - 12px)']);
	const [first, second] = only(
		[blank(), quote('Atenção: um.', { bold: ['Atenção:'] }), blank(), quote('Causa: dois.', { bold: ['Causa:'] })],
		'callout'
	);
	const boxOf = (c: typeof first) => withClass(drawn(buildCallout(c)), 'callout')[0];
	expect([boxOf(first).style.top, boxOf(first).style.bottom]).toEqual(['calc(var(--row) - 12px)', 'calc(var(--row) - 12px)']);
	expect([boxOf(second).style.top, boxOf(second).style.bottom]).toEqual(['2px', '2px']);
});

test('a decision draws its question as the title and its advice under it', () => {
	const { body } = card([blank(), quote('Decisão sua: Trocar agora ou no fim do mês?', { bold: ['Decisão', 'sua:'] }), quote('Recomendo no fim do mês.'), blank()]);
	expect(texts(all(body, 'h3'))).toEqual(['Trocar agora ou no fim do mês?']);
	expect(texts(all(body, 'p'))).toEqual(['Recomendo no fim do mês.']);
});

/** A card whose content takes `need` px: with `snug`, `saved` px less; it has `has` px, and `room` more with its blank rows whole. */
function sized(need: number, has: number, saved = 8, room = 16) {
	const box = element('div');
	box.style.top = 'calc(var(--row) - 12px)';
	box.style.bottom = 'calc(var(--row) - 12px)';
	const whole = () => box.style.top === '1px';
	Object.defineProperties(box, {
		scrollHeight: { get: () => Math.max(need - (box.classes.has('snug') ? saved : 0), has + (whole() ? room : 0)) },
		clientHeight: { get: () => has + (whole() ? room : 0) }
	});
	return box as unknown as HTMLElement & StandIn;
}

test('a card that fits keeps its padding and its space (16/11)', () => {
	const box = sized(50, 52);
	fitCard(box, { above: 1, below: 1 });
	expect([box.classes.has('snug'), box.style.top]).toEqual([false, 'calc(var(--row) - 12px)']);
});

test('a card that does not fit draws its parts closer first (16/11)', () => {
	const box = sized(56, 52);
	fitCard(box, { above: 1, below: 0 });
	expect([box.classes.has('snug'), box.style.top]).toEqual([true, 'calc(var(--row) - 12px)']);
});

test('a card that still does not fit takes its blank rows whole (16/11)', () => {
	const box = sized(70, 52);
	fitCard(box, { above: 1, below: 0 });
	expect([box.classes.has('snug'), box.style.top, box.style.bottom]).toEqual([true, '1px', '1px']);
});

test("no part of a card has a class the selection reads as a row of a table or a chart (16/11)", () => {
	const { box } = card(PARA_VOCE);
	const classes = (n: StandIn): string[] => [...n.classes, ...n.children.flatMap(classes)];
	expect(classes(box).filter((c) => ['head', 'bar-i', 'tl-i', 'seal-i', 'state-line', 'part'].includes(c))).toEqual([]);
});

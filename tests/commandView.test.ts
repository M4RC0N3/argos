// The copy button of a command, on stand-ins for its elements: the vitest environment has no DOM.

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { COPIED_MS, actOf, buildCopy, type Act } from '../src/lib/commandView';
import type { Command } from '../src/lib/pieces';

interface StandIn {
	textContent: string;
	classes: Set<string>;
	style: Record<string, string>;
	on: Record<string, (e: Event) => unknown>;
	children: StandIn[];
}

function standIn(): StandIn & Record<string, unknown> {
	const el: StandIn & Record<string, unknown> = {
		textContent: '',
		classes: new Set(),
		style: {},
		on: {},
		children: [],
		type: '',
		className: '',
		classList: {
			add: (c: string) => el.classes.add(c),
			remove: (c: string) => el.classes.delete(c)
		},
		addEventListener: (name: string, f: (e: Event) => unknown) => (el.on[name] = f),
		append: (child: StandIn) => el.children.push(child),
		ownerDocument: { createElement: () => standIn() }
	};
	return el;
}

/** The item's element and its button, built for `copy` at column 30. */
function built(write: (text: string) => Promise<void>) {
	const el = standIn();
	buildCopy('make -C ~/x install', 30, write)(el as unknown as HTMLElement);
	return { el, button: el.children[0] };
}

const event = () => ({ preventDefault: vi.fn(), stopPropagation: vi.fn() }) as unknown as Event & {
	preventDefault: ReturnType<typeof vi.fn>;
	stopPropagation: ReturnType<typeof vi.fn>;
};

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

test('the button says copiar, at its column, and lets the pointer through the rest of the row', () => {
	const { el, button } = built(async () => {});
	expect(el.classes.has('piece-command')).toBe(true);
	expect(button.textContent).toBe('copiar');
	expect(button.style.left).toBe('calc(var(--cell) * 30)');
});

test('a click writes the command and says copiado, then copiar again', async () => {
	const write = vi.fn(async () => {});
	const { button } = built(write);
	await button.on.click(event());
	expect(write).toHaveBeenCalledWith('make -C ~/x install');
	expect(button.textContent).toBe('copiado');
	expect(button.classes.has('done')).toBe(true);
	await vi.advanceTimersByTimeAsync(COPIED_MS);
	expect(button.textContent).toBe('copiar');
	expect(button.classes.has('done')).toBe(false);
});

test('a write that fails says so', async () => {
	const { button } = built(async () => {
		throw new Error('negado');
	});
	await button.on.click(event());
	expect(button.textContent).toBe('não copiou');
});

test('a press on the button starts no selection and leaves the focus with the terminal', () => {
	const { button } = built(async () => {});
	const e = event();
	button.on.mousedown(e);
	expect(e.preventDefault).toHaveBeenCalled();
	expect(e.stopPropagation).toHaveBeenCalled();
});

test('with a file, the Finder button comes before the copy button, at its own column', () => {
	const el = standIn();
	const show = vi.fn();
	buildCopy('/tmp/entrega/relatorio-final.pdf', 30, async () => {}, { x: 22, word: 'Finder', title: 'Mostrar no Finder', run: show })(el as unknown as HTMLElement);
	const [finder, copy] = el.children;
	expect(el.children.map((b) => b.textContent)).toEqual(['Finder', 'copiar']);
	expect(finder.style.left).toBe('calc(var(--cell) * 22)');
	expect(copy.style.left).toBe('calc(var(--cell) * 30)');
});

test('a click on Finder shows the file, and a press on it leaves the selection and the focus as they were', () => {
	const el = standIn();
	const show = vi.fn();
	buildCopy('/tmp/entrega/relatorio-final.pdf', 30, async () => {}, { x: 22, word: 'Finder', title: 'Mostrar no Finder', run: show })(el as unknown as HTMLElement);
	const [finder] = el.children;
	const press = event();
	finder.on.mousedown(press);
	expect(press.preventDefault).toHaveBeenCalled();
	expect(press.stopPropagation).toHaveBeenCalled();
	expect(show).not.toHaveBeenCalled();
	const click = event();
	finder.on.click(click);
	expect(click.stopPropagation).toHaveBeenCalled();
	expect(show).toHaveBeenCalledTimes(1);
});

test('with no file there is the copy button alone', () => {
	const { el } = built(async () => {});
	expect(el.children.map((b) => b.textContent)).toEqual(['copiar']);
});

test('a picture alone on its row has "ver", which asks the window for the picture and nothing else', () => {
	// His idea of 23/11. Mutation: Finder for every file -> a picture's path only shows where it is.
	const command = (over: Partial<Command>) => ({ file: null, open: null, take: null, ...over }) as Command;
	const ask = vi.fn();
	const act = actOf(command({ file: '/tmp/claude-501/amostra.png' }), ask);
	expect(act).toMatchObject({ word: 'ver', title: 'Ver na coluna' });
	act?.run();
	expect(ask).toHaveBeenCalledTimes(1);
	expect(ask).toHaveBeenLastCalledWith({ kind: 'picture', path: '/tmp/claude-501/amostra.png' });
	// A drawing is no picture of the column: it keeps the Finder.
	expect(actOf(command({ file: '/tmp/claude-501/logo.svg' }), ask)).toMatchObject({ word: 'Finder' });
	// With nobody to ask, no word.
	expect(actOf(command({ file: '/tmp/claude-501/amostra.png' }))).toBeNull();
});

test('what the second button of a lone code is: Finder for a file, and for an open what the click will do', () => {
	const command = (over: Partial<Command>) => ({ file: null, open: null, take: null, ...over }) as Command;
	const ask = vi.fn();
	expect(actOf(command({}), ask)).toBeNull();
	const file = actOf(command({ file: '/tmp/entrega/relatorio-final.pdf' }), ask);
	expect(file).toMatchObject({ word: 'Finder', title: 'Mostrar no Finder' });
	file?.run();
	expect(ask).toHaveBeenLastCalledWith({ kind: 'reveal', path: '/tmp/entrega/relatorio-final.pdf' });
	const said = (as: 'web' | 'document' | 'finder') => {
		const act = actOf(command({ open: { target: 'alvo', as } }), ask);
		act?.run();
		return [act?.word, act?.title];
	};
	expect(said('web')).toEqual(['abrir', 'Abrir no navegador']);
	expect(said('document')).toEqual(['abrir', 'Abrir no app do arquivo']);
	// Mutation: "abrir" for every open -> the button promises to open what the shell only shows.
	expect(said('finder')).toEqual(['Finder', 'Mostrar no Finder']);
	// The click sends the target, never the command's text.
	expect(ask).toHaveBeenLastCalledWith({ kind: 'open', target: 'alvo' });
});

// Slice C: the terminal's word, which places a command at the prompt of the row's shell in the
// column. What it places is `take` (takeText of the copy), never the copy itself.
describe("the terminal's word", () => {
	const command = (over: Partial<Command>) =>
		({ copy: '! make -C ~/x install', file: null, open: null, take: 'make -C ~/x install', ...over }) as Command;
	/** A take whose answers the test gives, one per call, in order. */
	function taker() {
		const answers: { resolve(v: string | null): void; reject(e: unknown): void }[] = [];
		const take = vi.fn(
			(_text: string) =>
				new Promise<string | null>((resolve, reject) => {
					answers.push({ resolve, reject });
				})
		);
		return { take, answers };
	}
	/** The terminal's word built before copiar, as the piece layer builds it. */
	function drawnWith(act: Act) {
		const el = standIn();
		buildCopy('! make -C ~/x install', 30, async () => {}, { ...act, x: 22 })(el as unknown as HTMLElement);
		return el.children;
	}

	test('a command that takes a text has the word terminal, its title and the class take', () => {
		const { take } = taker();
		const act = actOf(command({}), vi.fn(), take);
		expect(act).toMatchObject({ word: 'terminal', title: 'Levar ao terminal da coluna', cls: 'take' });
		const [word, copy] = drawnWith(act!);
		expect(word).toMatchObject({ textContent: 'terminal', className: 'copy act take', title: 'Levar ao terminal da coluna' });
		expect(copy).toMatchObject({ textContent: 'copiar', className: 'copy' });
		expect(word.style.left).toBe('calc(var(--cell) * 22)');
	});

	test('a click takes the text takeText gave, never the copy, and starts no selection', async () => {
		const { take, answers } = taker();
		const [word] = drawnWith(actOf(command({}), vi.fn(), take)!);
		const press = event();
		word.on.mousedown(press);
		expect(press.preventDefault).toHaveBeenCalled();
		expect(take).not.toHaveBeenCalled();
		const click = event();
		const done = word.on.click(click);
		expect(click.stopPropagation).toHaveBeenCalled();
		// Mutation: `take(c.copy)` -> the `!` goes to zsh, which reads it as history.
		expect(take.mock.calls).toEqual([['make -C ~/x install']]);
		answers[0].resolve(null);
		await done;
	});

	test('with no take function, or a command that takes nothing, there is no terminal word', () => {
		const { take } = taker();
		expect(actOf(command({}), vi.fn())).toBeNull();
		expect(actOf(command({ take: null }), vi.fn(), take)).toBeNull();
		// With no ask either: the take alone decides, as in a layer handed take and no ask.
		expect(actOf(command({}), undefined, take)).toMatchObject({ word: 'terminal' });
	});

	test("a file and an open keep their own button and never the terminal's", () => {
		const { take } = taker();
		const ask = vi.fn();
		// Hand-made: no recognized command has both, so the order alone is under test here.
		// Mutation: the take asked first -> a file's Finder becomes the terminal's word.
		expect(actOf(command({ file: '/tmp/entrega/relatorio-final.pdf' }), ask, take)).toMatchObject({ word: 'Finder' });
		expect(actOf(command({ open: { target: 'alvo', as: 'web' } }), ask, take)).toMatchObject({ word: 'abrir' });
		// With no ask, a file has no second button at all, as today: still not the terminal's.
		expect(actOf(command({ file: '/tmp/entrega/relatorio-final.pdf' }), undefined, take)).toBeNull();
		expect(take).not.toHaveBeenCalled();
	});

	test('a second click before the answer takes nothing; after it, a click takes again', async () => {
		const { take, answers } = taker();
		const [word] = drawnWith(actOf(command({}), vi.fn(), take)!);
		const first = word.on.click(event());
		// Mutation: no guard -> the same line lands twice at the prompt.
		word.on.click(event());
		expect(take).toHaveBeenCalledTimes(1);
		answers[0].resolve('O terminal está ocupado.');
		await first;
		word.on.click(event());
		expect(take).toHaveBeenCalledTimes(2);
	});

	test('a double-click takes once, even when the answer beats its second click; a later click takes again', async () => {
		// Final review, I1. Mutation: every click acts -> the answer frees the button between the two
		// clicks of one double-click, and the line lands twice at the prompt.
		const { take, answers } = taker();
		const [word] = drawnWith(actOf(command({}), vi.fn(), take)!);
		const click = (detail: number) => ({ ...event(), detail }) as unknown as Event;
		const first = word.on.click(click(1));
		answers[0].resolve(null);
		await first;
		void word.on.click(click(2));
		void word.on.click(click(3));
		expect(take).toHaveBeenCalledTimes(1);
		const later = word.on.click(click(1));
		expect(take).toHaveBeenCalledTimes(2);
		answers[1].resolve(null);
		await later;
		// Keyboard activation has no click count.
		const keyed = word.on.click(click(0));
		expect(take).toHaveBeenCalledTimes(3);
		answers[2].resolve(null);
		await keyed;
	});

	test('Finder and abrir act on every click, as before', () => {
		const el = standIn();
		const show = vi.fn();
		buildCopy('/tmp/entrega/relatorio-final.pdf', 30, async () => {}, { x: 22, word: 'Finder', title: 'Mostrar no Finder', run: show })(el as unknown as HTMLElement);
		const [finder] = el.children;
		finder.on.click({ ...event(), detail: 2 } as unknown as Event);
		expect(show).toHaveBeenCalledTimes(1);
	});

	test('a take that fails frees the button, and the failure goes nowhere else', async () => {
		const { take, answers } = taker();
		const [word] = drawnWith(actOf(command({}), vi.fn(), take)!);
		const first = word.on.click(event());
		answers[0].reject(new Error('sem janela'));
		// Mutation: no catch -> the click's promise rejects, an unhandled rejection in the window.
		await expect(first).resolves.toBeUndefined();
		word.on.click(event());
		expect(take).toHaveBeenCalledTimes(2);
	});

	test('the guard is the act, whatever button draws it again', async () => {
		const { take, answers } = taker();
		const act = actOf(command({}), vi.fn(), take)!;
		const [once] = drawnWith(act);
		const first = once.on.click(event());
		// Mutation: the guard in the button -> a drawing made again forgets the take on its way.
		const [again] = drawnWith(act);
		again.on.click(event());
		expect(take).toHaveBeenCalledTimes(1);
		answers[0].resolve(null);
		await first;
	});
});

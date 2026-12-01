import { describe, expect, test, vi } from 'vitest';

import {
	ANCHOR_CHARS,
	FULL_SCREEN_LINE,
	anchors,
	createSync,
	fullScreenLine,
	lineFor,
	pageTopFor,
	bufferLines,
	syncPoints,
	type TerminalPort
} from '../src/lib/sync';

const turn = (id: string, ask: string, top: number) => ({ id, ask, top });

describe('where each turn is in the terminal', () => {
	const lines = [
		' ▐▛███▜▌   Claude Code',
		'',
		'> revise as prioridades que setamos no começo do projeto',
		'',
		'⏺ O arranjo A tinha trilho, leitura e terminal.',
		'❯ ele abriu, porém ele nem estava azul',
		'⏺ O link funcionava, só não parecia link.',
		'>   como   funciona o app nap do argos? eu tenho uma sessão'
	];

	test('the line of his message, after the prompt mark and its spaces', () => {
		const turns = [
			turn('a', 'revise as prioridades que setamos no começo do projeto. faz mais sentido', 0),
			turn('b', 'ele abriu, porém ele nem estava azul e nem estava com cursor pointer', 400),
			turn('c', 'como funciona o app nap do argos? eu tenho uma sessão que esperava', 900)
		];
		expect(anchors(lines, turns)).toEqual([
			{ id: 'a', line: 2, top: 0 },
			{ id: 'b', line: 5, top: 400 },
			{ id: 'c', line: 7, top: 900 }
		]);
	});

	test('the first 24 characters, with the whitespace collapsed on both sides', () => {
		expect(ANCHOR_CHARS).toBe(24);
		// The terminal wrapped or cut the rest: the start is enough.
		const cut = ['> um ponto aqui: por que ao tentar'];
		expect(anchors(cut, [turn('a', 'um  ponto\naqui: por que ao tentar renomear uma sessão', 0)])).toEqual([
			{ id: 'a', line: 0, top: 0 }
		]);
	});

	test('a line that only quotes him, with no prompt mark, is not his message', () => {
		// Mutation: the mark optional -> the answer that repeats the question anchors the turn.
		const quoted = ['  revise as prioridades que setamos no começo', '> revise as prioridades que setamos no começo'];
		expect(anchors(quoted, [turn('a', 'revise as prioridades que setamos no começo', 0)])).toEqual([
			{ id: 'a', line: 1, top: 0 }
		]);
	});

	test('a turn no longer in the buffer is skipped, and the next ones still found', () => {
		const turns = [
			turn('gone', 'uma pergunta compactada que o terminal já perdeu', 0),
			turn('b', 'ele abriu, porém ele nem estava azul', 400),
			turn('c', 'como funciona o app nap do argos?', 900)
		];
		expect(anchors(lines, turns).map((a) => a.id)).toEqual(['b', 'c']);
	});

	test('only forward: the same words asked twice anchor two lines, in order', () => {
		const twice = ['> roda os testes de novo', '⏺ ok', '> roda os testes de novo'];
		const turns = [turn('a', 'roda os testes de novo', 0), turn('b', 'roda os testes de novo', 300)];
		expect(anchors(twice, turns)).toEqual([
			{ id: 'a', line: 0, top: 0 },
			{ id: 'b', line: 2, top: 300 }
		]);
	});

	test('a later turn never anchors above an earlier one', () => {
		// Mutation: each search from the bottom -> a anchors on line 1, after b, and the map folds back.
		const lines2 = ['> segunda pergunta aqui mesmo', '> primeira pergunta aqui mesmo'];
		const turns = [turn('a', 'primeira pergunta aqui mesmo', 0), turn('b', 'segunda pergunta aqui mesmo', 300)];
		expect(anchors(lines2, turns)).toEqual([{ id: 'b', line: 0, top: 300 }]);
	});

	test('a short message is found only whole: "feito" does not start "feito, vamos documentar:"', () => {
		// The central's, 02/11: turn 989, "feito", hours older than the buffer, took the line of 1266.
		// Mutation: the start alone -> 989 anchors there, 1266 is lost and the map lays hours of the page
		// over the terminal's last screens.
		const central = ['❯ eu preenchi o formulário, agora me ajude', '⏺ Pronto.', '❯ feito, vamos documentar:', '⏺ Documentado.'];
		const turns = [
			turn('989', 'feito', 52206),
			turn('1240', 'eu preenchi o formulário, agora me ajude a preencher essa parte', 74375),
			turn('1266', 'feito, vamos documentar: https://exemplo.com/termos', 74770)
		];
		expect(anchors(central, turns)).toEqual([
			{ id: '1240', line: 0, top: 74375 },
			{ id: '1266', line: 2, top: 74770 }
		]);
		expect(anchors(['❯ feito', '⏺ ok'], [turn('a', 'feito', 0)])).toEqual([{ id: 'a', line: 0, top: 0 }]);
	});

	test('from the newest: a message asked again anchors the turn the terminal still holds', () => {
		// The terminal keeps the end of the conversation: a "siga" in it is the newest "siga" of the page.
		// Mutation: from the oldest -> the first "siga", hours older than the buffer, takes it, and every
		// turn between them is lost.
		const lines3 = ['❯ siga', '⏺ Seguindo.', '❯ roda os testes agora', '⏺ Verdes.'];
		const turns = [
			turn('old', 'siga', 100),
			turn('mid', 'uma pergunta que o terminal já perdeu', 900),
			turn('new', 'siga', 4000),
			turn('last', 'roda os testes agora', 4600)
		];
		expect(anchors(lines3, turns)).toEqual([
			{ id: 'new', line: 0, top: 4000 },
			{ id: 'last', line: 2, top: 4600 }
		]);
	});

	test('the suggestion in the input box is not a message he sent', () => {
		// The central's buffer, 02/11 14:11: a sent message is the mark and a space; the input box at the
		// foot is the mark and a no-break space, with an old question of his greyed in as a suggestion.
		// Mutation: the input box read as a prompt -> the old turn anchors at the foot, and every turn
		// after it, all five in the buffer, is looked for below it and lost.
		const central = [
			'❯ certo, voce ja preencheu o que eu te pedi para preencher do cadastro no navegador?',
			'⏺ Preenchi.',
			'❯ pode mesclar o #22 do painel',
			'⏺ Mesclado.',
			'────────────',
			'❯ como estamos com o geral das sessões?',
			'────────────'
		];
		const turns = [
			turn('1125', 'como estamos com o geral das sessões?', 69985),
			turn('1222', 'certo, voce ja preencheu o que eu te pedi para preencher do cadastro', 76371),
			turn('1273', 'pode mesclar o #22 do painel', 79137)
		];
		expect(anchors(central, turns)).toEqual([
			{ id: '1222', line: 0, top: 76371 },
			{ id: '1273', line: 2, top: 79137 }
		]);
	});

	describe("the blocks of the agent's text (his call of 02/11)", () => {
		// Mutation: his messages alone -> between two of them the terminal holds every tool call the reading
		// folds into "os passos", the map stretches it all, and the terminal runs ahead of the reading.
		const answer = [
			'❯ roda os testes e me conta',
			'⏺ Bash(make test)',
			'  ⎿ 338 passed',
			'',
			'⏺ Rodei a suíte inteira, e tudo passou',
			'  sem nenhuma falha.',
			'',
			'  - a primeira coisa que mudou aqui',
			'    com a continuação dela',
			'  - a segunda',
			'',
			'✻ Worked for 9s'
		];
		const blocks = [
			{ text: 'Rodei a suíte inteira, e tudo passou sem nenhuma falha.', top: 200, height: 60 },
			{ text: 'a primeira coisa que mudou aqui com a continuação dela', top: 270, height: 48 },
			{ text: 'a segunda', top: 318, height: 24 }
		];

		test('each block found where it starts, and where it ends, after his message', () => {
			expect(anchors(answer, [{ ...turn('t', 'roda os testes e me conta', 0), blocks }])).toEqual([
				{ id: 't', line: 0, top: 0 },
				{ id: 't', line: 4, top: 200, block: true },
				{ id: 't', line: 6, top: 260, block: true },
				{ id: 't', line: 7, top: 270, block: true },
				{ id: 't', line: 9, top: 318, block: true },
				{ id: 't', line: 10, top: 342, block: true }
			]);
		});

		test('with none of his messages in the terminal, the blocks of every turn it holds are found', () => {
			// The central's, 02/11: his last three messages came through the page, never typed in its terminal,
			// and its 2244 lines held the answers of all three turns. Mutation: only the last turn's blocks
			// looked for -> 0 anchors there.
			const relayed = ['⏺ A resposta do primeiro turno, que o terminal ainda guarda', '', '⏺ Bash(ls)', '', '⏺ A resposta do segundo turno, mais recente que a outra', ''];
			const turns = [
				{ ...turn('a', 'uma pergunta pela página', 0), blocks: [{ text: 'A resposta do primeiro turno, que o terminal ainda guarda', top: 100, height: 30 }] },
				{ ...turn('b', 'outra pergunta pela página', 500), blocks: [{ text: 'A resposta do segundo turno, mais recente que a outra', top: 600, height: 30 }] }
			];
			expect(anchors(relayed, turns)).toEqual([
				{ id: 'a', line: 0, top: 100, block: true },
				{ id: 'a', line: 1, top: 130, block: true },
				{ id: 'b', line: 4, top: 600, block: true },
				{ id: 'b', line: 5, top: 630, block: true }
			]);
		});

		test('a block whose lines the terminal cut mid-word is still found', () => {
			// A history written at another width comes back cut inside words ("pas" / "sou"), as in the
			// central's of 02/11. Mutation: the lines joined with a space -> "pas sou", and no block found.
			const cut = ['❯ roda os testes e me conta', '⏺ Rodei a suí', 'te inteira, e tudo passou sem nenhuma falha.', ''];
			expect(anchors(cut, [{ ...turn('t', 'roda os testes e me conta', 0), blocks: blocks.slice(0, 1) }]).map((a) => a.line)).toEqual([0, 1, 3]);
		});

		test('a block the terminal does not have is skipped, and the next one still found', () => {
			const some = [{ text: 'um parágrafo que o terminal nunca mostrou', top: 150, height: 20 }, ...blocks.slice(2)];
			expect(anchors(answer, [{ ...turn('t', 'roda os testes e me conta', 0), blocks: some }]).map((a) => a.line)).toEqual([0, 9, 10]);
		});

		test('a block is looked for only inside its own turn', () => {
			// Mutation: blocks looked for to the end of the buffer -> a phrase of the next answer anchors this one.
			const two = [...answer.slice(0, 4), '❯ e agora?', '⏺ Rodei a suíte inteira, e tudo passou', ''];
			const turns = [
				{ ...turn('t', 'roda os testes e me conta', 0), blocks: blocks.slice(0, 1) },
				turn('u', 'e agora?', 500)
			];
			expect(anchors(two, turns)).toEqual([
				{ id: 't', line: 0, top: 0 },
				{ id: 'u', line: 4, top: 500 }
			]);
		});

		test('the turn before the first one found: its blocks are the start of the buffer', () => {
			// The central's, 02/11: the terminal's history starts inside an answer whose message it lost.
			const tail = ['  o fim de um parágrafo mais antigo', '', '  Esta é a resposta anterior que o terminal ainda guarda', '', '❯ nova pergunta aqui'];
			const turns = [
				turn('q', 'uma pergunta bem mais antiga', 0),
				{ ...turn('p', 'uma pergunta que o terminal perdeu', 900), blocks: [{ text: 'Esta é a resposta anterior que o terminal ainda guarda', top: 1000, height: 40 }] },
				turn('n', 'nova pergunta aqui', 1500)
			];
			const found = anchors(tail, turns);
			expect(found).toEqual([
				{ id: 'p', line: 2, top: 1000, block: true },
				{ id: 'p', line: 3, top: 1040, block: true },
				{ id: 'n', line: 4, top: 1500 }
			]);
			// Before that first block the terminal is still inside its own turn, p: it lies from p's top,
			// never from q's. Mutation: the rule of a message (the turn before) -> line 0 shows q.
			const points = syncPoints(found, { lines: 45, rows: 40, height: 3000, view: 800, covered: 60 }, turns);
			expect(points[0]).toEqual({ line: 0, top: 840 });
		});
	});

	test('a turn with nothing to look for is skipped', () => {
		expect(anchors(['> ', '>'], [turn('a', '   ', 0)])).toEqual([]);
	});

	test('of a buffer, every line is read whole: his messages and the blocks of the answers', () => {
		// The blocks are most of the lines; the buffer is read again only when it changed (see "who leads").
		const text = ['> pergunta um', '⏺ resposta que agora também se procura', '  ❯ pergunta dois'];
		const buffer = { length: 4, getLine: (y: number) => (y < 3 ? { translateToString: () => text[y] } : undefined) };
		expect(bufferLines(buffer)).toEqual(['> pergunta um', '⏺ resposta que agora também se procura', '  ❯ pergunta dois', '']);
	});
});

describe('the scroll of the two as one line', () => {
	// 1000 lines in the buffer, 40 on screen: the terminal stands from 0 to 960.
	// 5000 px of reading, 800 on screen: the page stands from 0 to 4200. 60 px of sticky top.
	const extent = { lines: 1000, rows: 40, height: 5000, view: 800, covered: 60 };
	const found = [
		{ id: 'a', line: 100, top: 560 },
		{ id: 'b', line: 400, top: 2060 },
		{ id: 'c', line: 700, top: 3060 }
	];
	const told = [turn('a', '', 560), turn('b', '', 2060), turn('c', '', 3060)];
	const points = syncPoints(found, extent, told);

	test('each anchor puts its turn on top of both, under the sticky top in the page', () => {
		expect(points).toEqual([
			{ line: 0, top: 0 },
			{ line: 100, top: 500 },
			{ line: 400, top: 2000 },
			{ line: 700, top: 3000 },
			{ line: 960, top: 4200 }
		]);
		expect(pageTopFor(400, points)).toBe(2000);
		expect(lineFor(2000, points)).toBe(400);
	});

	test('between two anchors, in proportion', () => {
		expect(pageTopFor(550, points)).toBe(2500);
		expect(lineFor(2500, points)).toBe(550);
	});

	test('before the first anchor, from the start', () => {
		expect(pageTopFor(50, points)).toBe(250);
		expect(lineFor(250, points)).toBe(50);
	});

	test('after the last, to the end of both', () => {
		expect(pageTopFor(960, points)).toBe(4200);
		expect(pageTopFor(830, points)).toBe(3600);
		expect(lineFor(4200, points)).toBe(960);
	});

	test('outside the ends, the ends', () => {
		expect(pageTopFor(-3, points)).toBe(0);
		expect(pageTopFor(5000, points)).toBe(4200);
		expect(lineFor(-1, points)).toBe(0);
		expect(lineFor(99_999, points)).toBe(960);
	});

	test('with no anchor, the terminal lies on the last turn: it keeps only the end of the conversation', () => {
		// No message of his in the terminal's history: all of it came after the last one the page has
		// (the argos session, 02/11: 2047 lines and none of his prompts). Mutation: no map -> the page
		// stood still while the terminal scrolled; the two in proportion from the start -> the last hour
		// laid over the whole conversation.
		const lying = syncPoints([], extent, told);
		expect(lying).toEqual([
			{ line: 0, top: 3000 },
			{ line: 960, top: 4200 }
		]);
		expect(pageTopFor(480, lying)).toBe(3600);
		expect(syncPoints([], extent, [])).toEqual([]);
	});

	test('a history that starts in the middle of the conversation: before the first anchor, the turn before it', () => {
		// The central's, 02/11: its first turn in the buffer is 1222, at line 766; the lines above it are
		// the end of 1141, the turn before it in the page. Mutation: from the start -> line 50 put the
		// page hours before anything the terminal holds; at the pace of the first stretch -> a turn heavy
		// with tools moved the page by a sliver a screen.
		const late = { lines: 2055, rows: 50, height: 82339, view: 870, covered: 130 };
		const turns = [turn('1125', '', 69985), turn('1141', '', 71515), turn('1222', '', 76371), turn('1240', '', 77406)];
		const mid = syncPoints(
			[
				{ id: '1222', line: 766, top: 76371 },
				{ id: '1240', line: 1164, top: 77406 }
			],
			late,
			turns
		);
		expect(mid[0]).toEqual({ line: 0, top: 71515 - 130 });
		expect(mid[1]).toEqual({ line: 766, top: 76371 - 130 });
		expect(pageTopFor(383, mid)).toBeCloseTo((71385 + 76241) / 2, 6);
		// The page above the turn before the first anchor has no line of its own: the terminal's first.
		expect(lineFor(1000, mid)).toBe(0);
	});

	test('where a block ends on the line the next starts, the next one is on top', () => {
		// Two list items with a margin between: the first ends at 294, the second starts at 302, both on
		// line 9 of the terminal. Mutation: the first of the two kept -> the item stood 8 px under the
		// sticky top (the proof on the central's, 02/11).
		const told = [turn('t', '', 0)];
		const items = syncPoints(
			[
				{ id: 't', line: 7, top: 330, block: true },
				{ id: 't', line: 9, top: 354, block: true },
				{ id: 't', line: 9, top: 362, block: true },
				{ id: 't', line: 10, top: 386, block: true }
			],
			extent,
			told
		);
		expect(pageTopFor(9, items)).toBe(362 - 60);
	});

	test('an anchor past the end of either stays at the end, and the map never folds back', () => {
		// The last turn is short: its top under the sticky top is past where the page can stand.
		const late = syncPoints([{ id: 'a', line: 990, top: 4900 }], extent, [turn('a', '', 4900)]);
		expect(late).toEqual([
			{ line: 0, top: 0 },
			{ line: 960, top: 4200 }
		]);
		expect(lineFor(4200, late)).toBe(960);
	});

	test('anchors out of order in the page never fold the map back', () => {
		// Mutation: no running maximum -> lineFor gives a line that goes up as the page goes down.
		const odd = syncPoints(
			[
				{ id: 'a', line: 100, top: 2060 },
				{ id: 'b', line: 300, top: 560 }
			],
			extent,
			[turn('b', '', 560), turn('a', '', 2060)]
		);
		let last = -1;
		for (let top = 0; top <= 4200; top += 50) {
			const line = lineFor(top, odd);
			expect(line).toBeGreaterThanOrEqual(last);
			last = line;
		}
		let previous = -1;
		for (let line = 0; line <= 960; line += 10) {
			const top = pageTopFor(line, odd);
			expect(top).toBeGreaterThanOrEqual(previous);
			previous = top;
		}
	});

	test('nothing to scroll on either side is no division by zero', () => {
		const still = syncPoints([{ id: 'a', line: 0, top: 0 }], { lines: 40, rows: 40, height: 700, view: 800, covered: 60 }, [
			turn('a', '', 0)
		]);
		expect(pageTopFor(0, still)).toBe(0);
		expect(lineFor(0, still)).toBe(0);
		expect(Number.isFinite(lineFor(300, still))).toBe(true);
	});
});

describe('who leads', () => {
	const ask = (n: number) => `pergunta número ${n} sobre o argos e a leitura`;
	const BUFFER = Array.from({ length: 1000 }, (_, y) => (y % 100 === 0 ? `> ${ask(y / 100)}` : `linha ${y}`));
	// A page that tells its blocks (none here): only such a page is synced.
	const TURNS = Array.from({ length: 10 }, (_, n) => ({ ...turn(`t${n}`, ask(n), 60 + n * 500), blocks: [] }));
	const VIEW = { top: 0, height: 800, covered: 60 };

	test('a page from before the blocks is not synced: his messages alone were the scroll he refused', () => {
		// His words of 02/11, on the scroll aligned on his messages only: "aqui vai mais rápido do que
		// na leitura". Until the duck-os tells its blocks, the two scroll on their own.
		const { sync, port, scrollPage } = setup();
		sync.turns(TURNS.map(({ blocks: _, ...t }) => t), 5000);
		sync.view(VIEW);
		sync.lead('terminal');
		port.top = 300;
		sync.terminalScrolled();
		expect(scrollPage).not.toHaveBeenCalled();
		sync.lead('column');
		sync.view({ ...VIEW, top: 2000 });
		expect(port.scrollToLine).not.toHaveBeenCalled();
	});

	function setup(over: Partial<TerminalPort> = {}) {
		const port = {
			normal: true,
			length: 1000,
			rows: 40,
			cols: 100,
			top: 960,
			first: BUFFER[0],
			lines: vi.fn(() => BUFFER),
			scrollToLine: vi.fn((line: number) => {
				port.top = line;
			}),
			...over
		};
		const scrollPage = vi.fn();
		let terminal: TerminalPort | null = port;
		const sync = createSync({ terminal: () => terminal, scrollPage, frame: (run) => run() });
		return { sync, port, scrollPage, drop: () => (terminal = null) };
	}

	function heard(sync: ReturnType<typeof createSync>) {
		sync.turns(TURNS, 5000);
		sync.view(VIEW);
	}

	test('a new page opens where the terminal stands, whoever leads', () => {
		// 03/11, in the window: back on a session, the terminal kept its place and the page opened at its
		// end, until the terminal scrolled once. With the pointer over the page it would have pulled the
		// terminal to its end instead. The terminal is the side that kept its place.
		for (const side of ['terminal', 'column'] as const) {
			const { sync, port, scrollPage } = setup({ top: 300 });
			sync.reset();
			sync.lead(side);
			heard(sync);
			expect(scrollPage, side).toHaveBeenCalledExactlyOnceWith(1500);
			expect(port.scrollToLine, side).not.toHaveBeenCalled();
			// The page's answer from where it was sent is not a move of its own.
			sync.view({ ...VIEW, top: 1500 });
			expect(port.scrollToLine, side).not.toHaveBeenCalled();
		}
	});

	test('a terminal at its end leaves a new page where it opened', () => {
		const { sync, port, scrollPage } = setup();
		sync.reset();
		sync.lead('column');
		heard(sync);
		expect(scrollPage).not.toHaveBeenCalled();
		expect(port.scrollToLine).not.toHaveBeenCalled();
	});

	test('the terminal under the pointer moves the page', () => {
		const { sync, port, scrollPage } = setup();
		heard(sync);
		sync.lead('terminal');
		port.top = 300;
		sync.terminalScrolled();
		// Line 300 is turn 3, at 1560 in the page: 1500 under the 60 px of sticky top.
		expect(scrollPage).toHaveBeenCalledExactlyOnceWith(1500);
	});

	test('the page under the pointer moves the terminal', () => {
		const { sync, port } = setup();
		heard(sync);
		sync.lead('column');
		sync.view({ ...VIEW, top: 2000 });
		expect(port.scrollToLine).toHaveBeenCalledExactlyOnceWith(400);
	});

	test('the echo of the one that follows is ignored', () => {
		// Mutation: no leader rule -> each pane moves the other, and the two feed each other.
		const { sync, port, scrollPage } = setup();
		heard(sync);
		sync.lead('terminal');
		port.top = 300;
		sync.terminalScrolled();
		sync.view({ ...VIEW, top: 1500 });
		expect(port.scrollToLine).not.toHaveBeenCalled();

		sync.lead('column');
		sync.view({ ...VIEW, top: 2000 });
		sync.terminalScrolled();
		expect(port.scrollToLine).toHaveBeenCalledOnce();
		expect(scrollPage).toHaveBeenCalledOnce();
	});

	test('with no turn found in the terminal, it moves over the last turn of the page', () => {
		// The turns the page has are older than the terminal's history: all of it is the last one.
		const plain = Array.from({ length: 1000 }, (_, y) => `linha ${y}`);
		const { sync, port, scrollPage } = setup({ lines: vi.fn(() => plain), first: plain[0] });
		heard(sync);
		sync.lead('terminal');
		port.top = 480;
		sync.terminalScrolled();
		// The last turn, t9, is at 4560: 4500 under the sticky top, past the page's 4200, so it stands there.
		expect(scrollPage).toHaveBeenCalledExactlyOnceWith(4200);
	});

	test('with nobody under the pointer yet, nothing moves', () => {
		const { sync, port, scrollPage } = setup();
		heard(sync);
		sync.view({ ...VIEW, top: 2000 });
		sync.terminalScrolled();
		expect(port.scrollToLine).not.toHaveBeenCalled();
		expect(scrollPage).not.toHaveBeenCalled();
	});

	test('after a switch nothing moves until the page told its turns and where it stands', () => {
		const { sync, port, scrollPage } = setup();
		heard(sync);
		sync.lead('terminal');
		sync.reset();
		port.top = 300;
		sync.terminalScrolled();
		sync.turns(TURNS, 5000);
		sync.terminalScrolled();
		expect(scrollPage).not.toHaveBeenCalled();
		// The new page's first view goes where the terminal stands, and is not sent twice.
		sync.view(VIEW);
		sync.terminalScrolled();
		expect(scrollPage).toHaveBeenCalledExactlyOnceWith(1500);
	});

	test('a view from before the turns does not count for them', () => {
		// A late view of the page left behind, heard after the switch, then the new page's turns.
		const { sync, port, scrollPage } = setup();
		sync.reset();
		sync.view(VIEW);
		sync.turns(TURNS, 5000);
		sync.lead('terminal');
		port.top = 300;
		sync.terminalScrolled();
		expect(scrollPage).not.toHaveBeenCalled();
	});

	test('a full screen keeps no history: nothing syncs, either way', () => {
		const { sync, port, scrollPage } = setup({ normal: false });
		heard(sync);
		sync.lead('terminal');
		sync.terminalScrolled();
		sync.lead('column');
		sync.view({ ...VIEW, top: 2000 });
		expect(scrollPage).not.toHaveBeenCalled();
		expect(port.scrollToLine).not.toHaveBeenCalled();
	});

	test('with no terminal nothing syncs', () => {
		const { sync, scrollPage, drop } = setup();
		heard(sync);
		drop();
		sync.lead('column');
		expect(() => sync.view({ ...VIEW, top: 2000 })).not.toThrow();
		sync.lead('terminal');
		sync.terminalScrolled();
		expect(scrollPage).not.toHaveBeenCalled();
	});

	test('the terminal at its end puts the page at its end, without reading the buffer', () => {
		// The answer streaming with the terminal at its end scrolls it every line.
		const { sync, port, scrollPage } = setup();
		heard(sync);
		sync.lead('terminal');
		port.top = 960;
		sync.terminalScrolled();
		expect(scrollPage).toHaveBeenCalledExactlyOnceWith(4200);
		expect(port.lines).not.toHaveBeenCalled();
	});

	test('the page at its end puts the terminal at its end, without reading the buffer', () => {
		const { sync, port } = setup({ top: 0 });
		heard(sync);
		// A new page reads the buffer once to stand where the terminal is; the end needs no reading.
		vi.mocked(port.lines).mockClear();
		sync.lead('column');
		sync.view({ ...VIEW, top: 4200 });
		expect(port.scrollToLine).toHaveBeenCalledExactlyOnceWith(960);
		expect(port.lines).not.toHaveBeenCalled();
	});

	test('a page that fits on screen does not move the terminal', () => {
		// Mutation: no guard -> a short page, at its end as soon as it is on screen, throws the terminal to its end.
		const { sync, port } = setup({ top: 300 });
		sync.turns(TURNS.slice(0, 1), 700);
		sync.lead('column');
		sync.view({ ...VIEW, top: 0 });
		expect(port.scrollToLine).not.toHaveBeenCalled();
	});

	test('the buffer is read once while nothing changed', () => {
		const { sync, port } = setup();
		heard(sync);
		sync.lead('column');
		sync.view({ ...VIEW, top: 1000 });
		sync.view({ ...VIEW, top: 2000 });
		sync.view({ ...VIEW, top: 2500 });
		expect(port.lines).toHaveBeenCalledOnce();
	});

	test('new lines, new turns or a trimmed history read it again', () => {
		const { sync, port } = setup();
		heard(sync);
		sync.lead('column');
		sync.view({ ...VIEW, top: 1000 });
		port.length = 1001;
		sync.view({ ...VIEW, top: 1100 });
		port.first = 'outra linha';
		sync.view({ ...VIEW, top: 1200 });
		sync.turns([...TURNS], 5000);
		sync.view({ ...VIEW, top: 1300 });
		port.cols = 80;
		sync.view({ ...VIEW, top: 1400 });
		expect(port.lines).toHaveBeenCalledTimes(5);
	});

	test('a terminal already where the page puts it is not moved', () => {
		const { sync, port } = setup({ top: 400 });
		heard(sync);
		sync.lead('column');
		sync.view({ ...VIEW, top: 2000 });
		expect(port.scrollToLine).not.toHaveBeenCalled();
	});

	test('a page already where the terminal puts it is not told', () => {
		const { sync, port, scrollPage } = setup();
		sync.turns(TURNS, 5000);
		sync.view({ ...VIEW, top: 1500 });
		sync.lead('terminal');
		port.top = 300;
		sync.terminalScrolled();
		expect(scrollPage).not.toHaveBeenCalled();
	});

	test('the terminal scrolling many times in a frame tells the page once, where it ended', () => {
		const frames: (() => void)[] = [];
		const port = {
			normal: true,
			length: 1000,
			rows: 40,
			cols: 100,
			top: 960,
			first: BUFFER[0],
			lines: () => BUFFER,
			scrollToLine: () => {}
		};
		const scrollPage = vi.fn();
		const sync = createSync({ terminal: () => port, scrollPage, frame: (run) => frames.push(run) });
		heard(sync);
		sync.lead('terminal');
		for (const top of [700, 500, 300]) {
			port.top = top;
			sync.terminalScrolled();
		}
		expect(frames).toHaveLength(1);
		frames[0]();
		expect(scrollPage).toHaveBeenCalledExactlyOnceWith(1500);
	});

	test('a page told again where it already stood does not move the terminal', () => {
		// The page measures its turns again (his new message, an answer streaming) and says where it
		// stands with each: it did not scroll, so the terminal stays where he took it.
		// Mutation: follow on every view -> his typing takes the terminal to its end, and the next
		// re-measure throws it back up to the turn the page shows.
		const { sync, port } = setup();
		heard(sync);
		sync.lead('column');
		sync.view({ ...VIEW, top: 2000 });
		expect(port.scrollToLine).toHaveBeenCalledExactlyOnceWith(400);

		port.top = 960;
		sync.terminalScrolled();
		sync.turns([...TURNS, turn('t10', ask(10), 5060)], 5600);
		sync.view({ ...VIEW, top: 2000 });
		expect(port.scrollToLine).toHaveBeenCalledOnce();
		expect(port.top).toBe(960);

		sync.view({ ...VIEW, top: 2500 });
		expect(port.scrollToLine).toHaveBeenCalledTimes(2);
	});

	test('a go makes the page the one that leads, so the terminal follows it', () => {
		const { sync, port } = setup();
		heard(sync);
		sync.lead('terminal');
		sync.went();
		sync.view({ ...VIEW, top: 2000 });
		expect(port.scrollToLine).toHaveBeenCalledExactlyOnceWith(400);
	});
});

describe('a terminal in full screen says why the reading stays', () => {
	// His report of 02/11: in a session still in full screen the reading never followed, and nothing said why.
	test('over a page that told its turns, the line says so and how to leave full screen', () => {
		expect(fullScreenLine(false, true)).toBe(FULL_SCREEN_LINE);
		expect(FULL_SCREEN_LINE).toBe('Em tela cheia, a leitura não acompanha a rolagem. Encerre e retome a sessão para sair dela.');
	});

	test('a terminal that keeps its history has nothing to say', () => {
		expect(fullScreenLine(true, true)).toBeNull();
	});

	test('with no reading to follow, or no terminal, nothing either', () => {
		expect(fullScreenLine(false, false)).toBeNull();
		expect(fullScreenLine(null, true)).toBeNull();
	});
});

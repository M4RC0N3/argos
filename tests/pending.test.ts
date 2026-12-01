// What the window reports of a callout to argosd (spec 2026-11-17-argos-app-com-plugins §4.3): a
// Para você or a Decisão sua, as the terminal shows it.

import { Unicode11Addon } from '@xterm/addon-unicode11';
import { Terminal as Headless } from '@xterm/headless';
import { expect, test } from 'vitest';

import { toSeen } from '../src/lib/pending';
import { readLine, recognize } from '../src/lib/pieces';

/** The pieces of what Claude Code printed, read from a headless terminal. */
function piecesOf(data: string, cols = 60) {
	const term = new Headless({ cols, rows: 20, allowProposedApi: true });
	term.loadAddon(new Unicode11Addon());
	term.unicode.activeVersion = '11';
	return new Promise<ReturnType<typeof recognize>>((done) =>
		term.write(data, () => {
			const b = term.buffer.active;
			done(recognize(Array.from({ length: b.length }, (_, y) => readLine(b.getLine(y), cols))));
		})
	);
}

const YOURS =
	'\r\n  \x1b[2m▎ \x1b[1;3mPara você:\x1b[22m Reiniciar o hub inventado.\r\n  \x1b[2;23m▎\r\n  ▎ \x1b[22m\x1b[94mmake -C ~/x restart\x1b[39m\x1b[m\r\n\r\n';
const DECISION =
	'\r\n  \x1b[2m▎ \x1b[1;3mDecisão sua:\x1b[22m Trocar agora ou no fim do mês?\r\n  \x1b[2;23m▎ \x1b[22mRecomendo no fim do mês.\x1b[m\r\n\r\n';
const ATTENTION = '\r\n  \x1b[2m▎ \x1b[1;3mAtenção:\x1b[22m O disco está quase cheio.\x1b[m\r\n\r\n';

test('a Para você is a task with its first sentence and its command', async () => {
	const [piece] = await piecesOf(YOURS);
	const seen = toSeen(piece, 'k1', 'c-inventada');
	expect(seen).not.toBeNull();
	expect(seen!.kind).toBe('task');
	expect(seen!.key).toBe('k1');
	expect(seen!.conversation).toBe('c-inventada');
	expect(seen!.title).toBe('Reiniciar o hub inventado.');
	expect(seen!.commands).toEqual(['make -C ~/x restart']);
});

test('a Decisão sua is a decision, its recommendation in the body', async () => {
	const [piece] = await piecesOf(DECISION);
	const seen = toSeen(piece, 'k1', null);
	expect(seen!.kind).toBe('decision');
	expect(seen!.conversation).toBeNull();
	expect(seen!.title).toBe('Trocar agora ou no fim do mês?');
	expect(seen!.body).toContain('Recomendo no fim do mês.');
});

test('an Atenção or another piece is no request', async () => {
	const [piece] = await piecesOf(ATTENTION);
	expect(piece.kind).toBe('callout');
	expect(toSeen(piece, 'k1', null)).toBeNull();
});

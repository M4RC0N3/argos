// The copy button of a command in the terminal (spec 2026-11-04, peças ricas, slice 2), as the
// mockup draws it: the word "copiar" at the end of the command's row. The item it lives in lets
// the pointer through, so the text around it stays the terminal's to select or Cmd+click. Before it
// (10/11), a file alone on its row has the word "Finder", which shows the file where it is, and an
// `open` of one target has the word for what the click will do: "abrir", or "Finder" again. Any
// other command the row's shell can take has the word "terminal" there (slice C), which places it
// at that shell's prompt in the column, never with Enter; it shows only under `.takes`.

import type { Link } from './links';
import type { OverlayItem } from './overlay';
import { pictureMime } from './picture';
import type { Command } from './pieces';

/** How long the button says it copied. */
export const COPIED_MS = 1400;

const write = (text: string) => navigator.clipboard.writeText(text);

/** The word "copiar" that writes `copy`, says it did, and takes no press away from the terminal. */
export function copyButton(doc: Document, copy: string, writeText: (text: string) => Promise<void> = write): HTMLButtonElement {
	const button = doc.createElement('button');
	button.type = 'button';
	button.className = 'copy';
	button.textContent = 'copiar';
	// A press on it is no selection of the row, and leaves the focus with the terminal.
	button.addEventListener('mousedown', (e) => {
		e.preventDefault();
		e.stopPropagation();
	});
	let back: ReturnType<typeof setTimeout> | undefined;
	button.addEventListener('click', async (e) => {
		e.stopPropagation();
		let said = 'copiado';
		try {
			await writeText(copy);
			button.classList.add('done');
		} catch {
			said = 'não copiou';
		}
		button.textContent = said;
		clearTimeout(back);
		back = setTimeout(() => {
			button.textContent = 'copiar';
			button.classList.remove('done');
		}, COPIED_MS);
	});
	return button;
}

/** The second button of a lone code: its word, what it says under the pointer, and what a click does. */
export interface Act {
	word: string;
	title: string;
	/** Never rejects: an act that waits for an answer settles once it has one. */
	run: () => void | Promise<void>;
	/** A class of its own beside `copy act`: `take` for the terminal's word, which CSS shows only under `.takes`. */
	cls?: string;
	/**
	 * Only the first click of a double or triple click acts: the terminal's word, whose answer can
	 * come between the two clicks of one double-click and free the act for a second line.
	 */
	firstClick?: boolean;
}

/**
 * What places a command's text at the prompt of the row's shell in the column: it resolves with
 * null once the line is there, or with the refusal's phrase, which the column says over the shell.
 * It must never reject: the button only waits for it, and a rejection is dropped unseen (the
 * button frees itself and shows nothing), so every failure on the way has to come as a phrase.
 */
export type Take = (text: string) => Promise<string | null>;

const FINDER = { word: 'Finder', title: 'Mostrar no Finder' } as const;
const VIEW = { word: 'ver', title: 'Ver na coluna' } as const;
const OPENS = {
	web: { word: 'abrir', title: 'Abrir no navegador' },
	document: { word: 'abrir', title: 'Abrir no app do arquivo' },
	finder: FINDER
} as const;
const TAKE = { word: 'terminal', title: 'Levar ao terminal da coluna', cls: 'take', firstClick: true } as const;

/**
 * The terminal's act for `text`: one take at a time. While one is on its way, a click takes
 * nothing; its answer, or its failure, frees it. The guard is the act's, so it holds whatever
 * button draws it again; a double-click is one click (`firstClick`, read by `actButton`).
 */
function takeAct(take: Take, text: string): Act {
	let away = false;
	return {
		...TAKE,
		run: async () => {
			if (away) return;
			away = true;
			try {
				await take(text);
			} catch {
				// Never reached by the window's take, which turns every failure into a phrase; a take
				// that rejects anyway is dropped here unseen, and the button is free again.
			} finally {
				away = false;
			}
		}
	};
}

/**
 * The second button of a lone code, or none: with `ask`, Finder for a file ("ver" for a picture
 * the column shows, his idea of 23/11), and for an `open` of
 * one target the word for what the click will do; with `take`, the terminal's word for any other
 * command whose `take` is a text. Finder and abrir ask the window for a link: the file's path to
 * show, or the open's target. The terminal's word gives `take` its text (`takeText` of the copy),
 * never the copy. Nothing here runs a command.
 */
export function actOf(c: Pick<Command, 'file' | 'open' | 'take'>, ask?: (link: Link) => void, take?: Take): Act | null {
	const { file, open } = c;
	if (file !== null) {
		if (!ask) return null;
		// A picture the column shows has "ver" in the Finder's place: its tab has the Finder.
		if (pictureMime(file)) return { ...VIEW, run: () => ask({ kind: 'picture', path: file }) };
		return { ...FINDER, run: () => ask({ kind: 'reveal', path: file }) };
	}
	if (open !== null) return ask ? { ...OPENS[open.as], run: () => ask({ kind: 'open', target: open.target }) } : null;
	if (take && c.take !== null) return takeAct(take, c.take);
	return null;
}

/** The word of an act, which runs it and takes no press away from the terminal. */
export function actButton(doc: Document, act: Act): HTMLButtonElement {
	const button = doc.createElement('button');
	button.type = 'button';
	button.className = act.cls ? `copy act ${act.cls}` : 'copy act';
	button.textContent = act.word;
	button.title = act.title;
	// A press on it is no selection of the row, and leaves the focus with the terminal.
	button.addEventListener('mousedown', (e) => {
		e.preventDefault();
		e.stopPropagation();
	});
	button.addEventListener('click', async (e) => {
		e.stopPropagation();
		// The second click of a double-click (`detail` 2 or more); a key's activation has none.
		if (act.firstClick && e.detail > 1) return;
		await act.run();
	});
	return button;
}

/**
 * What an overlay item over the button's row draws: the button at column `x`, which writes `copy`,
 * and before it, at its own column, the second button: a file's, an open's or the terminal's word.
 */
export function buildCopy(
	copy: string,
	x: number,
	writeText: (text: string) => Promise<void> = write,
	second?: Act & { x: number }
) {
	const build = (el: HTMLElement, _item?: OverlayItem) => {
		el.classList.add('piece-command');
		if (second) {
			const act = actButton(el.ownerDocument, second);
			act.style.left = `calc(var(--cell) * ${second.x})`;
			el.append(act);
		}
		const button = copyButton(el.ownerDocument, copy, writeText);
		button.style.left = `calc(var(--cell) * ${x})`;
		el.append(button);
	};
	// What it copies, for whoever holds the build (the piece layer's tests).
	return Object.assign(build, { copy });
}

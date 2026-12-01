// Who has the keyboard (spec 2026-11-10, item 14): the chosen session's terminal, or the column
// terminal, the chosen row's shell. The page keeps the owner and asks here after each thing he
// does, then gives the keys to whoever this says; the session's terminal takes them by itself only
// while they are the session's.

export type Keyboard = 'session' | 'shell';

/**
 * What he did, for the keys.
 * - To the shell: the Terminal chosen on the switch (`terminal-lens`), a press inside it
 *   (`shell-click`), a command placed at its prompt (`placed`): by the terminal's word of an
 *   answer, which showed the Terminal first, so it ends as choosing the Terminal does; or by a
 *   card of the column, whose row and Terminal come on screen only at the landing, just before.
 * - To the session's terminal: a press inside it (`session-click`); the ways that gave them back
 *   before there was a shell, which still do (item 14): a session chosen (`session-chosen`: the
 *   rail, Cmd+1…9, a card of Ver todas, an answer, another profile, the chosen row gone), a dialog
 *   closed (`dialog-closed`), Ver todas left (`overview-left`), a file pasted into the session
 *   (`pasted`); and the shell gone out of sight while it had them (`shell-hidden`: another lens, a tab).
 * - Back to whoever had them: an act that changes neither the session nor the lens (`act`): a row
 *   moved, the divider moved, a show of the session already chosen, a resume, another row taken
 *   off, a refusal.
 */
export type KeyboardMove =
	| 'terminal-lens'
	| 'shell-click'
	| 'placed'
	| 'session-click'
	| 'session-chosen'
	| 'dialog-closed'
	| 'overview-left'
	| 'pasted'
	| 'shell-hidden'
	| 'act';

/** Whether the chosen row has a shell the column can show, and whether the window is inert. */
export interface ShellPlace {
	can: boolean;
	inert: boolean;
}

/**
 * Who has the keys after a move. The shell takes them only when it has something to show, and
 * never under an inert window (Ver todas open or in flight): there, whoever had them keeps them.
 */
export function keyboardAfter(now: Keyboard, move: KeyboardMove, shell: ShellPlace): Keyboard {
	switch (move) {
		case 'terminal-lens':
		case 'shell-click':
		case 'placed':
			return shell.can && !shell.inert ? 'shell' : now;
		case 'act':
			return now;
		default:
			return 'session';
	}
}

/** An act of the rail or a key of the window, by the session chosen before and after it. */
export const actMove = (before: string | null, after: string | null): KeyboardMove =>
	before === after ? 'act' : 'session-chosen';

/**
 * The shell out of sight hands the keys to the session's terminal only when it had them; one that
 * comes back on screen takes none by itself (he presses inside it or chooses the Terminal).
 */
export const hiddenMove = (keyboard: Keyboard, shellShown: boolean): KeyboardMove | null =>
	keyboard === 'shell' && !shellShown ? 'shell-hidden' : null;

/**
 * Who has the keys now: the shell only while it is on screen. Out of sight (another lens, a tab,
 * its row gone) it holds none, and the session's terminal may take them again.
 */
export const keyboardOwner = (keyboard: Keyboard, shellShown: boolean): Keyboard =>
	keyboard === 'shell' && shellShown ? 'shell' : 'session';

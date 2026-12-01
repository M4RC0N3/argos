// Who has the keys, the session's terminal or the row's shell in the column (spec 2026-11-10,
// item 14): the page asks after each thing he does, and these are its answers.
import { describe, expect, test } from 'vitest';

import {
	actMove,
	hiddenMove,
	keyboardAfter,
	keyboardOwner,
	type Keyboard,
	type KeyboardMove
} from '../src/lib/keyboard';

/** The chosen row has a shell the column can show, and the window is not inert. */
const FREE = { can: true, inert: false };
/** Ver todas is open or in flight: `.window` is inert. */
const INERT = { can: true, inert: true };
/** A row from an older argosd, no row chosen, or no column: there is no shell to show. */
const NO_SHELL = { can: false, inert: false };
const PLACES = [FREE, INERT, NO_SHELL];
const BOTH: Keyboard[] = ['session', 'shell'];

describe('who has the keys', () => {
	test('the Terminal chosen, or a press inside the shell, gives them to the shell', () => {
		// Mutation: either move left with the session -> his keys go on to Claude Code under the shell he looks at.
		for (const now of BOTH) {
			expect(keyboardAfter(now, 'terminal-lens', FREE)).toBe('shell');
			expect(keyboardAfter(now, 'shell-click', FREE)).toBe('shell');
		}
	});

	test('a command placed at the shell\'s prompt by the terminal\'s word gives them to the shell, as the Terminal chosen does', () => {
		// Slice C. Mutation: `placed` read as a way back -> the line lands at the shell's prompt and
		// his next keys go on to Claude Code.
		for (const now of BOTH) expect(keyboardAfter(now, 'placed', FREE)).toBe('shell');
		expect(keyboardAfter('session', 'placed', INERT)).toBe('session');
		expect(keyboardAfter('shell', 'placed', INERT)).toBe('shell');
		expect(keyboardAfter('session', 'placed', NO_SHELL)).toBe('session');
	});

	test('never under an inert window: who had them keeps them', () => {
		// Mutation: inert not looked at -> a choice made mid-flight hands the keys to a shell under Ver todas.
		expect(keyboardAfter('session', 'terminal-lens', INERT)).toBe('session');
		expect(keyboardAfter('session', 'shell-click', INERT)).toBe('session');
		expect(keyboardAfter('shell', 'terminal-lens', INERT)).toBe('shell');
	});

	test('with no shell to show they stay with the session', () => {
		expect(keyboardAfter('session', 'terminal-lens', NO_SHELL)).toBe('session');
		expect(keyboardAfter('session', 'shell-click', NO_SHELL)).toBe('session');
	});

	test('the ways back of before, a press in the session terminal and a shell gone from sight give them to the session', () => {
		// Item 14: choosing a session, closing a dialog and leaving Ver todas give the keys back.
		// Mutation: one of these keeps the shell's -> a shell no longer his focus keeps his keys.
		const back: KeyboardMove[] = ['session-click', 'session-chosen', 'dialog-closed', 'overview-left', 'pasted', 'shell-hidden'];
		for (const move of back) {
			for (const place of PLACES) {
				for (const now of BOTH) expect(keyboardAfter(now, move, place), `${move} from ${now}`).toBe('session');
			}
		}
	});

	test('an act that changes neither the session nor the lens leaves them with whoever had them', () => {
		// Review of B6: Cmd+Option+↓, the divider dragged and a show of the session already chosen
		// sent his shell command to Claude Code as a prompt. Mutation: `act` gives them back.
		for (const place of PLACES) {
			for (const now of BOTH) expect(keyboardAfter(now, 'act', place)).toBe(now);
		}
	});

	test('an act that chose another session is a session chosen; one that did not is an act', () => {
		// The chosen row taken off, a show of another session, another profile.
		// Mutation: always an act -> the keys stay with a shell of a row no longer on screen.
		expect(actMove('k-a', 'k-b')).toBe('session-chosen');
		expect(actMove('k-a', null)).toBe('session-chosen');
		expect(actMove(null, 'k-a')).toBe('session-chosen');
		expect(actMove('k-a', 'k-a')).toBe('act');
		expect(actMove(null, null)).toBe('act');
	});

	test('a shell gone from sight hands the keys back only when it had them, and one back on screen takes none', () => {
		// Review of B6: a Cmd+click on a document in the shell opened a tab, and the hidden shell kept
		// the keys. Mutation: no move when it hides -> his keys go on to a shell he cannot see.
		expect(hiddenMove('shell', false)).toBe('shell-hidden');
		expect(hiddenMove('shell', true)).toBeNull();
		expect(hiddenMove('session', false)).toBeNull();
		expect(hiddenMove('session', true)).toBeNull();
	});

	test('a shell out of sight holds no keys', () => {
		// Mutation: the owner read without the screen -> another lens, a tab, or the row gone leave
		// the session's terminal unable to take the keys back by itself.
		expect(keyboardOwner('shell', true)).toBe('shell');
		expect(keyboardOwner('shell', false)).toBe('session');
		expect(keyboardOwner('session', true)).toBe('session');
		expect(keyboardOwner('session', false)).toBe('session');
	});
});

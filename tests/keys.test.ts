import { describe, expect, test } from 'vitest';

import {
	SEND_NOW,
	SESSION_KEY_EVENT,
	freshPress,
	keepsEscape,
	keyAction,
	menuKeyAction,
	pressOnce,
	shellKeys,
	terminalKeys
} from '../src/lib/keys';

const key = (k: string, mods: { meta?: boolean; ctrl?: boolean; alt?: boolean; shift?: boolean } = {}) => ({
	metaKey: mods.meta ?? false,
	ctrlKey: mods.ctrl ?? false,
	altKey: mods.alt ?? false,
	shiftKey: mods.shift ?? false,
	key: k
});

describe('the keyboard', () => {
	test('cmd, shift and P changes the profile', () => {
		expect(keyAction(key('p', { meta: true, shift: true }))).toEqual({ kind: 'switch-profile' });
		expect(keyAction(key('P', { meta: true, shift: true }))).toEqual({ kind: 'switch-profile' });
		expect(keyAction(key('p', { meta: true }))).toBeNull();
		expect(menuKeyAction('switch-profile')).toEqual({ kind: 'switch-profile' });
		expect(menuKeyAction('argos-pending')).toEqual({ kind: 'argos-pending' });
		expect(menuKeyAction('new-profile')).toEqual({ kind: 'new-profile' });
	});

	test('cmd, shift and M is the company map', () => {
		expect(keyAction(key('m', { meta: true, shift: true }))).toEqual({ kind: 'company-map' });
		expect(keyAction(key('M', { meta: true, shift: true }))).toEqual({ kind: 'company-map' });
		// Cmd+M alone is the system's own (minimize), and never the window's.
		expect(keyAction(key('m', { meta: true }))).toBeNull();
		expect(keyAction(key('m', { meta: true, shift: true, alt: true }))).toBeNull();
		expect(menuKeyAction('company-map')).toEqual({ kind: 'company-map' });
		// Held down, it opens once: twice would close it again.
		expect(pressOnce({ kind: 'company-map' })).toBe(true);
	});

	test('control, cmd and a digit picks a profile by its place in the list', () => {
		// The digits of the sessions with one more key: Cmd+3 is the third session, Ctrl+Cmd+3 the third profile.
		expect(keyAction(key('3', { meta: true, ctrl: true }))).toEqual({ kind: 'profile', position: 3 });
		expect(keyAction(key('1', { meta: true, ctrl: true }))).toEqual({ kind: 'profile', position: 1 });
		expect(keyAction(key('9', { meta: true, ctrl: true }))).toEqual({ kind: 'profile', position: 9 });
		// By the key's place too, for a layout whose digit row gives another character.
		expect(keyAction({ ...key('&', { meta: true, ctrl: true }), code: 'Digit2' })).toEqual({ kind: 'profile', position: 2 });
		for (const e of [
			key('0', { meta: true, ctrl: true }),
			key('3', { ctrl: true }),
			key('3', { meta: true, ctrl: true, alt: true }),
			key('3', { meta: true, ctrl: true, shift: true }),
			key('p', { meta: true, ctrl: true }),
			{ ...key('&', { meta: true, ctrl: true }), code: 'Digit0' }
		]) {
			expect(keyAction(e), JSON.stringify(e)).toBeNull();
		}
		for (let n = 1; n <= 9; n++) {
			expect(menuKeyAction(`profile-${n}`)).toEqual({ kind: 'profile', position: n });
		}
		for (const id of ['profile-0', 'profile-10', 'profile-']) {
			expect(menuKeyAction(id), id).toBeNull();
		}
		// The Perfis menu's Ctrl+Cmd submenu (his choice of 13/11): the same profiles, by their own ids.
		// Mutation: the submenu's ids not read -> Ctrl+Cmd does nothing with the keys in the column's page.
		for (let n = 1; n <= 9; n++) {
			expect(menuKeyAction(`profile-ctrl-${n}`)).toEqual({ kind: 'profile', position: n });
		}
		for (const id of ['profile-ctrl-0', 'profile-ctrl-10', 'profile-ctrl-', 'profile-ctrl']) {
			expect(menuKeyAction(id), id).toBeNull();
		}
		// The page and the menu can both hear it: picking the same profile twice is the same.
		expect(pressOnce({ kind: 'profile', position: 2 })).toBe(false);
	});

	test('shift, cmd and a digit picks a profile too, by the key\'s place', () => {
		// His request of 13/11. With Shift the digit row gives another character (`#` for the 3 on a
		// US keyboard), so the place decides. Mutation: read by the character -> no Shift digit works.
		expect(keyAction({ ...key('#', { meta: true, shift: true }), code: 'Digit3' })).toEqual({ kind: 'profile', position: 3 });
		expect(keyAction({ ...key('!', { meta: true, shift: true }), code: 'Digit1' })).toEqual({ kind: 'profile', position: 1 });
		expect(keyAction({ ...key('(', { meta: true, shift: true }), code: 'Digit9' })).toEqual({ kind: 'profile', position: 9 });
		for (const e of [
			{ ...key(')', { meta: true, shift: true }), code: 'Digit0' },
			{ ...key('#', { shift: true }), code: 'Digit3' },
			{ ...key('#', { meta: true, shift: true, alt: true }), code: 'Digit3' },
			key('!', { meta: true, shift: true }),
			{ ...key('O', { meta: true, shift: true }), code: 'KeyO' }
		]) {
			expect(keyAction(e), JSON.stringify(e)).toBeNull();
		}
		// Cmd and the digit alone is still the session's.
		expect(keyAction({ ...key('3', { meta: true }), code: 'Digit3' })).toEqual({ kind: 'select', position: 3 });
	});

	test('cmd, option and an arrow moves the chosen session', () => {
		expect(keyAction(key('ArrowUp', { meta: true, alt: true }))).toEqual({ kind: 'move-row', delta: -1 });
		expect(keyAction(key('ArrowDown', { meta: true, alt: true }))).toEqual({ kind: 'move-row', delta: 1 });
		expect(keyAction(key('ArrowUp', { alt: true }))).toBeNull();
		expect(keyAction(key('ArrowUp', { meta: true }))).toBeNull();
		expect(menuKeyAction('move-up')).toEqual({ kind: 'move-row', delta: -1 });
		expect(menuKeyAction('move-down')).toEqual({ kind: 'move-row', delta: 1 });
	});

	test('what is no good done twice ignores a held key', () => {
		expect(pressOnce({ kind: 'toggle-rail' })).toBe(true);
		expect(pressOnce({ kind: 'switch-profile' })).toBe(true);
		expect(pressOnce({ kind: 'move-row', delta: 1 })).toBe(true);
		expect(pressOnce({ kind: 'select', position: 1 })).toBe(false);
		expect(pressOnce({ kind: 'new' })).toBe(false);
	});

	test('cmd with a digit reaches a position', () => {
		expect(keyAction(key('3', { meta: true }))).toEqual({ kind: 'select', position: 3 });
		expect(keyAction(key('1', { meta: true }))).toEqual({ kind: 'select', position: 1 });
		expect(keyAction(key('9', { meta: true }))).toEqual({ kind: 'select', position: 9 });
	});

	test('cmd n opens a new session', () => {
		expect(keyAction(key('n', { meta: true }))).toEqual({ kind: 'new' });
		// Caps lock on: the key comes upper case, with no shift.
		expect(keyAction(key('N', { meta: true }))).toEqual({ kind: 'new' });
	});

	test('everything else belongs to the terminal', () => {
		for (const e of [
			key('0', { meta: true }),
			key('3', { meta: true, shift: true }),
			key('#', { meta: true, shift: true }),
			key('3', { meta: true, alt: true }),
			key('n', { meta: true, ctrl: true }),
			key('n', { meta: true, shift: true }),
			key('c', { ctrl: true }),
			key('Escape'),
			key('Tab', { shift: true }),
			key('o', { ctrl: true }),
			key('3'),
			key('n'),
			key('n', { ctrl: true })
		]) {
			expect(keyAction(e), JSON.stringify(e)).toBeNull();
		}
	});

	// The same keys as items of the app menu, which macOS reaches whatever has the keyboard (the
	// duck-os page in the reading column too); the shell passes on the item's id.
	test('the menu items stand for the same keys', () => {
		expect(SESSION_KEY_EVENT).toBe('session-key');
		expect(menuKeyAction('new-session')).toEqual({ kind: 'new' });
		for (let n = 1; n <= 9; n++) {
			expect(menuKeyAction(`session-${n}`)).toEqual({ kind: 'select', position: n });
		}
		for (const id of ['session-0', 'session-10', 'session-', 'quit', '']) {
			expect(menuKeyAction(id), id).toBeNull();
		}
	});

	test('send now comes from the menu too: with the keyboard in the reading column no key reaches the terminal', () => {
		expect(menuKeyAction('send-now')).toEqual({ kind: 'send-now' });
		expect(SEND_NOW).toBe('\x1b[27;5;13~');
	});

	test('cmd b hides or shows the rail, by the key and by the menu', () => {
		expect(keyAction(key('b', { meta: true }))).toEqual({ kind: 'toggle-rail' });
		expect(keyAction(key('B', { meta: true }))).toEqual({ kind: 'toggle-rail' });
		expect(menuKeyAction('toggle-rail')).toEqual({ kind: 'toggle-rail' });
		expect(keyAction(key('b'))).toBeNull();
		expect(keyAction(key('b', { meta: true, shift: true }))).toBeNull();
	});

	// A toggle done twice undoes itself, and the key can come by the page and by the menu.
	test('a press heard twice, or held down, counts once', () => {
		let clock = 1000;
		const fresh = freshPress(200, () => clock);
		expect(fresh()).toBe(true);
		clock += 5;
		expect(fresh()).toBe(false);
		for (let i = 0; i < 40; i++) {
			clock += 30;
			expect(fresh()).toBe(false);
		}
		clock += 200;
		expect(fresh()).toBe(true);
	});
});

describe('the text editing keys of iTerm', () => {
	test('ctrl with enter is send now, in the modifyOtherKeys form Claude Code turns on for WezTerm', () => {
		expect(terminalKeys(key('Enter', { ctrl: true }))).toBe(SEND_NOW);
	});

	test('shift or option with enter is a new line in Claude Code, not a send', () => {
		expect(terminalKeys(key('Enter', { shift: true }))).toBe('\x1b\r');
		expect(terminalKeys(key('Enter', { alt: true }))).toBe('\x1b\r');
	});

	test('option moves and deletes by word, cmd by line, as the natural text editing of iTerm', () => {
		expect(terminalKeys(key('ArrowLeft', { alt: true }))).toBe('\x1bb');
		expect(terminalKeys(key('ArrowRight', { alt: true }))).toBe('\x1bf');
		expect(terminalKeys(key('ArrowLeft', { meta: true }))).toBe('\x01');
		expect(terminalKeys(key('ArrowRight', { meta: true }))).toBe('\x05');
		expect(terminalKeys(key('Backspace', { alt: true }))).toBe('\x17');
		expect(terminalKeys(key('Backspace', { meta: true }))).toBe('\x15');
	});

	test('the plain keys and the rest stay with xterm', () => {
		for (const e of [
			key('Enter'),
			key('Enter', { meta: true }),
			key('ArrowLeft'),
			key('ArrowLeft', { shift: true }),
			key('Backspace'),
			key('c', { meta: true }),
			key('v', { meta: true }),
			key('3', { meta: true }),
			key('b', { alt: true })
		]) {
			expect(terminalKeys(e)).toBeNull();
		}
	});
});

describe('Ver todas', () => {
	const key = (over: Partial<Parameters<typeof keyAction>[0]>) => ({
		metaKey: false,
		ctrlKey: false,
		altKey: false,
		shiftKey: false,
		key: '',
		...over
	});

	test('Cmd+Esc opens and closes it', () => {
		expect(keyAction(key({ metaKey: true, key: 'Escape' }))).toEqual({ kind: 'overview' });
	});

	test('Esc alone stays with Claude Code', () => {
		expect(keyAction(key({ key: 'Escape' }))).toBeNull();
		expect(keyAction(key({ metaKey: true, shiftKey: true, key: 'Escape' }))).toBeNull();
	});

	test('the menu says the same', () => {
		expect(menuKeyAction('toggle-overview')).toEqual({ kind: 'overview' });
	});

	test('held down, it counts once', () => {
		expect(pressOnce({ kind: 'overview' })).toBe(true);
	});
});

describe('an Esc the page did not use', () => {
	// WKWebView hands a key no page prevented to AppKit, and a full-screen NSWindow leaves full screen on Esc
	// (`cancelOperation:`). His words, 02/11: "esc tirou o argos da tela cheia (não faz sentido)".
	test('stays in the window', () => {
		expect(keepsEscape({ ...key('Escape'), isComposing: false }, false)).toBe(true);
	});

	test('closes an open dialog by itself, which keeping it would stop', () => {
		expect(keepsEscape({ ...key('Escape'), isComposing: false }, true)).toBe(false);
	});

	test('that ends a composition is the field\'s', () => {
		expect(keepsEscape({ ...key('Escape'), isComposing: true }, false)).toBe(false);
	});

	test('any other key goes on', () => {
		expect(keepsEscape({ ...key('a'), isComposing: false }, false)).toBe(false);
	});
});

describe("the shell's keys", () => {
	test('Ctrl+Enter, Shift+Enter and Option+Enter are an ordinary terminal\'s: left to xterm', () => {
		for (const mods of [{ ctrl: true }, { shift: true }, { alt: true }, {}]) {
			expect(shellKeys(key('Enter', mods))).toBeNull();
		}
	});

	test("the text editing keys are the same as the main terminal's", () => {
		for (const [k, mods] of [
			['ArrowLeft', { alt: true }],
			['ArrowRight', { alt: true }],
			['Backspace', { alt: true }],
			['ArrowLeft', { meta: true }],
			['ArrowRight', { meta: true }],
			['Backspace', { meta: true }]
		] as const) {
			const sent = terminalKeys(key(k, mods));
			expect(sent).not.toBeNull();
			expect(shellKeys(key(k, mods))).toBe(sent);
		}
		expect(shellKeys(key('c', { ctrl: true }))).toBeNull();
		expect(shellKeys(key('3', { meta: true }))).toBeNull();
	});

	test("every key of the window stays the window's: the shell sends nothing for it", () => {
		const windowKeys = [
			...'123456789'.split('').map((d) => key(d, { meta: true })),
			key('n', { meta: true }),
			key('b', { meta: true }),
			key('Escape', { meta: true }),
			key('p', { meta: true, shift: true }),
			key('ArrowUp', { meta: true, alt: true }),
			key('ArrowDown', { meta: true, alt: true })
		];
		for (const e of windowKeys) {
			expect(keyAction(e)).not.toBeNull();
			expect(shellKeys(e)).toBeNull();
		}
	});
});

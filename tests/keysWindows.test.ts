import { describe, expect, it } from 'vitest';
import { clipboardKey, keyAction, windowsKeyAction } from '$lib/keys';
import { keyName, profileKey, rowKey } from '$lib/platform';

const k = (key: string, mods: Partial<{ ctrl: boolean; shift: boolean; alt: boolean; meta: boolean }> = {}, code?: string) => ({
	key,
	code,
	ctrlKey: !!mods.ctrl,
	shiftKey: !!mods.shift,
	altKey: !!mods.alt,
	metaKey: !!mods.meta
});

describe('the window keys on Windows', () => {
	it('selects a row by Ctrl and its digit, by the key place', () => {
		expect(windowsKeyAction(k('3', { ctrl: true }, 'Digit3'))).toEqual({ kind: 'select', position: 3 });
		expect(keyAction(k('3', { ctrl: true }, 'Digit3'), true)).toEqual({ kind: 'select', position: 3 });
	});

	it('keeps the Ctrl letters for Claude Code and the shell', () => {
		for (const key of ['b', 'n', 'o', 'c', 'v', 'r']) expect(windowsKeyAction(k(key, { ctrl: true }))).toBeNull();
	});

	it('takes Ctrl+Shift with a letter for the window', () => {
		expect(windowsKeyAction(k('N', { ctrl: true, shift: true }))).toEqual({ kind: 'new' });
		expect(windowsKeyAction(k('B', { ctrl: true, shift: true }))).toEqual({ kind: 'toggle-rail' });
		expect(windowsKeyAction(k('O', { ctrl: true, shift: true }))).toEqual({ kind: 'overview' });
		expect(windowsKeyAction(k('P', { ctrl: true, shift: true }))).toEqual({ kind: 'argos-pending' });
		expect(windowsKeyAction(k('M', { ctrl: true, shift: true }))).toEqual({ kind: 'company-map' });
		expect(windowsKeyAction(k('ArrowUp', { ctrl: true, shift: true }))).toEqual({ kind: 'move-row', delta: -1 });
	});

	it('never takes Ctrl+Alt, the AltGr of an ABNT2 keyboard', () => {
		expect(windowsKeyAction(k('2', { ctrl: true, alt: true }, 'Digit2'))).toBeNull();
		expect(windowsKeyAction(k('q', { ctrl: true, alt: true }))).toBeNull();
	});

	it('leaves the Mac keys to the Mac', () => {
		expect(keyAction(k('n', { meta: true }), true)).toBeNull();
		expect(keyAction(k('n', { meta: true }), false)).toEqual({ kind: 'new' });
		expect(keyAction(k('1', { ctrl: true }, 'Digit1'), false)).toBeNull();
	});
});

describe('copy and paste in a terminal on Windows', () => {
	it('copies with Ctrl+Shift+C, or Ctrl+C over a selection', () => {
		expect(clipboardKey(k('C', { ctrl: true, shift: true }), false, true)).toBe('copy');
		expect(clipboardKey(k('c', { ctrl: true }), true, true)).toBe('copy');
	});

	it('leaves Ctrl+C with nothing selected to Claude Code, as its interrupt', () => {
		expect(clipboardKey(k('c', { ctrl: true }), false, true)).toBeNull();
	});

	it('pastes with Ctrl+V and Ctrl+Shift+V', () => {
		expect(clipboardKey(k('v', { ctrl: true }), false, true)).toBe('paste');
		expect(clipboardKey(k('V', { ctrl: true, shift: true }), false, true)).toBe('paste');
	});

	it('says nothing on the Mac', () => {
		expect(clipboardKey(k('v', { ctrl: true }), false, false)).toBeNull();
	});
});

describe('the keys as the screen writes them', () => {
	it('writes the Mac symbols on the Mac and the words on Windows', () => {
		expect(keyName('new', false)).toBe('⌘N');
		expect(keyName('new', true)).toBe('Ctrl+Shift+N');
		expect(rowKey(1, false)).toBe('⌘1');
		expect(rowKey(1, true)).toBe('Ctrl+1');
		expect(profileKey(2, false)).toBe('⇧⌘2');
	});
});

// argos-windows, 26/11: one key for each thing off the Mac, never Ctrl+Alt, and the page writes the
// key the menu and windowsKeyAction take.
describe('the profile keys with Ctrl', () => {
	it('picks a profile by Ctrl+Shift and the digit, by the key place whatever the character', () => {
		expect(windowsKeyAction(k('@', { ctrl: true, shift: true }, 'Digit2'))).toEqual({ kind: 'profile', position: 2 });
		expect(windowsKeyAction(k('"', { ctrl: true, shift: true }, 'Digit2'))).toEqual({ kind: 'profile', position: 2 });
		expect(keyAction(k('(', { ctrl: true, shift: true }, 'Digit9'), true)).toEqual({ kind: 'profile', position: 9 });
		expect(windowsKeyAction(k('0', { ctrl: true, shift: true }, 'Digit0'))).toBeNull();
	});

	it('goes to the next profile by Ctrl+Shift+F, Ctrl+Shift+P staying the Pendências do Argos', () => {
		expect(windowsKeyAction(k('F', { ctrl: true, shift: true }))).toEqual({ kind: 'switch-profile' });
		expect(windowsKeyAction(k('P', { ctrl: true, shift: true }))).toEqual({ kind: 'argos-pending' });
		expect(windowsKeyAction(k('f', { ctrl: true }))).toBeNull();
	});

	it('writes the keys it takes, with no Alt', () => {
		expect(profileKey(2, true)).toBe('Ctrl+Shift+2');
		expect(profileKey('1…9', true)).toBe('Ctrl+Shift+1…9');
		expect(keyName('profile', true)).toBe('Ctrl+Shift+F');
		for (const name of ['new', 'rail', 'overview', 'map', 'pending', 'profile'] as const) expect(keyName(name, true)).not.toMatch(/Alt/);
	});

	it('leaves the Mac its own', () => {
		expect(profileKey(2, false)).toBe('⇧⌘2');
		expect(profileKey('1…9', false)).toBe('⇧⌘1…9');
		expect(keyName('profile', false)).toBe('⇧⌘P');
	});
});

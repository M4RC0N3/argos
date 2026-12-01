import { expect, test } from 'vitest';

import { PIECE_COLORS, SHELL_OPTIONS, TERMINAL_OPTIONS } from '../src/lib/theme';

test('the terminal reads like the Leitura profile', () => {
	expect(TERMINAL_OPTIONS.theme?.background).toBe('#2a2825');
	expect(TERMINAL_OPTIONS.theme?.foreground).toBe('#d4cdbe');
	expect(TERMINAL_OPTIONS.theme?.cursor).toBe('#d98b5f');
	expect(TERMINAL_OPTIONS.theme?.selectionBackground).toBe('#4a4036');
	expect(TERMINAL_OPTIONS.fontFamily).toBe("'JetBrains Mono', Menlo, monospace");
	expect(TERMINAL_OPTIONS.fontSize).toBe(16);
	expect(TERMINAL_OPTIONS.lineHeight).toBe(1.4);
	// A session keeps 200 lines, as argosd does (core/src/history.rs SESSION_LINES).
	expect(TERMINAL_OPTIONS.scrollback).toBe(200);
	// Option+drag selects text while Claude Code takes the mouse, as in iTerm.
	expect(TERMINAL_OPTIONS.macOptionClickForcesSelection).toBe(true);
});

test("PIECE_COLORS.background equals the terminal's background", () => {
	// A stamp's brackets take this color to vanish into the terminal behind them.
	expect(PIECE_COLORS.background).toBe(TERMINAL_OPTIONS.theme?.background);
});

test('every piece color is #RRGGBB, the only form an xterm decoration takes', () => {
	for (const color of Object.values(PIECE_COLORS)) expect(color).toMatch(/^#[0-9a-f]{6}$/);
});

test('the shell is the terminal with a smaller letter and the longer scrollback of a shell, and nothing else', () => {
	expect(SHELL_OPTIONS.fontSize).toBe(13);
	expect(SHELL_OPTIONS.scrollback).toBe(2000);
	const { fontSize: _a, scrollback: _b, ...terminal } = TERMINAL_OPTIONS;
	const { fontSize: _c, scrollback: _d, ...shell } = SHELL_OPTIONS;
	expect(shell).toEqual(terminal);
});

test("the shell's theme is a copy of the terminal's, not the same object", () => {
	expect(SHELL_OPTIONS.theme).toEqual(TERMINAL_OPTIONS.theme);
	expect(SHELL_OPTIONS.theme).not.toBe(TERMINAL_OPTIONS.theme);
});

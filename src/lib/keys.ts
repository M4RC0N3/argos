import { ctrlKeys } from '$lib/platform';

// The window's own keys (spec §8.9): Cmd+1…9 by the session's position, Cmd+Shift+1…9 and Ctrl+Cmd+1…9 by the profile's,
// Cmd+N, Cmd+B, Cmd+Esc, Cmd+Shift+P, Cmd+Shift+M, Cmd+Shift+. and Cmd+Option+↑/↓. Everything else belongs to the terminal: Claude
// Code needs Esc, Ctrl+C, Shift+Tab, Ctrl+O and the like intact.

export type KeyAction =
	| { kind: 'select'; position: number }
	| { kind: 'profile'; position: number }
	| { kind: 'new' }
	| { kind: 'send-now' }
	| { kind: 'toggle-rail' }
	| { kind: 'overview' }
	| { kind: 'switch-profile' }
	| { kind: 'move-row'; delta: number }
	| { kind: 'argos-pending' }
	| { kind: 'company-map' }
	| { kind: 'new-profile' }
	| { kind: 'pause' }
	| null;

export interface KeyLike {
	metaKey: boolean;
	ctrlKey: boolean;
	altKey: boolean;
	shiftKey: boolean;
	key: string;
	/** The key's place on the keyboard (`Digit3`), whatever character the layout gives it. */
	code?: string;
}

/** 1 to 9 for a key of the digit row, by its place or its character; null for any other. */
function digitOf(e: KeyLike): number | null {
	const place = /^Digit([1-9])$/.exec(e.code ?? '');
	if (place) return Number(place[1]);
	if (e.code?.startsWith('Digit')) return null;
	return e.key.length === 1 && e.key >= '1' && e.key <= '9' ? Number(e.key) : null;
}

/**
 * The window's keys on Windows and Linux, where the Windows key or Super never reaches the page: Ctrl+1…9 for the rows
 * (as the rail writes them), Ctrl+Shift+1…9 for the profiles, and Ctrl+Shift with a letter for the rest, as Windows Terminal keeps its own, so Claude Code keeps its
 * Ctrl letters (Ctrl+B, Ctrl+O, Ctrl+N) and the shell its own. No Ctrl+Alt: on an ABNT2 keyboard it is AltGr, which
 * types ¹²³ and /.
 */
export function windowsKeyAction(e: KeyLike): KeyAction {
	if (!e.ctrlKey || e.metaKey || e.altKey) return null;
	if (!e.shiftKey) {
		const position = digitOf(e);
		return position ? { kind: 'select', position } : null;
	}
	// A profile by Ctrl+Shift and the digit, by the key's place alone: with Shift the character says
	// nothing of the key (`@` or `"` for the 2).
	const place = /^Digit([1-9])$/.exec(e.code ?? '');
	if (place) return { kind: 'profile', position: Number(place[1]) };
	if (e.key === 'ArrowUp' || e.key === 'ArrowDown') return { kind: 'move-row', delta: e.key === 'ArrowUp' ? -1 : 1 };
	switch (e.key.toLowerCase()) {
		case 'n':
			return { kind: 'new' };
		case 'b':
			return { kind: 'toggle-rail' };
		case 'o':
			return { kind: 'overview' };
		case 'p':
			return { kind: 'argos-pending' };
		case 'm':
			return { kind: 'company-map' };
		case 'f':
			return { kind: 'switch-profile' };
		default:
			return null;
	}
}

/**
 * Copy and paste in a terminal on Windows, as Windows Terminal does them: Ctrl+Shift+C copies, and so does Ctrl+C with
 * text selected (with none it stays Claude Code's interrupt); Ctrl+V and Ctrl+Shift+V paste. On the Mac Cmd+C and Cmd+V
 * are the menu's, and this says nothing.
 */
export function clipboardKey(e: KeyLike, selected: boolean, win: boolean): 'copy' | 'paste' | null {
	if (!win || !e.ctrlKey || e.metaKey || e.altKey) return null;
	const key = e.key.toLowerCase();
	if (key === 'c' && (e.shiftKey || selected)) return 'copy';
	if (key === 'v') return 'paste';
	return null;
}

export function keyAction(e: KeyLike, win = ctrlKeys): KeyAction {
	if (win) return windowsKeyAction(e);
	if (!e.metaKey) return null;
	if (e.ctrlKey) {
		const position = e.altKey || e.shiftKey ? null : digitOf(e);
		return position ? { kind: 'profile', position } : null;
	}
	if (e.altKey) {
		if (e.shiftKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return null;
		return { kind: 'move-row', delta: e.key === 'ArrowUp' ? -1 : 1 };
	}
	if (e.shiftKey) {
		if (e.key === 'p' || e.key === 'P') return { kind: 'switch-profile' };
		// The company map. Cmd+M alone is the system's (minimize) and never comes here.
		if (e.key === 'm' || e.key === 'M') return { kind: 'company-map' };
		// Pause or resume every session, by the key's place: with Shift the period is `>` on a US
		// keyboard and `:` on an ABNT2 one. The Mac's only: on Linux the rail's button pauses with no
		// key, and Windows cannot pause yet.
		if (e.code === 'Period') return { kind: 'pause' };
		// His request of 13/11, by the key's place alone: with Shift the character says nothing of the
		// key (`#` for the 3 on a US keyboard). Ctrl+Cmd above stays, since macOS keeps Cmd+Shift+3, 4
		// and 5 for its screenshots.
		const place = /^Digit([1-9])$/.exec(e.code ?? '');
		return place ? { kind: 'profile', position: Number(place[1]) } : null;
	}
	if (e.key.length === 1 && e.key >= '1' && e.key <= '9') {
		return { kind: 'select', position: Number(e.key) };
	}
	if (e.key === 'n' || e.key === 'N') return { kind: 'new' };
	if (e.key === 'b' || e.key === 'B') return { kind: 'toggle-rail' };
	if (e.key === 'Escape') return { kind: 'overview' };
	return null;
}

/**
 * An Esc the page did not use stays in the window. WKWebView hands a key no page prevented to AppKit, and a
 * full-screen NSWindow leaves full screen on Esc (`cancelOperation:`), which a terminal app never does. An open dialog
 * closes on it by itself, and one that ends a composition (an accent, a dead key) is the field's.
 */
export const keepsEscape = (e: KeyLike & { isComposing: boolean }, dialogOpen: boolean) =>
	e.key === 'Escape' && !e.isComposing && !dialogOpen;

/** A key that undoes itself done twice: holding it down does it once. */
export const pressOnce = (action: KeyAction) =>
	action?.kind === 'toggle-rail' ||
	action?.kind === 'overview' ||
	action?.kind === 'company-map' ||
	action?.kind === 'switch-profile' ||
	action?.kind === 'move-row' ||
	action?.kind === 'pause';

/** How close two arrivals of a key are the same press. */
export const SAME_PRESS_MS = 200;

/**
 * For a key that is no good done twice: true for a press, false for its echo (the page and the
 * menu can both hear it) and for its repeats while it is held down.
 */
export function freshPress(ms = SAME_PRESS_MS, now: () => number = () => performance.now()) {
	let last = -Infinity;
	return () => {
		const at = now();
		const fresh = at - last >= ms;
		last = at;
		return fresh;
	};
}

/** The event the shell tells the page an item of its Sessões menu by (the item's id). */
export const SESSION_KEY_EVENT = 'session-key';

/**
 * An item of the app menu, as the key it stands for. The menu has Cmd+1…9, Shift+Cmd+1…9 and Ctrl+Cmd+1…9
 * (`profile-ctrl-N`, in a submenu of its own), Cmd+N, Cmd+B,
 * Cmd+Esc and Ctrl+Enter too, because macOS reaches it whatever has the keyboard, and a click in the
 * reading column gives the keyboard to the duck-os page, whose keys never reach this page.
 */
export function menuKeyAction(id: string): KeyAction {
	if (id === 'new-session') return { kind: 'new' };
	if (id === 'new-profile') return { kind: 'new-profile' };
	if (id === 'send-now') return { kind: 'send-now' };
	if (id === 'toggle-rail') return { kind: 'toggle-rail' };
	if (id === 'toggle-overview') return { kind: 'overview' };
	if (id === 'switch-profile') return { kind: 'switch-profile' };
	if (id === 'move-up') return { kind: 'move-row', delta: -1 };
	if (id === 'move-down') return { kind: 'move-row', delta: 1 };
	if (id === 'argos-pending') return { kind: 'argos-pending' };
	if (id === 'company-map') return { kind: 'company-map' };
	if (id === 'pause-sessions') return { kind: 'pause' };
	const profile = /^profile-(?:ctrl-)?([1-9])$/.exec(id);
	if (profile) return { kind: 'profile', position: Number(profile[1]) };
	const digit = /^session-([1-9])$/.exec(id);
	return digit ? { kind: 'select', position: Number(digit[1]) } : null;
}

/**
 * Ctrl+Enter is Claude Code's "send now": the modifyOtherKeys form it turns on for the terminals
 * it knows (the session says WezTerm), where xterm would send a plain Enter.
 */
export const SEND_NOW = '\x1b[27;5;13~';

/**
 * What a key the terminal would get wrong sends instead, as iTerm's natural text editing does
 * (and Ctrl+Enter as Claude Code's send now):
 * Shift or Option with Enter is Claude Code's new line (ESC and Enter, what its /terminal-setup
 * binds) where xterm would send a plain Enter; Option moves and deletes by word and Cmd by line.
 * Null leaves the key to xterm.
 */
export function terminalKeys(e: KeyLike): string | null {
	if (e.key === 'Enter' && e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) return SEND_NOW;
	if (e.ctrlKey) return null;
	const alt = e.altKey && !e.metaKey && !e.shiftKey;
	const cmd = e.metaKey && !e.altKey && !e.shiftKey;
	if (e.key === 'Enter' && !e.metaKey && (e.shiftKey || e.altKey)) return '\x1b\r';
	if (alt && e.key === 'ArrowLeft') return '\x1bb';
	if (alt && e.key === 'ArrowRight') return '\x1bf';
	if (alt && e.key === 'Backspace') return '\x17';
	if (cmd && e.key === 'ArrowLeft') return '\x01';
	if (cmd && e.key === 'ArrowRight') return '\x05';
	if (cmd && e.key === 'Backspace') return '\x15';
	return null;
}

/**
 * The keys of the shell (the user's own zsh, in the column): an ordinary terminal, so Enter with
 * Ctrl, Shift or Option is left to xterm (no send now, no ESC and Enter, which are Claude Code's).
 * The editing keys are the main terminal's. Contract: the caller asks `keyAction` first, as
 * `Terminals.svelte` does for the main terminal; a key that is the window's never gets here, and
 * if it does, this sends nothing for it.
 */
export function shellKeys(e: KeyLike): string | null {
	return e.key === 'Enter' ? null : terminalKeys(e);
}

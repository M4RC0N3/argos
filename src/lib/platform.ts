// The two things the page reads of where it runs:
// the system, for the window's keys and their names, and the edition, for what a standalone build
// leaves out (no central, no Panorama, no profiles, no duck-os). The edition is the shell's
// (`edition`, from the cargo feature `standalone`): one switch at build time, never a fork.

import { invoke } from '@tauri-apps/api/core';
import { writable } from 'svelte/store';

/** Whether the window runs on Windows. What is only Windows' reads this; a key reads `ctrlKeys`. */
export const onWindows = typeof navigator !== 'undefined' && /Windows/.test(navigator.userAgent);

/**
 * Whether a user agent is WebKitGTK's, the window's engine on Linux: "X11; Linux x86_64", on Wayland too. Told by the user agent alone, as `onWindows` is, never by
 * "not the Mac" nor by `navigator.platform`: the test runners run on Linux and must stay on the Mac's
 * keys, and Node's `platform` says "Linux x86_64" where jsdom's user agent says "(linux)" in lower case.
 */
export const linuxIn = (ua: string) => /\b(X11|Linux)\b/.test(ua) && !/Android/.test(ua);

/** Whether the window runs on Linux. */
export const onLinux = typeof navigator !== 'undefined' && linuxIn(navigator.userAgent ?? '');

/** Whether the window's keys are Ctrl's and not Cmd's: everywhere but the Mac (Windows and Linux). */
export const ctrlKeys = onWindows || onLinux;

/**
 * Whether the window's frame is the system's (`tauri.windows.conf.json`, `tauri.linux.conf.json`):
 * no corner kept for the three buttons of macOS, which only its overlaid title bar has.
 */
export const systemFrame = onWindows || onLinux;

/**
 * The key held to open a link with a click: Cmd on the Mac, Ctrl on Linux, whose desktop takes
 * Super. Windows keeps Cmd's (which never reaches it) until its `open_link` has a way to open
 * (argos-windows, 26/11): there a Ctrl+click would trade today's nothing for an error.
 */
export const linkKey = (linux = onLinux): 'Meta' | 'Control' => (linux ? 'Control' : 'Meta');

/** Whether the link key is held, and on Linux Super is not: Ctrl+Super is the desktop's. */
export const linkHeld = (e: { metaKey: boolean; ctrlKey: boolean }, linux = onLinux) => (linux ? e.ctrlKey && !e.metaKey : e.metaKey);

/** A key of the window as it is written on screen: the Mac's symbols, or the Ctrl words of Windows and Linux. */
export type KeyName = 'new' | 'rail' | 'overview' | 'map' | 'pending' | 'profile';

const MAC: Record<KeyName, string> = {
	new: '⌘N',
	rail: '⌘B',
	overview: '⌘⎋',
	map: '⇧⌘M',
	pending: '⌥⌘P',
	profile: '⇧⌘P'
};
const WINDOWS: Record<KeyName, string> = {
	new: 'Ctrl+Shift+N',
	rail: 'Ctrl+Shift+B',
	overview: 'Ctrl+Shift+O',
	map: 'Ctrl+Shift+M',
	pending: 'Ctrl+Shift+P',
	// The next profile: P is the Pendências do Argos' off the Mac, so F, of perfil.
	profile: 'Ctrl+Shift+F'
};

export const keyName = (name: KeyName, win = ctrlKeys) => (win ? WINDOWS : MAC)[name];

/** The key of the n-th row of the rail. */
export const rowKey = (n: number, win = ctrlKeys) => (win ? `Ctrl+${n}` : `⌘${n}`);

/** The key of the n-th profile, or of a range of them ("1…9"): Shift with the row's key, never Ctrl+Alt (AltGr). */
export const profileKey = (n: number | string, win = ctrlKeys) => (win ? `Ctrl+Shift+${n}` : `⇧⌘${n}`);

/** Whether this build leaves out what belongs to its maker's own desk (central, Panorama, profiles, duck-os). */
export const standalone = writable(false);

/** Asks the shell once; a shell from before the edition says nothing, and nothing is left out. */
export async function loadEdition() {
	try {
		const edition = await invoke<{ standalone?: boolean }>('edition');
		standalone.set(!!edition?.standalone);
	} catch {
		standalone.set(false);
	}
}

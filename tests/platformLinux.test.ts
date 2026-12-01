// The window on Linux: the keys are Ctrl's, as on
// Windows; a link opens on Ctrl+click, the desktop taking Super; the frame is the system's.
import { describe, expect, it } from 'vitest';

import { keyAction } from '$lib/keys';
import { ctrlKeys, keyName, linkHeld, linkKey, linuxIn, onLinux, profileKey, rowKey, systemFrame } from '$lib/platform';

// The user agents each engine gives the page.
const WEBKITGTK = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15';
const WKWEBVIEW = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)';
const WEBVIEW2 = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0';
// The test runners': jsdom says the host's system in lower case; Node says only itself.
const JSDOM = 'Mozilla/5.0 (linux) AppleWebKit/537.36 (KHTML, like Gecko) jsdom/26.1.0';
const NODE = 'Node.js/22';

describe('where the window runs', () => {
	it('knows WebKitGTK as Linux, on X11 and on Wayland alike', () => {
		expect(linuxIn(WEBKITGTK)).toBe(true);
		expect(linuxIn('Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15')).toBe(true);
		expect(linuxIn('Mozilla/5.0 (Linux aarch64) AppleWebKit/605.1.15')).toBe(true);
	});

	it('never takes the Mac or Windows for Linux', () => {
		expect(linuxIn(WKWEBVIEW)).toBe(false);
		expect(linuxIn(WEBVIEW2)).toBe(false);
		expect(linuxIn('Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36')).toBe(false);
	});

	it('leaves the test runners on the Mac keys, whatever system runs them', () => {
		expect(linuxIn(JSDOM)).toBe(false);
		expect(linuxIn(NODE)).toBe(false);
		expect(onLinux).toBe(false);
		expect(ctrlKeys).toBe(false);
		expect(systemFrame).toBe(false);
	});
});

describe('the keys on the Mac stay as they were', () => {
	it('writes the same symbols by default', () => {
		expect(keyName('new')).toBe('⌘N');
		expect(keyName('rail')).toBe('⌘B');
		expect(keyName('overview')).toBe('⌘⎋');
		expect(keyName('map')).toBe('⇧⌘M');
		expect(keyName('pending')).toBe('⌥⌘P');
		expect(rowKey(3)).toBe('⌘3');
		expect(profileKey(2)).toBe('⇧⌘2');
	});

	it('takes Cmd by default, and leaves Ctrl to the terminal', () => {
		const k = (key: string, meta: boolean, ctrl: boolean, code?: string) => ({ key, code, metaKey: meta, ctrlKey: ctrl, shiftKey: false, altKey: false });
		expect(keyAction(k('n', true, false))).toEqual({ kind: 'new' });
		expect(keyAction(k('3', false, true, 'Digit3'))).toBeNull();
	});
});

describe('the keys with Ctrl, on Linux as on Windows', () => {
	it('writes the words the Windows window writes', () => {
		expect(keyName('new', true)).toBe('Ctrl+Shift+N');
		expect(rowKey(3, true)).toBe('Ctrl+3');
		expect(profileKey(2, true)).toBe('Ctrl+Shift+2');
	});
});

describe('the key that opens a link with a click', () => {
	const e = (meta: boolean, ctrl: boolean) => ({ metaKey: meta, ctrlKey: ctrl });

	it('is Cmd on the Mac, and only Cmd', () => {
		expect(linkKey(false)).toBe('Meta');
		expect(linkHeld(e(true, false), false)).toBe(true);
		expect(linkHeld(e(true, true), false)).toBe(true);
		expect(linkHeld(e(false, true), false)).toBe(false);
		expect(linkHeld(e(true, false))).toBe(true);
		expect(linkHeld(e(false, true))).toBe(false);
	});

	it('is Ctrl on Linux, whose desktop takes Super', () => {
		expect(linkKey(true)).toBe('Control');
		expect(linkHeld(e(false, true), true)).toBe(true);
		expect(linkHeld(e(true, false), true)).toBe(false);
		expect(linkHeld(e(true, true), true)).toBe(false);
	});
});

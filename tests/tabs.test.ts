import { describe, expect, test } from 'vitest';

import {
	NO_TABS,
	closeTab,
	comeBack,
	onScreen,
	openTab,
	showLens,
	showTab,
	tabSays,
	type ColumnState
} from '../src/lib/tabs';

const PLAN = '/w/docs/plano.md';
const SPEC = '/w/docs/spec.md';
const NOTES = '/w/docs/notas.md';

const start = (over: Partial<ColumnState> = {}): ColumnState => ({ view: 'reading', lens: 'reading', tabs: NO_TABS, ...over });
const opened = (...paths: string[]) => paths.reduce(openTab, start());
const paths = (c: ColumnState) => c.tabs.list.map((t) => t.path);
const shown = (c: ColumnState) => onScreen(c)?.path ?? null;

describe('opening a document', () => {
	test('a new one is added at the end of the row and shown', () => {
		const c = opened(PLAN, SPEC);
		expect(paths(c)).toEqual([PLAN, SPEC]);
		expect(c.view).toBe('document');
		expect(shown(c)).toBe(SPEC);
		expect(c.tabs.list[0]).toEqual({ id: 1, path: PLAN, title: null, moved: null });
	});

	test('one already open shows its tab, and no new one comes', () => {
		const c = opened(PLAN, SPEC, PLAN);
		expect(paths(c)).toEqual([PLAN, SPEC]);
		expect(shown(c)).toBe(PLAN);
	});

	test('opening the one on screen changes nothing of it', () => {
		const c = tabSays(opened(PLAN), PLAN, 'O plano');
		expect(openTab(c, PLAN)).toEqual(c);
	});

	// The frame moved by itself: its address stays, or the page would load again under him.
	test('a tab whose frame moved is open at the page it moved to', () => {
		const c = tabSays(opened(PLAN), SPEC, 'A spec');
		expect(c.tabs.list).toEqual([{ id: 1, path: PLAN, title: 'A spec', moved: SPEC }]);
		expect(openTab(c, SPEC)).toEqual(c);
	});

	// Its address is still the one the frame was given, so only a new one brings the frame there.
	test('the file a tab moved away from opens in a tab of its own, at an address of its own', () => {
		const c = openTab(tabSays(opened(PLAN), SPEC, 'A spec'), PLAN);
		expect(c.tabs.list).toEqual([
			{ id: 1, path: PLAN, title: 'A spec', moved: SPEC },
			{ id: 2, path: PLAN, title: null, moved: null, visit: 1 }
		]);
		expect(c.tabs.shown).toBe(2);
	});

	test('a tab never takes the id of another, also after a close', () => {
		const c = openTab(closeTab(opened(PLAN, SPEC), 1), NOTES);
		expect(c.tabs.list.map((t) => t.id)).toEqual([2, 3]);
	});

	test('a lens on screen stays the one to go back to', () => {
		const c = openTab(showLens(start(), 'panorama'), PLAN);
		expect(c).toMatchObject({ view: 'document', lens: 'panorama' });
	});
});

describe('choosing a tab or a lens', () => {
	test('a click on a tab shows it', () => {
		const c = showTab(opened(PLAN, SPEC), 1);
		expect(c.view).toBe('document');
		expect(shown(c)).toBe(PLAN);
	});

	test('a lens shows the lens, and the tabs stay with none on screen', () => {
		const c = showLens(opened(PLAN, SPEC), 'panorama');
		expect(c.view).toBe('panorama');
		expect(paths(c)).toEqual([PLAN, SPEC]);
		expect(onScreen(c)).toBeNull();
	});

	test('the Pendências is what the session shows from then on; the Panorama lies over its tab', () => {
		expect(showLens(opened(PLAN), 'reading').tabs.shown).toBeNull();
		expect(showLens(opened(PLAN), 'panorama').tabs.shown).toBe(1);
	});

	test('a tab shown again goes where its frame was left', () => {
		const c = showTab(showLens(tabSays(opened(PLAN), SPEC, 'A spec'), 'reading'), 1);
		expect(c.tabs.list).toEqual([{ id: 1, path: SPEC, title: 'A spec', moved: null }]);
	});

	test('the tab on screen clicked again changes nothing, so its frame does not load again', () => {
		const c = tabSays(opened(PLAN), SPEC, 'A spec');
		expect(showTab(c, 1)).toEqual(c);
	});

	// Two tabs at one address would share the frame's: going from one to the other would not load it.
	test('a tab shown again takes an address no other tab has', () => {
		const moved = tabSays(showTab(opened(PLAN, SPEC), 1), SPEC, 'A spec');
		const c = showTab(showTab(moved, 2), 1);
		expect(c.tabs.list[0]).toEqual({ id: 1, path: SPEC, title: 'A spec', moved: null, visit: 1 });
		expect(c.tabs.list[1]).toEqual({ id: 2, path: SPEC, title: null, moved: null });
	});

	test('a tab that is not there changes nothing', () => {
		const c = opened(PLAN);
		expect(showTab(c, 9)).toEqual(c);
	});
});

describe('closing a tab', () => {
	test('closing the tab on screen shows its right neighbour', () => {
		const c = closeTab(showTab(opened(PLAN, SPEC, NOTES), 2), 2);
		expect(paths(c)).toEqual([PLAN, NOTES]);
		expect(shown(c)).toBe(NOTES);
	});

	test('with none to its right, its left one', () => {
		const c = closeTab(opened(PLAN, SPEC, NOTES), 3);
		expect(shown(c)).toBe(SPEC);
	});

	test('the last one gives the column back to the lens he was on before', () => {
		const c = closeTab(openTab(showLens(start(), 'panorama'), PLAN), 1);
		expect(c).toEqual({ view: 'panorama', lens: 'panorama', tabs: NO_TABS });
	});

	test('the Pendências by default', () => {
		expect(closeTab(opened(PLAN), 1)).toEqual(start());
	});

	test('a tab off screen closes, and the one on screen stays', () => {
		const c = closeTab(opened(PLAN, SPEC), 1);
		expect(paths(c)).toEqual([SPEC]);
		expect(shown(c)).toBe(SPEC);
	});

	test('closing the tab a lens lies over leaves the lens, and the session then shows its Pendências', () => {
		const c = closeTab(showLens(opened(PLAN, SPEC), 'panorama'), 2);
		expect(c.view).toBe('panorama');
		expect(paths(c)).toEqual([PLAN]);
		expect(c.tabs.shown).toBeNull();
	});

	test('the neighbour a close shows goes where its frame was left', () => {
		const c = closeTab(showTab(tabSays(opened(PLAN, SPEC), NOTES, 'Notas'), 1), 1);
		expect(c.tabs.list).toEqual([{ id: 2, path: NOTES, title: 'Notas', moved: null }]);
		expect(shown(c)).toBe(NOTES);
	});

	test('a tab that is not there changes nothing', () => {
		const c = opened(PLAN);
		expect(closeTab(c, 9)).toEqual(c);
	});
});

describe('a session chosen', () => {
	test('it comes back to its Pendências, or to the tab it showed', () => {
		expect(comeBack(NO_TABS)).toEqual(start());
		const c = comeBack(opened(PLAN, SPEC).tabs);
		expect(c.view).toBe('document');
		expect(shown(c)).toBe(SPEC);
	});

	test('the Panorama never comes back with it: the lens to go back to is the Pendências', () => {
		const c = comeBack(openTab(showLens(start(), 'panorama'), PLAN).tabs);
		expect(c.lens).toBe('reading');
		expect(closeTab(c, 1).view).toBe('reading');
	});

	test('the Terminal comes back with the session, with or without tabs; the Panorama does not', () => {
		const c = comeBack(showLens(start(), 'terminal').tabs);
		expect(c).toMatchObject({ view: 'terminal', lens: 'terminal' });
		expect(comeBack(showLens(start(), 'panorama').tabs)).toEqual(start());
		expect(comeBack(showLens(showLens(start(), 'terminal'), 'reading').tabs)).toEqual(start());
	});

	test('a tab opened after the Terminal is what the session comes back to', () => {
		const c = openTab(showLens(start(), 'terminal'), PLAN);
		expect(c).toMatchObject({ view: 'document', lens: 'terminal' });
		expect(comeBack(c.tabs).view).toBe('document');
		expect(closeTab(c, 1).view).toBe('terminal');
	});

	test('closing the shown tab with the Terminal on screen keeps the Terminal', () => {
		const c = closeTab(showLens(openTab(start(), PLAN), 'terminal'), 1);
		expect(c.view).toBe('terminal');
		expect(c.tabs.back).toBe('terminal');
	});

	test('the tab it shows comes back where its frame was left', () => {
		const c = comeBack(tabSays(opened(PLAN), SPEC, 'A spec').tabs);
		expect(c.tabs.list).toEqual([{ id: 1, path: SPEC, title: 'A spec', moved: null }]);
	});
});

describe('what the page in the frame says', () => {
	test('the title of the tab on screen', () => {
		expect(tabSays(opened(PLAN), PLAN, 'O plano').tabs.list).toEqual([{ id: 1, path: PLAN, title: 'O plano', moved: null }]);
	});

	test('a link followed inside it moves the tab, and its address stays', () => {
		expect(tabSays(opened(PLAN), SPEC, 'A spec').tabs.list).toEqual([{ id: 1, path: PLAN, title: 'A spec', moved: SPEC }]);
	});

	test('with a lens on screen it changes nothing', () => {
		const c = showLens(opened(PLAN), 'panorama');
		expect(tabSays(c, SPEC, 'A spec')).toEqual(c);
	});
});

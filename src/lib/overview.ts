// The cards of Ver todas: every session of the profile at once, each saying where it stands. What a
// session said last comes from its Janus record, the file that already says its state.

import { keyOf, plateLine, stateOf } from './rail';
import type { SessionView } from './types';

export interface Card {
	key: string;
	name: string;
	/** The tone of its dot. */
	tone: string;
	line: string;
	/** Its Cmd+1…9 on the rail; past the ninth, none. */
	shortcut: string | null;
	/** How much of the grid it takes: the central the most, then who waits. */
	span: 'central' | 'wide' | 'single';
}

/** How many sessions the central's card lists. */
const CENTRAL_LINES = 6;

/** What a card says: why it waits, what it said last, or its state. A card stays in this window. */
export function cardLine(s: SessionView, said: string | undefined): string {
	const state = stateOf(s);
	if (state.tone === 'waiting') return state.text;
	return said ? said : state.text;
}

/** The cards of a profile's rows, in their order, with the filter of the search field. */
export function overviewCards(rows: SessionView[], lines: Record<string, string>, filter: string): Card[] {
	const wanted = filter.trim().toLowerCase();
	return rows
		.map((s): Card => {
			const said = s.claude_session_id ? lines[s.claude_session_id] : undefined;
			const tone = stateOf(s).tone;
			return {
				key: s.key,
				name: s.name,
				tone,
				line: (s.central && !said ? plateLine(rows, s) : null) ?? cardLine(s, said),
				shortcut: keyOf(rows, s.key),
				span: s.central ? 'central' : tone === 'waiting' ? 'wide' : 'single'
			};
		})
		.filter((c) => !wanted || c.name.toLowerCase().includes(wanted) || c.line.toLowerCase().includes(wanted));
}

/** The sessions the central's card lists: who waits first, then the order of the rail. */
export function centralLines(cards: Card[]): Card[] {
	const others = cards.filter((c) => c.span !== 'central');
	return [...others.filter((c) => c.tone === 'waiting'), ...others.filter((c) => c.tone !== 'waiting')].slice(
		0,
		CENTRAL_LINES
	);
}

/** The card the sheet flies to: its own, or the first; with no card there is no flight. */
export function flightTarget(cards: Card[], key: string | null): string | null {
	return cards.find((c) => c.key === key)?.key ?? cards[0]?.key ?? null;
}

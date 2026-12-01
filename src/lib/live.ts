// Which sessions keep a live xterm (18/11: the window's WebKit reached 1.7 GB 22 minutes after a
// relaunch with ~40 sessions in the rail, one live xterm each). Only the chosen session and the
// last ones chosen before it keep one, with its renderer, its history and its pieces; choosing
// another mounts its xterm, and its attach replays the screen and the history argosd keeps. Every
// other open session keeps only a screen: an xterm never opened, with no history, which reads its
// output for the cards of Ver todas and the paste of an answer to one of its decisions.

import { touch } from './gpu';

/** How many sessions chosen before the one on screen keep their live xterm. */
export const LIVE_RECENT = 3;

/**
 * The sessions whose xterm is live: the chosen one, then the last chosen, up to `recent` of them,
 * only among `can` (the open sessions and the chosen one).
 */
export function liveKeys(order: string[], chosen: string | null, can: string[], recent = LIVE_RECENT): string[] {
	const living = new Set(can);
	const first = chosen ? touch(order, chosen) : order;
	return first.filter((k) => living.has(k)).slice(0, recent + (chosen && living.has(chosen) ? 1 : 0));
}

/** The order of choice without the sessions that closed or left the rail: one that opens again starts over. */
export const kept = (order: string[], can: string[]): string[] => order.filter((k) => can.includes(k));

/**
 * The bytes xterm sends for a paste: its new lines as Enters, between the bracketed paste marks
 * when the program asked for them. For a terminal never opened, whose own paste needs its page.
 */
export const pasted = (text: string, bracketed: boolean): string => {
	const keys = text.replace(/\r?\n/g, '\r');
	return bracketed ? `\x1b[200~${keys}\x1b[201~` : keys;
};

// The native Panorama lens. The shell reads the duck-os and
// `argos_core::panorama` builds the cards; the window only draws them. These are the shapes it
// draws and the sentences that are the window's own.

import type { StateLine } from './companyMap';
import type { CompanyView } from './companyRail';
import { readsAs } from './shell';
import type { SessionView } from './types';

/** One of his open asks. */
export interface PanoramaAsk {
	id: string;
	/** The line the list shows. */
	short: string;
	/** Its words in full, for the detail. */
	title: string;
	decision: boolean;
	recommendation: string | null;
	command: string | null;
	/** How many open asks this line stands for. */
	times: number;
	/** The session that asked it, for the detail. */
	from: string;
	/** "há 3 h". */
	asked: string;
}

/** A front stopped on him. */
export interface PanoramaFront {
	/** The front of its line, in words. */
	front: string;
	/** How long it waits, the number apart from its unit: "40" and "min". */
	waited: string;
	unit: string;
	/** The session's name, for the detail only. */
	session: string;
	/** Its line's next step, when no ask of his is open on it. */
	next: string | null;
	asks: PanoramaAsk[];
}

/** A session that moves without him: going on, or waiting on another session or on the outside. */
export interface PanoramaGoing {
	name: string;
	/** What the line shows: its front, else the project of its folder; never the session's name. */
	title: string;
	front: string | null;
	next: string | null;
	/** "espera <whom>", when it waits. */
	wait: string | null;
	/** "há 7 min". */
	age: string;
}

export interface Panorama {
	read_at: string;
	title: string;
	/** What was not read, and why, one sentence each. */
	unread: string[];
	fronts: PanoramaFront[];
	moving: PanoramaGoing[];
	/** The asks no session waits on now, the oldest first. */
	others: PanoramaAsk[];
	/** Every open ask the read brought, before any is hidden or merged; null with no read. */
	open_ids?: string[] | null;
}

/** The built lens, or the shell's sentence for why there is none. */
export type PanoramaOutcome = { panorama: Panorama | null; down: string | null };

/** How often the lens asks again while on screen. */
export const PANORAMA_EVERY = 60_000;

/** A shell of before the native lens (the window not reopened since `make install`). */
export const NO_PANORAMA_SHELL = 'O Panorama chega quando a janela do Argos for reaberta.';

export const FRONTS_TITLE = 'Paradas em você, da que espera há mais tempo';
export const MOVING_TITLE = 'Andando sem você';

/** The line that opens the asks no session waits on. */
export function othersLine(n: number): string {
	return n === 1 ? 'E um pedido que nenhuma sessão espera agora' : `E ${n} pedidos que nenhuma sessão espera agora, do mais antigo`;
}

/** The word beside an ask: what he does with it. */
export const askVerb = (a: PanoramaAsk) => (a.decision ? 'decidir' : 'fazer');

/** "2 vezes" beside an ask that came more than once; nothing for once. */
export const askTimes = (a: PanoramaAsk) => (a.times > 1 ? `${a.times} vezes` : null);

/**
 * Whether an ask's command goes as part of its text, with no box: a step in an app, what the
 * terminal reads as text. A web address keeps the box and its "copiar", as in the terminal
 * (review of #135).
 */
export function isStep(command: string): boolean {
	return readsAs(command) === 'text' && !/^https?:\/\/\S+$/.test(command.trim());
}

/** The rail as the shell's rule takes it (`argos_core::panorama::Rail`). */
export interface PanoramaRail {
	rows: {
		name: string;
		conversation: string | null;
		front: string | null;
		/** Its folder: the project, in words, of a row with no front. */
		folder: string | null;
		word: string | null;
		next: string | null;
		wait: string | null;
		line_at: number | null;
		/** The conversation of the turn that carried its line: a done line answers only its asks. */
		line_conversation: string | null;
		open: boolean;
		stuck: boolean;
	}[];
	/** The company message of the profile came: without it the lens never says that nothing is stopped. */
	lines_known: boolean;
	/** Why the company message did not come (an `empresa.json` that does not read, the argosd silent). */
	lines_refused: string | null;
}

export const EMPTY_RAIL: PanoramaRail = { rows: [], lines_known: false, lines_refused: null };

/** What the window read of the profile's company message: it came, or why it did not. */
export interface LinesRead {
	known: boolean;
	refused: string | null;
}

export const LINES_UNREAD: LinesRead = { known: false, refused: null };

/**
 * The rail for the Panorama's rule: each row with its conversation now (an ask goes to the card of
 * the conversation that asked it, never by the row's name) and its last Estado line, and whether
 * the company calls it stuck. `read` says whether the company message came, or why not, so the
 * lens never says a nothing it did not read (review of #137).
 */
export function railOf(map: CompanyView | null, rows: SessionView[], lines: Record<string, StateLine> = {}, read: LinesRead = LINES_UNREAD): PanoramaRail {
	const stuck = new Set(map?.stuck ?? []);
	return {
		rows: rows.map((r) => ({
			name: r.name,
			conversation: r.claude_session_id ?? null,
			front: lines[r.key]?.front ?? null,
			folder: r.cwd || null,
			word: lines[r.key]?.word ?? null,
			next: lines[r.key]?.next ?? null,
			wait: lines[r.key]?.wait ?? null,
			line_at: lines[r.key]?.at ?? null,
			line_conversation: lines[r.key]?.conversation ?? null,
			open: r.open,
			stuck: stuck.has(r.key)
		})),
		lines_known: read.known,
		lines_refused: read.refused
	};
}

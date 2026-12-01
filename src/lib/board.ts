// The board of the fronts, as the Panorama draws it (the Panorama do todo). argosd builds the view
// (`argos_core::board::view`): the sectors in the company's order, the fronts with something of his
// first, each named session as it is now and each of his requests open or gone. This keeps the few
// words the page picks, and which open requests the window may vouch for.

import type { Panorama } from '$lib/panorama';

export interface BoardLine {
	word: string;
	front: string | null;
	next: string | null;
	wait: string | null;
	/** "há 7 min". */
	age: string;
}

export interface BoardSession {
	name: string;
	/** `open`, `closed` or `gone` (not on the rail). */
	place: string;
	line: BoardLine | null;
}

export interface BoardHis {
	text: string;
	id: string | null;
	/** Still among the open requests the window read; null when it read none, or with no id. */
	open: boolean | null;
}

export interface BoardNumber {
	value: string;
	label: string;
	source: string;
	/** `dd/mm hh:mm`, when its source was read. */
	read: string;
}

export interface BoardFront {
	id: string;
	title: string;
	/** Where it is, in one sentence. */
	at: string;
	moved: string[];
	next: string;
	his: BoardHis[];
	sessions: BoardSession[];
	numbers: BoardNumber[];
}

export interface BoardSector {
	id: string;
	label: string;
	/** Who wrote it, by name, and how long ago. */
	by: string;
	age: string;
	fronts: BoardFront[];
}

export interface BoardView {
	sectors: BoardSector[];
}

/**
 * The open requests the window read, for argosd to mark his items open or gone: every open ask the
 * read brought, before the Panorama hid one (a done line answers it) or merged two into a line.
 * None, so nothing is said gone, with no read, a read that failed, a shell before the open ids, or
 * a profile whose Pendências are not the duck-os's (the Argos's ids are never in that read, or
 * argosd did not say where they come from).
 */
export function openIds(p: Panorama | null, pending: string | null | undefined): string[] | null {
	if (pending !== 'duck-os' || !p || p.unread.length || !p.open_ids) return null;
	return [...p.open_ids];
}

function waits(line: BoardLine): string {
	return line.wait === 'ele' ? 'espera você' : `espera ${line.wait}`;
}

/** Where a session the front names is now, in words. */
export function sessionWord(s: BoardSession): string {
	if (s.place === 'gone') return 'saiu do trilho';
	if (s.place === 'closed') return 'fechada';
	if (!s.line) return 'aberta, sem linha de Estado';
	const word = s.line.wait ? waits(s.line) : s.line.word;
	return `${word}, ${s.line.age}`;
}

export interface FrontState {
	word: string;
	/** The color: `waits` (gold, his), `going` (water green) or `stops` (soft). */
	tone: 'waits' | 'going' | 'stops';
	/** The session the word is of, when one. */
	who: string | null;
}

/** The state a block shows at its right: a session that waits on him, else one going, else the rest. */
export function frontState(f: BoardFront): FrontState {
	const open = f.sessions.filter((s) => s.place === 'open');
	const him = open.find((s) => s.line?.wait === 'ele');
	if (him) return { word: 'espera você', tone: 'waits', who: him.name };
	const going = open.find((s) => s.line?.word === 'andando');
	if (going) return { word: 'andando', tone: 'going', who: going.name };
	const other = open.find((s) => s.line);
	if (other?.line) return { word: other.line.wait ? waits(other.line) : other.line.word, tone: 'stops', who: other.name };
	if (open[0]) return { word: 'aberta', tone: 'stops', who: open[0].name };
	return { word: f.sessions.length ? 'sem sessão aberta' : 'sem sessão', tone: 'stops', who: null };
}

/** The mark of one of his items: gone from the open list, only when the window read it. */
export function hisMark(h: BoardHis): string | null {
	return h.id && h.open === false ? 'saiu da lista' : null;
}

/** Where a number came from and when it was read there. */
export function numberSource(n: BoardNumber): string {
	return `${n.source}, lido em ${n.read}`;
}

/** A `board` message from argosd, or none when it does not read. */
export function readBoard(e: unknown): { profile: string; view: BoardView } | null {
	if (!e || typeof e !== 'object') return null;
	const { profile, board } = e as { profile?: unknown; board?: unknown };
	if (typeof profile !== 'string' || !board || typeof board !== 'object') return null;
	const sectors = (board as { sectors?: unknown }).sectors;
	if (!Array.isArray(sectors)) return null;
	return { profile, view: board as BoardView };
}

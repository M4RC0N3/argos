// The Volta lens (livro de pedidos): the answers he has not seen yet and his questions still
// without one, for the profile the rail shows. argosd builds it (`argos_core::asks::volta`) from
// the book of his asks it keeps, and sends it only to the window (`asks`); this holds the words
// and the small rules of the drawing. The session's name, ids and hashes never show here.

import { profileOf } from './rail';
import type { SessionView } from './types';

/** One item: his question in one line with the hour he asked, and the answer's lead or how long it waits. */
export interface VoltaItem {
	id: string;
	/** The row's key, only for the click. */
	key: string;
	hour: string;
	question: string;
	label: string | null;
	lead: string | null;
	waiting: string | null;
}

/** What argosd sends: the unseen answers then the questions without one, all of them; the seen ones apart. */
export interface Volta {
	title_count: number;
	items: VoltaItem[];
	seen: VoltaItem[];
}

export const voltaTitle = (n: number) => `RESPOSTAS PARA VOCÊ (${n})`;
export const EMPTY_VOLTA = 'Nada esperando você.';
export const OLD_DAEMON_VOLTA = 'O livro chega quando o processo de fundo for reiniciado.';
export const moreLine = (n: number) => `mais ${n}`;
export const seenLine = (n: number) => `Já vistas (${n})`;

/** How many items show before `mais N`. */
export const VOLTA_SHOWN = 5;
/** How often the lens asks again while on screen. */
export const VOLTA_EVERY = 60_000;
/** The least time between two asks that his typing in a row of the profile brings. */
export const VOLTA_SETTLE = 5_000;

/** The colour of a lead block's label: gold for a decision, verde-água for a task, terracota for a warning. */
export function labelTone(label: string): 'gold' | 'work' | 'call' | 'soft' {
	if (label === 'Decisão sua') return 'gold';
	if (label === 'Para você') return 'work';
	if (label === 'Atenção') return 'call';
	return 'soft';
}

/**
 * When he last typed in each row of `profile`, as one mark: it changes when he types in one of
 * them, and the answers he saw there stop being new.
 */
export const inputMark = (sessions: SessionView[], profile: string | null): string =>
	sessions
		.filter((s) => profileOf(s) === profile)
		.map((s) => `${s.key}:${s.last_input_at ?? ''}`)
		.join('|');

const isText = (v: unknown): v is string => typeof v === 'string';
const orNull = (v: unknown): string | null => (isText(v) ? v : null);

function readItem(v: unknown): VoltaItem | null {
	if (!v || typeof v !== 'object') return null;
	const o = v as Record<string, unknown>;
	if (!isText(o.id) || !isText(o.key) || !isText(o.hour) || !isText(o.question)) return null;
	return { id: o.id, key: o.key, hour: o.hour, question: o.question, label: orNull(o.label), lead: orNull(o.lead), waiting: orNull(o.waiting) };
}

const readItems = (v: unknown): VoltaItem[] =>
	Array.isArray(v) ? v.map(readItem).filter((i): i is VoltaItem => i !== null) : [];

/** The Volta of an `asks` message, checked field by field; null when it is not one. */
export function readVolta(v: unknown): Volta | null {
	if (!v || typeof v !== 'object') return null;
	const o = v as Record<string, unknown>;
	if (typeof o.title_count !== 'number') return null;
	return { title_count: o.title_count, items: readItems(o.items), seen: readItems(o.seen) };
}

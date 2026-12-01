// The company map (slice 3.5, part D): the posts of a profile's company, who holds each, the tasks
// under it, and what each session says. Who waits on him, who is stuck and who is done are the
// background process's to say (`argos_core::company`, the three lists of the view): nothing here
// decides that again. Here is only what the map draws and the words of each seal.

import type { CompanyView, PostView } from './companyRail';
import type { SessionView } from './types';

/** A session's last state line, as the background process keeps it (`company::Line`). */
export interface StateLine {
	/** andando, esperando, feito or livre. */
	word: string;
	front: string | null;
	next: string | null;
	/** What `espera:` says: `ele`, `central`, a session, `fora: …`. */
	wait: string | null;
	/** When the answer that carried it arrived, in Unix seconds. */
	at: number;
	/** The conversation of the turn that carried it; null from an argosd from before. */
	conversation: string | null;
}

/** How a session is painted: gold waits on him, terracotta is stuck, teal moves. */
export type Tone = 'you' | 'stuck' | 'moving' | 'quiet' | 'plain';

export interface Cell {
	key: string;
	name: string;
	tone: Tone;
	seal: string;
	front: string;
	next: string | null;
	/** How old its state line is; none without a line. */
	age: string | null;
	/** His requests open in it, as a number on the row; none with none. A number, never a color (his answer of 23/11). */
	asks: string | null;
	open: boolean;
	/** The session on screen under the map, the one Esc comes back to. */
	chosen: boolean;
}

export interface MapPost {
	name: string;
	label: string;
	holder: Cell | null;
	tasks: Cell[];
}

export interface Count {
	text: string;
	tone: 'gold' | 'terra' | null;
}

export interface MapSector {
	id: string;
	label: string;
	/** The sector's own seat, apart from its posts; a sector of an older structure may have none. */
	chief: MapPost | null;
	posts: MapPost[];
	counts: Count[];
}

export interface CompanyMapView {
	tally: { posts: number; held: number; toHire: number; tasks: number; waiting: number; stuck: number };
	sectors: MapSector[];
	services: MapPost[];
	serviceCounts: Count[];
	/** The central as the bench's post, and what he opened outside the company under it. */
	bench: { post: MapPost; counts: Count[] };
}

/** The role of the post that heads a sector. */
const CHIEF = 'chefe';
/** After this long a parked session's line is no news (`company::STALE_SECS`); here only for the seal's words. */
const STALE_SECS = 2 * 60 * 60;

const text = (v: unknown): string | null => (typeof v === 'string' && v.trim() ? v : null);

/** The lines of a `company` message, each checked: what has no word or no time is no line. */
export function readLines(raw: unknown): Record<string, StateLine> {
	const lines: Record<string, StateLine> = {};
	if (!raw || typeof raw !== 'object') return lines;
	for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
		if (!value || typeof value !== 'object') continue;
		const v = value as Record<string, unknown>;
		const word = text(v.word);
		if (!word || typeof v.at !== 'number' || !Number.isFinite(v.at)) continue;
		lines[key] = { word, front: text(v.front), next: text(v.next), wait: text(v.wait), at: v.at, conversation: text(v.conversation) };
	}
	return lines;
}

/** How long ago, in the largest whole unit; none under a minute. */
function span(at: number, now: number): string | null {
	const secs = Math.max(0, now - at);
	if (secs < 60) return null;
	if (secs < 3600) return `${Math.floor(secs / 60)} min`;
	if (secs < 48 * 3600) return `${Math.floor(secs / 3600)} h`;
	return `${Math.floor(secs / 86400)} dias`;
}

/** The age of a state line, as the map says it. Both in Unix seconds. */
export function age(at: number, now: number): string {
	const long = span(at, now);
	return long ? `há ${long}` : 'agora';
}

/** Why a session the view calls stuck is stuck, in the words of its seal. */
function stuckSeal(line: StateLine | undefined, now: number): string {
	if (!line) return 'sem linha de Estado';
	if (line.word === 'esperando' && !line.wait) return 'espera sem dizer por quem';
	if (now - line.at > STALE_SECS) return `sem notícia há ${span(line.at, now)}`;
	return 'mesma frente de outra sessão';
}

function plural(n: number, one: string, many: string, none: string): string {
	return n === 0 ? none : n === 1 ? `1 ${one}` : `${n} ${many}`;
}

/** The map of a profile's company: `now` in Unix seconds, `chosen` the session on screen. */
export function companyMap(
	company: CompanyView,
	rows: SessionView[],
	lines: Record<string, StateLine>,
	now: number,
	chosen: string | null
): CompanyMapView {
	const byKey = new Map(rows.map((r) => [r.key, r]));
	const waiting = new Set(company.waiting);
	const stuck = new Set(company.stuck);
	const done = new Set(company.done);

	function cell(key: string): Cell | null {
		const row = byKey.get(key);
		if (!row) return null;
		const line = lines[key];
		const base = {
			key,
			name: row.name,
			front: line?.front ?? '—',
			next: line?.next ?? null,
			age: line ? age(line.at, now) : null,
			asks: row.pending ? plural(row.pending, 'pedido', 'pedidos', '') : null,
			open: row.open,
			chosen: key === chosen
		};
		if (!row.open) return { ...base, tone: 'quiet', seal: 'fechada' };
		// A finished task waits to be closed, and is never stuck.
		if (done.has(key)) return { ...base, tone: 'quiet', seal: 'feito, pode fechar' };
		// What waits on him is his to move, whatever else is true of it.
		if (waiting.has(key)) return { ...base, tone: 'you', seal: 'esperando você' };
		// The central writes no state line: it coordinates, and is never stuck for that.
		if (row.central) return { ...base, tone: 'plain', seal: 'coordena', front: line?.front ?? 'a central' };
		if (stuck.has(key)) return { ...base, tone: 'stuck', seal: stuckSeal(line, now) };
		if (!line) return { ...base, tone: 'plain', seal: 'sem linha de Estado' };
		if (line.word === 'andando') return { ...base, tone: 'moving', seal: 'andando' };
		if (line.word === 'livre') return { ...base, tone: 'quiet', seal: 'livre' };
		if (line.word === 'esperando' && line.wait) {
			return { ...base, tone: 'plain', seal: `esperando ${line.wait.split(':')[0].trim()}` };
		}
		return { ...base, tone: 'plain', seal: line.word };
	}

	const cells = (keys: string[]) => keys.flatMap((k) => cell(k) ?? []);
	const post = (p: PostView): MapPost => ({
		name: p.name,
		label: p.label,
		holder: p.holder ? cell(p.holder) : null,
		tasks: cells(p.tasks)
	});
	const members = (posts: MapPost[]) => posts.flatMap((p) => [...(p.holder ? [p.holder] : []), ...p.tasks]);
	const tones = (posts: MapPost[]): Count[] => {
		const all = members(posts);
		const you = all.filter((c) => c.tone === 'you').length;
		const held = all.filter((c) => c.tone === 'stuck').length;
		return [
			...(you ? [{ text: `${you} esperando você`, tone: 'gold' as const }] : []),
			...(held ? [{ text: plural(held, 'travada', 'travadas', ''), tone: 'terra' as const }] : [])
		];
	};
	const seats = (posts: MapPost[]) =>
		`${plural(posts.length, 'posto', 'postos', 'nenhum posto')} · ${plural(posts.filter((p) => p.holder).length, 'ocupado', 'ocupados', 'nenhum ocupado')}`;
	const taskCount = (posts: MapPost[]) => posts.reduce((n, p) => n + p.tasks.length, 0);

	const sectors = company.sectors.map((s): MapSector => {
		const all = s.posts.map(post);
		const at = s.posts.findIndex((p) => p.role === CHIEF);
		const chief = at < 0 ? null : all[at];
		const posts = all.filter((_, i) => i !== at);
		return {
			id: s.id,
			label: s.label,
			chief,
			posts,
			counts: [
				{ text: seats(posts), tone: null },
				{ text: plural(taskCount(all), 'tarefa', 'tarefas', 'nenhuma tarefa'), tone: null },
				...tones(all)
			]
		};
	});
	const services = company.services.map(post);

	const central = rows.find((r) => r.central);
	const placed = new Set(
		[...sectors.flatMap((s) => [...(s.chief ? [s.chief] : []), ...s.posts]), ...services].flatMap((p) =>
			members([p]).map((c) => c.key)
		)
	);
	const bench: MapPost = {
		name: 'central',
		label: 'central',
		holder: central ? cell(central.key) : null,
		tasks: cells(company.bench.filter((k) => k !== central?.key && !placed.has(k)))
	};

	const structure = [...sectors.flatMap((s) => [...(s.chief ? [s.chief] : []), ...s.posts]), ...services];
	const drawn = [...members(structure), ...members([bench])];
	return {
		tally: {
			posts: structure.length,
			held: structure.filter((p) => p.holder).length,
			toHire: structure.filter((p) => !p.holder).length,
			tasks: taskCount(structure),
			waiting: drawn.filter((c) => c.tone === 'you').length,
			stuck: drawn.filter((c) => c.tone === 'stuck').length
		},
		sectors,
		services,
		serviceCounts: [{ text: seats(services), tone: null }, ...tones(services)],
		bench: {
			post: bench,
			counts: [{ text: plural(bench.tasks.length, 'sessão', 'sessões', 'nenhuma sessão'), tone: null }, ...tones([bench])]
		}
	};
}

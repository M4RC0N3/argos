// The old pages on scroll-up, like a chat (his words, 26/11: "todo chat que se respeita no mundo,
// whatsapp, etc, só carrega mensagens antigas quando voce rola para cima, e faz paginacao"). The
// terminal keeps 200 lines; at their top a wheel up opens a band over the terminal that asks
// argosd for one page of the conversation at a time (`pages`, the window's alone) and draws it as
// prose, never into the xterm. Up to `LIVE_PAGES` stay in the window: one more lets the page
// farthest from it go, which comes back by its cursor when he scrolls to it, and the band closing
// lets every one go. This holds the rules and the words; `OldPages.svelte` draws.

/** One entry of a page: his message or an answer, as argosd keeps it. */
export interface PageEntry {
	n: number;
	at: number;
	who: 'him' | 'answer';
	text: string;
	/** argosd kept the text's start only (the book's 8,000 characters of his message, 32 KiB of an answer). */
	cut?: boolean;
}

/**
 * What argosd sends for `pages`: oldest first; `older` is the cursor of the page before, null at
 * the start. `before` echoes the cursor the page answers (null, the newest); an argosd from before
 * the echo sends none.
 */
export interface Page {
	key: string;
	conversation: string | null;
	before?: number | null;
	entries: PageEntry[];
	older: number | null;
}

/** One page in the band, oldest first: the cursor it was asked with (null, the newest), and its entries while in the window. */
export interface Slot {
	before: number | null;
	entries: PageEntry[] | null;
}

/** The band of a row: its pages and the cursor of the next older one (undefined, never asked; null, the start). */
export interface Band {
	key: string;
	conversation: string | null;
	slots: Slot[];
	older: number | null | undefined;
	loading: boolean;
}

/** How many pages stay in the window's memory at once. */
export const LIVE_PAGES = 3;

export const LOADING = 'Carregando mensagens antigas…';
export const START = 'O começo da conversa.';
export const NONE = 'Esta conversa ainda não tem mensagens antigas guardadas.';
export const EDGE = 'o topo das 200 linhas do terminal';
export const BACK = 'Voltar ao terminal';
export const OLD_DAEMON = 'As mensagens antigas chegam quando o processo de fundo for reiniciado.';
export const goneLine = (n: number) => `A página ${n} saiu da memória da janela. Ela volta quando você rolar até aqui.`;
export const pageTitle = (n: number) => `Mensagens antigas, página ${n}`;
export const WHO: Record<PageEntry['who'], string> = { him: 'você', answer: 'a sessão' };

export const NOT_ARRIVED = 'As mensagens antigas não chegaram. Role de novo para pedir outra vez.';
/** How long a page may take after argosd said yes before the band says it did not come. */
export const PAGE_WAIT_MS = 5_000;
/** Under an entry argosd kept only the start of. */
export const CUT = 'O resto desta mensagem não foi guardado.';

/** A key that is a modifier alone (Shift, Cmd…): pressing it is no key of his for the band. */
export const isModifier = (e: { key: string }) => ['Shift', 'Control', 'Alt', 'Meta', 'CapsLock', 'Fn', 'OS'].includes(e.key);

/**
 * A key pressed with the keys nowhere (a click in the band took them from the terminal) closes the
 * band, the key itself going nowhere; a modifier alone and a shortcut with Cmd or Ctrl (the copy of
 * what he selected in it) do not.
 */
export const closesFromBand = (e: { key: string; metaKey: boolean; ctrlKey: boolean }) => !isModifier(e) && !e.metaKey && !e.ctrlKey;

/**
 * Whether a page answers the ask of cursor `asked`: one that echoes another cursor is a late page
 * of an earlier ask and never lands as the next; one with no echo, from an argosd before it, does.
 */
export const answers = (page: Page, asked: number | null) => page.before === undefined || page.before === asked;

/** A wheel up at the top of the terminal's lines opens the band. */
export const wantsBand = (viewportY: number, deltaY: number) => viewportY === 0 && deltaY < 0;

export const emptyBand = (key: string): Band => ({ key, conversation: null, slots: [], older: undefined, loading: false });

export const asking = (band: Band): Band => ({ ...band, loading: true });

export const liveCount = (band: Band) => band.slots.filter((s) => s.entries !== null).length;

/** The number a page shows, counted from the newest, 1. */
export const pageNumber = (band: Band, index: number) => band.slots.length - index;

/** The cursor of the next older page to ask for, or null: one is on its way, or the start was reached. */
export function nextAsk(band: Band): { before: number | null } | null {
	if (band.loading || band.older === null) return null;
	if (band.older === undefined) return band.slots.length ? null : { before: null };
	return { before: band.older };
}

/**
 * The band with the page argosd sent for `asked`: a page that left comes back in its place, a new
 * one goes on top; then, past `LIVE_PAGES`, the page farthest from it lets its entries go. A page
 * of another row changes nothing; one of another conversation of the row starts the band over.
 */
export function withPage(band: Band, asked: number | null, page: Page): Band {
	if (page.key !== band.key) return band;
	let next: Band = band;
	if (band.conversation !== null && page.conversation !== band.conversation) next = emptyBand(band.key);
	next = { ...next, conversation: page.conversation, loading: false };
	// Nothing before the cursor (or nothing kept yet): the start of the conversation.
	if (!page.entries.length) return { ...next, older: null };
	const slots = next.slots.slice();
	let at = slots.findIndex((s) => s.before === asked && s.entries === null);
	if (at >= 0) {
		slots[at] = { before: asked, entries: page.entries };
	} else {
		slots.unshift({ before: asked, entries: page.entries });
		at = 0;
		next = { ...next, older: page.older };
	}
	while (slots.filter((s) => s.entries !== null).length > LIVE_PAGES) {
		const live = slots.map((s, i) => (s.entries !== null && i !== at ? i : -1)).filter((i) => i >= 0);
		const far = live.reduce((a, b) => (Math.abs(b - at) > Math.abs(a - at) ? b : a));
		slots[far] = { before: slots[far].before, entries: null };
	}
	return { ...next, slots };
}

/** The local day and time of an entry, `dd/mm hh:mm`. */
export function when(at: number): string {
	const d = new Date(at * 1000);
	const two = (n: number) => String(n).padStart(2, '0');
	return `${two(d.getDate())}/${two(d.getMonth() + 1)} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

export interface Run {
	text: string;
	code?: true;
	bold?: true;
}
export type Block = { kind: 'text'; runs: Run[] } | { kind: 'code'; text: string };

/** A line's inline code and bold as runs; everything else is text, never markup. */
function runsOf(text: string): Run[] {
	const runs: Run[] = [];
	const re = /`([^`\n]+)`|\*\*([^*\n]+)\*\*/g;
	let last = 0;
	for (let m = re.exec(text); m; m = re.exec(text)) {
		if (m.index > last) runs.push({ text: text.slice(last, m.index) });
		runs.push(m[1] !== undefined ? { text: m[1], code: true } : { text: m[2], bold: true });
		last = m.index + m[0].length;
	}
	if (last < text.length) runs.push({ text: text.slice(last) });
	return runs;
}

/** A text as its paragraphs and fenced blocks: a quote loses its marks, and blank paragraphs go. */
export function blocks(text: string): Block[] {
	const out: Block[] = [];
	let para: string[] = [];
	const flush = () => {
		const joined = para.join('\n').trim();
		if (joined) out.push({ kind: 'text', runs: runsOf(joined) });
		para = [];
	};
	const lines = text.replace(/\r\n?/g, '\n').split('\n');
	for (let i = 0; i < lines.length; i++) {
		const line = lines[i];
		if (/^\s*```/.test(line)) {
			flush();
			const code: string[] = [];
			for (i++; i < lines.length && !/^\s*```/.test(lines[i]); i++) code.push(lines[i]);
			out.push({ kind: 'code', text: code.join('\n') });
			continue;
		}
		if (!line.trim()) {
			flush();
			continue;
		}
		para.push(line.replace(/^\s*>\s?/, ''));
	}
	flush();
	return out;
}

const isInt = (v: unknown): v is number => typeof v === 'number' && Number.isInteger(v);

/** The `pages` message, or null when a field is out of shape; an entry of another shape is left out. */
export function readPage(e: unknown): Page | null {
	if (!e || typeof e !== 'object') return null;
	const m = e as Record<string, unknown>;
	if (typeof m.key !== 'string' || !Array.isArray(m.entries)) return null;
	if (m.conversation !== null && typeof m.conversation !== 'string') return null;
	if (m.older !== null && !isInt(m.older)) return null;
	if (m.before !== undefined && m.before !== null && !isInt(m.before)) return null;
	const entries = m.entries.filter(
		(x): x is PageEntry =>
			!!x &&
			typeof x === 'object' &&
			isInt((x as PageEntry).n) &&
			isInt((x as PageEntry).at) &&
			((x as PageEntry).who === 'him' || (x as PageEntry).who === 'answer') &&
			typeof (x as PageEntry).text === 'string'
	);
	const page: Page = { key: m.key, conversation: m.conversation as string | null, entries, older: m.older as number | null };
	if (m.before !== undefined) page.before = m.before as number | null;
	return page;
}

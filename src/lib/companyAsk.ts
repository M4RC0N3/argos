// His ok in the window for a company action a session asks through the MCP. argosd says what the
// yes does and who
// asked (`confirm`), and only the window answers (`confirm_answer`); this is what the window reads
// of the message and how the dialog of the approved sample (`tests/harness/confirm-sample.html`)
// says it. The rule of what may be asked, and what happens, is argosd's.
import { profileLabel } from './rail';
import type { ProfileView } from './types';

/** A confirmation on his screen, as argosd sent it. */
export interface CompanyAsk {
	ask: number;
	profile: string;
	title: string;
	what: string;
	verb: string;
	/** The session that asked, by name. */
	by: string;
	/** Its reason, in its own words: one line, cut by argosd. */
	reason: string;
	/** How long argosd waits for him before the ask leaves his screen by itself. */
	secs: number;
	/** When it leaves by itself (ms): argosd's `until`, or `secs` from when the window heard it. */
	deadline: number;
	/** What is asked, for the icon: hiring a post, turning a sector on or off, or a phone's key. */
	action: 'power' | 'hire' | 'key';
	/** For a phone's key: the 6 digits he compares with the phone. */
	code: string | null;
}

/** Who asks, when the phone asked (`argos_core::remote::BY_PHONE`). */
export const BY_PHONE = 'celular';

/** The verb takes a click only this long after the dialog appeared: no click meant for what was there lands on it. */
export const VERB_AFTER_MS = 1000;

const TEXTS = ['profile', 'title', 'what', 'verb', 'by', 'reason'] as const;

/** argosd's `confirm` message, heard at `now`, or null for one this window cannot draw whole. */
export function readAsk(e: unknown, now = Date.now()): CompanyAsk | null {
	if (!e || typeof e !== 'object') return null;
	const m = e as Record<string, unknown>;
	if (typeof m.ask !== 'number' || !Number.isInteger(m.ask)) return null;
	if (typeof m.secs !== 'number' || !Number.isInteger(m.secs) || m.secs <= 0) return null;
	if (TEXTS.some((f) => typeof m[f] !== 'string')) return null;
	if (!m.title || !m.verb) return null;
	const action = m.action === 'hire' || m.action === 'key' ? m.action : 'power';
	if (action === 'key' && !(typeof m.code === 'string' && /^[0-9]{6}$/.test(m.code))) return null;
	return {
		ask: m.ask,
		profile: m.profile as string,
		title: m.title as string,
		what: m.what as string,
		verb: m.verb as string,
		by: m.by as string,
		reason: m.reason as string,
		secs: m.secs,
		deadline: typeof m.until === 'number' && m.until > 0 ? m.until * 1000 : now + m.secs * 1000,
		action,
		code: action === 'key' ? (m.code as string) : null
	};
}

/** Whether the phone asked: no session's reason to show, and he may answer there too. */
export function fromPhone(ask: CompanyAsk): boolean {
	return ask.by === BY_PHONE && !ask.reason;
}

/** The 6 digits in two groups of 3, as the phone shows them. */
export function codeGroups(code: string): string[] {
	return [code.slice(0, 3), code.slice(3)];
}

/**
 * The asks on his screen with `ask` in: argosd keeps two turns (a session's and the phone's), so
 * two may be on at once. One already there (a new connection hears it again) keeps its place; the
 * window shows the first.
 */
export function withAsk(queue: CompanyAsk[], ask: CompanyAsk): CompanyAsk[] {
	return queue.some((a) => a.ask === ask.ask) ? queue.map((a) => (a.ask === ask.ask ? ask : a)) : [...queue, ask];
}

/** The asks on his screen with `ask` gone. */
export function withoutAsk(queue: CompanyAsk[], ask: number): CompanyAsk[] {
	return queue.some((a) => a.ask === ask) ? queue.filter((a) => a.ask !== ask) : queue;
}

/**
 * Whether the ask `next` bounces the Dock: once per ask, and only with the window behind another
 * app, where the dialog would run out unseen. A window that connects again hears the same ask, and
 * it does not bounce twice.
 */
export function bounces(next: number, last: number | null, focused: boolean): boolean {
	return !focused && next !== last;
}

/** The line at the foot: how long until the ask leaves by itself. */
export function leftText(ms: number): string {
	const secs = Math.max(0, Math.ceil(ms / 1000));
	return `Sai sozinho em ${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;
}

/** Whether the verb takes a click: a second after the dialog appeared. */
export function verbReady(shownAt: number, now: number): boolean {
	return now - shownAt >= VERB_AFTER_MS;
}

const NAME = /^[a-z0-9]+(?:-[a-z0-9]+)+$/;
const TRAIL = /[.,;:!?]+$/;

/** What the yes does, with a session's name and a folder drawn as code, as in the sample. */
export function parts(what: string): { text: string; code: boolean }[] {
	const out: { text: string; code: boolean }[] = [];
	const add = (text: string, code: boolean) => {
		if (!text) return;
		const last = out[out.length - 1];
		if (last && last.code === code && !code) last.text += text;
		else out.push({ text, code });
	};
	for (const piece of what.split(/(\s+)/)) {
		const trail = piece.match(TRAIL)?.[0] ?? '';
		const word = piece.slice(0, piece.length - trail.length);
		const code = NAME.test(word) || (/^[~/]/.test(word) && word.length > 1 && word.includes('/'));
		if (code) {
			add(word, true);
			add(trail, false);
		} else add(piece, false);
	}
	return out;
}

/** For an ask of a profile other than the one on screen, the words that say which. */
export function otherProfile(profile: string, shown: string, profiles: ProfileView[]): string | null {
	if (profile === shown) return null;
	return `perfil ${profileLabel(profile, profiles)}, que não está à mostra`;
}

// The pause of every session, as the window shows it: the button at the foot of the rail, the band
// at its top, the seal of each row and the veil over a frozen session's terminal. argosd decides who
// freezes and who closes and says the band's words (`argos_core::pause`); the window only draws them.
import type { SessionView } from './types';

/** The pause as argosd last said it (`Message::Pause`): since when it holds, whether this system pauses at all, and its words now. */
export interface PauseView {
	since: number | null;
	available: boolean;
	/** The band while it holds, the resume's line right after it ends, else none. */
	said: string | null;
}

/** How long the resume's line ("Retomando: …") stays on the band. */
export const RESUMING_MS = 10_000;

/** A paused row's word where its state goes: the pane's and the central's plate. */
export const SEAL = 'pausada';
export const SEAL_AT_WORK = 'pausada, congelada no meio do turno';
export const SEAL_FROZEN = 'pausada, congelada';
export const SEAL_CLOSED = 'pausada, fechada sem perda';

export const PAUSE_TIP = 'Pausar todas as sessões';
export const PAUSE_KEY = '⇧⌘.';
export const RESUME_TIP = 'Retomar as sessões pausadas';

export const VEIL_TITLE = 'Esta sessão está pausada.';
export const VEIL_LINE = 'O que ela fazia continua de onde parou quando você retomar.';
export const VEIL_OTHERS = 'As outras seguem pausadas.';

/** The pause message as argosd sends it; anything out of its shape is none. */
export function readPause(e: unknown): PauseView | null {
	if (!e || typeof e !== 'object') return null;
	const { since, available, said } = e as Record<string, unknown>;
	if (since !== null && typeof since !== 'number') return null;
	if (typeof available !== 'boolean') return null;
	return { since, available, said: typeof said === 'string' ? said : null };
}

/** A pause he has not resumed holds. */
export const holds = (p: PauseView | null): boolean => p?.since != null;

/** The band at the top of the rail: argosd's words, the first sentence (or what goes before a colon) in bold. */
export type Band = { tone: 'held' | 'going'; lead: string; rest: string } | null;

export function bandOf(p: PauseView | null): Band {
	if (!p?.said) return null;
	const at = p.said.search(/[.:](\s|$)/);
	const cut = at < 0 ? p.said.length : at + 1;
	return { tone: holds(p) ? 'held' : 'going', lead: p.said.slice(0, cut), rest: p.said.slice(cut).trim() };
}

/** What the button does now: none where the system cannot pause, or with an argosd before the pause. */
export function pauseAction(p: PauseView | null): 'pause' | 'resume' | null {
	if (!p?.available) return null;
	return holds(p) ? 'resume' : 'pause';
}

/** A row's seal in the pause, in place of its state; none out of it. */
export function sealOf(view: SessionView): string | null {
	if (view.paused === 'closed') return SEAL_CLOSED;
	if (view.paused !== 'frozen') return null;
	return view.activity === 'working' || view.activity === 'background' ? SEAL_AT_WORK : SEAL_FROZEN;
}

/** A frozen row takes no key: none leaves the page for it. One the pause closed is a closed row like any other. */
export const takesKeys = (view: SessionView): boolean => view.paused !== 'frozen';

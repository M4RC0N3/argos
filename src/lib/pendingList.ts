// The words of the Pendências do Argos lens (spec 2026-11-17-argos-app-com-plugins §4.3).
import type { SessionView } from './types';

export const TITLE = 'Pendências do Argos';
export const EMPTY = 'Nada espera por você nesta sessão.';
export const OLD_DAEMON_PENDING = 'As Pendências do Argos chegam quando o processo de fundo for reiniciado.';
/** What an argosd before the requests answers a request it does not know. */
export const BAD_REQUEST = 'O processo de fundo não entendeu o pedido.';
/** What argosd answers a report of a row no longer on the rail (`RegistryError::Unknown`). */
export const GONE = 'Essa sessão não existe mais.';
/** How long the line of one taken off offers to put it back (`pending::RESTORE_SECS`). */
export const RESTORE_MS = 10_000;

export const removedLine = (title: string) => `Saiu: ${title}`;

/** The folds the list remembers open or closed, by the duck-os's own keys (`PendingColumn.svelte`). */
export const OTHERS_KEY = 'pendencias.outras';
export const ENDED_KEY = 'pendencias.encerradas';

/**
 * Whether a request's session ended, for "De sessões encerradas" (the duck-os's `ended`): closed,
 * and none that comes back with the same conversation (asleep, waiting its wave, closed by the
 * pause, on its way in). A row off the rail ended too.
 */
export function sessionEnded(row: Pick<SessionView, 'open'> & Partial<SessionView> | undefined): boolean {
	if (!row) return true;
	return !row.open && !row.asleep && !row.queued && !row.paused && !row.arriving;
}

/**
 * How long ago a request was seen, as the duck-os's `jobAge` writes it with `yesterday`; both in
 * seconds since 1970.
 */
export function seenAge(at: number, now: number): string {
	const minutes = Math.floor((now - at) / 60);
	if (minutes < 1) return 'agora';
	if (minutes < 60) return `há ${minutes} min`;
	if (minutes < 24 * 60) return `há ${Math.floor(minutes / 60)} h`;
	const day = (secs: number) => {
		const d = new Date(secs * 1000);
		return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
	};
	const days = Math.round((day(now) - day(at)) / (24 * 60 * 60 * 1000));
	return days <= 1 ? 'ontem' : `há ${days} dias`;
}
export const checkedLine = (note: string) => `Conferido: ${note}`;

/** The fold "Saiu porque foi feito", folded until he unfolds it: the duck-os's key. */
export const DONE_KEY = 'pendencias.feitos';

/** A time of day, as the duck-os's fold writes when a check came; seconds since 1970. */
export function hhmm(at: number): string {
	const d = new Date(at * 1000);
	return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}
export const kindWord = (kind: 'task' | 'decision') => (kind === 'decision' ? 'Decisão sua' : 'Para você');

/** Why his answer did not reach the session, in the duck-os's words (`PendingColumn.svelte`). */
export const ANSWER_WHY = {
	closed: 'A sessão desta decisão não está aberta no Argos.',
	refused: 'O Argos não respondeu.'
} as const;

/** Every control character but the new line, as `column.ts` keeps out of a paste. */
const CONTROL = /[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/g;

/**
 * His answer to a decision as it goes to the session: the head the argosd worded, then his words
 * without control characters or the spaces around them, cut to the room, in UTF-16 units, never
 * in the middle of a character. None when he wrote nothing.
 */
export function answerText(answer: { head: string; room: number }, his: string): string | null {
	const words = his.replace(CONTROL, '').trim();
	if (!words) return null;
	let kept = '';
	for (const ch of words) {
		if (kept.length + ch.length > answer.room) break;
		kept += ch;
	}
	return kept ? answer.head + kept : null;
}

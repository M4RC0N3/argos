// Argos's own requests, as the window sees them (spec 2026-11-17-argos-app-com-plugins §4.3): a
// Para você or a Decisão sua drawn in a session's terminal goes to argosd, which decides whether
// it is new. The window decides nothing about identity.

import type { Cell, Piece } from './pieces';

export type PendingKind = 'task' | 'decision';

/** What the window reports (`pending_seen`), as `argos_core::pending::Seen`. */
export interface SeenRequest {
	key: string;
	conversation: string | null;
	kind: PendingKind;
	title: string;
	body: string;
	commands: string[];
}

/** The head of his answer to a decision and the room left for his words, in UTF-16 units. */
export interface PendingAnswer {
	head: string;
	room: number;
}

/** A request kept, as `argos_core::pending::Item`. */
export interface PendingItem {
	id: string;
	key: string;
	conversation: string | null;
	kind: PendingKind;
	title: string;
	body: string;
	commands: string[];
	/** `cleared`: an agent's check with a proof took it into the fold "Saiu porque foi feito". */
	state: 'open' | 'removed' | 'cleared';
	seen_at: number;
	removed_at: number | null;
	note: string | null;
	/** When the note came, and the row whose session checked it; absent from an argosd before them. */
	checked_at?: number | null;
	checked_by?: string | null;
	/** When a proof took it into the fold. */
	cleared_at?: number | null;
	/** How the window words his answer to a decision (`pending::answer_of`); none for a task or an argosd before it. */
	answer?: PendingAnswer | null;
	/** The requests asked again that joined it, oldest first (`pending::Repeat`); absent from an argosd before them. */
	repeats?: PendingRepeat[];
	/** The name its row had when it asked, for once the row has left the rail; absent from an argosd before it. */
	session_name?: string | null;
}

/** A request asked again, kept under the one it repeats: by the id it named, or by its words. */
export interface PendingRepeat {
	id: string;
	key: string;
	conversation: string | null;
	title: string;
	body: string;
	commands: string[];
	seen_at: number;
	by: 'relay' | 'words';
	/** As `PendingItem.session_name`. */
	session_name?: string | null;
}

/** A callout piece. */
export type Callout = Extract<Piece, { kind: 'callout' }>;

const text = (cell: Cell) => cell.map((r) => r.text).join('');

/** Whether a piece is a request: a callout of a Para você or a Decisão sua with a first sentence. */
export const isRequest = (piece: Piece): piece is Callout =>
	piece.kind === 'callout' && (piece.tone === 'yours' || piece.tone === 'decision') && piece.title !== null;

/** The report of a drawn piece, or null when it is no request. */
export function toSeen(piece: Piece, key: string, conversation: string | null): SeenRequest | null {
	if (!isRequest(piece)) return null;
	return {
		key,
		conversation,
		kind: piece.tone === 'decision' ? 'decision' : 'task',
		title: text(piece.title!).trim(),
		body: piece.paragraphs.map(text).join('\n'),
		commands: piece.commands.map((c) => c.copy)
	};
}

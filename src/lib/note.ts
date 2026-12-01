// A note (`.md`) in a tab of the reading column, read and drawn by the window itself, with no
// frame and nothing asked of the duck-os (step 5 of the accelerated order). The shell reads it and
// the core turns it into typed blocks (`argos_core::note`); whether the column may show the file
// is the core's (`argos_core::document`). The page only draws, with an element of its own for each
// block and span, and never sets markup from the note.

import type { Link } from './links';

/** Where a link in a note points, as the core sorts it (`note::LinkTo`). */
export type NoteLinkTo =
	| { kind: 'web'; url: string }
	| { kind: 'note'; path: string; anchor: string | null }
	| { kind: 'wiki'; name: string }
	| { kind: 'file'; path: string }
	| { kind: 'anchor'; id: string };

export type NoteSpan =
	| { kind: 'text'; text: string }
	| { kind: 'code'; text: string }
	| { kind: 'strong'; spans: NoteSpan[] }
	| { kind: 'emphasis'; spans: NoteSpan[] }
	| { kind: 'strike'; spans: NoteSpan[] }
	| { kind: 'link'; to: NoteLinkTo; spans: NoteSpan[] }
	| { kind: 'break' };

/** The alignment of a table's column, as the line under its head says. */
export type NoteAlign = 'none' | 'left' | 'center' | 'right';

/** A column's alignment as CSS; none leaves the table's own. */
export const alignOf = (align: NoteAlign | undefined): string | null =>
	align === 'left' || align === 'center' || align === 'right' ? align : null;

/** The colors of the terminal's cards, by who the callout is for. */
export type NoteTone = 'call' | 'gold' | 'sea' | 'plain';

export interface NoteItem {
	task: boolean | null;
	blocks: NoteBlock[];
}

export type NoteBlock =
	| { kind: 'heading'; level: number; id: string; spans: NoteSpan[] }
	| { kind: 'paragraph'; spans: NoteSpan[] }
	| { kind: 'list'; start: number | null; items: NoteItem[] }
	| { kind: 'code'; lang: string | null; text: string }
	| { kind: 'quote'; blocks: NoteBlock[] }
	| { kind: 'callout'; tone: NoteTone; label: string; blocks: NoteBlock[] }
	| { kind: 'table'; align: NoteAlign[]; head: NoteSpan[][]; rows: NoteSpan[][][] }
	| { kind: 'rule' };

/** Where each wikilink of a note leads, as the shell found it on disk: a path, or null for none. */
export type NoteWikis = Record<string, string | null>;

export interface Note {
	title: string | null;
	blocks: NoteBlock[];
	/** Absent from a shell of before, which looks for none. */
	wikis?: NoteWikis;
}

/** A note the shell read for the column, or why it read none. */
export type NoteOutcome = { note: Note | null; error: string | null };

/**
 * The shell's refusal of a note out of the session's folders (`document::OUTSIDE`): that note goes
 * to the duck-os page, as before the native tab.
 */
export const NOTE_OUTSIDE = 'O documento está fora das pastas desta sessão.';

/** Whether a tab's path is a note the window may draw: a `.md` on disk, not a duck-os page. */
export function isNote(path: string): boolean {
	if (!path.startsWith('/')) return false;
	const name = path.slice(path.lastIndexOf('/') + 1);
	const dot = name.lastIndexOf('.');
	return dot > 0 && name.slice(dot + 1).toLowerCase() === 'md';
}

/** The folder of a note, from its path. */
const folderOf = (note: string): string => note.slice(0, note.lastIndexOf('/')) || '/';

/** A path written in a note, from the note's folder: absolute and `~` as written. */
const fromNote = (path: string, note: string): string =>
	path.startsWith('/') || path === '~' || path.startsWith('~/') ? path : `${folderOf(note)}/${path}`;

/** The note a wikilink names, beside the note it is in: its heading and its extension left out. */
export function wikiPath(name: string, note: string): string {
	const bare = name.split('#')[0].trim();
	const file = bare.toLowerCase().endsWith('.md') ? bare : `${bare}.md`;
	return fromNote(file, note);
}

/**
 * What a click on a link of a note asks the window: where it opens is the link rule's (the shell's
 * `open_link`), from the note's folder. A heading of the same note is the page's to scroll to.
 */
/** What the shell said of a wikilink: its path, null for no note, or undefined when it did not look. */
function foundFor(name: string, wikis: NoteWikis | undefined): string | null | undefined {
	// Only the shell's own names: `__proto__` or `constructor` in a note is a name like any other.
	return wikis && Object.hasOwn(wikis, name) ? wikis[name] : undefined;
}

/** A wikilink the shell found no note for: the page dims it, and a click opens nothing. */
export function missingWiki(to: NoteLinkTo, wikis: NoteWikis | undefined): boolean {
	return to.kind === 'wiki' && foundFor(to.name, wikis) === null;
}

/** The editor's address for a file, percent-encoded as the core's (`link::editor`) is. */
export function editorUrl(path: string): string {
	let out = '';
	for (const byte of new TextEncoder().encode(path)) {
		const c = String.fromCharCode(byte);
		out += /[A-Za-z0-9\-_.~\/]/.test(c) ? c : `%${byte.toString(16).toUpperCase().padStart(2, '0')}`;
	}
	return `vscode://file${out}`;
}

export function noteLink(to: NoteLinkTo, note: string, wikis?: NoteWikis): Link | null {
	switch (to.kind) {
		case 'web':
			return { kind: 'url', url: to.url };
		case 'note':
		case 'file':
			return { kind: 'path', path: fromNote(to.path, note), line: null };
		case 'wiki': {
			// The note of that name the shell found in the vault; beside this one when it did not look.
			const found = foundFor(to.name, wikis);
			if (found === null) return null;
			return { kind: 'path', path: found ?? wikiPath(to.name, note), line: null };
		}
		case 'anchor':
			return null;
	}
}

/** The words of spans, with their marks gone. */
export function plain(spans: NoteSpan[]): string {
	return spans
		.map((s) =>
			s.kind === 'text' || s.kind === 'code' ? s.text : s.kind === 'break' ? ' ' : plain(s.spans)
		)
		.join('');
}

/** What the tab says when the window's shell is one of before the native notes. */
export const NO_NOTE_SHELL = 'Reabra a janela do Argos para ler o documento.';

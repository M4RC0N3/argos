// The checks of Cmd+N before anything is asked of the background process: the same rules and the
// same phrases as `argos_core::name` and the registry, so the field says what the daemon would.

import type { SessionView } from './types';

export const NAME_MAX = 40;
const SUGGEST_MAX = 30;
const RESERVED = 'central';

export const NAME_RULE = 'O nome usa só letras minúsculas, números e hífen, até 40 caracteres.';
export const NAME_RESERVED = 'Esse nome é da central.';
export const NAME_TAKEN = 'Já existe uma sessão com esse nome.';
export const BAD_CONVERSATION = 'Esse id de conversa não é válido.';

const RULE = new RegExp(`^[a-z0-9-]{1,${NAME_MAX}}$`);

/** The phrase that refuses `name`, or null. Every session on the rail holds its name, open or closed. */
export function checkName(name: string, sessions: SessionView[]): string | null {
	if (!RULE.test(name)) return NAME_RULE;
	if (name === RESERVED) return NAME_RESERVED;
	if (sessions.some((s) => s.name === name)) return NAME_TAKEN;
	return null;
}

const UNACCENT: Record<string, string> = {};
for (const [plain, accented] of [
	['a', 'áàâãä'],
	['e', 'éèêë'],
	['i', 'íìîï'],
	['o', 'óòôõö'],
	['u', 'úùûü'],
	['c', 'ç']
]) {
	for (const c of accented) UNACCENT[c] = plain;
}

const trimSlashes = (path: string) => path.replace(/\/+$/, '');

/**
 * The start of a name from the folder's last component, as `suggest_name` makes it: lowercase,
 * without accents, anything else as one hyphen, no hyphen at the ends, cut at 30 and ending in
 * `-` for him to finish. The home folder suggests nothing.
 */
export function suggestion(cwd: string, home: string): string {
	const folder = trimSlashes(cwd);
	if (!folder || folder === trimSlashes(home)) return '';
	const last = folder.slice(folder.lastIndexOf('/') + 1);
	let out = '';
	for (const c of [...last.toLowerCase()].map((c) => UNACCENT[c] ?? c)) {
		if (/^[a-z0-9]$/.test(c)) out += c;
		else if (out && !out.endsWith('-')) out += '-';
	}
	out = [...out].slice(0, SUGGEST_MAX).join('').replace(/-+$/, '');
	return out ? `${out}-` : '';
}

/** The most folders a session has beyond its own, as `FOLDERS_MAX` in `argos_core::launch`. */
export const FOLDERS_MAX = 8;
export const FOLDERS_TOO_MANY = 'Uma sessão leva até 8 pastas a mais.';

/**
 * The folders a session works in beyond its own, as `extra_folders` leaves them: no slash at the
 * end, each once, in the order picked, without the session's own folder. Every one he picked
 * stays, past the ceiling too: `checkFolders` says so, and he takes out the ones he chooses.
 */
export function extraFolders(cwd: string, picked: string[]): string[] {
	const bare = (path: string) => trimSlashes(path.trim()) || (path.trim().startsWith('/') ? '/' : '');
	const own = bare(cwd);
	const out: string[] = [];
	for (const folder of picked.map(bare)) {
		if (folder && folder !== own && !out.includes(folder)) out.push(folder);
	}
	return out;
}

/** The phrase that refuses the folders beyond the session's own, or null, as the background process would. */
export function checkFolders(folders: string[]): string | null {
	return folders.length > FOLDERS_MAX ? FOLDERS_TOO_MANY : null;
}

/** What Cmd+N proposes: the chosen session's folder, the profile's root, the workspace. */
export const proposedFolder = (chosen: string | undefined, root: string | null | undefined, home: string) =>
	chosen ?? root ?? (home ? `${home}/workspace` : '');

/** The folder he typed, as the background process takes it: `~` at the start is his home. */
export function expandFolder(folder: string, home: string): string {
	const typed = folder.trim();
	const path = typed === '~' || typed.startsWith('~/') ? trimSlashes(home) + typed.slice(1) : typed;
	return path.length > 1 ? trimSlashes(path) : path;
}

/** The name a title suggests (bringing a session in): the slug of the title, cut at 40 on a hyphen; the folder's suggestion without a title. */
export function titleSuggestion(title: string | null, cwd: string, home: string): string {
	let out = '';
	for (const c of [...(title ?? '').toLowerCase()].map((c) => UNACCENT[c] ?? c)) {
		if (/^[a-z0-9]$/.test(c)) out += c;
		else if (out && !out.endsWith('-')) out += '-';
	}
	out = out.replace(/-+$/, '');
	if (out.length > NAME_MAX) {
		const cut = out.slice(0, NAME_MAX + 1);
		out = cut.slice(0, Math.max(cut.lastIndexOf('-'), 1)).replace(/-+$/, '');
	}
	return out || suggestion(cwd, home);
}

const CONVERSATION = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

/** The phrase that refuses a conversation id, or null: a lowercase UUID, as `is_session_id`. */
export function checkConversation(id: string): string | null {
	return CONVERSATION.test(id) ? null : BAD_CONVERSATION;
}

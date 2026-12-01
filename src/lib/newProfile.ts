// "Novo perfil": what the
// dialog asks argosd for, and the line it says when the account chosen is another profile's too.
// Every refusal (the name, a folder another profile has, an account that does not exist) is
// argosd's, by `add_from_window`: the dialog says the sentence it hears.
import { expandFolder, extraFolders } from './newSession';
import type { ProfileView } from './types';

/** The account a profile is born with when he asks for a new one: argosd makes the same folder. */
export const newAccount = (home: string, id: string) => `${home.replace(/\/+$/, '')}/.claude-${id}`;

/**
 * The profile that already uses `account`, as the table writes it, or null. Read as text (the
 * window has no file system): `~` and an end slash are the same folder, a link is not. Two
 * profiles on one account share memory and rules, which he may want: it is said, never refused.
 */
export function sharedWith(account: string, profiles: ProfileView[], home: string): string | null {
	const folder = expandFolder(account, home);
	if (!folder) return null;
	return profiles.find((p) => p.account && expandFolder(p.account, home) === folder)?.id ?? null;
}

export const sharedLine = (id: string) => `Esta conta também é do perfil ${id}: os dois dividem memória e regras.`;

/** The `profile_create` line: the folders whole, the main one first; `conta` only for one that exists. */
export function profileRequest(id: string, folder: string, more: string[], account: string | null, home: string) {
	const main = expandFolder(folder, home);
	const others = extraFolders(main, more.map((f) => expandFolder(f, home)));
	return {
		op: 'profile_create',
		profile: id,
		pastas: [main, ...others],
		...(account === null ? {} : { conta: expandFolder(account, home) })
	};
}

/** The field argosd's refusal names, for its border and the keys; read only from how the sentence begins. */
export function refusedField(error: string | null): 'name' | 'folder' | 'account' | null {
	if (!error) return null;
	if (error.startsWith('O perfil precisa de um nome') || error.startsWith('Já existe um perfil')) return 'name';
	if (error.startsWith('A conta') || error.startsWith('A pasta da conta nova')) return 'account';
	return error.startsWith('A pasta') ? 'folder' : null;
}

// The rail by groups: each group of the shown profile is a section with its own "+", in the order
// they were made, then "Sem grupo" with the rest. Which group a row is in is argosd's word
// (`group` in the row): the one he put it in, by the group's "+" or by the row's menu, never its
// folder's. A profile with no group keeps the one plain list.

import type { RailGroup } from './companyRail';
import { suggestion } from './newSession';
import type { Group, SessionView } from './types';

export const NO_GROUP = 'Sem grupo';
/** The ninth folder beyond a group's own, as argosd says it. */
export const GROUP_FOLDERS_TOO_MANY = 'Um grupo leva até 8 pastas a mais.';

/** The groups of `profile`, in the order argosd keeps them. */
export const groupsOf = (groups: Group[], profile: string) => groups.filter((g) => g.profile === profile);

/** One section per group, even an empty one (its "+" is the way in), then the rows of none. */
export function groupSections(rows: SessionView[], groups: Group[], profile: string): RailGroup[] {
	const mine = groupsOf(groups, profile);
	const rest = rows.filter((r) => !r.central);
	if (!mine.length) return [{ label: '', count: '', rows: rest }];
	const ids = new Set(mine.map((g) => g.id));
	const sections: RailGroup[] = mine.map((g) => ({
		label: g.label,
		count: '',
		rows: rest.filter((r) => r.group === g.id),
		group: g
	}));
	const loose = rest.filter((r) => !r.group || !ids.has(r.group));
	if (loose.length) sections.push({ label: NO_GROUP, count: '', rows: loose });
	return sections;
}

/** One line of a row's menu: into `group`, or out of every one (null). */
export interface GroupOption { id: string; text: string; group: string | null }

/**
 * What a row's menu says of the groups: "Mover para o grupo …" for each group of its profile it
 * is not in, in their order, then "Tirar do grupo" when it is in one. None for the central.
 */
export function groupOptions(groups: Group[], s: SessionView): GroupOption[] {
	if (s.central) return [];
	const mine = groupsOf(groups, s.profile);
	const inOne = !!s.group && mine.some((g) => g.id === s.group);
	const options: GroupOption[] = mine
		.filter((g) => g.id !== s.group)
		.map((g) => ({ id: `group-to-${g.id}`, text: `Mover para o grupo ${g.label}`, group: g.id }));
	if (inOne) options.push({ id: 'group-out', text: 'Tirar do grupo', group: null });
	return options;
}

/**
 * The name a session opened by a group's "+" is born with: the group folder's suggestion, then
 * `-2`, `-3`… as `free_name` does, the first no row of the rail holds. Without a suggestion
 * (the home folder), `sessao`.
 */
export function provisionalName(group: Group, sessions: SessionView[], home: string): string {
	const base = suggestion(group.folder, home).replace(/-+$/, '') || 'sessao';
	const taken = new Set(sessions.map((s) => s.name));
	if (!taken.has(base) && base !== 'central') return base;
	for (let n = 2; n <= 99; n++) {
		const name = `${base.slice(0, 40 - String(n).length - 1)}-${n}`;
		if (!taken.has(name)) return name;
	}
	return base;
}

/**
 * The words of "Apagar grupo e sessões" in a group's menu, said again before it happens: the
 * group and how many rows of the rail go with it, the open ones ended.
 */
export function deleteWords(group: Group, sessions: SessionView[]): string {
	const n = sessions.filter((s) => s.group === group.id && !s.central).length;
	if (n === 0) return `Apagar ${group.label} (nenhuma sessão)`;
	return n === 1 ? `Apagar ${group.label} e encerrar a sessão dele` : `Apagar ${group.label} e encerrar as ${n} sessões dele`;
}

/** The label a new group of `folder` proposes, as `default_label`: its last name. */
export function groupLabel(folder: string): string {
	const last = folder.replace(/\/+$/, '').split('/').pop() ?? '';
	return [...last].slice(0, 40).join('');
}

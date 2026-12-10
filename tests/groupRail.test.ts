import { describe, expect, it } from 'vitest';

import { NO_GROUP, deleteWords, groupLabel, groupOptions, groupSections, provisionalName } from '../src/lib/groupRail';
import type { Group, SessionView } from '../src/lib/types';

const row = (key: string, extra: Partial<SessionView> = {}): SessionView => ({
	key,
	number: 2,
	name: key,
	cwd: '/w',
	central: false,
	open: true,
	activity: 'idle',
	reason: null,
	claude_session_id: null,
	closed_at: null,
	reading: 'duckos',
	pid: null,
	arriving: false,
	profile: 'rumo',
	...extra
});

const loja: Group = { id: 'g1', profile: 'rumo', label: 'Loja', folder: '/w/loja' };
const caixa: Group = { id: 'g2', profile: 'rumo', label: 'Caixa', folder: '/w/caixa' };
const outro: Group = { id: 'g3', profile: 'pessoal', label: 'Casa', folder: '/c' };

describe('groupSections', () => {
	it('keeps one plain list when the profile has no group', () => {
		const rows = [row('central', { central: true }), row('a')];
		expect(groupSections(rows, [outro], 'rumo')).toEqual([{ label: '', count: '', rows: [rows[1]] }]);
	});

	it('gives each group its rows, in the order the groups were made, then the rest', () => {
		const a = row('a', { group: 'g2' });
		const b = row('b', { group: 'g1' });
		const c = row('c');
		const gone = row('d', { group: 'sumiu' });
		const sections = groupSections([row('central', { central: true }), a, b, c, gone], [loja, caixa, outro], 'rumo');
		expect(sections.map((s) => s.label)).toEqual(['Loja', 'Caixa', NO_GROUP]);
		expect(sections[0].rows).toEqual([b]);
		expect(sections[0].group).toEqual(loja);
		expect(sections[1].rows).toEqual([a]);
		expect(sections[2].rows).toEqual([c, gone]);
	});

	it('shows an empty group, for its "+", and leaves out an empty "Sem grupo"', () => {
		const sections = groupSections([row('a', { group: 'g1' })], [loja, caixa], 'rumo');
		expect(sections.map((s) => [s.label, s.rows.length])).toEqual([
			['Loja', 1],
			['Caixa', 0]
		]);
	});
});

describe('provisionalName', () => {
	it('starts from the folder and takes the first free number', () => {
		expect(provisionalName(loja, [], '/Users/v')).toBe('loja');
		expect(provisionalName(loja, [row('loja'), row('loja-2')], '/Users/v')).toBe('loja-3');
	});

	it('never takes the central nor an empty name', () => {
		const home: Group = { ...loja, folder: '/Users/v' };
		expect(provisionalName(home, [], '/Users/v')).toBe('sessao');
		const central: Group = { ...loja, folder: '/w/central' };
		expect(provisionalName(central, [], '/Users/v')).toBe('central-2');
	});
});

describe('groupOptions', () => {
	it('offers each other group of the row\'s profile, and the way out when it is in one', () => {
		expect(groupOptions([loja, caixa, outro], row('a'))).toEqual([
			{ id: 'group-to-g1', text: 'Mover para o grupo Loja', group: 'g1' },
			{ id: 'group-to-g2', text: 'Mover para o grupo Caixa', group: 'g2' }
		]);
		expect(groupOptions([loja, caixa, outro], row('a', { group: 'g1' }))).toEqual([
			{ id: 'group-to-g2', text: 'Mover para o grupo Caixa', group: 'g2' },
			{ id: 'group-out', text: 'Tirar do grupo', group: null }
		]);
	});

	it('says nothing for the central, for a profile with no group, and of a group that is gone', () => {
		expect(groupOptions([loja], row('central', { central: true }))).toEqual([]);
		expect(groupOptions([outro], row('a'))).toEqual([]);
		expect(groupOptions([loja], row('a', { group: 'sumiu' }))).toEqual([
			{ id: 'group-to-g1', text: 'Mover para o grupo Loja', group: 'g1' }
		]);
	});
});

describe('groupLabel', () => {
	it('is the folder name', () => {
		expect(groupLabel('/w/rumo/garcomia-core/')).toBe('garcomia-core');
	});
});

describe('shownName', () => {
	it('is the title Claude Code gave the conversation, or the name', async () => {
		const { shownName } = await import('../src/lib/rail');
		expect(shownName(row('loja', { title: 'Login no Safari' }))).toBe('Login no Safari');
		expect(shownName(row('loja'))).toBe('loja');
		expect(shownName(row('loja', { title: null }))).toBe('loja');
	});
});

describe('deleteWords', () => {
	it('says the group and how many rows go with it, the central never', () => {
		const rows = [row('central', { central: true, group: 'g1' }), row('a', { group: 'g1' }), row('b', { group: 'g1', open: false }), row('c', { group: 'g2' }), row('d')];
		expect(deleteWords(loja, rows)).toBe('Apagar Loja e encerrar as 2 sessões dele');
		expect(deleteWords(caixa, rows)).toBe('Apagar Caixa e encerrar a sessão dele');
		expect(deleteWords(outro, rows)).toBe('Apagar Casa (nenhuma sessão)');
	});
});

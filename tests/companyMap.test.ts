import { describe, expect, test } from 'vitest';

import { age, companyMap, readLines, type StateLine } from '../src/lib/companyMap';
import type { CompanyView } from '../src/lib/companyRail';
import type { SessionView } from '../src/lib/types';

// Every name, front and step here is invented.
const NOW = 1_800_000_000;
const MIN = 60;
const HOUR = 3600;

function row(key: string, name: string, more: Partial<SessionView> = {}): SessionView {
	return {
		key,
		name,
		number: 2,
		cwd: `/w/${name}`,
		open: true,
		central: false,
		activity: 'idle',
		claude_session_id: null,
		...more
	} as SessionView;
}

const line = (word: string, more: Partial<StateLine> = {}): StateLine => ({
	word,
	front: null,
	next: null,
	wait: null,
	at: NOW - 5 * MIN,
	conversation: null,
	...more
});

const post = (name: string, role: string, label: string, holder: string | null = null, tasks: string[] = []) => ({
	name,
	role,
	label,
	holder,
	tasks
});

/** A shop with a chief to hire, a held post with two tasks and a post to hire; one service; a bench. */
function company(more: Partial<CompanyView> = {}): CompanyView {
	return {
		sectors: [
			{
				id: 'horta',
				label: 'A horta',
				sessions: 3,
				waiting: 0,
				stuck: 0,
				to_hire: 2,
				posts: [
					post('horta-chefe', 'chefe', 'chefe'),
					post('horta-codigo', 'codigo', 'código', 'k-holder', ['k-task', 'k-other']),
					post('horta-loja', 'loja', 'loja')
				]
			}
		],
		services: [post('balcao-inventado', 'servico', 'balcão', 'k-desk')],
		bench: ['k-central', 'k-loose'],
		waiting: [],
		stuck: [],
		done: [],
		...more
	};
}

const ROWS = [
	row('k-central', 'central', { central: true, number: 1 }),
	row('k-holder', 'horta-codigo'),
	row('k-task', 'canteiro-novo'),
	row('k-other', 'rega-automatica'),
	row('k-desk', 'balcao-inventado'),
	row('k-loose', 'estudo-de-solo'),
	row('k-shut', 'colheita-antiga', { open: false, activity: null })
];

const cells = (c: CompanyView, lines: Record<string, StateLine> = {}, chosen: string | null = null) => {
	const map = companyMap(c, ROWS, lines, NOW, chosen);
	const posts = [...map.sectors.flatMap((s) => [...(s.chief ? [s.chief] : []), ...s.posts]), ...map.services, map.bench.post];
	const all = posts.flatMap((p) => [...(p.holder ? [p.holder] : []), ...p.tasks]);
	return { map, of: (key: string) => all.find((cell) => cell.key === key) };
};

describe('the company map, from the view the background process sends', () => {
	test('every post is there, held or to hire, with its tasks under it', () => {
		const { map } = cells(company());
		const [sector] = map.sectors;
		expect(sector.label).toBe('A horta');
		// The chief is the sector's own seat, apart from its posts.
		expect(sector.chief).toMatchObject({ name: 'horta-chefe', holder: null, tasks: [] });
		expect(sector.posts.map((p) => [p.label, p.name, p.holder?.name ?? null, p.tasks.map((t) => t.name)])).toEqual([
			['código', 'horta-codigo', 'horta-codigo', ['canteiro-novo', 'rega-automatica']],
			// Mutation: a post with no session left out -> he never sees what is still to hire.
			['loja', 'horta-loja', null, []]
		]);
		expect(map.services.map((p) => [p.label, p.holder?.name])).toEqual([['balcão', 'balcao-inventado']]);
		// The bench: the central as its post, and what he opened outside the company under it.
		expect(map.bench.post.holder?.name).toBe('central');
		expect(map.bench.post.tasks.map((t) => t.name)).toEqual(['estudo-de-solo']);
	});

	test('the numbers on top count what is drawn', () => {
		const { map } = cells(
			company({ waiting: ['k-task'], stuck: ['k-other', 'k-loose'] }),
			{ 'k-task': line('esperando', { wait: 'ele' }) }
		);
		expect(map.tally).toEqual({ posts: 4, held: 2, toHire: 2, tasks: 2, waiting: 1, stuck: 2 });
		expect(map.sectors[0].counts).toEqual([
			{ text: '2 postos · 1 ocupado', tone: null },
			{ text: '2 tarefas', tone: null },
			{ text: '1 esperando você', tone: 'gold' },
			{ text: '1 travada', tone: 'terra' }
		]);
	});

	test('a sector with nothing in it says so in words', () => {
		const empty = company();
		empty.sectors[0].posts = [post('horta-chefe', 'chefe', 'chefe'), post('horta-loja', 'loja', 'loja')];
		const { map } = cells(empty);
		expect(map.sectors[0].counts).toEqual([
			{ text: '1 posto · nenhum ocupado', tone: null },
			{ text: 'nenhuma tarefa', tone: null }
		]);
	});
});

describe('what each session says on the map', () => {
	test('gold is who waits on him and terracotta is who is stuck, as the view says', () => {
		const { of } = cells(company({ waiting: ['k-task'], stuck: ['k-other'] }), {
			'k-task': line('esperando', { wait: 'ele', front: 'canteiro de ervas', next: 'a resposta dele sobre o adubo' }),
			'k-other': line('andando', { front: 'canteiro de ervas' })
		});
		expect(of('k-task')).toMatchObject({
			tone: 'you',
			seal: 'esperando você',
			front: 'canteiro de ervas',
			next: 'a resposta dele sobre o adubo'
		});
		// Mutation: the color taken from the line's own word -> a session the core calls stuck
		// (the same front as another's) is drawn as moving.
		expect(of('k-other')).toMatchObject({ tone: 'stuck', seal: 'mesma frente de outra sessão' });
		expect(of('k-holder')?.tone).not.toBe('you');
	});

	test('a stuck session says why', () => {
		const stuck = company({ stuck: ['k-holder', 'k-task', 'k-other'] });
		const { of } = cells(stuck, {
			'k-task': line('esperando'),
			'k-other': line('andando', { front: 'rega', at: NOW - 3 * HOUR - 10 * MIN })
		});
		expect(of('k-holder')).toMatchObject({ tone: 'stuck', seal: 'sem linha de Estado', front: '—', age: null });
		expect(of('k-task')?.seal).toBe('espera sem dizer por quem');
		expect(of('k-other')?.seal).toBe('sem notícia há 3 h');
	});

	test('a task whose line says done reads "feito, pode fechar" and is never stuck', () => {
		// Mutation: stuck painted before done -> a finished task turns terracotta while it waits to be closed.
		const { of, map } = cells(company({ done: ['k-task'], stuck: ['k-task'] }), {
			'k-task': line('feito', { front: 'canteiro novo' })
		});
		expect(of('k-task')).toMatchObject({ tone: 'quiet', seal: 'feito, pode fechar', front: 'canteiro novo' });
		expect(map.tally.stuck).toBe(0);
	});

	test('who waits on him is gold even when the view also calls it stuck, and is counted once', () => {
		const { of, map } = cells(company({ waiting: ['k-task'], stuck: ['k-task'] }));
		expect(of('k-task')).toMatchObject({ tone: 'you', seal: 'esperando você' });
		expect(map.tally).toMatchObject({ waiting: 1, stuck: 0 });
	});

	test('the requests of his open in a session are a number on its row, and never a color', () => {
		// His answer of 23/11: gold is only who wrote that it waits on him. On his rail that night 16
		// of 21 sessions had a request open, and the map was gold nearly everywhere.
		const rows = ROWS.map((r) =>
			r.key === 'k-task' ? { ...r, pending: 12 } : r.key === 'k-other' ? { ...r, pending: 1 } : r.key === 'k-loose' ? { ...r, pending: 0 } : r
		);
		const map = companyMap(company(), rows, { 'k-task': line('andando') }, NOW, null);
		const [task, other] = map.sectors[0].posts[0].tasks;
		expect(task).toMatchObject({ asks: '12 pedidos', tone: 'moving' });
		expect(other.asks).toBe('1 pedido');
		expect(map.bench.post.tasks[0].asks).toBeNull();
		// A background process from before the count says none.
		expect(map.sectors[0].posts[0].holder?.asks).toBeNull();
		expect(map.tally.waiting).toBe(0);
	});

	test('the other words of a line', () => {
		const { of } = cells(company(), {
			'k-holder': line('andando', { front: 'rega', next: 'a suíte no nó' }),
			'k-task': line('esperando', { wait: 'central' }),
			'k-other': line('esperando', { wait: 'fora: o correio' }),
			'k-desk': line('livre'),
			'k-loose': line('pausado')
		});
		expect(of('k-holder')).toMatchObject({ tone: 'moving', seal: 'andando', next: 'a suíte no nó' });
		expect(of('k-task')).toMatchObject({ tone: 'plain', seal: 'esperando central' });
		expect(of('k-other')?.seal).toBe('esperando fora');
		expect(of('k-desk')).toMatchObject({ tone: 'quiet', seal: 'livre' });
		expect(of('k-loose')).toMatchObject({ tone: 'plain', seal: 'pausado' });
	});

	test('a closed occupant stays in its post, closed', () => {
		const shut = company();
		shut.sectors[0].posts[2].holder = 'k-shut';
		const { of } = cells(shut);
		expect(of('k-shut')).toMatchObject({ tone: 'quiet', seal: 'fechada', open: false });
	});

	test('the central coordinates: it is never stuck for having no state line', () => {
		// Mutation: the central read as any row -> it is terracotta forever, since it writes no Estado.
		const { of, map } = cells(company({ stuck: ['k-central'] }));
		expect(of('k-central')).toMatchObject({ tone: 'plain', seal: 'coordena' });
		expect(map.tally.stuck).toBe(0);
		expect(cells(company({ waiting: ['k-central'] })).of('k-central')).toMatchObject({ tone: 'you', seal: 'esperando você' });
	});

	test('the session on screen is marked, for Esc to come back to', () => {
		const { of } = cells(company(), {}, 'k-task');
		expect(of('k-task')?.chosen).toBe(true);
		expect(of('k-holder')?.chosen).toBe(false);
	});

	test('a key the rail no longer has draws nothing', () => {
		const gone = company();
		gone.sectors[0].posts[1].tasks = ['k-task', 'k-gone'];
		gone.bench = ['k-loose', 'k-gone-too'];
		const { map } = cells(gone);
		expect(map.sectors[0].posts[0].tasks.map((t) => t.key)).toEqual(['k-task']);
		expect(map.bench.post.tasks.map((t) => t.key)).toEqual(['k-loose']);
	});
});

describe('how old a state line is', () => {
	test('in minutes, hours and days', () => {
		expect(age(NOW - 20, NOW)).toBe('agora');
		expect(age(NOW - 7 * MIN, NOW)).toBe('há 7 min');
		expect(age(NOW - 59 * MIN - 59, NOW)).toBe('há 59 min');
		expect(age(NOW - 3 * HOUR - 40 * MIN, NOW)).toBe('há 3 h');
		expect(age(NOW - 50 * HOUR, NOW)).toBe('há 2 dias');
		// A clock that ran back never says a negative age.
		expect(age(NOW + 30, NOW)).toBe('agora');
	});

	test('each line carries its age', () => {
		const { of } = cells(company(), { 'k-holder': line('andando', { at: NOW - 12 * MIN }) });
		expect(of('k-holder')?.age).toBe('há 12 min');
	});
});

describe('the lines as they come from the background process', () => {
	test('only what has the shape of a line is kept', () => {
		expect(
			readLines({
				a: { word: 'andando', front: 'rega', next: null, wait: null, at: 10, conversation: 'c-a' },
				b: { word: 'livre', at: 11, conversation: 7 },
				c: { front: 'sem palavra', at: 12 },
				d: 'texto',
				e: { word: 'andando', at: 'ontem' }
			})
		).toEqual({
			a: { word: 'andando', front: 'rega', next: null, wait: null, at: 10, conversation: 'c-a' },
			b: { word: 'livre', front: null, next: null, wait: null, at: 11, conversation: null }
		});
		expect(readLines(null)).toEqual({});
	});
});

// The rail the window hands to the Panorama's rule (plan 2026-11-25, direction 2): each row with
// its conversation now and its last Estado line, and whether the company message came. Every name
// is invented.
import { expect, test } from 'vitest';

import type { StateLine } from '../src/lib/companyMap';
import type { CompanyView } from '../src/lib/companyRail';
import { railOf } from '../src/lib/panorama';
import type { SessionView } from '../src/lib/types';

const row = (key: string, name: string, conversation: string | null = null) => ({ key, name, claude_session_id: conversation, cwd: `/casa/${name}`, open: true }) as SessionView;

const MAP: CompanyView = { sectors: [], services: [], bench: [], waiting: [], stuck: ['k2'], done: [] };

test('each row goes with its conversation now, its last Estado line, whether it is open and whether it is stuck', () => {
	// the line was said in another conversation than the row's now (a /resume since): both go
	const line = { word: 'esperando', front: 'o frete', next: 'a resposta do correio', wait: 'ele', at: 1700, conversation: 'c0' } as StateLine;
	const closed = { ...row('k2', 'loja-envio'), open: false } as SessionView;
	expect(railOf(MAP, [row('k1', 'loja-chefe', 'c1'), closed], { k1: line }).rows).toEqual([
		{ name: 'loja-chefe', conversation: 'c1', front: 'o frete', folder: '/casa/loja-chefe', word: 'esperando', next: 'a resposta do correio', wait: 'ele', line_at: 1700, line_conversation: 'c0', open: true, stuck: false },
		{ name: 'loja-envio', conversation: null, front: null, folder: '/casa/loja-envio', word: null, next: null, wait: null, line_at: null, line_conversation: null, open: false, stuck: true }
	]);
});

test('the rail says whether the company message came, and why not (review of #137)', () => {
	const rows = [row('k1', 'loja-chefe', 'c1')];
	const before = railOf(MAP, rows);
	expect([before.lines_known, before.lines_refused]).toEqual([false, null]);
	const read = railOf(MAP, rows, {}, { known: true, refused: null });
	expect([read.lines_known, read.lines_refused]).toEqual([true, null]);
	expect(railOf(null, rows, {}, { known: false, refused: 'A empresa não lê: x' }).lines_refused).toBe('A empresa não lê: x');
});

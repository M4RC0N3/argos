// The drawing of a box table, on stand-ins for its elements.

import { expect, test } from 'vitest';

import type { Piece, Run } from '../src/lib/pieces';
import { buildTable } from '../src/lib/tableView';
import { all, element } from './standIn';

const plain = (text: string): Run => ({ text, bold: false, code: false });
const COMPARISON: Extract<Piece, { kind: 'table' }> = {
	kind: 'table',
	line: 0,
	rows: 7,
	text: '',
	head: [[], [plain('OVH')], [{ text: 'Hetzner', bold: true, code: false }]],
	body: [
		[[plain('Preço')], [plain('R$ 40 por mês')], [plain('R$ 30 por mês')]],
		[[plain('Disco')], [plain('80 GB em '), { text: '~/dados', bold: false, code: true }], [plain('160 GB')]]
	],
	rec: 2
};

function drawn(piece = COMPARISON) {
	const root = element('div');
	const build = buildTable(piece);
	build(root as unknown as HTMLElement, { hide() {}, show() {}, resize() {}, remove() {} });
	return { root, build, rows: all(root, 'tr') };
}

test('the table draws its head and body, the recommended column marked, code in its own element', () => {
	const { root, build, rows } = drawn();
	expect(build.kind).toBe('table');
	expect([...root.classes]).toEqual(['piece-drawn', 'piece-table']);
	expect(rows.map((r) => r.children.map((c) => c.textContent))).toEqual([
		['', 'OVH', 'Hetzner'],
		['Preço', 'R$ 40 por mês', 'R$ 30 por mês'],
		['Disco', '80 GB em ~/dados', '160 GB']
	]);
	expect(rows[0].children.map((c) => c.tag)).toEqual(['th', 'th', 'th']);
	expect(rows.map((r) => r.children[2].classes.has('rec'))).toEqual([true, true, true]);
	expect(rows.map((r) => r.children[1].classes.has('rec'))).toEqual([false, false, false]);
	// A comparison: the first column names the rows.
	expect(rows.slice(1).map((r) => r.children[0].classes.has('key'))).toEqual([true, true]);
	expect(all(rows[2], 'code').map((c) => c.textContent)).toEqual(['~/dados']);
	expect(all(rows[0], 'strong').map((c) => c.textContent)).toEqual(['Hetzner']);
});

test('a table with a head in its first cell is no comparison', () => {
	const { rows } = drawn({ ...COMPARISON, head: [[plain('Sessão')], [plain('Estado')], [plain('Pasta')]], rec: null });
	expect(rows.flatMap((r) => r.children.filter((c) => c.classes.has('key') || c.classes.has('rec')))).toEqual([]);
});

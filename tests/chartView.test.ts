// The drawing of a grafico block, on stand-ins for its elements.

import { expect, test, vi } from 'vitest';

import { buildChart } from '../src/lib/chartView';
import { all, element, withClass } from './standIn';

function drawn(source: string) {
	const root = element('div');
	const item = { hide() {}, show() {}, resize: vi.fn(), remove() {} };
	const build = buildChart(source);
	build(root as unknown as HTMLElement, item);
	return { root, build, item, bars: withClass(root, 'bar-i') };
}

test('the chart draws its title, a bar per row with its value, the widest one marked', () => {
	const { root, build, bars } = drawn('barras testes · testes por parte\ninterface: 395\nRust: 256\nsimulador: 157');
	expect(build.kind).toBe('chart');
	expect([...root.classes]).toEqual(['piece-drawn', 'piece-chart']);
	expect(all(root, 'h4').map((h) => h.textContent)).toEqual(['testes por parte']);
	expect(bars.map((b) => [b.children[0].textContent, b.children[2].textContent])).toEqual([
		['interface', '395'],
		['Rust', '256'],
		['simulador', '157']
	]);
	const fills = withClass(root, 'fill');
	expect(fills[0].style.width).toBe('100%');
	expect(fills.map((f) => f.classes.has('max'))).toEqual([true, false, false]);
});

test('grouped bars show the group on its first bar and the series as a legend', () => {
	const { root, bars } = drawn('barras h · horas\nsemana 1 · Padaria: 20\nsemana 1 · ZEN: 10\nsemana 2 · Padaria: 18\nsemana 2 · ZEN: 12');
	expect(bars.map((b) => b.children[0].textContent)).toEqual(['semana 1', '', 'semana 2', '']);
	expect(withClass(root, 'legend')[0].textContent).toBe('PadariaZEN');
	expect(withClass(root, 'fill').map((f) => [...f.classes].filter((c) => /^s\d$/.test(c)))).toEqual([['s0'], ['s1'], ['s0'], ['s1']]);
});

test('a chart that cannot be drawn takes one row and says why', () => {
	const { root, item } = drawn('pizza\na: 1');
	expect(item.resize).toHaveBeenCalledWith(1);
	expect(root.classes.has('error')).toBe(true);
	expect(root.textContent).toBe('gráfico · não deu para desenhar: só sei desenhar barras');
});

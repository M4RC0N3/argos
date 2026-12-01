// The grafico block read as bars (spec 2026-11-04, peças ricas, slice 3), by the reading's rules:
// duck-os backend/app/terminal/pieces.py:chart.

import { expect, test } from 'vitest';

import { readChart, type Chart } from '../src/lib/chart';

const drawn = (source: string) => {
	const chart = readChart(source);
	if ('error' in chart) throw new Error(chart.error);
	return chart as Chart;
};

test('bars with a unit and a title', () => {
	const chart = drawn('barras testes · testes por parte\ninterface: 395\nRust: 256\nsimulador: 157');
	expect(chart.title).toBe('testes por parte');
	expect(chart.series).toEqual([]);
	const bars = chart.groups.flatMap((g) => g.bars);
	expect(bars.map((b) => [b.label, b.value, b.display, b.top])).toEqual([
		['interface', 395, '395', true],
		['Rust', 256, '256', false],
		['simulador', 157, '157', false]
	]);
	expect(bars[0].share).toBe(100);
	expect(bars[2].share).toBeCloseTo((157 / 395) * 100);
	expect(chart.groups.map((g) => g.name)).toEqual([null]);
});

test('no title: the unit says it', () => {
	expect(drawn('barras h\na: 2').title).toBe('em h');
	expect(drawn('barras\na: 2').title).toBe('');
});

test('numbers as he writes them', () => {
	const values = drawn('barras\na: 1.500\nb: 1,5\nc: 2.5').groups[0].bars.map((b) => [b.value, b.display]);
	expect(values).toEqual([
		[1500, '1.500'],
		[1.5, '1,5'],
		[2.5, '2.5']
	]);
	expect(drawn('barras R$ · custo\nOVH: 40\nHetzner: 30').groups[0].bars.map((b) => b.display)).toEqual(['R$ 40', 'R$ 30']);
});

test('grupo · série groups the bars, a series per color', () => {
	const chart = drawn('barras h · horas por semana\nsemana 1 · Padaria: 20\nsemana 1 · ZEN: 10\nsemana 2 · Padaria: 18\nsemana 2 · ZEN: 12');
	expect(chart.series).toEqual(['Padaria', 'ZEN']);
	expect(chart.groups.map((g) => [g.name, g.bars.map((b) => [b.label, b.series, b.top])])).toEqual([
		['semana 1', [['Padaria', 0, false], ['ZEN', 1, false]]],
		['semana 2', [['Padaria', 0, false], ['ZEN', 1, false]]]
	]);
});

test('what cannot be drawn says why', () => {
	expect(readChart('pizza\na: 1')).toEqual({ error: 'só sei desenhar barras' });
	expect(readChart('barras\na: muito')).toEqual({ error: 'a linha 2 não tem número' });
	expect(readChart('barras\nsem dois pontos')).toEqual({ error: 'a linha 2 não tem número' });
	expect(readChart('barras\na: -3')).toEqual({ error: 'a linha 2 tem número negativo' });
	expect(readChart('barras unidades')).toEqual({ error: 'não há nenhuma linha com valor' });
});

// A grafico block drawn over its rows, as the rich pieces mockup draws it (`.chart`): the title,
// then a bar per row with its label and value. Grouped bars give their group on its first bar, a
// color per series and a legend. What cannot be drawn takes one row and says why.

import { readChart } from './chart';
import type { OverlayItem } from './overlay';

/** What an overlay item over a grafico block draws. */
export function buildChart(source: string) {
	const build = (el: HTMLElement, item: OverlayItem) => {
		el.classList.add('piece-drawn', 'piece-chart');
		const chart = readChart(source);
		if ('error' in chart) {
			item.resize(1);
			el.classList.add('error');
			el.textContent = `gráfico · não deu para desenhar: ${chart.error}`;
			return;
		}
		const doc = el.ownerDocument;
		const part = (tag: string, className = '') => {
			const node = doc.createElement(tag);
			if (className) node.className = className;
			return node;
		};
		const box = part('div', 'chart');
		const head = part('div', 'head');
		const title = part('h4');
		title.textContent = chart.title;
		head.append(title);
		if (chart.series.length) {
			const legend = part('div', 'legend');
			chart.series.forEach((name, i) => {
				const entry = part('span');
				entry.append(part('i', `s${i}`), doc.createTextNode(name));
				legend.append(entry);
			});
			head.append(legend);
		}
		box.append(head);
		let bars = 0;
		for (const group of chart.groups)
			group.bars.forEach((bar, b) => {
				const line = part('div', 'bar-i');
				const label = part('span', 'label');
				label.textContent = group.name === null ? bar.label : b === 0 ? group.name : '';
				const track = part('span', 'track');
				const fill = part('i', `fill s${bar.series}${bar.top ? ' max' : ''}`);
				fill.style.width = `${bar.share}%`;
				track.append(fill);
				const value = part('b');
				value.textContent = bar.display;
				line.append(label, track, value);
				box.append(line);
				bars++;
			});
		box.style.gridTemplateRows = `auto repeat(${bars}, 1fr)`;
		el.append(box);
	};
	return Object.assign(build, { kind: 'chart' as const });
}

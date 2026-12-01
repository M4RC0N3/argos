// A grafico block read as bars (spec 2026-11-04, peças ricas, slice 3), by the rules the reading
// draws it with (duck-os backend/app/terminal/pieces.py:chart): `barras [unidade] [· título]`, then
// `rótulo: valor`, the numbers as he writes them (`1,5` and `1.500`); `grupo · série` as every
// label groups the bars, a series per color. What cannot be drawn says why.

export interface Bar {
	label: string;
	value: number;
	/** The value as written, after `R$ ` when that is the unit. */
	display: string;
	/** Its length, as a % of the longest. */
	share: number;
	series: number;
	/** The longest bar of a chart with no groups. */
	top: boolean;
}

export interface Chart {
	title: string;
	series: string[];
	groups: { name: string | null; bars: Bar[] }[];
}

const THOUSANDS = /^[1-9]\d{0,2}(?:\.\d{3})+$/;
const NUMBER = /^[+-]?\d+(?:\.\d+)?$/;

/** The number written, with a comma for its decimals and a dot for its thousands as he writes them; null for none. */
function valueOf(written: string): number | null {
	const text = written.trim();
	const plain = text.includes(',') || THOUSANDS.test(text) ? text.replaceAll('.', '').replace(',', '.') : text;
	return NUMBER.test(plain) ? Number(plain) : null;
}

export function readChart(source: string): Chart | { error: string } {
	const lines = source.replace(/\n+$/, '').split('\n');
	const [kind, ...head] = lines[0].trim().split(' ');
	if (kind !== 'barras') return { error: 'só sei desenhar barras' };
	const rest = head.join(' ');
	const cut = rest.indexOf('·');
	const unit = (cut < 0 ? rest : rest.slice(0, cut)).trim();
	const title = cut < 0 ? '' : rest.slice(cut + 1).trim();
	const rows: { label: string; value: number; written: string }[] = [];
	for (let i = 1; i < lines.length; i++) {
		if (!lines[i].trim()) continue;
		const colon = lines[i].lastIndexOf(':');
		const written = colon < 0 ? '' : lines[i].slice(colon + 1).trim();
		const value = colon < 0 ? null : valueOf(written);
		if (value === null) return { error: `a linha ${i + 1} não tem número` };
		if (value < 0) return { error: `a linha ${i + 1} tem número negativo` };
		rows.push({ label: lines[i].slice(0, colon).trim(), value, written });
	}
	if (!rows.length) return { error: 'não há nenhuma linha com valor' };
	const top = Math.max(...rows.map((r) => r.value));
	const grouped = rows.every((r) => r.label.includes(' · '));
	const series: string[] = [];
	const groups: Chart['groups'] = [];
	for (const r of rows) {
		const cut = r.label.indexOf(' · ');
		const name = grouped ? r.label.slice(0, cut) : null;
		const label = grouped ? r.label.slice(cut + 3) : r.label;
		if (grouped && !series.includes(label)) series.push(label);
		if (!groups.length || groups[groups.length - 1].name !== name) groups.push({ name, bars: [] });
		groups[groups.length - 1].bars.push({
			label,
			value: r.value,
			display: unit === 'R$' ? `R$ ${r.written}` : r.written,
			share: top ? (r.value / top) * 100 : 0,
			series: grouped ? series.indexOf(label) : 0,
			top: !grouped && r.value === top
		});
	}
	return { title: title || (unit ? `em ${unit}` : ''), series, groups };
}

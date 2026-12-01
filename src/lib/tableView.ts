// A box table drawn over its rows, as the rich pieces mockup draws it (`.cmp`): the head soft, a
// fine line between rows, the recommended column (its head cell in bold) raised, and in a
// comparison (no head in its first cell) the first column naming the rows.

import type { OverlayItem } from './overlay';
import type { Cell, Piece, Run } from './pieces';

/** A run of a cell as an element: inline code in its own, bold in its own, the rest as text. */
function runNode(doc: Document, run: Run): Node {
	if (!run.code && !run.bold) return doc.createTextNode(run.text);
	const node = doc.createElement(run.code ? 'code' : 'strong');
	node.textContent = run.text;
	return node;
}

/** What an overlay item over a table's rows draws: the table, in the reading's letters. */
export function buildTable(piece: Extract<Piece, { kind: 'table' }>) {
	const build = (el: HTMLElement, _item?: OverlayItem) => {
		el.classList.add('piece-drawn', 'piece-table');
		const doc = el.ownerDocument;
		const comparison = !piece.head[0]?.some((r) => r.text.trim());
		const row = (cells: Cell[], tag: 'th' | 'td') => {
			const tr = doc.createElement('tr');
			cells.forEach((cell, c) => {
				const td = doc.createElement(tag);
				if (c === piece.rec) td.classList.add('rec');
				if (comparison && c === 0 && tag === 'td') td.classList.add('key');
				for (const run of cell) td.append(runNode(doc, run));
				tr.append(td);
			});
			return tr;
		};
		const table = doc.createElement('table');
		table.append(row(piece.head, 'th'), ...piece.body.map((cells) => row(cells, 'td')));
		el.append(table);
	};
	return Object.assign(build, { kind: 'table' as const });
}

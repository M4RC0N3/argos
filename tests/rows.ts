// Rows as Claude Code 2.1.318 prints the reading pieces, copied from the recording, for the tests
// that read them (tests/prose.test.ts) and draw them (tests/proseView.test.ts).

import { recognize, type Cell, type Piece, type PieceLine } from '../src/lib/pieces';

/** The color of inline code, as a cell says it: the palette's 12, the Leitura theme's. */
export const CODE = (1 << 24) | 12;
const COLS = 110;

/** A row of COLS cells; the words in `bold`, `dim`, `code` and `italic` take that mark where they first appear. */
export function row(
	text: string,
	opts: { bold?: string[]; dim?: string[]; code?: string[]; italic?: string[]; wrapped?: boolean } = {}
): PieceLine {
	const chars = [...text.padEnd(COLS)];
	const marks = (words: string[] | undefined) => {
		const on = chars.map(() => false);
		for (const w of words ?? []) {
			const at = text.indexOf(w);
			for (let x = at; x < at + w.length; x++) on[x] = true;
		}
		return on;
	};
	const code = marks(opts.code);
	return {
		chars,
		bold: marks(opts.bold),
		dim: marks(opts.dim),
		fg: code.map((c) => (c ? CODE : 0)),
		...(opts.italic ? { italic: marks(opts.italic) } : {}),
		wrapped: opts.wrapped ?? false
	};
}

export const blank = () => row('');
export const words = (cell: Cell | null) => (cell ?? []).map((r) => r.text).join('');
export const only = <K extends Piece['kind']>(lines: PieceLine[], kind: K) =>
	recognize(lines).filter((p): p is Extract<Piece, { kind: K }> => p.kind === kind);
export const quote = (text: string, opts: { bold?: string[]; code?: string[]; italic?: string[] } = {}) =>
	row(`  ▎ ${text}`.trimEnd(), { ...opts, dim: ['▎'] });

/** The quote of the recording of a callout inside a list item (Claude Code 2.1.322), whole. */
export const LIST_QUOTE =
	'ao regar, a mangueira molha os três canteiros do fundo: até dez mudas novas ficam encharcadas no mesmo dia, todas juntas. Isso não se desfaz.';
/** The recommendation of the Decisão sua inside item 5 of that recording, whose line wraps. */
export const LIST_RECOMMENDATION =
	'Recomendo hoje, porque o canteiro já secou, a muda nova não aguenta mais um dia de sol e o risco de esperar é maior que o de regar agora.';
/** The quote of item 3 of that recording, whose first row ends at the terminal's last cell. */
export const LIST_QUOTE_AT_WIDTH =
	'ao regar, a mangueira molha os três canteiros do fundo: até dez mudas novas ficam encharcadas nos mesmos dias, todas juntas. Isso não se desfaz.';
/**
 * Item 1 of a numbered list as that recording prints it: the item's paragraph and its code at the
 * item's column, and its quote at the margin, its first row with the bar and its rest with none,
 * italic as the quote's text; then item 2, right under it.
 */
export const LIST_ITEM = [
	row('  1. Primeiro passo, com texto bastante para ocupar duas linhas no terminal de teste de cento e dez colunas,'),
	row('     sem dúvida.'),
	blank(),
	row('     bash /tmp/exemplo/roteiro.sh', { code: ['bash /tmp/exemplo/roteiro.sh'] }),
	blank(),
	quote('Atenção: ao regar, a mangueira molha os três canteiros do fundo: até dez mudas novas ficam encharcadas no', {
		bold: ['Atenção:'],
		italic: ['Atenção: ao regar, a mangueira molha os três canteiros do fundo: até dez mudas novas ficam encharcadas no']
	}),
	row('  mesmo dia, todas juntas. Isso não se desfaz.', { italic: ['mesmo dia, todas juntas. Isso não se desfaz.'] }),
	row('  2. Segundo passo, depois do roteiro acima.')
];

export const TIMELINE = [
	row('  - 10:37 a primeira coisa aconteceu', { bold: ['10:37 '] }),
	row('  - 10:52 a segunda, com texto bastante para quebrar numa segunda linha do terminal de teste de cento e dez', { bold: ['10:52 '] }),
	row('    colunas'),
	row('  - 29/10 a terceira, numa data', { bold: ['29/10 '] })
];
export const ATTENTION = [
	quote('Atenção: um destaque que não pode passar batido, com texto suficiente para ocupar duas linhas no terminal', { bold: ['Atenção:'] }),
	quote('de teste.')
];
export const STRIP = row('  1609 testes · 3,5 s de suíte · 0 falhas', { bold: ['1609 ', '3,5 s ', '0 '] });
export const STATE = quote('Estado: esperando · frente: teste · próximo: nada · espera: ele · prova: vi', { bold: ['Estado:'] });


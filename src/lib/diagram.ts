// The mermaid diagrams drawn in the terminal (spec 2026-11-04, peças ricas). Mermaid is bundled and
// loaded only when the first diagram shows up; each source is rendered once. The source comes from
// a model's answer, so mermaid runs strict: no scripts, no click handlers, its SVG sanitized.

import { DIAGRAM_THEME } from './theme';

/** What the renderer uses of mermaid. */
export interface MermaidLike {
	initialize(config: object): void;
	render(id: string, text: string): Promise<{ svg: string }>;
}

export type Rendered = { svg: string } | { error: true };

/**
 * The source with each row that starts with no indentation, after the first, put back on the row
 * above it: Claude Code breaks a code row too wide for the terminal at a word, and its next row starts
 * at the margin, where the diagram's own rows keep their indentation.
 */
export function joinBroken(source: string): string {
	const rows: string[] = [];
	for (const [i, row] of source.split('\n').entries()) {
		if (i > 1 && row && !/^\s/.test(row)) rows[rows.length - 1] += ` ${row}`;
		else rows.push(row);
	}
	return rows.join('\n');
}

/** How many drawn diagrams are kept: more than a screen of sessions shows at once. */
export const KEEP = 32;

export function createDiagrams(load: () => Promise<MermaidLike>) {
	const done = new Map<string, Promise<Rendered>>();
	let ready: Promise<MermaidLike> | undefined;
	let next = 0;

	const start = () =>
		(ready ??= load().then(async (mermaid) => {
			mermaid.initialize({
				startOnLoad: false,
				securityLevel: 'strict',
				theme: 'base',
				themeVariables: DIAGRAM_THEME,
				flowchart: { curve: 'basis', padding: 10 }
			});
			// Mermaid measures its labels as it draws them: the font has to be there first.
			if (typeof document !== 'undefined') await document.fonts?.ready;
			return mermaid;
		}));

	/** The source as printed, then, if mermaid refuses it, with the rows Claude Code broke put back. */
	async function draw(source: string): Promise<Rendered> {
		let mermaid: MermaidLike;
		try {
			mermaid = await start();
		} catch {
			return { error: true };
		}
		for (const text of new Set([source, joinBroken(source)])) {
			try {
				const { svg } = await mermaid.render(`argos-diagram-${next++}`, text);
				return { svg };
			} catch {
				// The next way, or the error.
			}
		}
		return { error: true };
	}

	return {
		render(source: string): Promise<Rendered> {
			let rendered = done.get(source);
			if (rendered) done.delete(source);
			else rendered = draw(source);
			// The last drawn first out: the window lives for days, and every diagram ever shown stayed.
			done.set(source, rendered);
			if (done.size > KEEP) done.delete(done.keys().next().value as string);
			return rendered;
		}
	};
}

/** The app's diagrams. */
export const diagrams = createDiagrams(() => import('mermaid').then((m) => m.default as MermaidLike));

// A mermaid diagram drawn over its block's rows, and the same diagram enlarged on a click.

import { diagrams } from './diagram';
import type { OverlayItem } from './overlay';

/** Fits mermaid's SVG to its box, keeping its proportions. */
function fit(svg: SVGSVGElement | null, align: string) {
	if (!svg) return;
	svg.removeAttribute('style');
	svg.setAttribute('width', '100%');
	svg.setAttribute('height', '100%');
	svg.setAttribute('preserveAspectRatio', `${align} meet`);
}

/**
 * The SVG with no link in it: mermaid's strict mode keeps an http(s) link a diagram's author wrote,
 * and in the window a click on it would replace the app with the page.
 */
export const unlink = (svg: string) => svg.replace(/<a\b[^>]*>/g, '').replace(/<\/a>/g, '');

/** The diagram large over the window; a click or Esc closes it. */
export function openZoom(svg: string) {
	const back = document.createElement('div');
	back.className = 'piece-zoom';
	const panel = document.createElement('div');
	panel.className = 'panel';
	panel.innerHTML = unlink(svg);
	fit(panel.querySelector('svg'), 'xMidYMid');
	back.append(panel);
	document.body.append(back);
	const key = (e: KeyboardEvent) => {
		if (e.key !== 'Escape') return;
		e.preventDefault();
		e.stopPropagation();
		close();
	};
	const close = () => {
		back.remove();
		removeEventListener('keydown', key, true);
	};
	// A press on it leaves the focus where it was, with the terminal.
	back.addEventListener('mousedown', (e) => e.preventDefault());
	back.addEventListener('click', close);
	addEventListener('keydown', key, true);
}

/** What an overlay item over a mermaid block draws: the diagram, or one row saying it has an error. */
export function buildDiagram(source: string) {
	return (el: HTMLElement, item: OverlayItem) => {
		el.classList.add('piece-diagram');
		// The drawing covers the code: a drag on it is no selection of the rows under it, and a press
		// on it leaves the focus with the terminal, for the next thing he types.
		el.addEventListener('mousedown', (e) => {
			e.preventDefault();
			e.stopPropagation();
		});
		void diagrams.render(source).then((rendered) => {
			if ('error' in rendered) {
				item.resize(1);
				el.classList.add('error');
				el.textContent = 'mermaid · diagrama com erro';
				return;
			}
			const frame = document.createElement('div');
			frame.className = 'frame';
			// Mermaid's own output, sanitized by its strict mode.
			frame.innerHTML = unlink(rendered.svg);
			fit(frame.querySelector('svg'), 'xMinYMid');
			const hint = document.createElement('span');
			hint.className = 'hint';
			hint.textContent = 'clique para ampliar';
			el.replaceChildren(frame, hint);
			el.addEventListener('click', () => openZoom(rendered.svg));
		});
	};
}

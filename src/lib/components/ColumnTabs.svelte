<script lang="ts">
	// The tabs of the chosen session, as a browser's, in a row of their own under the lens switch
	// (his call of 06/11), drawn only while the session has one. The tab on screen joins the page
	// under it; the others are their names, a hairline apart. Many shrink to a floor and the row
	// scrolls sideways, never onto a second line, keeping the tab on screen in view. What a click
	// does is `tabs.ts`.
	import { documentName } from '$lib/column';
	import type { SessionTabs } from '$lib/tabs';

	interface Props {
		tabs: SessionTabs;
		/** The id of the tab on screen; null while a lens shows. */
		onScreen: number | null;
		onShow: (id: number) => void;
		onClose: (id: number) => void;
	}

	let { tabs, onScreen, onShow, onClose }: Props = $props();

	let row: HTMLElement | undefined = $state();

	/** The room kept beside a tab brought into view, for its rounded foot. */
	const EDGE = 10;

	// A tab that comes on screen comes into view. Only the row moves: scrollIntoView would move
	// every box around it too, the sheet's included.
	$effect(() => {
		void tabs.list.length;
		const tab = onScreen === null ? null : row?.querySelector<HTMLElement>(`[data-tab="${onScreen}"]`);
		if (!row || !tab) return;
		const left = tab.offsetLeft - EDGE;
		const right = tab.offsetLeft + tab.offsetWidth + EDGE;
		if (left < row.scrollLeft) row.scrollLeft = left;
		else if (right > row.scrollLeft + row.clientWidth) row.scrollLeft = right - row.clientWidth;
	});

	/** A mouse wheel goes along the row, where a trackpad already goes by itself. */
	function wheel(e: WheelEvent) {
		if (!row || row.scrollWidth <= row.clientWidth || Math.abs(e.deltaX) >= Math.abs(e.deltaY)) return;
		row.scrollLeft += e.deltaY;
	}
</script>

<nav class="tabs" aria-label="Documentos abertos" bind:this={row} onwheel={wheel}>
	{#each tabs.list as tab (tab.id)}
		{@const name = documentName(tab)}
		<span class="tab" class:on={tab.id === onScreen} data-tab={tab.id}>
			<button class="name" aria-pressed={tab.id === onScreen} title={tab.moved ?? tab.path} onclick={() => onShow(tab.id)}>
				{name}
			</button>
			<button class="close" aria-label={`Fechar ${name}`} title="Fechar o documento" onclick={() => onClose(tab.id)}>
				<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" /></svg>
			</button>
		</span>
	{/each}
</nav>

<style lang="scss">
	// The foot of the tab on screen curves out into the page, as a browser's tab does.
	$foot: 8px;

	.tabs {
		position: relative;
		flex: none;
		display: flex;
		align-items: flex-end;
		height: 40px;
		padding: 6px 12px 0;
		overflow-x: auto;
		overflow-y: hidden;
		scrollbar-width: none;
		background: rgb(0 0 0 / 0.16);
		box-shadow: inset 0 -1px var(--line);

		&::-webkit-scrollbar {
			display: none;
		}
	}

	.tab {
		position: relative;
		display: flex;
		flex: 0 1 200px;
		align-items: center;
		gap: 4px;
		min-width: 104px;
		height: 34px;
		padding: 0 6px 0 14px;
		border-radius: 9px 9px 0 0;
		font-size: 14px;
		font-weight: 550;
		color: var(--soft);
		transition: color 0.18s;

		// The hairline between two names: none beside the tab on screen or under the pointer.
		&::before {
			content: '';
			position: absolute;
			left: 0;
			top: 9px;
			bottom: 9px;
			width: 1px;
			background: var(--line-2);
		}

		&:first-child::before,
		&.on::before,
		&.on + .tab::before,
		&:hover::before,
		&:hover + .tab::before {
			opacity: 0;
		}

		&:hover {
			color: var(--strong);
			background: rgb(255 255 255 / 0.04);
		}

		&.on {
			z-index: 1;
			color: var(--strong);
			background: var(--sheet);

			&::after {
				content: '';
				position: absolute;
				left: -$foot;
				right: -$foot;
				bottom: 0;
				height: $foot;
				pointer-events: none;
				background:
					radial-gradient(circle at 0 0, transparent #{$foot - 0.5px}, var(--sheet) $foot) left bottom / #{$foot} #{$foot} no-repeat,
					radial-gradient(circle at 100% 0, transparent #{$foot - 0.5px}, var(--sheet) $foot) right bottom / #{$foot} #{$foot} no-repeat;
			}
		}

		button {
			background: none;
			border: 0;
			color: inherit;
			cursor: pointer;
		}
	}

	.name {
		flex: 1;
		min-width: 0;
		padding: 4px 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		text-align: left;

		&:focus-visible {
			outline: none;
			text-decoration: underline;
		}
	}

	.close {
		display: grid;
		flex: none;
		padding: 4px;
		border-radius: 5px;
		color: var(--faint);

		svg {
			fill: none;
			stroke: currentColor;
			stroke-width: 1.4;
		}

		&:hover,
		&:focus-visible {
			color: var(--strong);
			background: rgb(255 255 255 / 0.07);
			outline: none;
		}
	}
</style>

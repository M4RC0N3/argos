<script lang="ts">
	// The one header of the sheet: the session, its state and what can be done with it, and on the
	// other side the lens the reading column shows; its tabs are a row of their own under it
	// (ColumnTabs). The window is dragged by it.
	import { keyName, standalone, systemFrame } from '$lib/platform';
	import { LENSES } from '$lib/column';
	import { paneState, rowActions, shownName, stateOf, waitingLine, whereLine, type RowAction } from '$lib/rail';
	import type { Lens, View } from '$lib/tabs';
	import type { SessionView } from '$lib/types';

	interface Props {
		session: SessionView | null;
		home: string;
		/** What the column shows: while a tab does, no lens is marked. */
		view: View;
		/** Whether the rail is there; without it, this header says who waits for him. */
		rail: boolean;
		waiting: number;
		/** Whether the reading column takes its width; without it there is nothing to switch. */
		column?: boolean;
		onToggleRail: () => void;
		onView: (lens: Lens) => void;
		/** One of `rowActions`, the same a right click on the session's row offers. */
		onAction: (s: SessionView, action: RowAction) => void;
	}

	let {
		session,
		home,
		view,
		rail,
		waiting,
		column = true,
		onToggleRail,
		onView,
		onAction
	}: Props = $props();

	// A standalone build has no Panorama: it reads the duck-os and the sessions' fronts.
	const lenses = $derived($standalone ? LENSES.filter((v) => v.view !== 'panorama') : LENSES);
	const at = $derived(lenses.findIndex((v) => v.view === view));
</script>

<header class="sheet-head" class:bare={!rail && !systemFrame} data-tauri-drag-region>
	<button
		class="rail-toggle"
		aria-label={rail ? 'Esconder o trilho' : 'Mostrar o trilho'}
		aria-pressed={!rail}
		title={`${rail ? 'Esconder' : 'Mostrar'} o trilho (${keyName('rail')})`}
		onclick={onToggleRail}
	>
		<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
			<rect x="1.5" y="2.5" width="13" height="11" rx="1.5" />
			<path d="M6 2.5v11" />
		</svg>
	</button>
	{#if !rail && waitingLine(waiting)}
		<span class="waits">{waitingLine(waiting)}</span>
	{/if}
	{#if session}
		<h1 class="name" title={session.title ? session.name : undefined}>{shownName(session)}</h1>
		<span class="where" title={[session.cwd, ...(session.folders ?? [])].join('\n')}
			>{whereLine(session.cwd, session.folders, home)}</span
		>
		<span class="state"><i class="dot {stateOf(session).tone}" aria-hidden="true"></i>{paneState(session)}</span>
		<div class="actions">
			{#each rowActions(session) as a (a.action)}
				<button class="word" class:danger={a.action === 'end'} onclick={() => onAction(session, a.action)}>{a.text}</button>
			{/each}
		</div>
	{:else}
		<h1 class="name quiet">Nenhuma sessão escolhida</h1>
	{/if}
	{#if column}
		<nav class="views" aria-label="O que a coluna mostra">
			<div class="switch" style:--at={at} style:--lenses={lenses.length}>
				{#if at >= 0}<i class="thumb" aria-hidden="true"></i>{/if}
				{#each lenses as v (v.view)}
					<button class:on={v.view === view} aria-pressed={v.view === view} onclick={() => onView(v.view)}>
						{v.label}
					</button>
				{/each}
			</div>
		</nav>
	{/if}
</header>

<style lang="scss">
	.sheet-head {
		flex: none;
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		height: 64px;
		padding: 0 24px 0 20px;
		white-space: nowrap;

		// With no rail the three buttons of macOS sit on the sheet; the system's frame has none.
		&.bare {
			padding-left: 84px;
		}
	}

	.rail-toggle {
		display: grid;
		flex: none;
		padding: 4px;
		background: none;
		border: 0;
		border-radius: 6px;
		color: var(--dim);
		cursor: pointer;

		svg {
			fill: none;
			stroke: currentColor;
			stroke-width: 1.2;
		}

		&:hover,
		&:focus-visible {
			color: var(--strong);
			outline: none;
		}
	}

	.waits {
		flex: none;
		font-size: 14px;
		font-weight: 550;
		color: var(--wait);
	}

	// Its own width up to the cap. It gives way only after the folder is gone (see `.where`), cut at
	// its end, down to three or four letters and the ellipsis: the rail beside always shows it whole.
	.name {
		flex: 0 1 auto;
		min-width: 3.5ch;
		max-width: 30%;
		margin: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		font-family: var(--read-title);
		font-size: 27px;
		font-weight: 500;
		line-height: 1.2;
		letter-spacing: -0.012em;
		color: var(--strong);

		&.quiet {
			font-size: 20px;
			color: var(--dim);
		}
	}

	// The first to give way, cut at its end, down to nothing; then the name. The order is the flex
	// algorithm's, not a ratio: with a basis of 0 the folder never asks for room, only grows into what
	// is left, up to its own width. While the rest fits, the line grows and the name keeps its width;
	// once the rest does not fit even with no folder, the line shrinks, and the folder, at 0 and not
	// shrinking, leaves the name the only one to give. A ratio of shrink factors would take a sliver of
	// the name with every pixel of folder, and a name a sliver short already ends in an ellipsis.
	.where {
		flex: 1 0 0;
		min-width: 0;
		max-width: max-content;
		overflow: hidden;
		text-overflow: ellipsis;
		font-family: var(--mono);
		font-size: 13px;
		color: var(--dim);
	}

	.state {
		display: flex;
		flex: none;
		align-items: center;
		gap: 8px;
		font-size: 14px;
		color: var(--soft);
	}

	.actions {
		display: flex;
		flex: none;
		gap: 14px;
		margin-left: 6px;
	}

	// Never shrinks: a box narrower than the switch would push the switch out of it, into the header's
	// padding and past the sheet's edge, which cuts it.
	.views {
		display: flex;
		flex: none;
		align-items: center;
		gap: 14px;
		margin-left: auto;
	}

	// One slot per lens, `--lenses` of them: the thumb slides over the same width. The mockup's
	// 84 px, which Pendências needs (70 px of its word in 76 crowded the thumb's edges).
	.switch {
		--slot: 84px;

		position: relative;
		flex: none;
		display: grid;
		grid-template-columns: repeat(var(--lenses), var(--slot));
		padding: 3px;
		border-radius: 10px;
		background: rgb(0 0 0 / 0.18);

		button {
			position: relative;
			z-index: 1;
			padding: 4px 0;
			background: none;
			border: 0;
			text-align: center;
			font-size: 14px;
			font-weight: 550;
			color: var(--soft);
			cursor: pointer;
			transition: color 0.18s;

			&.on,
			&:hover,
			&:focus-visible {
				color: var(--strong);
				outline: none;
			}
		}
	}

	.thumb {
		position: absolute;
		top: 3px;
		bottom: 3px;
		left: 3px;
		width: var(--slot);
		border-radius: 7px;
		background: rgb(255 255 255 / 0.09);
		box-shadow: inset 0 1px rgb(255 255 255 / 0.06);
		transform: translateX(calc(var(--at) * var(--slot)));
		transition: transform 0.34s var(--spring);
	}
</style>

<script lang="ts">
	// The central's plate, at the head of the rail in every profile: the central is special for all
	// of them. It says how the profile stands and who waits; a click on the waits line goes to the
	// next one. Closed, it offers to come back; in a profile with no central yet, it offers to open one.
	import { rowKey } from '$lib/platform';
	import { stateOf } from '$lib/rail';
	import type { SessionView } from '$lib/types';

	interface Props {
		central: SessionView | null;
		/** What it says under its name. */
		line: string;
		/** How many wait, in words; none, no line. */
		waits: string | null;
		chosen: boolean;
		onChoose: () => void;
		/** Goes to the next one that waits; null when none here can be chosen. */
		onNext: (() => void) | null;
		onResume: () => void;
		/** What it offers: open a central the profile never had, bring a closed one back, or nothing. */
		action: 'open' | 'resume' | null;
		onOpen: () => void;
		/** A right click on the plate: the menu of what can be done to the central. */
		onMenu: () => void;
	}

	let { central, line, waits, chosen, onChoose, onNext, onResume, action, onOpen, onMenu }: Props = $props();

	const tone = $derived(central ? stateOf(central).tone : 'closed');

	/** The light on the glass follows the pointer. */
	function light(e: PointerEvent) {
		const plate = e.currentTarget as HTMLElement;
		const box = plate.getBoundingClientRect();
		plate.style.setProperty('--mx', `${e.clientX - box.left}px`);
		plate.style.setProperty('--my', `${e.clientY - box.top}px`);
	}
</script>

<section class="plate" class:on={chosen} aria-label="Central" onpointermove={light}>
	<button class="head" disabled={!central} aria-current={chosen ? 'true' : undefined} onclick={onChoose}
		oncontextmenu={(e) => {
			e.preventDefault();
			if (central) onMenu();
		}}>
		<span class="top">
			<i class="dot {tone}" aria-hidden="true"></i>
			<b>Central</b>
			{#if central}<kbd>{rowKey(1)}</kbd>{/if}
		</span>
		<span class="line">{line}</span>
	</button>
	{#if action === 'resume'}
		<button class="word back" onclick={onResume}>retomar</button>
	{:else if action === 'open'}
		<button class="word back" onclick={onOpen}>abrir</button>
	{/if}
	{#if waits}
		{#if onNext}
			<button class="next" onclick={onNext}>
				{waits}
				<svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true"><path d="M6 3.5L10.5 8 6 12.5" /></svg>
			</button>
		{:else}
			<p class="next">{waits}</p>
		{/if}
	{/if}
</section>

<style lang="scss">
	.plate {
		position: relative;
		flex: none;
		overflow: hidden;
		border-radius: 14px;
		background: linear-gradient(176deg, rgb(255 255 255 / 0.15), rgb(255 255 255 / 0.055));
		box-shadow:
			inset 0 1px rgb(255 255 255 / 0.2),
			inset 0 0 0 1px rgb(255 255 255 / 0.05),
			0 14px 34px rgb(0 0 0 / 0.28);
		transition: box-shadow 0.24s var(--out);

		&.on {
			box-shadow:
				inset 0 1px rgb(255 255 255 / 0.22),
				inset 0 0 0 1px rgb(243 222 170 / 0.42),
				0 16px 40px rgb(0 0 0 / 0.34);
		}

		&::after {
			content: '';
			position: absolute;
			inset: 0;
			border-radius: inherit;
			pointer-events: none;
			background: radial-gradient(280px circle at var(--mx, 50%) var(--my, 0%), rgb(255 255 255 / 0.11), transparent 66%);
			opacity: 0;
			transition: opacity 0.22s;
		}

		&:hover::after {
			opacity: 1;
		}
	}

	button {
		position: relative;
		z-index: 1;
		background: none;
		border: 0;
		text-align: left;
		cursor: pointer;
	}

	.head {
		display: block;
		width: 100%;
		padding: 13px 14px 12px;

		&:disabled {
			cursor: default;
		}

		&:focus-visible {
			outline: 2px solid rgb(147 203 194 / 0.7);
			outline-offset: -2px;
			border-radius: 14px;
		}
	}

	.top {
		display: flex;
		align-items: center;
		gap: 9px;

		b {
			font-family: var(--read-title);
			font-size: 26px;
			font-weight: 500;
			line-height: 1.15;
			letter-spacing: -0.012em;
			color: var(--strong);
		}

		kbd {
			margin-left: auto;
		}
	}

	.line {
		display: block;
		min-height: 21px;
		margin-top: 3px;
		font-size: 14.5px;
		line-height: 1.4;
		color: #c9c3b6;
	}

	.back {
		margin: -4px 0 10px 14px;
		color: var(--strong);
	}

	.next {
		display: flex;
		align-items: center;
		width: calc(100% - 28px);
		margin: -3px 14px 12px;
		padding: 9px 0 0;
		border-top: 1px solid rgb(255 255 255 / 0.1);
		font-size: 15px;
		font-weight: 550;
		color: var(--wait);

		svg {
			margin-left: auto;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.6;
			stroke-linecap: round;
			stroke-linejoin: round;
			opacity: 0.8;
		}
	}

	button.next:focus-visible {
		outline: 2px solid rgb(147 203 194 / 0.7);
		outline-offset: 2px;
	}
</style>

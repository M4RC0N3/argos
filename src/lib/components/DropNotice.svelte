<script lang="ts">
	// What a drag over the window says, on the band at the foot of the terminal. It takes no pointer
	// and never touches Claude Code's own prompt: the drop itself is still a paste.
	// The band also says why the reading stays while a terminal in full screen scrolls: that line has
	// no image to show.
	interface Props {
		line: string;
		image?: boolean;
	}

	let { line, image = true }: Props = $props();
</script>

<p class="drop-notice" role="status">
	{#if image}
		<svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
			<rect x="3" y="4" width="14" height="12" rx="2" />
			<circle cx="7.4" cy="8.2" r="1.3" />
			<path d="M3.4 14.2l4-3.6 3 2.6 2.2-1.9 3.6 3.1" />
		</svg>
	{/if}
	{line}
</p>

<style lang="scss">
	.drop-notice {
		position: absolute;
		// Both ends: with only the start, the far edge of an absolute item is the container's.
		grid-column: 1 / 2;
		grid-row: 1 / 2;
		left: 20px;
		right: 8px;
		bottom: 14px;
		z-index: 3;
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 0;
		padding: 22px 18px;
		border-radius: 12px;
		background: rgb(47 60 58 / 0.94);
		box-shadow: inset 0 0 0 1.5px rgb(147 203 194 / 0.55);
		font-size: 15.5px;
		font-weight: 550;
		color: var(--strong);
		pointer-events: none;
		animation: rise 0.18s var(--out);

		svg {
			flex: none;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.5;
			stroke-linecap: round;
			stroke-linejoin: round;
		}
	}

	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.drop-notice {
			animation: none;
		}
	}
</style>

<script lang="ts">
	// The spine of the sheet, between the terminal and the reading column: dragged by the mouse or
	// moved by the arrow keys, and a double click gives the default back. The terminal is the element
	// before it.
	//
	// With a reading page that told its turns, a tick for each turn at the height of the "você" it
	// marks, moving with the text, and the turns off screen stacked at the ends (`textTicks`); the
	// tick of the turn on top brighter, his question in a hint beside the nearest tick, and the ticks
	// opening under the pointer as the Dock does. A press that moves at most 4 px is a click, and takes
	// the reading to the nearest turn. With nothing told, it is a plain axis. The reading column is the
	// element after it.
	//
	// While it is dragged, only a line follows the hand (`ghost`, moved by a transform, which lays out
	// nothing), and the terminal and the reading column take their widths once, when he lets go (his
	// call of 19/11: each step used to lay out the whole window and the reading column's page anew,
	// many times a second, and the Mac froze, the mouse pointer too). The arrow keys still move it a
	// step at a time.
	import type { PageReading } from '$lib/column';
	import { NUDGE_PX, clampTerminal } from '$lib/layout';
	import { dock, hereTurn, isClick, nearestTick, textTicks } from '$lib/spine';

	interface Props {
		/** What the reading page told of its turns and where it stands. */
		reading: PageReading;
		/** The session waits for him: its last turn says so. */
		waiting: boolean;
		/** The terminal's new width, while it moves. */
		onMove: (width: number) => void;
		/** A drag began or ended: the page takes the mouse back from the reading column's iframe. */
		onDragging: (dragging: boolean) => void;
		/** It stopped: the place is kept. */
		onCommit: () => void;
		onReset: () => void;
		/** A click on the spine: the reading goes to that turn. */
		onGo: (id: string) => void;
	}

	let { reading, waiting, onMove, onDragging, onCommit, onReset, onGo }: Props = $props();

	/** Where the hint stands from the spine: past it, over the reading's margin. */
	const TIP_LEFT = 40;
	const TIP_ABOVE = 14;
	const TIP_MARGIN = 10;

	let element: HTMLElement;
	let height = $state(0);
	/** Where in its width the spine was taken: it follows the hand from that point, with no jump. */
	let grip = 0;
	/** A press, until it moves past a click: where the terminal started and how wide it was then. */
	let press: { x: number; y: number; moved: boolean; left: number; width: number } | null = null;
	/** The terminal's width where the line stands, while it is dragged. */
	let target: number | null = null;
	/** How far the line stands from the spine, while it is dragged; none otherwise. */
	let ghost: number | null = $state(null);
	/** The pointer over the spine, from its top; none while it is pressed or away. */
	let pointer: number | null = $state(null);
	let origin = $state({ left: 0, top: 0 });
	let tipHeight = $state(0);

	/**
	 * Where the reading's frame starts, from the spine's top: measured again whenever the page moves,
	 * and once more when the column's arrival (it slides 14 px in on a switch) has ended, or the ticks
	 * stay where the frame was mid-slide until the next scroll.
	 */
	let frameTop = $state(0);
	function measureFrame() {
		const frame = (element?.nextElementSibling as HTMLElement | null)?.querySelector('iframe');
		frameTop = frame && element ? frame.getBoundingClientRect().top - element.getBoundingClientRect().top : 0;
	}
	$effect(() => {
		void reading.view;
		measureFrame();
		const sliding = (element?.nextElementSibling as HTMLElement | null)?.getAnimations?.({ subtree: true }) ?? [];
		if (sliding.length) void Promise.allSettled(sliding.map((a) => a.finished)).then(measureFrame);
	});
	const ys = $derived(textTicks(reading.turns, reading.view, frameTop, height));
	const here = $derived(hereTurn(reading.turns, reading.view));
	const near = $derived(pointer === null ? -1 : nearestTick(ys, pointer));
	/** The hint keeps its last words while it fades. */
	let tip = $state({ text: '', top: 0 });
	$effect(() => {
		if (near < 0 || !reading.turns[near]) return;
		const top = origin.top + ys[near] - TIP_ABOVE;
		tip = { text: reading.turns[near].ask, top: Math.min(top, window.innerHeight - tipHeight - TIP_MARGIN) };
	});

	const terminal = () => (element.previousElementSibling as HTMLElement).getBoundingClientRect();

	function moveTo(width: number, left: number) {
		onMove(clampTerminal(width, left, window.innerWidth));
	}

	function hover(e: PointerEvent) {
		const box = element.getBoundingClientRect();
		origin = { left: box.left, top: box.top };
		pointer = e.clientY - box.top;
	}

	function down(e: PointerEvent) {
		if (e.button !== 0) return;
		e.preventDefault();
		element.setPointerCapture(e.pointerId);
		const box = terminal();
		grip = e.clientX - box.right;
		press = { x: e.clientX, y: e.clientY, moved: false, left: box.left, width: box.width };
		pointer = null;
		onDragging(true);
	}

	function move(e: PointerEvent) {
		if (!element.hasPointerCapture(e.pointerId)) return hover(e);
		if (!press) return;
		if (!press.moved && isClick(e.clientX - press.x, e.clientY - press.y)) return;
		press.moved = true;
		target = clampTerminal(e.clientX - grip - press.left, press.left, window.innerWidth);
		ghost = target - press.width;
	}

	function up(e: PointerEvent) {
		if (!element.hasPointerCapture(e.pointerId)) return;
		element.releasePointerCapture(e.pointerId);
		const click = e.type === 'pointerup' && press !== null && !press.moved;
		// A drag the system took away (pointercancel) leaves the width as it was.
		const width = e.type === 'pointerup' && press?.moved ? target : null;
		press = null;
		target = null;
		ghost = null;
		if (width !== null) onMove(width);
		onDragging(false);
		if (click) {
			const turn = reading.turns[nearestTick(ys, e.clientY - element.getBoundingClientRect().top)];
			if (turn) onGo(turn.id);
		}
		onCommit();
	}

	function key(e: KeyboardEvent) {
		if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
		e.preventDefault();
		const { left, width } = terminal();
		moveTo(width + (e.key === 'ArrowLeft' ? -NUDGE_PX : NUDGE_PX), left);
		onCommit();
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
	bind:this={element}
	bind:clientHeight={height}
	class="spine"
	class:reading={ys.length > 0}
	role="separator"
	aria-orientation="vertical"
	aria-label="Divisa entre o terminal e a leitura"
	tabindex="0"
	onpointerdown={down}
	onpointermove={move}
	onpointerup={up}
	onpointercancel={up}
	onpointerleave={() => (pointer = null)}
	ondblclick={onReset}
	onkeydown={key}
>
	{#if ghost !== null}
		<i class="ghost" style:transform="translateX({ghost}px)"></i>
	{/if}
	{#each ys as y, i}
		{@const open = pointer === null ? null : dock(y - pointer)}
		<i
			class="tick"
			class:here={i === here}
			class:wait={waiting && i === ys.length - 1}
			class:lit={open?.lit}
			style:top="{y}px"
			style:transform={open && i !== here && open.scale > 1 ? `scaleX(${open.scale})` : null}
		></i>
	{/each}
</div>
{#if ys.length}
	<p
		class="tip"
		class:on={near >= 0}
		aria-hidden="true"
		bind:offsetHeight={tipHeight}
		style:left="{origin.left + TIP_LEFT}px"
		style:top="{tip.top}px"
	>
		{tip.text}
	</p>
{/if}

<style lang="scss">
	.spine {
		position: relative;
		cursor: col-resize;
		touch-action: none;

		// With turns to go to, a click is the spine's first use.
		&.reading {
			cursor: pointer;
		}

		// The axis fades at both ends: the sheet has no border here, only a line of light.
		&::after {
			content: '';
			position: absolute;
			top: 8px;
			bottom: 18px;
			left: 50%;
			width: 1px;
			background: linear-gradient(
				180deg,
				transparent,
				rgb(255 255 255 / 0.13) 6%,
				rgb(255 255 255 / 0.13) 94%,
				transparent
			);
			transition: background 0.14s;
		}

		&:hover::after,
		&:active::after,
		&:focus-visible::after {
			background: linear-gradient(
				180deg,
				transparent,
				rgb(255 255 255 / 0.3) 6%,
				rgb(255 255 255 / 0.3) 94%,
				transparent
			);
		}

		&:focus-visible {
			outline: none;
		}
	}

	// The line that follows the hand while the spine is dragged, as bright as the axis under the hand.
	.ghost {
		position: absolute;
		z-index: 40;
		top: 8px;
		bottom: 18px;
		left: 50%;
		width: 1px;
		background: rgb(255 255 255 / 0.5);
		pointer-events: none;
	}

	.tick {
		position: absolute;
		z-index: 1;
		left: 50%;
		width: 9px;
		height: 1px;
		// Its middle on the line it marks.
		margin: -0.5px 0 0 -4.5px;
		border-radius: 1px;
		background: rgb(255 255 255 / 0.28);
		transition:
			background 0.14s,
			transform 0.14s var(--out);
		pointer-events: none;

		&.wait {
			background: var(--wait);
		}

		&.here {
			background: #fff6e4;
			transform: scaleX(2.2);
		}

		&.lit {
			background: rgb(255 255 255 / 0.75);
		}
	}

	.tip {
		position: fixed;
		z-index: 30;
		max-width: 340px;
		margin: 0;
		padding: 8px 12px;
		border-radius: 9px;
		background: rgb(52 49 44 / 0.92);
		-webkit-backdrop-filter: blur(14px);
		backdrop-filter: blur(14px);
		box-shadow:
			inset 0 1px rgb(255 255 255 / 0.1),
			0 16px 40px rgb(0 0 0 / 0.5);
		font-family: var(--read-title);
		font-size: 17px;
		line-height: 1.3;
		color: var(--strong);
		pointer-events: none;
		opacity: 0;
		transform: translateY(3px);
		transition:
			opacity 0.12s,
			transform 0.16s var(--out);

		&.on {
			opacity: 1;
			transform: none;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.tick,
		.tip {
			transition: none;
		}
	}
</style>

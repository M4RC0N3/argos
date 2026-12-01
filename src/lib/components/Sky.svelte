<script lang="ts">
	// The sky behind the window. The hour's gradient paints at once, so a sky is there even with no
	// worker; the worker's two layers come over it. The clouds slide by CSS alone, one small step at a
	// time, and stop with the window hidden. Ver todas opens it through `--sky-open`, from 0 to 1.
	import { onMount } from 'svelte';

	import { settled } from '$lib/layout';
	import { skyColours, starField, type Rgb } from '$lib/sky';

	/** How much smaller than the window the sums run; the blur of scaling up is part of the look. */
	const SCALE = 0.35;
	const REFRESH_MS = 5 * 60 * 1000;
	const DRIFT_PX_PER_S = 4;
	const STEPS_PER_S = 4;
	const RESIZE_SETTLE_MS = 300;

	let base: HTMLCanvasElement;
	let stars: HTMLCanvasElement;
	let clouds: HTMLCanvasElement[] = $state([]);
	let gradient = $state('');
	let hidden = $state(false);
	let driftSeconds = $state(420);

	const css = ([r, g, b]: Rgb) => `rgb(${Math.round(r * 255)} ${Math.round(g * 255)} ${Math.round(b * 255)})`;
	const hourNow = () => {
		const now = new Date();
		return now.getHours() + now.getMinutes() / 60;
	};

	function put(canvas: HTMLCanvasElement, width: number, height: number, data: Uint8ClampedArray<ArrayBuffer>) {
		canvas.width = width;
		canvas.height = height;
		canvas.getContext('2d')?.putImageData(new ImageData(data, width, height), 0, 0);
	}

	function drawStars(hour: number, seed: number) {
		stars.width = window.innerWidth;
		stars.height = window.innerHeight;
		const context = stars.getContext('2d');
		if (!context) return;
		context.fillStyle = 'rgb(191 204 242)';
		for (const s of starField(hour, stars.width, stars.height, seed)) {
			context.globalAlpha = s.a;
			context.fillRect(s.x, s.y, 1, 1);
		}
	}

	onMount(() => {
		const seed = Math.floor(Math.random() * 1000);
		let worker: Worker | null = null;
		let last = 0;

		function refresh() {
			last = Date.now();
			const hour = hourNow();
			const [top, middle, low] = skyColours(hour);
			gradient = `linear-gradient(to top, ${css(low)}, ${css(middle)} 42%, ${css(top)})`;
			driftSeconds = window.innerWidth / DRIFT_PX_PER_S;
			drawStars(hour, seed);
			worker?.postMessage({
				hour,
				width: Math.ceil(window.innerWidth * SCALE),
				height: Math.ceil(window.innerHeight * SCALE),
				seed
			});
		}

		const stale = () => {
			hidden = document.hidden;
			if (!hidden && Date.now() - last >= REFRESH_MS) refresh();
		};

		try {
			worker = new Worker(new URL('../sky.worker.ts', import.meta.url), { type: 'module' });
			worker.onmessage = (e) => {
				const { width, height, base: sky, clouds: layer } = e.data;
				put(base, width, height, sky);
				for (const canvas of clouds) put(canvas, width, height, layer.slice());
			};
			worker.onerror = () => {
				worker?.terminate();
				worker = null;
			};
		} catch {
			worker = null;
		}

		refresh();
		const timer = setInterval(stale, REFRESH_MS);
		const resized = settled(refresh, RESIZE_SETTLE_MS);
		const onResize = () => resized.call();
		document.addEventListener('visibilitychange', stale);
		window.addEventListener('focus', stale);
		window.addEventListener('resize', onResize);
		return () => {
			clearInterval(timer);
			resized.cancel();
			worker?.terminate();
			document.removeEventListener('visibilitychange', stale);
			window.removeEventListener('focus', stale);
			window.removeEventListener('resize', onResize);
		};
	});
</script>

<div class="sky" aria-hidden="true" style:background-image={gradient}>
	<canvas class="layer" bind:this={base}></canvas>
	<canvas class="layer" bind:this={stars}></canvas>
	<div
		class="clouds"
		class:hidden
		style:animation-duration="{driftSeconds}s"
		style:animation-timing-function="steps({Math.round(driftSeconds * STEPS_PER_S)})"
	>
		<canvas bind:this={clouds[0]}></canvas>
		<canvas bind:this={clouds[1]}></canvas>
	</div>
	<i class="dim"></i>
</div>

<style lang="scss">
	.sky {
		position: fixed;
		inset: 0;
		z-index: 0;
		overflow: hidden;
		background-color: var(--void);
		transform: scale(calc(1 + 0.06 * var(--sky-open, 0)));
	}

	.layer,
	.dim {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}

	.clouds {
		position: absolute;
		inset: 0 auto 0 0;
		display: flex;
		width: 200%;
		height: 100%;
		animation-name: drift;
		animation-iteration-count: infinite;

		&.hidden {
			animation-play-state: paused;
		}

		canvas {
			width: 50%;
			height: 100%;
		}
	}

	// The working window sits a little under full light, and Ver todas lifts it.
	.dim {
		background: #000;
		opacity: calc(0.232 * (1 - var(--sky-open, 0)));
	}

	@keyframes drift {
		to {
			transform: translateX(-50%);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.clouds {
			animation: none;
		}
	}
</style>

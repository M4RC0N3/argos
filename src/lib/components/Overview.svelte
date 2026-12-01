<script lang="ts">
	// Ver todas: the sheet flies into its own card and the others come up around it. A number from 0
	// to 1 stands for the whole flight and drives paused animations, so a pinch follows the fingers,
	// a key can turn it around in the air, and nothing changes the size of a terminal. The page calls
	// `toggle` and `close`; the rail and the sheet are moved from here, by transform only.
	import { onDestroy, onMount, tick } from 'svelte';

	import {
		FLIGHT_MS,
		landingGoal,
		pinchProgress,
		stepProgress,
		wheelProgress
	} from '$lib/flight';
	import type { GesturePhase } from '$lib/column';
	import { centralLines, flightTarget, overviewCards } from '$lib/overview';
	import { profileLabel, waitingCount } from '$lib/rail';
	import type { ProfileView, SessionView } from '$lib/types';

	interface Props {
		/** The sheet and the rail, which fly; the rail may be hidden. */
		sheet: HTMLElement | undefined;
		rail: HTMLElement | undefined;
		rows: SessionView[];
		profile: string;
		/** The profiles, for the word on top. */
		profiles: ProfileView[];
		selectedKey: string | null;
		/** The last rows of a session's terminal. */
		tail: (key: string, rows: number) => string[];
		fetchLines: (ids: string[]) => Promise<Record<string, string>>;
		onChoose: (key: string) => void;
		/** The sheet is back: the keyboard goes to the terminal. */
		onClosed: () => void;
		onNew: () => void;
		/**
		 * Something else lies over the window and holds it (the company map): nothing here leaves the
		 * sheet, by key or by pinch. Two layers over one window would each write its `inert`, and the
		 * first to go would hand the keys to a terminal under the other.
		 */
		covered?: boolean;
	}

	let {
		sheet,
		rail,
		rows,
		profile,
		profiles,
		selectedKey,
		tail,
		fetchLines,
		onChoose,
		onClosed,
		onNew,
		covered = false
	}: Props = $props();

	/** How often an open grid reads the screens and the lines again. */
	const REFRESH_MS = 2000;
	const MINI_ROWS = 24;
	/** How long the sheet crosses with its card on landing. */
	const CROSSFADE_MS = 160;
	/** After a wheel of a pinch, how long with no other one means the fingers let go. */
	const LET_GO_MS = 110;

	type State = 'work' | 'flying' | 'scrub' | 'all';
	let view: State = $state('work');
	let filter = $state('');
	let lines: Record<string, string> = $state({});
	let minis: Record<string, string[]> = $state({});

	let grid: HTMLElement | undefined = $state();
	let head: HTMLElement | undefined = $state();
	let find: HTMLInputElement | undefined = $state();

	const cards = $derived(overviewCards(rows, lines, filter));
	const waits = $derived(waitingCount(rows));
	const showing = $derived(view !== 'work');

	let anims: Animation[] = [];
	let flown: HTMLElement | null = null;
	let prog = 0;
	let goal = 0;
	let frame = 0;
	let stamp = 0;
	let landing: (() => void) | null = null;
	let letGo: ReturnType<typeof setTimeout> | undefined;
	let refresher: ReturnType<typeof setInterval> | undefined;
	let gestureFrom = 0;
	/** What to do once the sheet is back. */
	let afterClose: (() => void) | null = null;

	const motion = () => !matchMedia('(prefers-reduced-motion: reduce)').matches;
	const windowOf = () => sheet?.parentElement as HTMLElement | undefined;

	function refresh() {
		const next: Record<string, string[]> = {};
		for (const s of rows) next[s.key] = tail(s.key, MINI_ROWS);
		minis = next;
		const ids = rows.flatMap((s) => (s.claude_session_id ? [s.claude_session_id] : []));
		void fetchLines(ids).then((said) => (lines = said));
	}

	function stop() {
		for (const a of anims) a.cancel();
		anims = [];
	}

	/** Lays the flight out, paused: the grid is measured where it will be, and nothing moves yet. */
	async function prep() {
		stop();
		filter = '';
		if (flown) flown.style.visibility = '';
		// Inert from here until the sheet is back: a key or a click in the air reaches no session.
		const page = windowOf();
		if (page) {
			page.inert = true;
			page.style.opacity = '';
		}
		refresh();
		await tick();
		if (!sheet || !grid) return;
		const target = flightTarget(cards, selectedKey);
		const card = target ? grid.querySelector<HTMLElement>(`[data-key="${target}"]`) : null;
		flown = card;
		const put = (el: Element, kf: Keyframe[], delay = 0, duration = FLIGHT_MS) => {
			const a = el.animate(kf, { duration, delay, fill: 'both', easing: 'linear' });
			a.pause();
			anims.push(a);
		};
		const half = FLIGHT_MS / 2;
		if (rail) {
			put(rail, [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateX(-34px) scale(.975)' }], 0, half);
		}
		if (head) {
			put(head, [{ opacity: 0, transform: 'translateY(-12px)' }, { opacity: 1, transform: 'none' }], FLIGHT_MS * 0.4, FLIGHT_MS * 0.6);
		}
		if (card) {
			card.scrollIntoView({ block: 'nearest' });
			const [a, b] = [sheet.getBoundingClientRect(), card.getBoundingClientRect()];
			const scale = b.width / a.width;
			sheet.style.transformOrigin = '0 0';
			card.style.visibility = 'hidden';
			put(sheet, [
				{ transform: 'none', clipPath: 'inset(0 0 0 0 round 16px)' },
				{
					transform: `translate(${b.left - a.left}px,${b.top - a.top}px) scale(${scale})`,
					clipPath: `inset(0 0 ${Math.max(0, a.height - b.height / scale)}px 0 round ${16 / scale}px)`
				}
			]);
			for (const other of grid.children) {
				if (other === card) continue;
				const box = other.getBoundingClientRect();
				const away = Math.hypot(box.left - b.left, box.top - b.top);
				put(
					other,
					[{ opacity: 0, transform: 'scale(.8)' }, { opacity: 1, transform: 'none' }],
					Math.min(half, 40 + away * 0.24),
					half
				);
			}
		} else {
			put(sheet, [{ opacity: 1 }, { opacity: 0 }]);
		}
	}

	function seek(to: number) {
		prog = to;
		for (const a of anims) a.currentTime = to * FLIGHT_MS;
		// On the sky alone: on the root it would restyle every terminal, every frame.
		document.querySelector<HTMLElement>('.sky')?.style.setProperty('--sky-open', String(to));
	}

	function step(ms: number) {
		frame = 0;
		const next = stepProgress(prog, goal, ms - stamp, motion());
		stamp = ms;
		seek(next);
		if (prog !== goal) frame = requestAnimationFrame(step);
		else landing?.();
	}

	function fly(to: number, done: () => void) {
		goal = to;
		landing = done;
		stamp = performance.now();
		if (!frame) frame = requestAnimationFrame(step);
	}

	function land() {
		// The card waits under the sheet, whole, and the sheet fades off it.
		if (flown) flown.style.visibility = '';
		view = 'all';
		refresher = setInterval(refresh, REFRESH_MS);
		find?.focus({ preventScroll: true });
		// Opacity, not `visibility`: the chosen terminal sets its own, and a child's beats its parent's.
		const page = windowOf();
		const gone = () => {
			if (page) page.style.opacity = '0';
			stop();
		};
		if (!page || !motion()) return gone();
		const fade = page.animate([{ opacity: 1 }, { opacity: 0 }], { duration: CROSSFADE_MS, fill: 'forwards' });
		fade.onfinish = gone;
		anims.push(fade);
	}

	function back() {
		stop();
		clearInterval(refresher);
		if (flown) flown.style.visibility = '';
		flown = null;
		view = 'work';
		const page = windowOf();
		if (page) page.inert = false;
		onClosed();
		const then = afterClose;
		afterClose = null;
		then?.();
	}

	/** The way it is going, turned around in the air. */
	function flip() {
		if (goal === 1) fly(0, back);
		else fly(1, land);
	}

	async function open() {
		if (view !== 'work' || covered) return;
		view = 'flying';
		(document.activeElement as HTMLElement | null)?.blur();
		await prep();
		seek(0);
		fly(1, land);
	}

	/** Back to the sheet, on `key` if one was chosen here. */
	export async function close(key: string | null = null, then: (() => void) | null = null) {
		if (view === 'flying' || view === 'scrub') {
			// Already in the air: it takes the choice along, and turns back if it was going to the cards.
			if (key && key !== selectedKey) onChoose(key);
			afterClose = then ?? afterClose;
			if (view === 'flying' && goal === 1) flip();
			return;
		}
		if (view !== 'all') return;
		view = 'flying';
		clearInterval(refresher);
		afterClose = then;
		if (key && key !== selectedKey) {
			onChoose(key);
			await tick();
		}
		await prep();
		seek(1);
		fly(0, back);
	}

	export function toggle() {
		if (view === 'flying') flip();
		// A pinch whose end never came: the keyboard lets it go, or the window would stay inert.
		else if (view === 'scrub') letGoNow();
		else if (view === 'work') void open();
		else if (view === 'all') void close();
	}

	export const isOpen = () => view !== 'work';

	/** A pinch takes over the flight from the side it stands on. */
	async function hold(from: number) {
		if (covered) return;
		view = 'scrub';
		clearInterval(refresher);
		await prep();
		seek(from);
	}

	function letGoNow() {
		if (view !== 'scrub') return;
		view = 'flying';
		if (landingGoal(prog)) fly(1, land);
		else fly(0, back);
	}

	/** The wheel a pinch gives where the engine sends one: the window's own, or the reading page's. */
	export function pinchWheel(deltaY: number) {
		if (view === 'work' && deltaY > 0) void hold(0);
		else if (view === 'all' && deltaY < 0) void hold(1);
		if (view !== 'scrub') return;
		cancelAnimationFrame(frame);
		frame = 0;
		seek(wheelProgress(prog, deltaY));
		clearTimeout(letGo);
		letGo = setTimeout(letGoNow, LET_GO_MS);
	}

	/** A pinch in one of its moments: the window's own, or one the reading page passed on. */
	export function gesture(phase: GesturePhase, scale: number) {
		if (phase === 'start') {
			if (view === 'work' || view === 'all') {
				gestureFrom = view === 'all' ? 1 : 0;
				void hold(gestureFrom);
			}
		} else if (phase === 'change') {
			if (view !== 'scrub') return;
			cancelAnimationFrame(frame);
			frame = 0;
			seek(pinchProgress(gestureFrom, scale));
		} else {
			letGoNow();
		}
	}

	function onWheel(e: WheelEvent) {
		if (!e.ctrlKey) return;
		e.preventDefault();
		pinchWheel(e.deltaY);
	}

	// WebKit, the window's own engine, sends a pinch as gesture events, not as a wheel with Ctrl.
	type GestureEvent = Event & { scale: number };

	const onGesture = (phase: GesturePhase) => (e: Event) => {
		e.preventDefault();
		gesture(phase, (e as GestureEvent).scale);
	};
	const onGestureStart = onGesture('start');
	const onGestureChange = onGesture('change');
	const onGestureEnd = onGesture('end');

	function onKey(e: KeyboardEvent) {
		if (view === 'scrub' && e.key === 'Escape') letGoNow();
		if (view !== 'all') return;
		if (e.key === 'Escape' && !e.metaKey) void close();
		if (e.key === 'Enter' && document.activeElement === find && cards[0]) void close(cards[0].key);
	}

	/** The light on a card follows the pointer, and the card leans toward it. */
	function lean(e: PointerEvent) {
		const card = (e.target as HTMLElement).closest<HTMLElement>('.card');
		if (!card) return;
		const box = card.getBoundingClientRect();
		const [x, y] = [e.clientX - box.left, e.clientY - box.top];
		card.style.setProperty('--mx', `${x}px`);
		card.style.setProperty('--my', `${y}px`);
		if (view === 'all' && motion()) {
			const [rx, ry] = [(y / box.height - 0.5) * -3.2, (x / box.width - 0.5) * 3.2];
			card.style.transform = `rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg) translateZ(14px)`;
		}
	}

	function stand(e: PointerEvent) {
		const card = (e.target as HTMLElement).closest<HTMLElement>('.card');
		if (card && !card.contains(e.relatedTarget as Node | null)) card.style.transform = '';
	}

	onMount(() => {
		window.addEventListener('wheel', onWheel, { passive: false });
		window.addEventListener('gesturestart', onGestureStart);
		window.addEventListener('gesturechange', onGestureChange);
		window.addEventListener('gestureend', onGestureEnd);
		window.addEventListener('keydown', onKey);
		return () => {
			window.removeEventListener('wheel', onWheel);
			window.removeEventListener('gesturestart', onGestureStart);
			window.removeEventListener('gesturechange', onGestureChange);
			window.removeEventListener('gestureend', onGestureEnd);
			window.removeEventListener('keydown', onKey);
		};
	});

	onDestroy(() => {
		cancelAnimationFrame(frame);
		clearTimeout(letGo);
		clearInterval(refresher);
		stop();
	});
</script>

<section class="overview" class:on={showing} data-view={view} aria-label="Todas as sessões" aria-hidden={!showing}>
	{#if showing}
		<header bind:this={head}>
			<h2>{profileLabel(profile, profiles)}</h2>
			<span>{rows.length} {rows.length === 1 ? 'sessão' : 'sessões'}{waits ? `, ${waits} ${waits === 1 ? 'espera' : 'esperam'} você` : ''}</span>
			<input bind:this={find} bind:value={filter} placeholder="Procurar sessão" autocomplete="off" aria-label="Procurar sessão" />
		</header>
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div class="grid" bind:this={grid} onpointermove={lean} onpointerout={stand}>
			{#each cards as c (c.key)}
				<button
					class="card"
					class:central-card={c.span === 'central'}
					class:wide={c.span === 'wide'}
					data-key={c.key}
					onclick={() => close(c.key)}
				>
					{#if c.span === 'central'}
						<span class="board">
							<span class="top"><i class="dot {c.tone}" aria-hidden="true"></i><b>{c.name === 'central' ? 'Central' : c.name}</b>{#if c.shortcut}<kbd>{c.shortcut}</kbd>{/if}</span>
							<span class="say">{c.line}</span>
							{#each centralLines(cards) as other (other.key)}
								<span class="board-line" class:quiet={other.tone !== 'waiting'}><b>{other.name}</b><span>{other.line}</span></span>
							{/each}
						</span>
					{:else}
						<span class="mini" aria-hidden="true">
							<span class="page">{#each minis[c.key] ?? [] as row, i (i)}<span>{row || ' '}</span>{/each}</span>
						</span>
						<span class="foot">
							<span class="top"><i class="dot {c.tone}" aria-hidden="true"></i><b>{c.name}</b>{#if c.shortcut}<kbd>{c.shortcut}</kbd>{/if}</span>
							<span class="now">{c.line}</span>
						</span>
					{/if}
				</button>
			{/each}
			{#if !filter}
				<button class="ghost" onclick={() => close(null, onNew)}>
					<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg>
					Nova sessão
				</button>
			{/if}
		</div>
	{/if}
</section>

<style lang="scss">
	.overview {
		position: fixed;
		inset: 0;
		z-index: 1;
		display: flex;
		flex-direction: column;
		padding: 32px 34px 22px;
		visibility: hidden;

		&.on {
			visibility: visible;
		}
	}

	header {
		flex: none;
		display: flex;
		align-items: center;
		gap: 18px;
		min-height: 40px;
		margin-bottom: 27px;

		// With no rail on screen the three buttons of macOS sit here.
		padding-top: 10px;

		h2 {
			margin: 0;
			font-family: var(--read-title);
			font-size: 38px;
			font-weight: 500;
			letter-spacing: -0.016em;
			color: var(--strong);
			text-shadow: 0 2px 24px rgb(0 0 0 / 0.35);
		}

		span {
			font-size: 15px;
			color: #d3cdc0;
			text-shadow: 0 1px 12px rgb(0 0 0 / 0.4);
		}

		input {
			width: 240px;
			margin-left: auto;
			padding: 8px 13px;
			border: 0;
			border-radius: 9px;
			outline: 0;
			background: rgb(255 255 255 / 0.1);
			-webkit-backdrop-filter: blur(20px);
			backdrop-filter: blur(20px);
			box-shadow: inset 0 1px rgb(255 255 255 / 0.12);
			font-size: 15px;
			color: var(--strong);

			&::placeholder {
				color: var(--soft);
			}
		}
	}

	.grid {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		grid-auto-rows: minmax(150px, 1fr);
		grid-auto-flow: dense;
		gap: 14px;
		padding: 4px;
		margin: -4px;
		overflow-y: auto;
		perspective: 1400px;
		scrollbar-width: none;

		&::-webkit-scrollbar {
			display: none;
		}
	}

	@media (max-width: 1400px) {
		.grid {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}

	.card {
		position: relative;
		display: flex;
		flex-direction: column;
		justify-content: flex-end;
		min-width: 0;
		min-height: 0;
		padding: 0;
		overflow: hidden;
		border: 0;
		border-radius: 16px;
		background: rgb(32 30 27 / 0.9);
		box-shadow:
			inset 0 1px rgb(255 255 255 / 0.1),
			inset 0 0 0 0.5px rgb(255 255 255 / 0.06),
			0 18px 40px rgb(0 0 0 / 0.34);
		text-align: left;
		cursor: pointer;
		transition: box-shadow 0.26s var(--out);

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

		&:hover {
			box-shadow:
				inset 0 1px rgb(255 255 255 / 0.16),
				inset 0 0 0 0.5px rgb(255 255 255 / 0.1),
				0 30px 60px rgb(0 0 0 / 0.46);

			&::after {
				opacity: 1;
			}
		}

		&:focus-visible {
			outline: 2px solid rgb(147 203 194 / 0.7);
			outline-offset: 2px;
		}

		&.wide {
			grid-column: span 2;
		}

		&.central-card {
			grid-column: span 2;
			grid-row: span 2;
			justify-content: flex-start;
			background: linear-gradient(176deg, rgb(44 42 46 / 0.62), rgb(24 22 26 / 0.68));
			-webkit-backdrop-filter: blur(28px) saturate(1.3);
			backdrop-filter: blur(28px) saturate(1.3);
			box-shadow:
				inset 0 1px rgb(255 255 255 / 0.24),
				inset 0 0 0 1px rgb(243 222 170 / 0.3),
				0 26px 56px rgb(0 0 0 / 0.4);
		}
	}

	.top {
		display: flex;
		align-items: center;
		gap: 9px;

		b {
			min-width: 0;
			overflow: hidden;
			text-overflow: ellipsis;
			white-space: nowrap;
			font-size: 16.5px;
			font-weight: 620;
			color: var(--strong);
		}

		kbd {
			margin-left: auto;
		}
	}

	.mini {
		position: absolute;
		inset: 0;
		overflow: hidden;
		pointer-events: none;
	}

	.page {
		position: absolute;
		left: 0;
		bottom: 64px;
		display: flex;
		flex-direction: column;
		width: 357%;
		padding: 0 42px;
		font-family: var(--mono);
		font-size: 15px;
		line-height: 1.42;
		white-space: pre;
		color: var(--ink);
		transform: scale(0.28);
		transform-origin: 0 100%;
	}

	.foot {
		position: relative;
		display: block;
		padding: 34px 15px 12px;
		background: linear-gradient(transparent, rgb(36 34 31 / 0.96) 42%);
	}

	.now {
		display: block;
		margin-top: 3px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 14.5px;
		line-height: 1.35;
		color: var(--soft);
	}

	.wide .now {
		color: var(--wait);
	}

	.board {
		position: relative;
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		padding: 20px 22px;

		.top b {
			font-family: var(--read-title);
			font-size: 42px;
			font-weight: 500;
			letter-spacing: -0.015em;
		}
	}

	.say {
		margin: 10px 0 16px;
		font-family: var(--read-title);
		font-size: 25px;
		line-height: 1.32;
		color: var(--strong);
	}

	.board-line {
		display: flex;
		gap: 12px;
		align-items: baseline;
		padding: 10px 0;
		border-top: 1px solid rgb(255 255 255 / 0.1);
		font-size: 15.5px;
		line-height: 1.38;
		color: var(--wait);

		b {
			flex: none;
			width: 96px;
			overflow: hidden;
			text-overflow: ellipsis;
			font-weight: 600;
			color: var(--strong);
		}

		span {
			min-width: 0;
			overflow: hidden;
			text-overflow: ellipsis;
			white-space: nowrap;
		}

		&.quiet {
			color: #cdc7ba;

			b {
				font-weight: 500;
				color: var(--ink);
			}
		}
	}

	.ghost {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 9px;
		border: 0;
		border-radius: 16px;
		background: none;
		-webkit-backdrop-filter: blur(16px);
		backdrop-filter: blur(16px);
		box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.1);
		font-size: 15px;
		font-weight: 550;
		color: #d3cdc0;
		cursor: pointer;
		transition:
			color 0.16s,
			background 0.16s;

		&:hover,
		&:focus-visible {
			color: var(--strong);
			background: rgb(255 255 255 / 0.03);
			outline: none;
		}

		svg {
			fill: none;
			stroke: currentColor;
			stroke-width: 1.5;
			stroke-linecap: round;
		}
	}
</style>

<script lang="ts">
	// The company map (slice 3.5, part D), drawn as the sample he approved on 22/11: him on the left,
	// each sector with its chief's seat, the posts of each (held or to hire) and the tasks under them,
	// then the services and the bench. It lies over the window, which stays whole underneath and
	// inert: no terminal is unmade, made or told a new size. A click on a session chooses it; the
	// page closes the map on Esc. What waits on him and what is stuck come from the background
	// process (`companyMap` only paints them).
	import { onDestroy, onMount, tick } from 'svelte';

	import { companyMap, type Cell, type MapPost, type StateLine } from '$lib/companyMap';
	import type { CompanyView } from '$lib/companyRail';
	import type { SessionView } from '$lib/types';

	interface Props {
		/** The window under the map: inert while the map is over it. */
		page: HTMLElement | undefined;
		/** The profile's word, on top. */
		title: string;
		company: CompanyView;
		rows: SessionView[];
		lines: Record<string, StateLine>;
		/** The session on screen under the map. */
		chosen: string | null;
		onChoose: (key: string) => void;
		/** A post to hire: the new session opens with its name. */
		onHire: (name: string) => void;
		/** The sectors that are on: their chief is open (part E). */
		on?: string[];
		/** Turns a sector on or off; resolves to the background process's refusal, if any. */
		onPower?: (sector: string, on: boolean) => Promise<string | null>;
		onClose: () => void;
	}

	let { page, title, company, rows, lines, chosen, onChoose, onHire, on = [], onPower, onClose }: Props = $props();

	/** The refusal of the last switch of each sector, until the next click. */
	let refused: Record<string, string> = $state({});
	async function power(sector: string, now: boolean) {
		const { [sector]: _old, ...rest } = refused;
		refused = rest;
		const why = await onPower?.(sector, now);
		if (why) refused = { ...refused, [sector]: why };
	}

	/** How often the ages are read again while the map is open. */
	const CLOCK_MS = 30_000;
	const clock = () => Math.floor(Date.now() / 1000);

	let now = $state(clock());
	let root: HTMLElement | undefined = $state();
	let tree: HTMLElement | undefined = $state();
	let wires: { d: string; soft: boolean }[] = $state([]);

	const view = $derived(companyMap(company, rows, lines, now, chosen));
	/** A chief's own row among its posts, only when someone sits there or works under it. */
	/** How many rows the tree has: he stands beside all of them. */
	const groups = $derived(view.sectors.length + (view.services.length ? 1 : 0) + 1);
	const seated = (post: MapPost | null): MapPost[] => (post && (post.holder || post.tasks.length) ? [post] : []);

	let timer: ReturnType<typeof setInterval> | undefined;
	let watcher: ResizeObserver | undefined;

	/** The tree's wires: from him to each sector, and from each sector to each of its posts. */
	function wire() {
		if (!tree) return;
		const box = tree.getBoundingClientRect();
		const at = (el: Element, side: 'left' | 'right') => {
			const r = el.getBoundingClientRect();
			return { x: (side === 'right' ? r.right : r.left) - box.left, y: r.top + 20 - box.top };
		};
		const top = tree.querySelector('.root .who');
		if (!top || getComputedStyle(top).display === 'none' || box.width < 960) {
			wires = [];
			return;
		}
		const curve = (a: { x: number; y: number }, b: { x: number; y: number }) => {
			const mid = (a.x + b.x) / 2;
			return `M${a.x},${a.y} C${mid},${a.y} ${mid},${b.y} ${b.x},${b.y}`;
		};
		const next: { d: string; soft: boolean }[] = [];
		for (const chief of tree.querySelectorAll<HTMLElement>('.chief')) {
			const soft = chief.classList.contains('aside');
			next.push({ d: curve(at(top, 'right'), at(chief, 'left')), soft });
			const team = chief.nextElementSibling;
			for (const label of team?.querySelectorAll(':scope > .post > .label') ?? []) {
				next.push({ d: curve(at(chief, 'right'), at(label, 'left')), soft });
			}
		}
		wires = next;
	}

	$effect(() => {
		void view;
		void tick().then(wire);
	});

	onMount(() => {
		// Inert from here until the map is gone: a key or a click in the air reaches no session.
		page?.toggleAttribute('inert', true);
		root?.focus({ preventScroll: true });
		timer = setInterval(() => (now = clock()), CLOCK_MS);
		if (typeof ResizeObserver !== 'undefined' && tree) {
			watcher = new ResizeObserver(wire);
			watcher.observe(tree);
		}
	});

	onDestroy(() => {
		clearInterval(timer);
		watcher?.disconnect();
		page?.toggleAttribute('inert', false);
	});
</script>

{#snippet session(c: Cell, kind: 'holder' | 'task' | 'loose')}
	<button
		type="button"
		class="s {c.tone}"
		class:holder={kind === 'holder'}
		class:chosen={c.chosen}
		data-key={c.key}
		onclick={() => onChoose(c.key)}
	>
		<span class="name"
			>{#if kind === 'task'}<small>tarefa</small>{/if}{c.name}{#if c.chosen}<small class="here">na tela</small>{/if}</span
		>
		<span class="seal">{c.seal}{#if c.asks}<small class="asks" title="Pedidos seus abertos nas Pendências do Argos">{c.asks}</small>{/if}</span>
		<span class="front"
			>{c.front}{#if c.age}<small class="age">{c.age}</small>{/if}{#if c.next}<span class="next">{c.next}</span
				>{/if}</span
		>
	</button>
{/snippet}

{#snippet seat(p: MapPost)}
	<div class="post">
		<span class="label">{p.label}</span>
		<div class="body">
			{#if p.holder}
				{@render session(p.holder, 'holder')}
			{:else}
				<button type="button" class="s hire" data-hire={p.name} title="Abrir uma sessão com este nome" onclick={() => onHire(p.name)}>
					<b>{p.name}</b> · a contratar
				</button>
			{/if}
			{#if p.tasks.length}
				<div class="tasks">
					{#each p.tasks as t (t.key)}
						{@render session(t, 'task')}
					{/each}
				</div>
			{/if}
		</div>
	</div>
{/snippet}

<div class="company-map" bind:this={root} tabindex="-1" role="region" aria-label="Mapa da empresa">
	<div class="frame">
		<header data-tauri-drag-region>
			<h1>{title}</h1>
			<span class="modes">Empresa · <b>mapa</b></span>
			<button type="button" class="back" onclick={onClose}>Voltar <kbd>esc</kbd></button>
		</header>

		<div class="tally">
			<div><strong>{view.tally.posts}</strong>postos</div>
			<div><strong>{view.tally.held}</strong>ocupados</div>
			<div><strong>{view.tally.toHire}</strong>a contratar</div>
			<div><strong>{view.tally.tasks}</strong>tarefas abertas</div>
			<div class="gold"><strong>{view.tally.waiting}</strong>esperando você</div>
			<div class="terra"><strong>{view.tally.stuck}</strong>travadas</div>
		</div>

		<div class="map" bind:this={tree}>
			<svg class="wires" aria-hidden="true">
				{#each wires as w, i (i)}
					<path d={w.d} class:soft={w.soft} />
				{/each}
			</svg>
			<div class="root" style:grid-row="1 / span {groups}"><div class="who">Você</div><div class="sub">o topo da empresa</div></div>

			{#each view.sectors as s (s.id)}
				{@const lit = on.includes(s.id)}
				<div class="chief">
					<div class="title">
						<h2>{s.label}</h2>
						{#if onPower}
							<button type="button" class="power" class:lit onclick={() => power(s.id, !lit)}>{lit ? 'Desligar' : 'Ligar'}</button>
						{/if}
					</div>
					{#if s.chief}
						<div class="seat">
							<b>chefe</b>
							{s.chief.name}{#if !s.chief.holder}
								·
								{#if lit || !onPower}
									<button type="button" class="hire" data-hire={s.chief.name} onclick={() => onHire(s.chief!.name)}
										>a contratar</button
									>
								{:else}
									<span class="off">desligado</span>
								{/if}{/if}
						</div>
					{/if}
					{#if refused[s.id]}
						<div class="refused" role="alert">{refused[s.id]}</div>
					{/if}
					<div class="counts">
						{#each s.counts as c (c.text)}<span class={c.tone ?? ''}>{c.text}</span>{/each}
					</div>
				</div>
				<div class="team">
					{#each [...seated(s.chief), ...s.posts] as p (p.name)}
						{@render seat(p)}
					{/each}
				</div>
			{/each}

			{#if view.services.length}
				<div class="chief aside">
					<h2>serviços</h2>
					<div class="what">postos que atendem todos os setores</div>
					<div class="counts">
						{#each view.serviceCounts as c (c.text)}<span class={c.tone ?? ''}>{c.text}</span>{/each}
					</div>
				</div>
				<div class="team">
					{#each view.services as p (p.name)}
						{@render seat(p)}
					{/each}
				</div>
			{/if}

			<div class="chief aside">
				<h2>bancada</h2>
				<div class="what">a central e o que você abre fora da empresa</div>
				<div class="counts">
					{#each view.bench.counts as c (c.text)}<span class={c.tone ?? ''}>{c.text}</span>{/each}
				</div>
			</div>
			<div class="team">
				<div class="post">
					<span class="label">central</span>
					<div class="body">
						{#if view.bench.post.holder}
							{@render session(view.bench.post.holder, 'holder')}
						{/if}
						{#if view.bench.post.tasks.length}
							<div class="tasks">
								<!-- A bench session is no task of a post: its row does not say it is. -->
								{#each view.bench.post.tasks as t (t.key)}
									{@render session(t, 'loose')}
								{/each}
							</div>
						{/if}
					</div>
				</div>
			</div>
		</div>

		<div class="legend">
			<span class="holder"><i></i>posto ocupado: sessão fixa do posto</span>
			<span class="hire"><i></i>posto a contratar</span>
			<span>tarefa: sessão temporária, pendurada no posto, que fecha quando acaba</span>
			<span>bancada: sessão sua, fora dos postos</span>
			<span class="gold"><i></i>espera por você</span>
			<span class="terra"><i></i>travada</span>
			<span class="teal"><i></i>andando</span>
		</div>
	</div>
</div>

<style lang="scss">
	// The colors and the measures are the approved sample's (2026-11-22-mapa-da-empresa-amostra.html).
	.company-map {
		--map-bg: #2a2825;
		--map-panel: #312e2a;
		--map-line: #4a443d;
		--map-ink: #d4cdbe;
		--map-muted: #9a917f;
		--map-faint: #6f675a;
		--map-gold: #d9b45f;
		--map-gold-bg: #3a3326;
		--map-terra: #d07a5a;
		--map-terra-bg: #3b2c25;
		--map-teal: #6fb3a8;
		position: fixed;
		inset: 0;
		// Over the window (`.window` is 2 and comes later in the page), under the menus and the dialogs.
		z-index: 5;
		overflow: auto;
		background: var(--map-bg);
		color: var(--map-ink);
		font: 14px/1.45 system-ui;
		outline: none;
	}
	.frame {
		max-width: 1320px;
		margin: 0 auto;
		padding: 34px 24px 40px;
	}
	header {
		display: flex;
		align-items: baseline;
		gap: 18px;
		flex-wrap: wrap;
		margin-bottom: 14px;
	}
	h1 {
		font: 500 26px/1.2 var(--read-title);
		margin: 0;
	}
	.modes {
		color: var(--map-muted);
		font-size: 13px;
		b {
			color: var(--map-ink);
			font-weight: 600;
		}
	}
	.back {
		margin-left: auto;
		background: none;
		border: 0;
		color: var(--map-muted);
		font: inherit;
		font-size: 13px;
		cursor: pointer;
		&:hover {
			color: var(--map-ink);
		}
		kbd {
			font: 11px var(--mono);
			color: var(--map-faint);
			margin-left: 4px;
		}
	}
	.tally {
		display: flex;
		flex-wrap: wrap;
		gap: 22px;
		margin: 0 0 22px;
		font-size: 13px;
		color: var(--map-muted);
		strong {
			font: 600 20px/1 system-ui;
			color: var(--map-ink);
			margin-right: 4px;
		}
		.gold strong {
			color: var(--map-gold);
		}
		.terra strong {
			color: var(--map-terra);
		}
	}

	.map {
		position: relative;
		display: grid;
		grid-template-columns: 110px 250px 1fr;
		column-gap: 44px;
		row-gap: 22px;
	}
	.wires {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		pointer-events: none;
		overflow: visible;
		path {
			fill: none;
			stroke: var(--map-line);
			stroke-width: 1.2;
			&.soft {
				stroke-dasharray: 3 4;
			}
		}
	}
	.root {
		grid-column: 1;
		align-self: center;
		text-align: center;
		.who {
			font: 500 22px/1.1 var(--read-title);
		}
		.sub {
			color: var(--map-muted);
			font-size: 12px;
			margin-top: 4px;
		}
	}

	.chief {
		grid-column: 2;
		align-self: start;
		background: var(--map-panel);
		border: 1px solid var(--map-line);
		border-radius: 10px;
		padding: 12px 14px;
		.title {
			display: flex;
			align-items: baseline;
			justify-content: space-between;
			gap: 8px;
		}
		h2 {
			font: 500 18px/1.2 var(--read-title);
			margin: 0 0 2px;
		}
		// The sector's switch (part E): a word, quiet off, in the chief's teal on.
		.power {
			background: none;
			border: 1px solid var(--map-line);
			border-radius: 6px;
			padding: 2px 9px;
			color: var(--map-muted);
			font: 12px system-ui;
			cursor: pointer;
			&:hover {
				color: var(--map-ink);
				border-color: var(--map-muted);
			}
			&.lit {
				color: var(--map-teal);
				border-color: var(--map-teal);
			}
		}
		.refused {
			color: var(--map-terra);
			font-size: 12px;
			margin: 2px 0 6px;
		}
		.what {
			color: var(--map-muted);
			font-size: 12px;
			margin-bottom: 8px;
		}
		.seat {
			font: 12px var(--mono);
			color: var(--map-faint);
			margin-bottom: 6px;
			b {
				font: 500 12px system-ui;
				color: var(--map-muted);
			}
			.off {
				color: var(--map-faint);
			}
			.hire {
				background: none;
				border: 0;
				padding: 0;
				color: inherit;
				font: inherit;
				cursor: pointer;
				text-decoration: underline dotted;
				text-underline-offset: 3px;
				&:hover {
					color: var(--map-ink);
				}
			}
		}
		.counts {
			font-size: 12.5px;
			display: flex;
			flex-wrap: wrap;
			gap: 4px 12px;
			.gold {
				color: var(--map-gold);
			}
			.terra {
				color: var(--map-terra);
			}
		}
		&.aside {
			background: transparent;
			border-style: dashed;
		}
	}

	.team {
		grid-column: 3;
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding-top: 4px;
		min-width: 0;
	}
	.post {
		display: grid;
		grid-template-columns: 110px 1fr;
		gap: 10px;
		align-items: start;
		> .label {
			font-size: 12.5px;
			padding-top: 7px;
			text-align: right;
		}
		> .body {
			display: flex;
			flex-direction: column;
			gap: 2px;
			min-width: 0;
		}
	}
	.s {
		display: grid;
		grid-template-columns: 196px 150px 1fr;
		gap: 12px;
		align-items: baseline;
		padding: 6px 10px;
		border: 0;
		border-radius: 7px;
		background: transparent;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		.name {
			font: 13px/1.3 var(--mono);
			overflow-wrap: anywhere;
			small {
				font: 11px system-ui;
				color: var(--map-faint);
				margin-right: 8px;
			}
			small.here {
				color: var(--map-muted);
				margin: 0 0 0 8px;
				white-space: nowrap;
			}
		}
		.seal {
			font-size: 12px;
			color: var(--map-muted);
			.asks {
				display: block;
				color: var(--map-faint);
				font-size: 11.5px;
			}
		}
		.front {
			font-size: 13px;
			min-width: 0;
			.age {
				color: var(--map-faint);
				font-size: 11.5px;
				margin-left: 8px;
			}
			.next {
				display: block;
				color: var(--map-muted);
				font-size: 12px;
			}
		}
		&:hover,
		&:focus-visible {
			outline: 1px solid var(--map-line);
			outline-offset: -1px;
		}
		&.holder {
			background: var(--map-panel);
		}
		&.chosen {
			outline: 1px solid var(--map-muted);
			outline-offset: -1px;
		}
		&.you {
			background: var(--map-gold-bg);
			.seal {
				color: var(--map-gold);
			}
		}
		// The count of his open requests keeps its own quiet ink on any row.
		&.you .seal .asks,
		&.stuck .seal .asks,
		&.moving .seal .asks {
			color: var(--map-faint);
		}
		&.stuck {
			background: var(--map-terra-bg);
			.seal {
				color: var(--map-terra);
			}
		}
		&.moving .seal {
			color: var(--map-teal);
		}
		&.quiet .name,
		&.quiet .front {
			color: var(--map-muted);
		}
		&.hire {
			display: block;
			color: var(--map-faint);
			font-size: 12.5px;
			outline: 1px dashed var(--map-line);
			outline-offset: -1px;
			b {
				font-weight: 500;
				color: var(--map-muted);
			}
			&:hover {
				color: var(--map-muted);
				outline-style: solid;
			}
		}
	}
	.tasks {
		display: flex;
		flex-direction: column;
		gap: 1px;
		margin-left: 22px;
		.s {
			grid-template-columns: 174px 150px 1fr;
			padding: 3px 10px;
			font-size: 12.5px;
			.name {
				font-size: 12px;
			}
			.front {
				font-size: 12.5px;
			}
		}
	}

	.legend {
		margin-top: 30px;
		display: flex;
		flex-wrap: wrap;
		gap: 8px 26px;
		font-size: 12.5px;
		color: var(--map-muted);
		i {
			display: inline-block;
			width: 12px;
			height: 12px;
			border-radius: 3px;
			vertical-align: -2px;
			margin-right: 6px;
		}
		.holder i {
			background: var(--map-panel);
			outline: 1px solid var(--map-line);
		}
		.hire i {
			outline: 1px dashed var(--map-line);
		}
		.gold i {
			background: var(--map-gold-bg);
			outline: 1px solid var(--map-gold);
		}
		.terra i {
			background: var(--map-terra-bg);
			outline: 1px solid var(--map-terra);
		}
		.teal i {
			outline: 1px solid var(--map-teal);
		}
	}

	@media (max-width: 960px) {
		.map {
			grid-template-columns: 1fr;
		}
		.root,
		.chief,
		.team {
			grid-column: 1;
			grid-row: auto;
		}
		.wires {
			display: none;
		}
		.post {
			grid-template-columns: 1fr;
			> .label {
				text-align: left;
				padding-top: 0;
			}
		}
		.s,
		.tasks .s {
			grid-template-columns: 1fr;
			gap: 2px;
		}
	}
</style>

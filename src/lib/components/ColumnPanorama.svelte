<script lang="ts">
	// The Panorama lens, the window's own. The shell reads the duck-os
	// and `argos_core::panorama` builds the cards: one for each front stopped on him, the one that
	// waits longest first, with his asks of it; then what moves without him; then, folded, the asks
	// no session waits on. This only draws them. Each ask is one line that opens to its words, what
	// the session recommends and its command, which takes the terminal's word by the rule the
	// Pendências do Argos use. It asks when it shows, every minute while on screen and as soon as the
	// company lines come, keeps the last answer until the next one comes, and says the duck-os down
	// in its place. One per profile.
	import { onMount, untrack } from 'svelte';

	import { actButton, actOf, copyButton, type Take } from '$lib/commandView';
	import { takeText } from '$lib/shell';
	import {
		EMPTY_RAIL,
		FRONTS_TITLE,
		MOVING_TITLE,
		NO_PANORAMA_SHELL,
		PANORAMA_EVERY,
		askTimes,
		askVerb,
		isStep,
		othersLine,
		type Panorama,
		type PanoramaRail,
		type PanoramaAsk
	} from '$lib/panorama';
	import type { Transport } from '$lib/transport';
	import { openIds, type BoardView } from '$lib/board';
	import PanoramaBoard from '$lib/components/PanoramaBoard.svelte';

	interface Props {
		/** The profile whose day it is: the chosen session's, or the rail's. */
		profile: string | null;
		transport: Transport;
		/** The rail for the rule (`railOf`): each row's name, conversation and last Estado line. */
		rail?: PanoramaRail;
		/** A row of the profile when its Pendências are the Argos's (`argosRowOf`): the asks are the argosd's. */
		argos?: string | null;
		/** The column can take a command now, as the terminal's word can; none by default. */
		takes?: boolean;
		/** A command to the chosen row's shell, as the Pendências do Argos send one. */
		onTake?: Take;
		/** The profile's board of the fronts, as argosd last sent it; none before the first. */
		board?: BoardView | null;
		/** Asks argosd for the board, with the open requests this read vouches for. */
		askBoard?: (open: string[] | null) => Promise<string | null>;
		/** Where the profile's Pendências come from (`ProfileView.pending`): only the duck-os's are vouched for. */
		pending?: string | null;
	}

	let { profile, transport, rail = EMPTY_RAIL, argos = null, takes = false, onTake, board = null, askBoard, pending = null }: Props = $props();

	let panorama = $state<Panorama | null>(null);
	let down = $state<string | null>(null);

	let alive = false;
	let asking = false;
	/** Something the read depends on changed while one was on its way: one more goes after it. */
	let again = false;
	async function ask() {
		if (!transport.panorama) {
			down = NO_PANORAMA_SHELL;
			return;
		}
		if (asking) {
			again = true;
			return;
		}
		asking = true;
		do {
			again = false;
			const got = await transport.panorama(profile, rail, argos);
			if (!alive) break;
			panorama = got.panorama;
			down = got.panorama ? null : got.down;
			// The board after each read, so his items are marked against the asks it just read.
			void askBoard?.(openIds(got.panorama, pending));
		} while (again && alive);
		asking = false;
	}

	onMount(() => {
		alive = true;
		void ask();
		const timer = setInterval(() => void ask(), PANORAMA_EVERY);
		return () => {
			alive = false;
			clearInterval(timer);
		};
	});

	// The lines of the company message came, or were refused (review of #137): the lens asks at
	// once, so "Ainda não li" never stays up to a minute.
	let read: string | undefined;
	$effect(() => {
		const now = `${rail.lines_known}|${rail.lines_refused ?? ''}|${argos ?? ''}`;
		if (read !== undefined && now !== read) untrack(() => void ask());
		read = now;
	});

	/** The buttons of a command: the terminal's word, where the rule takes the line and the shell can now, then the copy. */
	function copy(node: HTMLElement, text: string) {
		const act = takes && onTake ? actOf({ file: null, open: null, take: takeText(text) }, undefined, onTake) : null;
		if (act) node.append(actButton(document, act));
		node.append(copyButton(document, text));
	}
</script>

{#snippet box()}
	<svg class="box" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><rect x="1.5" y="1.5" width="9" height="9" rx="1.5" /></svg>
{/snippet}

{#snippet line(a: PanoramaAsk, age: boolean)}
	<li class="ask">
		<details>
			<summary>
				{@render box()}
				<span class="short">{a.short}{#if askTimes(a)}<span class="times">{askTimes(a)}</span>{/if}</span>
				<span class="verb" class:decide={a.decision}>{age ? a.asked : askVerb(a)}</span>
			</summary>
			<div class="detail">
				{#if a.title.trim().replace(/\?$/, '').trim() !== a.short}<p class="full">{a.title}</p>{/if}
				{#if a.recommendation}<p class="rec">{a.recommendation}</p>{/if}
				{#if a.command && isStep(a.command)}
					<!-- a step in an app, not a line of shell: part of the ask, with no box to copy -->
					<p class="step">{a.command}</p>
				{:else if a.command}
					<p class="command"><code>{a.command}</code><span use:copy={a.command}></span></p>
				{/if}
				<p class="from">Pedido por {a.from}, {a.asked}.</p>
			</div>
		</details>
	</li>
{/snippet}

{#if panorama}
	<div class="panorama">
		<header>
			<span class="read">Lido às {panorama.read_at}</span>
			<h1>{panorama.title}</h1>
			{#each panorama.unread as u (u)}<p class="missing">{u}</p>{/each}
		</header>
		{#if board?.sectors.length}<PanoramaBoard view={board} />{/if}
		{#if panorama.fronts.length}
			<section class="fronts" aria-label={FRONTS_TITLE}>
				<h2>{FRONTS_TITLE}</h2>
				<ol>
					{#each panorama.fronts as f, i (i)}
						<li class="card">
							<p class="clock"><b>{f.waited}</b><span>{f.unit}</span></p>
							<div class="body">
								<h3>{f.front}</h3>
								{#if f.asks.length}
									<ul>{#each f.asks as a (a.id)}{@render line(a, false)}{/each}</ul>
								{:else if f.next}
									<p class="next">{f.next}</p>
								{/if}
							</div>
						</li>
					{/each}
				</ol>
			</section>
		{/if}
		{#if panorama.moving.length}
			<section class="moving" aria-label={MOVING_TITLE}>
				<h2>{MOVING_TITLE}</h2>
				<ul>
					{#each panorama.moving as g (g.name)}
						<li><span class="what">{g.title}</span><span class="how">{g.wait ?? 'andando'}</span></li>
					{/each}
				</ul>
			</section>
		{/if}
		{#if panorama.others.length}
			<details class="others">
				<summary>{othersLine(panorama.others.length)}</summary>
				<ul>{#each panorama.others as a (a.id)}{@render line(a, true)}{/each}</ul>
			</details>
		{/if}
	</div>
{:else if down}
	<p class="line">{down}</p>
	{#if board?.sectors.length}<div class="panorama"><PanoramaBoard view={board} /></div>{/if}
{/if}

<style lang="scss">
	// Direction 2, his choice of 25/11: one card per front stopped on him, the time it waits large
	// on the left in the color of what waits, the front as its title, his asks one line each. The
	// body has the terminal's size of letter, and nothing he reads is small or faint.
	.panorama {
		height: 100%;
		overflow: auto;
		padding: 20px 24px 36px;
		font-size: 15.5px;
		line-height: 1.45;
		color: var(--ink);
	}

	header,
	section,
	.others {
		max-width: 600px;
	}

	.read {
		display: block;
		font-size: 14px;
		color: var(--soft);
	}

	h1 {
		margin: 4px 0 6px;
		font: 400 24px/1.2 var(--read-title);
		color: var(--strong);
	}

	.missing {
		margin: 4px 0 0;
		font-size: 14px;
		color: var(--danger);
	}

	h2 {
		margin: 26px 0 6px;
		font: 500 18px/1.3 var(--read-title);
		color: var(--strong);
	}

	ol,
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.card {
		display: grid;
		grid-template-columns: 58px minmax(0, 1fr);
		gap: 14px;
		padding: 12px 0;
		border-top: 1px solid var(--line);
	}

	.clock {
		margin: 0;
		text-align: right;
		color: var(--call);

		b {
			display: block;
			font: 500 30px/1 var(--read-title);
		}

		span {
			font-size: 14px;
		}
	}

	h3 {
		margin: 0 0 4px;
		font: 500 19px/1.25 var(--read-title);
		color: var(--strong);
		overflow-wrap: anywhere;
	}

	.next {
		margin: 0;
		color: var(--soft);
	}

	summary {
		display: grid;
		grid-template-columns: 16px minmax(0, 1fr) auto;
		gap: 8px;
		align-items: baseline;
		padding: 3px 0;
		cursor: pointer;
		list-style: none;

		&::-webkit-details-marker {
			display: none;
		}
	}

	.box {
		position: relative;
		top: 1px;
		fill: none;
		stroke: var(--soft);
		stroke-width: 1.3;
	}

	.short {
		overflow-wrap: anywhere;
	}

	.times {
		margin-left: 8px;
		color: var(--soft);
		white-space: nowrap;
	}

	.verb {
		font-size: 14px;
		color: var(--work);
		white-space: nowrap;

		&.decide {
			color: var(--gold);
		}
	}

	.detail {
		margin: 2px 0 8px 24px;

		p {
			margin: 4px 0 0;
		}
	}

	.rec {
		color: var(--ink);
	}

	.from {
		font-size: 14px;
		color: var(--soft);
	}

	.command {
		display: flex;
		align-items: baseline;
		gap: 10px;
		padding: 5px 8px;
		border-radius: 3px;
		background: var(--raise);

		code {
			flex: 1;
			min-width: 0;
			overflow-wrap: anywhere;
			font: 13.5px/1.4 var(--mono);
		}
	}

	.moving li {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 6px 0;
		border-top: 1px solid var(--line);

		.how {
			color: var(--soft);
			white-space: nowrap;
		}
	}

	.others {
		margin-top: 22px;

		> summary {
			display: block;
			color: var(--soft);
		}

		ul {
			margin-top: 6px;
		}

		.verb {
			color: var(--soft);
		}
	}

	.line {
		max-width: 460px;
		margin: 0;
		padding: 64px 32px 0;
		font-size: 17px;
		line-height: 1.55;
		color: var(--soft);
	}
</style>

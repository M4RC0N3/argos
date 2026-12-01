<script lang="ts">
	// The Volta lens (livro de pedidos), as the sample he approved on 26/11 ("sobre a tela do livro,
	// segue assim"): the answers he has not seen yet, each its lead under his question in a small line,
	// then his questions still without an answer, five at most and "mais N"; the seen ones folded
	// under "Já vistas". argosd builds it (`argos_core::asks::volta`), and this only draws it. It asks
	// when it shows, every minute while on screen, and soon after he types in a row of the profile
	// (at most once in `VOLTA_SETTLE`); hidden, it never asks. A click on an item chooses its row,
	// as the rail does. The session's name, ids and hashes never show here.
	import { onMount, untrack } from 'svelte';

	import {
		EMPTY_VOLTA,
		OLD_DAEMON_VOLTA,
		VOLTA_EVERY,
		VOLTA_SETTLE,
		VOLTA_SHOWN,
		labelTone,
		moreLine,
		seenLine,
		voltaTitle,
		type Volta,
		type VoltaItem
	} from '$lib/volta';

	interface Props {
		/** What argosd last sent for this profile; null before it came. */
		volta: Volta | null;
		/** The background process does not keep the book yet. */
		old?: boolean;
		/** When he last typed in each row of the profile (`inputMark`): a change asks again, soon. */
		mark?: string;
		/** Asks argosd for the Volta of this profile; it comes back through `volta`. */
		ask: () => Promise<void> | void;
		/** A click on an item: its row is chosen. */
		onSelect: (key: string) => void;
	}

	let { volta, old = false, mark = '', ask, onSelect }: Props = $props();

	let more = $state(false);
	let seenOpen = $state(false);

	const items = $derived(volta?.items ?? []);
	const shown = $derived(more ? items : items.slice(0, VOLTA_SHOWN));
	const hidden = $derived(items.length - shown.length);

	let alive = false;
	let last = 0;
	let soon: ReturnType<typeof setTimeout> | null = null;
	function go() {
		if (!alive) return;
		last = Date.now();
		void ask();
	}

	onMount(() => {
		alive = true;
		go();
		const timer = setInterval(() => {
			if (!document.hidden) go();
		}, VOLTA_EVERY);
		return () => {
			alive = false;
			clearInterval(timer);
			if (soon) clearTimeout(soon);
		};
	});

	// He typed in a row of the profile: an answer there may now be seen. Once in a while at most.
	let before: string | undefined;
	$effect(() => {
		const now = mark;
		if (before !== undefined && now !== before && !soon) {
			untrack(() => {
				soon = setTimeout(
					() => {
						soon = null;
						go();
					},
					Math.max(0, last + VOLTA_SETTLE - Date.now())
				);
			});
		}
		before = now;
	});
</script>

{#snippet item(i: VoltaItem)}
	<li>
		<button class="item" onclick={() => onSelect(i.key)}>
			{#if i.waiting}
				<span class="answer none">{i.waiting} · <span class="q">“{i.question}”</span></span>
			{:else}
				<span class="ask"><span class="hour">{i.hour}</span> {i.question}</span>
				{#if i.lead}
					<span class="answer"
						>{#if i.label}<span class="label {labelTone(i.label)}">{i.label}</span>{' '}{/if}{i.lead}</span
					>
				{/if}
			{/if}
		</button>
	</li>
{/snippet}

{#if old}
	<p class="line">{OLD_DAEMON_VOLTA}</p>
{:else if volta}
	<div class="volta">
		<h1>{voltaTitle(volta.title_count)}</h1>
		{#if volta.title_count === 0}
			<p class="empty">{EMPTY_VOLTA}</p>
		{/if}
		{#if shown.length}
			<ol class="items">
				{#each shown as i (i.id)}{@render item(i)}{/each}
			</ol>
		{/if}
		{#if hidden > 0}
			<button class="more" onclick={() => (more = true)}>{moreLine(hidden)}</button>
		{/if}
		{#if volta.seen.length}
			<button class="folded" aria-expanded={seenOpen} onclick={() => (seenOpen = !seenOpen)}>
				<svg class:open={seenOpen} viewBox="0 0 10 10" width="10" height="10" aria-hidden="true">
					<path d="M3 2l4 3-4 3" />
				</svg>{seenLine(volta.seen.length)}
			</button>
			{#if seenOpen}
				<ol class="items seen">
					{#each volta.seen as i (i.id)}{@render item(i)}{/each}
				</ol>
			{/if}
		{/if}
	</div>
{/if}

<style lang="scss">
	// The approved sample of 26/11: his question small and grey over the answer's lead, in the
	// reading face, two lines at most; what still waits in terracota, one line.
	.volta {
		height: 100%;
		overflow: auto;
		padding: 18px 24px 36px;
		font: 15.5px/1.45 var(--ui);
		color: var(--ink);
	}

	h1 {
		margin: 2px 0 10px;
		font: 500 13px/1.2 var(--ui);
		letter-spacing: 0.08em;
		color: var(--strong);
	}

	.empty {
		margin: 0;
		padding: 12px 0;
		border-top: 1px solid var(--line);
		color: var(--soft);
	}

	ol {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	button {
		display: block;
		width: 100%;
		margin: 0;
		border: 0;
		border-top: 1px solid var(--line);
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}

	.item {
		padding: 12px 0;
	}

	.ask {
		display: block;
		margin-bottom: 3px;
		overflow: hidden;
		font-size: 13px;
		color: var(--faint);
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.hour {
		color: var(--soft);
	}

	.answer {
		display: -webkit-box;
		overflow: hidden;
		font: 400 16.5px/1.4 var(--read-title);
		color: var(--strong);
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;

		&.none {
			display: block;
			overflow: hidden;
			font: 14.5px/1.45 var(--ui);
			color: var(--call);
			white-space: nowrap;
			text-overflow: ellipsis;
		}
	}

	.q {
		color: var(--soft);
	}

	.label {
		margin-right: 4px;
		font: 500 13px var(--ui);

		&.gold {
			color: var(--gold);
		}

		&.work {
			color: var(--work);
		}

		&.call {
			color: var(--call);
		}

		&.soft {
			color: var(--soft);
		}
	}

	.more,
	.folded {
		padding: 10px 0;
		font-size: 14px;
		color: var(--soft);
	}

	.folded svg {
		margin-right: 6px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.3;
		transition: transform 0.15s var(--out);

		&.open {
			transform: rotate(90deg);
		}
	}

	.seen {
		opacity: 0.6;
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

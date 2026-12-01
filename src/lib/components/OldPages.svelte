<script lang="ts">
	// The band of old pages over the chosen terminal, as the sample he approved on 27/11
	// (`tests/harness/old-pages-sample.html`): opened by a wheel up at the top of the terminal's 200
	// lines, it asks argosd for one page at a time and draws each as prose, never into the xterm.
	// A wheel up at its top asks the page before; up to `LIVE_PAGES` stay, and the one farthest
	// away lets its entries go and comes back by its cursor when he scrolls to it; a wheel down at
	// its bottom, or a click on its edge, closes it, and every page goes with it. A page that left is
	// read at his scroll only, never at the band's own, so one let go in sight never brings itself back.
	// A click in its text that selects nothing gives the keys back to the terminal; with text
	// selected, Cmd+C copies it, and the next key closes the band. The keys never
	// come here: they stay with the terminal, and a key he types closes the band (`Terminals`).
	import { onDestroy, onMount, tick } from 'svelte';
	import { get } from 'svelte/store';
	import type { SessionsStore } from '$lib/stores/sessions';
	import { BAD_REQUEST } from '$lib/pendingList';
	import {
		BACK,
		CUT,
		EDGE,
		LOADING,
		NONE,
		NOT_ARRIVED,
		OLD_DAEMON,
		PAGE_WAIT_MS,
		START,
		WHO,
		answers,
		asking,
		blocks,
		closesFromBand,
		emptyBand,
		goneLine,
		nextAsk,
		pageNumber,
		pageTitle,
		when,
		withPage,
		type Band,
		type Page
	} from '$lib/oldPages';

	interface Props {
		store: SessionsStore;
		/** The chosen row: the band lives as long as it stays chosen. */
		rowKey: string;
		onClose: () => void;
		/** A click in the band that selected nothing: the keys go back to the terminal. */
		onKeysBack?: () => void;
	}

	let { store, rowKey, onClose, onKeysBack }: Props = $props();

	// svelte-ignore state_referenced_locally
	let band = $state<Band>(emptyBand(rowKey));
	let error = $state<string | null>(null);
	let box: HTMLDivElement | undefined = $state();
	/** The cursor of the ask on its way (null, the newest); undefined with none. */
	let asked: number | null | undefined = undefined;
	/** The last page the store had, so one from before this band is never taken for an answer. */
	// The store is the window's one, for the band's whole life.
	// svelte-ignore state_referenced_locally
	let seen: Page | null = get(store).oldPage;
	let first = true;
	/**
	 * Where the band last put its own scroll (`keep`, the first page): a scroll event that finds it
	 * there is the band's, however late the engine hands it over (WebKit does), never his.
	 */
	let placed: number | null = null;
	/** Each ask's number: a page or a timeout of an earlier one changes nothing. */
	let ticket = 0;
	/** The wait of the ask on its way for its page, cleared when the band leaves. */
	let wait: ReturnType<typeof setTimeout> | undefined;
	onDestroy(() => clearTimeout(wait));

	/** Moves the band's scroll by itself, never read as his scroll. */
	function scrollBy(dy: number) {
		if (!box || !dy) return;
		box.scrollTop += dy;
		placed = box.scrollTop;
	}

	const slotId = (before: number | null) => (before === null ? 'newest' : String(before));

	/** The element he is reading: the first one whose bottom is below the band's top, with where it is. */
	function anchor(): { id: string; top: number } | null {
		if (!box) return null;
		const top = box.getBoundingClientRect().top;
		for (const el of box.querySelectorAll<HTMLElement>('[data-slot]')) {
			const r = el.getBoundingClientRect();
			if (r.bottom > top) return { id: el.dataset.slot!, top: r.top - top };
		}
		return null;
	}

	/** What he was reading stays where it was, whatever came or went above it. */
	function keep(at: { id: string; top: number } | null) {
		if (!box || !at) return;
		const el = box.querySelector<HTMLElement>(`[data-slot="${at.id}"]`);
		if (el) scrollBy(el.getBoundingClientRect().top - box.getBoundingClientRect().top - at.top);
	}

	async function take(page: Page) {
		if (page.key !== rowKey || asked === undefined || !answers(page, asked)) return;
		clearTimeout(wait);
		const at = anchor();
		band = withPage(band, asked, page);
		asked = undefined;
		error = null;
		await tick();
		if (!box) return;
		if (first) {
			// The first page opens at its bottom, right above the terminal's lines.
			first = false;
			scrollBy(box.scrollHeight - box.scrollTop);
		} else keep(at);
	}

	/** The ask `mine` ends without a page: the band stops waiting and says why. */
	function failed(mine: number, why: string) {
		if (mine !== ticket || asked === undefined) return;
		asked = undefined;
		band = { ...band, loading: false };
		error = why;
	}

	async function load(before: number | null) {
		if (band.loading || asked !== undefined) return;
		const mine = ++ticket;
		asked = before;
		band = asking(band);
		error = null;
		const refused = await store.listPages(rowKey, before);
		if (refused !== null) return failed(mine, refused === BAD_REQUEST ? OLD_DAEMON : refused);
		// argosd sends the page before its yes, but the two come by different ways: a page that
		// never comes (one that did not read, another row's) must not hold the band forever.
		clearTimeout(wait);
		wait = setTimeout(() => failed(mine, NOT_ARRIVED), PAGE_WAIT_MS);
	}

	// svelte-ignore state_referenced_locally
	const unsubscribe = store.subscribe((s) => {
		if (!s.oldPage || s.oldPage === seen) return;
		seen = s.oldPage;
		void take(s.oldPage);
	});
	onDestroy(unsubscribe);

	onMount(() => {
		void load(null);
	});

	function onwheel(e: WheelEvent) {
		if (!box) return;
		if (e.deltaY < 0 && box.scrollTop <= 0) {
			const next = nextAsk(band);
			if (next) void load(next.before);
		} else if (e.deltaY > 0 && box.scrollTop + box.clientHeight >= box.scrollHeight - 2) onClose();
	}

	/**
	 * A page that left comes back by its cursor once he scrolls to it, and the one farthest from it
	 * goes. Read at his scroll only, never the band's own (`placed`): with every page in sight, a
	 * page brought back would let another go in sight, which would come back at once, and so on.
	 */
	function onscroll() {
		if (!box) return;
		if (placed !== null && Math.abs(box.scrollTop - placed) < 1) return;
		placed = null;
		if (band.loading || asked !== undefined) return;
		const view = box.getBoundingClientRect();
		for (const el of box.querySelectorAll<HTMLElement>('.gone')) {
			const r = el.getBoundingClientRect();
			if (r.bottom > view.top && r.top < view.bottom) {
				const before = el.dataset.before ?? '';
				void load(before === '' ? null : Number(before));
				return;
			}
		}
	}


	/** A click that selected nothing gives the keys back to the terminal; the edge's click closes. */
	function onpointerup(e: PointerEvent) {
		if ((e.target as Element | null)?.closest('.edge')) return;
		if (window.getSelection()?.isCollapsed ?? true) onKeysBack?.();
	}

	/** A key with the keys nowhere (text selected in the band) closes it; Cmd+C copies first. */
	function onkeydown(e: KeyboardEvent) {
		const at = document.activeElement;
		if (at && at !== document.body && !box?.contains(at)) return;
		if (closesFromBand(e)) onClose();
	}
</script>

<svelte:window {onkeydown} />

<div class="old-pages" bind:this={box} {onwheel} {onscroll} {onpointerup} role="log" aria-label="Mensagens antigas">
	{#if band.loading}
		<p class="note">{LOADING}</p>
	{:else if band.older === null && band.slots.length}
		<p class="note">{START}</p>
	{/if}
	{#each band.slots as slot, i (slotId(slot.before))}
		{#if slot.entries}
			<section class="page" data-slot={slotId(slot.before)}>
				<div class="head">
					<b>{pageTitle(pageNumber(band, i))}</b>
					<span>{when(slot.entries[0].at)} · {slot.entries.length} {slot.entries.length === 1 ? 'mensagem' : 'mensagens'}</span>
				</div>
				{#each slot.entries as entry (entry.n)}
					<div class="turn" class:him={entry.who === 'him'}>
						<p class="who">{WHO[entry.who]}</p>
						{#each blocks(entry.text) as block, b (b)}
							{#if block.kind === 'code'}
								<pre>{block.text}</pre>
							{:else}
								<p>{#each block.runs as run, r (r)}{#if run.code}<code>{run.text}</code>{:else if run.bold}<strong>{run.text}</strong>{:else}{run.text}{/if}{/each}</p>
							{/if}
						{/each}
						{#if entry.cut === true}
							<p class="cut">{CUT}</p>
						{/if}
					</div>
				{/each}
			</section>
		{:else}
			<div class="gone" data-slot={slotId(slot.before)} data-before={slot.before ?? ''}>{goneLine(pageNumber(band, i))}</div>
		{/if}
	{/each}
	{#if !band.loading && !band.slots.length && band.older === null && !error}
		<p class="note">{NONE}</p>
	{/if}
	{#if error}
		<p class="note error" role="status">{error}</p>
	{/if}
	<button type="button" class="edge" data-slot="edge" title={BACK} onclick={onClose}><span>{EDGE}</span></button>
</div>

<style lang="scss">
	.old-pages {
		position: absolute;
		inset: 6px 8px 12px 24px;
		z-index: 20;
		overflow-y: auto;
		overscroll-behavior: contain;
		padding: 14px 18px 4px 0;
		background: var(--sheet);
		font-family: var(--ui);
		color: var(--ink);
	}

	.page {
		margin: 0 0 10px;
		padding: 16px 18px 10px;
		background: var(--raise);
		border-radius: 10px;
	}

	.head {
		display: flex;
		gap: 12px;
		align-items: baseline;
		margin: 0 0 12px;
		font-size: 12.5px;
		color: var(--faint);

		b {
			font: 500 16px/1.2 var(--read-title);
			color: var(--strong);
			letter-spacing: -0.005em;
		}
	}

	.turn {
		margin: 0 0 14px;

		p {
			margin: 0 0 6px;
			font-size: 14.5px;
			line-height: 1.55;
			white-space: pre-line;
			overflow-wrap: anywhere;
		}

		.who {
			margin: 0 0 3px;
			font-size: 12px;
			color: var(--faint);
		}

		&.him .who {
			color: var(--work);
		}

		&.him p:not(.who) {
			color: var(--strong);
		}

		// As specific as the line above, and after it: his entry's mark stays faint.
		p.cut,
		&.him p.cut {
			margin: 2px 0 0;
			font-size: 12px;
			color: var(--faint);
		}

		code,
		pre {
			font-family: var(--mono);
			font-size: 13.5px;
			color: var(--strong);
		}

		pre {
			margin: 0 0 6px;
			white-space: pre-wrap;
			overflow-wrap: anywhere;
		}
	}

	.gone {
		margin: 8px 0;
		padding: 10px 14px;
		border: 1px dashed var(--line-2);
		border-radius: 10px;
		font-size: 13px;
		color: var(--faint);
	}

	.note {
		margin: 0;
		padding: 10px 0 14px;
		text-align: center;
		font-size: 13px;
		color: var(--faint);

		&.error {
			color: var(--wait);
		}
	}

	.edge {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		margin: 14px 0 12px;
		padding: 0;
		border: 0;
		background: none;
		font: 12.5px var(--ui);
		color: var(--faint);
		cursor: pointer;

		&::before,
		&::after {
			content: '';
			flex: 1;
			height: 1px;
			background: var(--line-2);
		}

		&:hover {
			color: var(--soft);
		}
	}
</style>

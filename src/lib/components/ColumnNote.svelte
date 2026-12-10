<script lang="ts">
	// A note (`.md`) in a tab of the reading column, read by the shell and drawn by the window
	// itself, with no frame and nothing asked of the duck-os (step 5 of the accelerated order; the
	// body in Newsreader, his choice of 28/11, ~22:1x: "pode seguir com o recomendado, o que achar
	// melhor"). The shell reads the note once, with the folders of the session whose tab this is,
	// and the core turns it into typed blocks (`argos_core::note`): every block and span here is an
	// element of the page's own, and nothing from the note is ever set as markup. A note the shell
	// says is out of the session's reach goes back to the duck-os page (`onElsewhere`); any other
	// refusal is said in a line. The blocks live only while this tab is on screen.
	import { onMount } from 'svelte';

	import type { Link } from '$lib/links';
	import {
		alignOf,
		editorUrl,
		missingWiki,
		NO_NOTE_SHELL,
		NOTE_OUTSIDE,
		noteLink,
		type Note,
		type NoteBlock,
		type NoteLinkTo,
		type NoteSpan
	} from '$lib/note';
	import type { Transport } from '$lib/transport';

	interface Props {
		/** The note, as the shell found it on disk. */
		path: string;
		/** The folder of the session whose tab this is, and the ones it has beyond it. */
		cwd: string;
		folders: string[];
		/** The profile the session is of, which says its reach where its folder is of several. */
		profile?: string;
		transport: Transport;
		/** A link for the window to open: another note, a file, a web address, the Finder, the editor. */
		onLink: (link: Link) => void;
		/** The note's title, for the tab's name. */
		onTitle: (title: string) => void;
		/** The shell will not read this note: the duck-os page shows it. */
		onElsewhere: () => void;
	}

	let { path, cwd, folders, profile, transport, onLink, onTitle, onElsewhere }: Props = $props();

	let note: Note | null = $state(null);
	let refusal: string | null = $state(null);
	let page: HTMLElement | undefined = $state();
	/** The code block whose "copiar" was just pressed, by its place. */
	let copied: string | null = $state(null);

	onMount(() => {
		let alive = true;
		if (!transport.document) {
			refusal = NO_NOTE_SHELL;
			return;
		}
		void transport.document(path, cwd, folders, profile).then((got) => {
			// The tab left while the shell read: nothing of it is kept.
			if (!alive) return;
			if (got.note) {
				note = got.note;
				if (got.note.title) onTitle(got.note.title);
			} else if (got.error === NOTE_OUTSIDE) onElsewhere();
			else refusal = got.error ?? NO_NOTE_SHELL;
		});
		return () => {
			alive = false;
		};
	});

	/** A click on a link of the note: a heading of it scrolls here, the rest goes to the window. */
	function follow(to: NoteLinkTo) {
		if (to.kind === 'anchor') {
			page?.querySelector(`[data-heading="${CSS.escape(to.id)}"]`)?.scrollIntoView({ block: 'start' });
			return;
		}
		const link = noteLink(to, path, note?.wikis);
		if (link) onLink(link);
	}

	function copy(text: string, at: string) {
		void navigator.clipboard?.writeText(text).then(() => {
			copied = at;
			setTimeout(() => {
				if (copied === at) copied = null;
			}, 1500);
		});
	}

	const external = (to: NoteLinkTo) => to.kind === 'web';
	const wiki = (to: NoteLinkTo) => to.kind === 'wiki';
	const missing = (to: NoteLinkTo) => missingWiki(to, note?.wikis);
	const heading = (level: number) => `h${Math.min(Math.max(level, 1), 6)}`;
</script>

{#snippet spans(list: NoteSpan[])}
	{#each list as span, i (i)}
		{#if span.kind === 'text'}{span.text}{:else if span.kind === 'code'}<code>{span.text}</code
			>{:else if span.kind === 'strong'}<strong>{@render spans(span.spans)}</strong
			>{:else if span.kind === 'emphasis'}<em>{@render spans(span.spans)}</em
			>{:else if span.kind === 'strike'}<s>{@render spans(span.spans)}</s
			>{:else if span.kind === 'link'}<!-- svelte-ignore a11y_missing_attribute: no href on purpose, so no middle click or drag takes an address out of the page; role and Enter keep it a link --><a
				role="link"
				tabindex="0"
				title={span.to.kind === 'web' ? span.to.url : missing(span.to) ? 'Nenhuma nota com esse nome' : undefined}
				draggable="false"
				class:wiki={wiki(span.to)}
				class:missing={missing(span.to)}
				class:web={external(span.to)}
				onclick={(e) => {
					// The window decides where it opens: the page itself never navigates, and no link
					// has an address (`href`) a middle click or a drag could take out of it.
					e.preventDefault();
					follow(span.to);
				}}
				onkeydown={(e) => {
					if (e.key !== 'Enter') return;
					e.preventDefault();
					follow(span.to);
				}}
				onauxclick={(e) => e.preventDefault()}
				>{@render spans(span.spans)}{#if external(span.to)}<svg viewBox="0 0 12 12" aria-hidden="true"
						><path
							d="M4.5 2.5h5v5M9.5 2.5L3 9"
							fill="none"
							stroke="currentColor"
							stroke-width="1.2"
							stroke-linecap="round"
						/></svg
					>{/if}</a
			>{:else if span.kind === 'break'}<br />{/if}
	{/each}
{/snippet}

{#snippet blocks(list: NoteBlock[], at: string)}
	{#each list as block, i (i)}
		{#if block.kind === 'heading'}
			<svelte:element this={heading(block.level)} data-heading={block.id}
				>{@render spans(block.spans)}</svelte:element
			>
		{:else if block.kind === 'paragraph'}
			<p>{@render spans(block.spans)}</p>
		{:else if block.kind === 'list'}
			{@const tasks = block.items.some((item) => item.task !== null)}
			{#if block.start !== null}
				<ol start={block.start}>
					{#each block.items as item, j (j)}
						<li>{@render blocks(item.blocks, `${at}.${i}.${j}`)}</li>
					{/each}
				</ol>
			{:else}
				<ul class:tasks>
					{#each block.items as item, j (j)}
						<li class:task={item.task !== null} class:done={item.task === true}>
							{#if item.task !== null}
								<svg class="box" viewBox="0 0 14 14" aria-hidden="true">
									{#if item.task}
										<rect x="1" y="1" width="12" height="12" rx="3" class="checked" />
										<path d="M4 7.2l2 2 4-4.4" class="tick" />
									{:else}
										<rect x="1" y="1" width="12" height="12" rx="3" class="open" />
									{/if}
								</svg>
							{/if}
							<div class="item">{@render blocks(item.blocks, `${at}.${i}.${j}`)}</div>
						</li>
					{/each}
				</ul>
			{/if}
		{:else if block.kind === 'code'}
			<div class="code">
				<div class="bar">
					<span>{block.lang ?? ''}</span>
					<button type="button" onclick={() => copy(block.text, `${at}.${i}`)}
						>{copied === `${at}.${i}` ? 'copiado' : 'copiar'}</button
					>
				</div>
				<pre><code>{block.text}</code></pre>
			</div>
		{:else if block.kind === 'quote'}
			<blockquote>{@render blocks(block.blocks, `${at}.${i}`)}</blockquote>
		{:else if block.kind === 'callout'}
			<div class="callout {block.tone}">
				<svg viewBox="0 0 16 16" aria-hidden="true">
					{#if block.tone === 'call'}
						<path d="M8 2.2l6 10.6H2z" class="stroke" stroke-linejoin="round" />
						<path d="M8 6.6v3" class="stroke" stroke-linecap="round" />
						<circle cx="8" cy="11.3" r=".85" fill="currentColor" />
					{:else if block.tone === 'gold'}
						<circle cx="8" cy="8" r="6.3" class="stroke" />
						<path d="M6.3 6.3a1.8 1.8 0 1 1 2.4 1.7c-.5.2-.7.6-.7 1v.4" class="stroke" stroke-linecap="round" />
						<circle cx="8" cy="11.4" r=".85" fill="currentColor" />
					{:else}
						<circle cx="8" cy="8" r="6.3" class="stroke" />
						<path d="M8 7.2v3.6" class="stroke" stroke-linecap="round" />
						<circle cx="8" cy="5" r=".9" fill="currentColor" />
					{/if}
				</svg>
				<span class="label">{block.label}</span>
				<div class="body">{@render blocks(block.blocks, `${at}.${i}`)}</div>
			</div>
		{:else if block.kind === 'table'}
			<div class="table">
				<table>
					<thead>
						<tr>
							{#each block.head as cell, j (j)}<th style:text-align={alignOf(block.align[j])}
									>{@render spans(cell)}</th
								>{/each}
						</tr>
					</thead>
					<tbody>
						{#each block.rows as row, j (j)}
							<tr>
								{#each row as cell, k (k)}<td style:text-align={alignOf(block.align[k])}
										>{@render spans(cell)}</td
									>{/each}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else if block.kind === 'rule'}
			<hr />
		{/if}
	{/each}
{/snippet}

<div class="pane">
	<header>
		<span class="where" title={path}>{path}</span>
		<button type="button" class="word" title="Mostrar no Finder" onclick={() => onLink({ kind: 'reveal', path })}
			>Finder</button
		>
		<button type="button" class="word" onclick={() => onLink({ kind: 'url', url: editorUrl(path) })}
			>Abrir no VS Code</button
		>
	</header>
	{#if note}
		<article class="note" bind:this={page}>{@render blocks(note.blocks, 'n')}</article>
	{:else if refusal}
		<p class="line">{refusal}</p>
	{/if}
</div>

<style lang="scss">
	.pane {
		--sea: #7fb3a8;
		--well: #232120;
		display: flex;
		flex-direction: column;
		height: 100%;
		min-height: 0;
		background: var(--sheet);
	}

	header {
		flex: none;
		display: flex;
		align-items: baseline;
		gap: 16px;
		padding: 12px 20px 10px;
		font-size: 13px;
		color: var(--dim);
		box-shadow: inset 0 -1px var(--line);
	}

	.where {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		font-family: var(--mono);
		font-size: 12.5px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.word {
		flex: none;
		border: 0;
		padding: 0;
		background: none;
		color: var(--soft);
		font: inherit;
		cursor: pointer;

		&:hover {
			color: var(--strong);
		}
	}

	.line {
		margin: 0;
		padding: 20px 26px;
		color: var(--soft);
		font-size: 14.5px;
		line-height: 1.55;
	}

	// The note: the body set as a page, in the titles' serif (his choice of B).
	.note {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: 22px 26px 40px;
		font: 17px/1.6 var(--read-title);
		color: var(--ink);
		overflow-wrap: anywhere;

		> :global(:first-child) {
			margin-top: 0;
		}

		:global(h1) {
			margin: 4px 0 18px;
			font: 500 30px/1.12 var(--read-title);
			letter-spacing: -0.012em;
			color: var(--strong);
		}

		:global(h2) {
			margin: 30px 0 8px;
			font: 500 21px/1.25 var(--read-title);
			color: var(--strong);
		}

		:global(h3),
		:global(h4),
		:global(h5),
		:global(h6) {
			margin: 22px 0 6px;
			font: 600 17px/1.35 var(--read-title);
			color: var(--strong);
		}

		:global(p) {
			margin: 0 0 12px;
		}

		:global(strong) {
			color: var(--strong);
			font-weight: 600;
		}

		:global(code) {
			font: 13px/1 var(--mono);
			color: var(--strong);
			background: rgb(255 255 255 / 0.06);
			padding: 2px 5px;
			border-radius: 4px;
		}

		:global(ul),
		:global(ol) {
			margin: 0 0 14px;
			padding-left: 22px;
		}

		:global(li) {
			margin: 3px 0;
		}

		:global(li::marker) {
			color: var(--faint);
		}

		:global(li > .item > p:last-child),
		:global(li > p:last-child) {
			margin-bottom: 0;
		}

		:global(a) {
			color: var(--sea);
			text-decoration: underline;
			text-decoration-color: rgb(127 179 168 / 0.45);
			text-underline-offset: 3px;
			text-decoration-thickness: 1px;
			cursor: pointer;

			&:hover {
				text-decoration-color: var(--sea);
			}

			&:focus-visible {
				outline: 1px solid var(--sea);
				outline-offset: 2px;
				border-radius: 2px;
			}
		}

		:global(a.wiki) {
			text-decoration-style: dotted;
			text-decoration-thickness: 1.5px;
		}

		// A wikilink with no note of its name, as in the sample: faint, dashed, and it opens nothing.
		:global(a.missing) {
			color: var(--faint);
			text-decoration-style: dashed;
			text-decoration-color: var(--faint);
			cursor: help;
		}

		:global(a.web svg) {
			width: 11px;
			height: 11px;
			margin-left: 2px;
			vertical-align: -1px;
		}

		:global(hr) {
			border: 0;
			height: 1px;
			background: var(--line-2);
			margin: 26px 0;
		}

		// A quote: set in, softer, in italic, no line beside it.
		:global(blockquote) {
			margin: 0 0 14px;
			padding: 0 0 0 18px;
			color: var(--soft);
			font-style: italic;
		}
	}

	// A task: an SVG box, never a character.
	.tasks {
		list-style: none;
		padding-left: 2px !important;
	}

	.task {
		display: flex;
		gap: 9px;
		align-items: baseline;

		&.done > .item {
			color: var(--soft);
			text-decoration: line-through;
			text-decoration-color: rgb(163 155 141 / 0.5);
		}
	}

	.box {
		width: 14px;
		height: 14px;
		flex: none;
		transform: translateY(2px);

		.checked {
			fill: rgb(127 179 168 / 0.2);
			stroke: var(--sea);
		}

		.open {
			fill: none;
			stroke: var(--faint);
		}

		.tick {
			fill: none;
			stroke: var(--sea);
			stroke-width: 1.5;
			stroke-linecap: round;
			stroke-linejoin: round;
		}
	}

	.item {
		min-width: 0;
	}

	// Code: the well, the language and "copiar" as words.
	.code {
		margin: 4px 0 16px;
		padding: 12px 14px 13px;
		background: var(--well);
		border-radius: 8px;

		.bar {
			display: flex;
			justify-content: space-between;
			margin: -2px 0 8px;
			font: 12px/1 var(--ui);
			color: var(--faint);

			button {
				border: 0;
				padding: 0;
				background: none;
				color: var(--soft);
				font: inherit;
				cursor: pointer;

				&:hover {
					color: var(--strong);
				}
			}
		}

		pre {
			margin: 0;
			overflow-x: auto;
		}

		code {
			display: block;
			padding: 0;
			background: none;
			font: 13px/1.55 var(--mono);
			color: var(--ink);
			white-space: pre;
		}
	}

	// A callout, as the terminal draws a card: tint, icon and label in the owner's color.
	.callout {
		display: grid;
		grid-template-columns: 18px 1fr;
		gap: 4px 10px;
		margin: 6px 0 18px;
		padding: 12px 14px;
		border-radius: 8px;
		background: rgb(255 255 255 / 0.045);
		--tone: var(--soft);

		&.sea {
			background: rgb(127 179 168 / 0.08);
			--tone: var(--sea);
		}

		&.call {
			background: rgb(217 139 95 / 0.09);
			--tone: var(--call);
		}

		&.gold {
			background: rgb(227 201 141 / 0.08);
			--tone: var(--gold);
		}

		svg {
			width: 16px;
			height: 16px;
			margin-top: 3px;
			color: var(--tone);
		}

		.stroke {
			fill: none;
			stroke: currentColor;
			stroke-width: 1.3;
		}

		.label {
			font: 600 13.5px/1.6 var(--ui);
			color: var(--tone);
		}

		.body {
			grid-column: 2;

			:global(p:last-child) {
				margin-bottom: 0;
			}
		}
	}

	// A table: hairlines, no boxes; in the interface's type, as in the sample.
	.table {
		overflow-x: auto;
		margin: 4px 0 18px;

		table {
			width: 100%;
			border-collapse: collapse;
			font: 14px/1.45 var(--ui);
		}

		th {
			text-align: left;
			font-weight: 600;
			color: var(--strong);
			padding: 6px 10px 6px 0;
			border-bottom: 1px solid var(--line-2);
		}

		td {
			padding: 6px 10px 6px 0;
			border-bottom: 1px solid var(--line);
			font-variant-numeric: tabular-nums;
		}
	}
</style>

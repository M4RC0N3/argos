<script lang="ts">
	// The Pendências do Argos of the chosen session: his requests, drawn by the window, with no
	// duck-os (spec 2026-11-17-argos-app-com-plugins §4.3). Only he takes one off.
	import { actButton, actOf, copyButton, type Take } from '$lib/commandView';
	import { takeText } from '$lib/shell';
	import type { PendingItem } from '$lib/pending';
	import type { AnswerResult } from '$lib/column';
	import {
		ANSWER_WHY,
		DONE_KEY,
		ENDED_KEY,
		EMPTY,
		OLD_DAEMON_PENDING,
		OTHERS_KEY,
		RESTORE_MS,
		TITLE,
		answerText,
		checkedLine,
		hhmm,
		kindWord,
		removedLine,
		seenAge
	} from '$lib/pendingList';
	import { tick } from 'svelte';

	interface Props {
		items: PendingItem[];
		/** The background process does not keep requests yet. */
		old: boolean;
		/** Takes one off: the refusal's phrase, or null. */
		onRemove: (id: string) => Promise<string | null>;
		/** Puts it back, within 10 s: the refusal's phrase, or null. */
		onRestore: (id: string) => Promise<string | null>;
		/** Parts a repeat from the one it went under: the refusal's phrase, or null. */
		onSeparate?: (id: string) => Promise<string | null>;
		/** The row's shell can take a line now (`takes`), and how: the terminal's word of a command. */
		takes?: boolean;
		onTake?: Take;
		/** Pastes his answer into the session that holds the conversation, as a duck-os card's. */
		onAnswer?: (conversation: string, text: string) => AnswerResult;
		/** Every other row's of its profile, in the order asked: folded, as the duck-os has them. */
		elsewhere?: PendingItem[];
		/** The name of a row on the rail, for the line under one of another session. */
		nameOf?: (key: string) => string | null;
		/** A row whose session is closed: its requests wait in "De sessões encerradas". */
		endedOf?: (key: string) => boolean;
		/** What an agent's proof took off his list, every row's of the profile, newest first. */
		cleared?: PendingItem[];
		/** His "Limpar" on that fold: the refusal's phrase, or null. */
		onClear?: (ids: string[]) => Promise<string | null>;
	}

	let {
		items,
		old,
		onRemove,
		onRestore,
		onSeparate,
		takes = false,
		onTake,
		onAnswer,
		elsewhere = [],
		nameOf = () => null,
		endedOf = () => false,
		cleared = [],
		onClear
	}: Props = $props();

	/** What waits from a closed session goes in its own fold at the end, as the duck-os has it. */
	const live = $derived(elsewhere.filter((i) => !endedOf(i.key)));
	const ended = $derived(elsewhere.filter((i) => endedOf(i.key)));

	/** Each fold as he left it: folded until he unfolds it. Without storage it starts folded. */
	function remembered(key: string): boolean {
		try {
			return localStorage.getItem(key) === '1';
		} catch {
			return false;
		}
	}
	function keep(key: string, open: boolean) {
		try {
			localStorage.setItem(key, open ? '1' : '0');
		} catch {
			// as above
		}
	}
	let othersOpen = $state(remembered(OTHERS_KEY));
	let endedOpen = $state(remembered(ENDED_KEY));
	let doneOpen = $state(remembered(DONE_KEY));

	/** The clock of the lines under another session's cards, a minute at a time. */
	let now = $state(Math.floor(Date.now() / 1000));
	$effect(() => {
		const clock = setInterval(() => (now = Math.floor(Date.now() / 1000)), 60_000);
		return () => clearInterval(clock);
	});
	/** A request's session: by its row's name on the rail now, else by the name the row had when it
	    asked, as the duck-os's `_session_name`. */
	const sessionOf = (item: Pick<PendingItem, 'key' | 'session_name'>) => nameOf(item.key) ?? item.session_name ?? null;
	const whose = (item: Pick<PendingItem, 'key' | 'seen_at' | 'session_name'>) =>
		[sessionOf(item), seenAge(item.seen_at, now)].filter(Boolean).join(' · ');
	/** The card whose repeats are open, one at a time, as the duck-os's. */
	let opened: string | null = $state(null);

	/** The box of his answer, open on one decision at a time, and what he wrote in it. */
	let reply: { id: string; why: string | null } | null = $state(null);
	let draft = $state('');
	let box: HTMLTextAreaElement | undefined = $state();
	/** WebKit's correction, off: not in Svelte's types of a textarea. */
	const noCorrection: Record<string, string> = { autocorrect: 'off' };

	const answerable = (item: PendingItem) => !!(item.answer && item.conversation && onAnswer);

	function compose(item: PendingItem) {
		reply = { id: item.id, why: null };
		draft = '';
	}

	async function cancel(item: PendingItem) {
		reply = null;
		draft = '';
		await tick();
		document.getElementById(`responder-${item.id}`)?.focus();
	}

	/** Placed in the session's input, the request leaves as Tirar takes it, with desfazer. */
	async function send(item: PendingItem) {
		const text = reply && item.answer ? answerText(item.answer, draft) : null;
		if (!reply || !text || !item.conversation || !onAnswer) return;
		const result = onAnswer(item.conversation, text);
		if (!result.placed) {
			reply.why = ANSWER_WHY[result.why];
			await tick();
			box?.focus();
			return;
		}
		reply = null;
		draft = '';
		await remove(item);
	}

	function keys(e: KeyboardEvent, item: PendingItem) {
		if (e.isComposing) return; // the Enter or the Esc of an accent belongs to the field
		if (e.key === 'Enter' && e.metaKey) {
			e.preventDefault();
			void send(item);
		} else if (e.key === 'Escape') {
			e.preventDefault();
			void cancel(item);
		}
	}

	const focusNow = (node: HTMLElement) => node.focus();

	/** The one taken off last, while it can come back. */
	let gone: { id: string; title: string } | null = $state(null);
	let error: string | null = $state(null);
	let timer: ReturnType<typeof setTimeout> | undefined;

	async function remove(item: PendingItem) {
		error = await onRemove(item.id);
		if (error) return;
		clearTimeout(timer);
		gone = { id: item.id, title: item.title };
		timer = setTimeout(() => (gone = null), RESTORE_MS);
	}

	async function restore() {
		if (!gone) return;
		const id = gone.id;
		clearTimeout(timer);
		gone = null;
		error = await onRestore(id);
	}

	/** The duck-os's line of who saw it done, in its words: "<session> conferiu às hh:mm: <note>". */
	function doneLine(item: PendingItem): string {
		const who = (item.checked_by && nameOf(item.checked_by)) || 'o agente';
		const what = item.kind === 'decision' ? 'registrou a resposta' : 'conferiu';
		const at = item.checked_at ? ` às ${hhmm(item.checked_at)}` : '';
		return `${who} ${what}${at}: ${item.note ?? ''}`;
	}

	async function undo(id: string) {
		error = await onRestore(id);
	}

	async function clear() {
		if (!onClear) return;
		error = await onClear(cleared.map((i) => i.id));
	}

	async function separate(id: string) {
		if (!onSeparate) return;
		error = await onSeparate(id);
	}

	/**
	 * The buttons of a command, the terminal's own: the terminal's word, where the rule of the
	 * terminal takes the line and the row's shell can take it now (spec §4.3, after slice 1), then
	 * the copy.
	 */
	function copy(node: HTMLElement, { text, mine }: { text: string; mine: boolean }) {
		// The terminal's word takes a line to the chosen row's shell: never one of another session's.
		const act = mine && takes && onTake ? actOf({ file: null, open: null, take: takeText(text) }, undefined, onTake) : null;
		if (act) node.append(actButton(document, act));
		node.append(copyButton(document, text));
	}
</script>

<section class="pending" aria-label={TITLE}>
	<h2>{TITLE}</h2>
	{#if gone}
		<p class="gone">{removedLine(gone.title)} · <button type="button" class="word" onclick={restore}>desfazer</button></p>
	{/if}
	{#if error}
		<p class="error">{error}</p>
	{/if}
	{#if old}
		<p class="line">{OLD_DAEMON_PENDING}</p>
	{:else}
		{#if !items.length}
			<p class="line">{EMPTY}</p>
		{/if}
		<div class="here">
			{#each items as item (item.id)}
				{@render card(item, true)}
			{/each}
		</div>
		{@render fold('Em outras sessões', 'pendencias-outras', live, othersOpen, () => {
			othersOpen = !othersOpen;
			keep(OTHERS_KEY, othersOpen);
		})}
		{@render fold('De sessões encerradas', 'pendencias-encerradas', ended, endedOpen, () => {
			endedOpen = !endedOpen;
			keep(ENDED_KEY, endedOpen);
		})}
		{#if cleared.length}
			<!-- What an agent proved done, as the duck-os's fold: out of the list, newest first. -->
			<div class="done">
				<p class="head">
					<button
						type="button"
						class="fold"
						aria-expanded={doneOpen}
						aria-controls="pendencias-feitos"
						onclick={() => {
							doneOpen = !doneOpen;
							keep(DONE_KEY, doneOpen);
						}}
					>
						<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M3.5 1.5 7 5l-3.5 3.5" /></svg>
						<span>Saiu porque foi feito</span><span class="count">{cleared.length}</span>
					</button>
					<!-- his words of 27/11 for the duck-os's fold, "as 'saiu porque foi feito' podemos
					     deletar todas": one click, folded or not, no dialog -->
					{#if onClear}<button type="button" class="word" onclick={clear}>Limpar</button>{/if}
				</p>
				<div id="pendencias-feitos" hidden={!doneOpen}>
					{#each cleared as item (item.id)}
						<article class="card left" class:decision={item.kind === 'decision'}>
							{#if item.kind === 'decision'}<p class="label">Decisão sua · respondida</p>{/if}
							<p class="title">{item.title}</p>
							<p class="note">{doneLine(item)}</p>
							<p class="actions">
								<span class="whose">{sessionOf(item) ? `${sessionOf(item)} · ` : ''}saiu {seenAge(item.cleared_at ?? item.seen_at, now)}</span>
								<button type="button" class="word" onclick={() => undo(item.id)}>desfazer</button>
							</p>
						</article>
					{/each}
				</div>
			</div>
		{/if}
	{/if}
</section>

{#snippet fold(word: string, id: string, list: PendingItem[], open: boolean, toggle: () => void)}
	{#if list.length}
		<button type="button" class="fold" aria-expanded={open} aria-controls={id} onclick={toggle}>
			<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M3.5 1.5 7 5l-3.5 3.5" /></svg>
			<span>{word}</span><span class="count">{list.length}</span>
		</button>
		<div {id} hidden={!open}>
			{#each list as item (item.id)}
				{@render card(item, false)}
			{/each}
		</div>
	{/if}
{/snippet}

{#snippet card(item: PendingItem, mine: boolean)}
	<article class="card" class:decision={item.kind === 'decision'}>
		<p class="label">{kindWord(item.kind)}</p>
		<p class="title">{item.title}</p>
		{#if item.repeats?.length}
			<!-- A request asked again is one card: "+N" opens what each repeat said, and whose it is. -->
			<button
				type="button"
				class="times"
				aria-expanded={opened === item.id}
				aria-label={`pedido ${item.repeats.length + 1} vezes: ver as repetições`}
				onclick={() => (opened = opened === item.id ? null : item.id)}>+{item.repeats.length}</button
			>
			{#if opened === item.id}
				<ul class="again">
					{#each item.repeats as again (again.id)}
						<li>
							<span>{whose(again)} · {again.title}</span>
							{#if onSeparate}
								<button type="button" class="word" onclick={() => separate(again.id)}>separar</button>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		{/if}
		{#each item.body.split('\n').filter((l) => l.trim()) as line, i (i)}
			<p class="body">{line}</p>
		{/each}
		{#each item.commands as command, i (`${i}:${takes}:${mine}`)}
			<p class="command"><code>{command}</code><span use:copy={{ text: command, mine }}></span></p>
		{/each}
		{#if item.note}
			<p class="note">{checkedLine(item.note)}</p>
		{/if}
		{#if !mine}
			<p class="whose">{whose(item)}</p>
		{/if}
		{#if reply?.id === item.id}
			<div class="reply">
				<!-- No correction from the Mac: in the window's WebKit its bubble under the last word
				     spent the first click on the button closing itself, and it changed his words. -->
				<textarea
					rows="3"
					placeholder="Sua resposta"
					aria-label="Sua resposta"
					{...noCorrection}
					autocapitalize="off"
					autocomplete="off"
					spellcheck="false"
					maxlength={item.answer?.room}
					bind:value={draft}
					bind:this={box}
					onkeydown={(e) => keys(e, item)}
					use:focusNow
				></textarea>
				{#if reply?.why}<p class="why" role="alert">{reply.why}</p>{/if}
				<p class="actions">
					<button type="button" class="word" disabled={!draft.trim()} onclick={() => send(item)}
						>levar à sessão</button
					>
					<button type="button" class="word" onclick={() => cancel(item)}>cancelar</button>
				</p>
			</div>
		{/if}
		<p class="actions">
			{#if answerable(item) && reply?.id !== item.id}
				<button type="button" class="word" id="responder-{item.id}" onclick={() => compose(item)}
					>responder</button
				>
			{/if}
			<button type="button" class="word" onclick={() => remove(item)}>Tirar</button>
		</p>
	</article>
{/snippet}

<style lang="scss">
	.pending {
		height: 100%;
		overflow-y: auto;
		padding: 18px 20px;
		color: var(--ink, #d4cdbe);
		font: 14px/1.5 system-ui, sans-serif;
	}
	h2 {
		margin: 0 0 14px;
		font: 500 20px/1.3 'Newsreader', serif;
	}
	.card {
		margin: 0 0 12px;
		padding: 12px 14px;
		border-radius: 8px;
		background: rgba(116, 168, 160, 0.1);
		&.decision {
			background: rgba(201, 164, 92, 0.1);
		}
	}
	.label {
		margin: 0 0 4px;
		font-size: 12px;
		opacity: 0.75;
	}
	.title {
		margin: 0 0 6px;
		font-weight: 600;
	}
	.body,
	.note,
	.command {
		margin: 0 0 6px;
	}
	.command {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		span {
			display: inline-flex;
			gap: 4px;
		}
	}
	.note {
		opacity: 0.8;
	}
	code {
		font: 13px/1.4 'JetBrains Mono', monospace;
	}
	.word {
		border: 0;
		padding: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-decoration: underline;
		cursor: pointer;
	}
	.word:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.actions {
		display: flex;
		gap: 14px;
		margin: 0;
	}
	.reply {
		margin: 8px 0 10px;
		textarea {
			box-sizing: border-box;
			width: 100%;
			margin: 0 0 6px;
			padding: 8px 10px;
			border: 1px solid rgba(212, 205, 190, 0.25);
			border-radius: 6px;
			background: rgba(0, 0, 0, 0.18);
			color: inherit;
			font: inherit;
			resize: vertical;
			&:focus {
				outline: none;
				border-color: rgba(201, 164, 92, 0.7);
			}
		}
	}
	.why {
		margin: 0 0 6px;
		color: #d98b5f;
	}
	.fold {
		display: flex;
		align-items: center;
		gap: 6px;
		margin: 6px 0 12px;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: 500 14px/1.4 system-ui, sans-serif;
		cursor: pointer;
		svg {
			width: 10px;
			height: 10px;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.4;
			transition: transform 120ms ease;
		}
		&[aria-expanded='true'] svg {
			transform: rotate(90deg);
		}
		.count {
			opacity: 0.65;
			font-variant-numeric: tabular-nums;
		}
	}
	/* As the card's other words: no box, the word underlined. */
	.times {
		margin: 0 0 6px;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		text-decoration: underline;
		cursor: pointer;
		opacity: 0.8;
	}
	.again {
		margin: 0 0 8px;
		padding: 0;
		list-style: none;
		font-size: 12px;
		opacity: 0.75;
		li {
			display: flex;
			gap: 10px;
			margin: 2px 0;
		}
	}
	/* What left on a proof: its titles read as done, as the duck-os's. */
	.done {
		/* The fold's margin is the line's: an uneven margin on the button alone set its words 3 px
		   above Limpar, since the line centers the margin box. */
		.head {
			display: flex;
			align-items: center;
			gap: 10px;
			margin: 6px 0 12px;
			.fold {
				flex: 1;
				min-width: 0;
				margin: 0;
			}
		}
		.left .title {
			opacity: 0.65;
		}
		.actions .whose {
			flex: 1;
			margin: 0;
		}
	}
	.whose {
		margin: 0 0 6px;
		font-size: 12px;
		opacity: 0.7;
	}
	.line,
	.gone,
	.error {
		margin: 0 0 12px;
		opacity: 0.85;
	}
</style>

<script lang="ts">
	// His ok for a company action a session asked through the MCP, as the sample he approved draws it
	// (`tests/harness/confirm-sample.html`): what the yes does, who asked and its reason, marked as
	// the session's words. A modal over everything, the map and Ver todas included, so no key reaches
	// a session until he answers. The verb takes only a click of the pointer, and only a second after
	// the dialog appeared; Enter and space never answer, and Esc is "Agora não", once. argosd takes the
	// ask off his screen when its time runs out, and the keys go back to whoever had them. Until then
	// the dialog stays: one the engine closes by itself (a second Esc, by the close-watcher rule) opens
	// again, for no window key is held with no dialog on screen (review of #136). His phone's asks
	// (option A, `tests/harness/key-sample.html`) come here too: a key to save shows the 6 digits he
	// compares with the phone, and a sector the phone asked says he may confirm there.
	import { onDestroy, onMount } from 'svelte';

	import { codeGroups, fromPhone, leftText, parts, verbReady, type CompanyAsk } from '$lib/companyAsk';

	interface Props {
		ask: CompanyAsk;
		/** Which profile, when it is not the one on screen. */
		note: string | null;
		/** His answer to argosd; its refusal is said here, or null when it went. */
		onAnswer: (yes: boolean) => Promise<string | null>;
	}

	let { ask, note, onAnswer }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let body: HTMLElement | undefined = $state();
	const shownAt = Date.now();
	let now = $state(shownAt);
	let busy = $state(false);
	/** His answer went: no second one, whatever he presses after. */
	let answered = false;
	let gone = false;
	let error: string | null = $state(null);
	const ready = $derived(verbReady(shownAt, now));
	const left = $derived(leftText(ask.deadline - now));
	/** Whoever had the keys before the dialog took them. */
	const before = typeof document === 'undefined' ? null : (document.activeElement as HTMLElement | null);
	let tick: ReturnType<typeof setInterval> | undefined;
	let soon: ReturnType<typeof setTimeout> | undefined;

	onMount(() => {
		dialog?.showModal();
		body?.focus();
		tick = setInterval(() => (now = Date.now()), 1000);
		soon = setTimeout(() => (now = Date.now()), 1000);
	});

	onDestroy(() => {
		gone = true;
		clearInterval(tick);
		clearTimeout(soon);
		if (dialog?.open) dialog.close();
		if (before?.isConnected && !before.closest('[inert]')) before.focus();
	});

	async function answer(yes: boolean) {
		if (busy || answered) return;
		busy = true;
		error = await onAnswer(yes);
		answered = error === null;
		busy = false;
	}

	/** Closed by the engine while the ask is still his: open again, with the keys. */
	function closed() {
		if (gone || !dialog) return;
		dialog.showModal();
		body?.focus();
	}

	/** Only a click of the pointer: a click made by a key (Enter, space) comes with no detail. */
	function go(e: MouseEvent) {
		if (e.detail === 0 || !verbReady(shownAt, Date.now())) return;
		void answer(true);
	}

	/** Enter and space never answer, on any button. */
	function keys(e: KeyboardEvent) {
		if (e.key === 'Enter' || e.key === ' ') e.preventDefault();
	}

	/** Esc is "Agora não"; the dialog stays until argosd takes the ask off his screen. */
	function cancel(e: Event) {
		e.preventDefault();
		void answer(false);
	}
</script>

<dialog
	class="ask"
	bind:this={dialog}
	oncancel={cancel}
	onclose={closed}
	onkeydown={keys}
	aria-labelledby="company-ask-title"
>
	<div class="body" tabindex="-1" bind:this={body}>
		<div class="top">
			{#if ask.action === 'key'}
				<svg
					class="key"
					viewBox="0 0 18 18"
					fill="none"
					stroke="currentColor"
					stroke-width="1.6"
					stroke-linecap="round"
					stroke-linejoin="round"
					aria-hidden="true"
					><rect x="4.5" y="1.8" width="9" height="14.4" rx="2" /><path d="M8 13.6h2" /><circle
						cx="9"
						cy="6.6"
						r="1.6"
					/><path d="M9 8.2v2.6M9 9.8h1.3" /></svg
				>
			{:else if ask.action === 'hire'}
				<svg
					class="hire"
					viewBox="0 0 18 18"
					fill="none"
					stroke="currentColor"
					stroke-width="1.6"
					stroke-linecap="round"
					stroke-linejoin="round"
					aria-hidden="true"
					><circle cx="7.5" cy="6" r="3" /><path d="M2 15.5c.6-3 2.8-4.6 5.5-4.6s4.9 1.6 5.5 4.6" /><path
						d="M14.5 4.5v4M12.5 6.5h4"
					/></svg
				>
			{:else}
				<svg
					class="power"
					viewBox="0 0 18 18"
					fill="none"
					stroke="currentColor"
					stroke-width="1.6"
					stroke-linecap="round"
					aria-hidden="true"><path d="M9 2.5v6" /><path d="M5.2 4.9a5.6 5.6 0 1 0 7.6 0" /></svg
				>
			{/if}
			<span>Pede o seu ok{#if note}<span class="profile">{` · ${note}`}</span>{/if}</span>
		</div>
		<h2 id="company-ask-title">{ask.title}</h2>
		<p class="what">
			{#each parts(ask.what) as part, i (i)}{#if part.code}<code>{part.text}</code>{:else}{part.text}{/if}{/each}
		</p>
		{#if ask.action === 'key' && ask.code}
			<div class="code">
				<span class="label">o código que o celular mostra</span>
				<div class="digits">
					{#each codeGroups(ask.code) as group, i (i)}<span>{group}</span>{/each}
				</div>
				<p class="hint">Se o código for outro, ou se você não pediu o cadastro agora, responda Agora não.</p>
			</div>
		{:else if fromPhone(ask)}
			<div class="from">
				<p class="who">Pedido do celular. Você também pode confirmar lá, com Face ID.</p>
			</div>
		{:else}
			<div class="from">
				<p class="who">Pedido de <code>{ask.by}</code></p>
				{#if ask.reason}
					<p class="said"><span class="label">o motivo, nas palavras da sessão</span>{ask.reason}</p>
				{/if}
			</div>
		{/if}
		<p class="error" role="alert">{error ?? ''}</p>
		<footer>
			<span class="left">{left}</span>
			<button type="button" class="word" tabindex="-1" disabled={busy} onclick={(e) => e.detail > 0 && answer(false)}
				>Agora não</button
			>
			<button type="button" class="go" tabindex="-1" disabled={!ready || busy} onclick={go}>{ask.verb}</button>
		</footer>
	</div>
</dialog>

<style lang="scss">
	.ask {
		width: min(460px, calc(100vw - 32px));
		padding: 0;
		background: var(--raise);
		color: var(--ink);
		border: 1px solid var(--line-2);
		border-radius: 12px;
		box-shadow: 0 28px 90px rgb(0 0 0 / 0.5);

		&::backdrop {
			background: rgb(12 11 10 / 0.62);
		}
	}

	.body {
		padding: 24px 28px 20px;
		outline: none;
	}

	.top {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 0 0 12px;
		font-size: 13px;
		color: var(--gold);

		svg {
			width: 18px;
			height: 18px;
			flex: none;
		}
	}

	.profile {
		color: var(--soft);
	}

	h2 {
		margin: 0 0 8px;
		font: 500 25px/1.2 var(--read-title);
		letter-spacing: -0.005em;
		color: var(--strong);
	}

	.what {
		margin: 0;
		font-size: 14.5px;
		line-height: 1.5;
	}

	code {
		font-family: var(--mono);
		font-size: 13.5px;
		color: var(--strong);
	}

	.from {
		margin: 18px 0 0;
		padding: 12px 14px;
		background: var(--sheet);
		border-radius: 8px;
	}

	.who {
		margin: 0 0 6px;
		font-size: 13px;
		color: var(--soft);

		code {
			font-size: 13px;
		}
	}

	.said {
		margin: 0;
		font-size: 14px;
		line-height: 1.5;
		color: var(--ink);
	}

	.label {
		display: block;
		margin: 0 0 3px;
		font-size: 12px;
		color: var(--faint);
	}

	.code {
		margin: 16px 0 0;
		padding: 14px 16px;
		background: var(--sheet);
		border-radius: 8px;

		.label {
			margin: 0 0 6px;
		}
	}

	.digits {
		font: 500 30px/1 var(--mono);
		letter-spacing: 0.08em;
		color: var(--strong);

		span + span {
			margin-left: 0.45em;
		}
	}

	.hint {
		margin: 8px 0 0;
		font-size: 13px;
		line-height: 1.45;
		color: var(--soft);
	}

	.error {
		margin: 12px 0 0;
		font-size: 13px;
		color: var(--call);

		&:empty {
			display: none;
		}
	}

	footer {
		display: flex;
		align-items: center;
		gap: 22px;
		margin-top: 18px;
	}

	.left {
		flex: 1;
		font-size: 12.5px;
		color: var(--faint);
	}

	.word {
		background: none;
		border: 0;
		padding: 2px 0;
		color: var(--soft);
		font: inherit;
		font-size: 14px;
		font-weight: 500;
		cursor: pointer;
	}

	.go {
		padding: 9px 18px;
		background: var(--call);
		border: 0;
		border-radius: 8px;
		font: inherit;
		font-size: 14.5px;
		font-weight: 600;
		color: #241d18;
		cursor: pointer;

		&:hover:not(:disabled) {
			background: #e49c73;
		}

		&:disabled {
			opacity: 0.4;
			cursor: default;
		}
	}
</style>

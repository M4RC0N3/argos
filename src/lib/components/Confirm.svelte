<script lang="ts">
	// A question before an act that closes something: the message, the act in a word, and Cancelar.
	// Enter does the act; Esc or Cancelar leaves everything as it was.
	import { onMount } from 'svelte';

	interface Props {
		title: string;
		message: string;
		action: string;
		/** Does the act; its refusal is said here, or null when it is done. */
		onConfirm: () => Promise<string | null>;
		onClose: () => void;
	}

	let { title, message, action, onConfirm, onClose }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let go: HTMLButtonElement | undefined = $state();
	let error: string | null = $state(null);
	let busy = $state(false);

	onMount(() => {
		dialog?.showModal();
		go?.focus();
	});

	async function confirm(e: SubmitEvent) {
		e.preventDefault();
		if (busy) return;
		busy = true;
		error = await onConfirm();
		busy = false;
		if (!error) dialog?.close();
	}
</script>

<dialog class="sheet" bind:this={dialog} onclose={onClose} aria-labelledby="confirm-title">
	<form onsubmit={confirm}>
		<h2 id="confirm-title">{title}</h2>
		<p class="message">{message}</p>
		<p class="error" role="alert">{error ?? ''}</p>
		<footer>
			<button type="button" class="word" onclick={() => dialog?.close()}>Cancelar</button>
			<button type="submit" class="go danger" bind:this={go} disabled={busy}>{action}</button>
		</footer>
	</form>
</dialog>

<script lang="ts">
	// Trazer para o argos: a session alive outside argos gets a name here, and its conversation
	// enters the rail on its way in; the background process opens it once he closes the outside
	// one (/exit there). The name starts from its title, by the same rules as Cmd+N.
	import { onMount } from 'svelte';

	import { checkName, titleSuggestion } from '$lib/newSession';
	import { ARRIVING_NOTICE } from '$lib/rail';
	import type { OutsideView, SessionView } from '$lib/types';

	interface Props {
		outside: OutsideView;
		sessions: SessionView[];
		home: string;
		onBring: (name: string) => Promise<string | null>;
		onClose: () => void;
	}

	let { outside, sessions, home, onBring, onClose }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let field: HTMLInputElement | undefined = $state();
	let name = $state('');
	let error: string | null = $state(null);
	let busy = $state(false);

	onMount(() => {
		name = titleSuggestion(outside.title, outside.cwd, home);
		dialog?.showModal();
		field?.focus();
		field?.select();
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (busy) return;
		error = checkName(name, sessions);
		if (error) return;
		busy = true;
		error = await onBring(name);
		busy = false;
		if (!error) dialog?.close();
	}
</script>

<dialog class="sheet" bind:this={dialog} onclose={onClose} aria-labelledby="bring-title">
	<form onsubmit={submit}>
		<h2 id="bring-title">Trazer para o argos</h2>
		<p class="lead">{ARRIVING_NOTICE}</p>
		<label for="bring-name">Nome</label>
		<input
			id="bring-name"
			bind:this={field}
			bind:value={name}
			oninput={() => (error = null)}
			spellcheck="false"
			autocomplete="off"
			aria-invalid={error ? 'true' : undefined}
			aria-describedby="bring-error"
		/>
		<p class="error" id="bring-error" role="alert">{error ?? ''}</p>
		<footer>
			<button type="button" class="word" onclick={() => dialog?.close()}>Cancelar</button>
			<button type="submit" class="go" disabled={busy}>Trazer</button>
		</footer>
	</form>
</dialog>

<style lang="scss">
	.lead {
		margin: 0 0 16px;
		font-size: 14.5px;
		line-height: 1.5;
		color: var(--soft);
	}
</style>

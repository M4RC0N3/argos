<script lang="ts">
	// Renomear: the new name by the same rules as Cmd+N. The background process types `/rename`
	// into the session only while it rests; its refusal is said under the field.
	import { onMount } from 'svelte';

	import { checkName } from '$lib/newSession';
	import type { SessionView } from '$lib/types';

	interface Props {
		session: SessionView;
		sessions: SessionView[];
		onRename: (name: string) => Promise<string | null>;
		onClose: () => void;
	}

	let { session, sessions, onRename, onClose }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let field: HTMLInputElement | undefined = $state();
	let name = $state('');
	let error: string | null = $state(null);
	let busy = $state(false);

	onMount(() => {
		name = session.name;
		dialog?.showModal();
		field?.focus();
		field?.select();
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (busy) return;
		if (name === session.name) {
			dialog?.close();
			return;
		}
		error = checkName(
			name,
			sessions.filter((s) => s.key !== session.key)
		);
		if (error) return;
		busy = true;
		error = await onRename(name);
		busy = false;
		if (!error) dialog?.close();
	}
</script>

<dialog class="sheet" bind:this={dialog} onclose={onClose} aria-labelledby="rename-title">
	<form onsubmit={submit}>
		<h2 id="rename-title">Renomear {session.name}</h2>
		<label for="rename-name">Nome</label>
		<input
			id="rename-name"
			bind:this={field}
			bind:value={name}
			oninput={() => (error = null)}
			spellcheck="false"
			autocomplete="off"
			aria-invalid={error ? 'true' : undefined}
			aria-describedby="rename-error"
		/>
		<p class="error" id="rename-error" role="alert">{error ?? ''}</p>
		<footer>
			<button type="button" class="word" onclick={() => dialog?.close()}>Cancelar</button>
			<button type="submit" class="go" disabled={busy}>Renomear</button>
		</footer>
	</form>
</dialog>

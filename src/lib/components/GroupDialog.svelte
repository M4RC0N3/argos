<script lang="ts">
	// "Novo grupo" and "Renomear grupo": a group is a folder with a label, and every session the
	// rail shows under it works in that folder. A new one asks the folder ("Escolher…" for the
	// picker) and the label, which follows the folder's name until he writes one of his own; a
	// rename asks the label alone. The refusal is argosd's, said under the fields.
	import { onMount } from 'svelte';
	import { open as pickFolder } from '@tauri-apps/plugin-dialog';

	import { groupLabel } from '$lib/groupRail';
	import { expandFolder } from '$lib/newSession';
	import type { Group } from '$lib/types';

	interface Props {
		home: string;
		/** The group to rename; none for a new one. */
		group?: Group | null;
		/** Where the folder field of a new one starts. */
		folder?: string;
		/** A new one: argosd's refusal, or null once it is made. */
		onCreate?: (label: string, folder: string) => Promise<string | null>;
		/** A rename: argosd's refusal, or null. */
		onRename?: (label: string) => Promise<string | null>;
		onClose: () => void;
	}

	let { home, group = null, folder: startFolder = '', onCreate, onRename, onClose }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let labelField: HTMLInputElement | undefined = $state();
	let folder = $state('');
	let label = $state('');
	let error: string | null = $state(null);
	let busy = $state(false);

	onMount(() => {
		folder = startFolder;
		label = group ? group.label : groupLabel(expandFolder(startFolder, home));
		dialog?.showModal();
		labelField?.focus();
		labelField?.select();
	});

	/** A new folder brings its name, unless he already wrote a label of his own. */
	function folderChanged(next: string) {
		const before = groupLabel(expandFolder(folder, home));
		folder = next;
		if (label === before || label === '') label = groupLabel(expandFolder(next, home));
		error = null;
	}

	async function choose() {
		const picked = await pickFolder({
			directory: true,
			multiple: false,
			defaultPath: expandFolder(folder, home) || home || undefined,
			title: 'Pasta do grupo'
		});
		if (typeof picked === 'string') folderChanged(picked);
		labelField?.focus();
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (busy) return;
		if (group && label.trim() === group.label) {
			dialog?.close();
			return;
		}
		busy = true;
		error = group ? await onRename!(label) : await onCreate!(label, expandFolder(folder, home));
		busy = false;
		if (!error) dialog?.close();
	}
</script>

<dialog class="sheet" bind:this={dialog} onclose={onClose} aria-labelledby="group-title">
	<form onsubmit={submit}>
		<h2 id="group-title">{group ? `Renomear o grupo ${group.label}` : 'Novo grupo'}</h2>
		{#if !group}
			<label for="group-folder">Pasta</label>
			<div class="folder">
				<input
					id="group-folder"
					value={folder}
					oninput={(e) => folderChanged(e.currentTarget.value)}
					spellcheck="false"
					autocomplete="off"
					aria-describedby="group-hint"
				/>
				<button type="button" class="word" onclick={choose}>Escolher…</button>
			</div>
			<p class="hint" id="group-hint">Toda sessão aberta pelo + do grupo nasce nesta pasta.</p>
		{/if}
		<label for="group-label">Nome</label>
		<input
			id="group-label"
			bind:this={labelField}
			bind:value={label}
			oninput={() => (error = null)}
			spellcheck="false"
			autocomplete="off"
			aria-invalid={error ? 'true' : undefined}
			aria-describedby="group-error"
		/>
		<p class="error" id="group-error" role="alert">{error ?? ''}</p>
		<footer>
			<button type="button" class="word" onclick={() => dialog?.close()}>Cancelar</button>
			<button type="submit" class="go" disabled={busy}>{group ? 'Renomear' : 'Criar o grupo'}</button>
		</footer>
	</form>
</dialog>

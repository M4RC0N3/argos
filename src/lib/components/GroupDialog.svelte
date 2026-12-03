<script lang="ts">
	// "Novo grupo" and "Editar grupo": a group is a folder with a label, and every session the
	// rail shows under it works in that folder. Like the Nova sessão, "Escolher…" takes several
	// folders at once: the first is the group's own, in the field, where its "+" opens a session,
	// and the others (Claude Code's --add-dir) go each on a line under it, with "principal" to be
	// the group's own instead and "tirar". Several at once in the picker is a Cmd-click nobody
	// sees, so "Adicionar pasta…" under them adds more, one picker after another, where a second
	// "Escolher…" would start over. The label follows the folder's name until he writes one of his
	// own. An edit keeps the group's own folder, where its "+" opens a session, and changes
	// the label and the others. The refusal is argosd's, said under the fields.
	import { onMount } from 'svelte';
	import { open as pickFolder } from '@tauri-apps/plugin-dialog';

	import { GROUP_FOLDERS_TOO_MANY, groupLabel } from '$lib/groupRail';
	import { FOLDERS_MAX, expandFolder, extraFolders } from '$lib/newSession';
	import type { Group } from '$lib/types';

	interface Props {
		home: string;
		/** The group to edit; none for a new one. */
		group?: Group | null;
		/** Where the folder field of a new one starts. */
		folder?: string;
		/** A new one: argosd's refusal, or null once it is made. */
		onCreate?: (label: string, folder: string, folders: string[]) => Promise<string | null>;
		/** An edit: argosd's refusal, or null. */
		onEdit?: (label: string, folders: string[]) => Promise<string | null>;
		onClose: () => void;
	}

	let { home, group = null, folder: startFolder = '', onCreate, onEdit, onClose }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let labelField: HTMLInputElement | undefined = $state();
	let folder = $state('');
	/** The folders beyond the group's own, as he picked them. */
	let more: string[] = $state([]);
	let label = $state('');
	let error: string | null = $state(null);
	let busy = $state(false);

	onMount(() => {
		folder = group ? group.folder : startFolder;
		more = group ? [...(group.folders ?? [])] : [];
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

	async function pick(title: string): Promise<string[]> {
		const picked = await pickFolder({
			directory: true,
			multiple: true,
			defaultPath: expandFolder(folder, home) || home || undefined,
			title
		});
		return typeof picked === 'string' ? [picked] : Array.isArray(picked) ? picked : [];
	}

	/** A new group's folder, picked again: the first is its own, the others go beyond it. */
	async function choose() {
		const list = await pick('Pastas do grupo');
		if (list.length) {
			folderChanged(list[0]);
			more = extraFolders(list[0], list.slice(1));
		}
		labelField?.focus();
	}

	/** "Adicionar pasta…": the picked ones join the others, one picker after another; with no folder
	 * of its own yet, the first picked becomes it. */
	async function add() {
		const list = await pick('Pastas a mais do grupo');
		const own = group ? group.folder : expandFolder(folder, home);
		if (list.length && !own) {
			folderChanged(list[0]);
			more = extraFolders(list[0], [...more, ...list.slice(1)]);
		} else if (list.length) {
			more = extraFolders(own, [...more, ...list]);
			error = null;
		}
		labelField?.focus();
	}

	function drop(path: string) {
		more = more.filter((f) => f !== path);
		error = null;
	}

	/** The group is in `path`, and the folder it was in before goes with it. */
	function lead(path: string) {
		const before = expandFolder(folder, home);
		folderChanged(path);
		more = extraFolders(path, more.map((f) => (f === path ? before : f)));
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (busy) return;
		const own = group ? group.folder : expandFolder(folder, home);
		const extra = extraFolders(own, more);
		if (extra.length > FOLDERS_MAX) {
			error = GROUP_FOLDERS_TOO_MANY;
			return;
		}
		busy = true;
		error = group ? await onEdit!(label, extra) : await onCreate!(label, own, extra);
		busy = false;
		if (!error) dialog?.close();
	}
</script>

<dialog class="sheet" bind:this={dialog} onclose={onClose} aria-labelledby="group-title">
	<form onsubmit={submit}>
		<h2 id="group-title">{group ? `Editar o grupo ${group.label}` : 'Novo grupo'}</h2>
		<label for="group-folder">Pastas</label>
		<div class="folder">
			<input
				id="group-folder"
				value={folder}
				oninput={(e) => folderChanged(e.currentTarget.value)}
				readonly={!!group}
				spellcheck="false"
				autocomplete="off"
				aria-describedby="group-hint"
			/>
			{#if !group}
				<button type="button" class="word" onclick={choose}>Escolher…</button>
			{/if}
		</div>
		{#if more.length}
			<ul class="more" aria-label="Pastas a mais">
				{#each more as path (path)}
					<li>
						<span class="path" title={path}>{path}</span>
						{#if !group}
							<button type="button" class="word" onclick={() => lead(path)} aria-label="Tornar {path} a principal"
								>principal</button
							>
						{/if}
						<button type="button" class="word" onclick={() => drop(path)} aria-label="Tirar {path}">tirar</button>
					</li>
				{/each}
			</ul>
		{/if}
		<button type="button" class="word add-folder" onclick={add}>+ Adicionar pasta…</button>
		<p class="hint" id="group-hint">
			{group
				? 'A primeira pasta é a do grupo e fica. As outras vão junto com toda sessão aberta pelo + dele.'
				: 'Toda sessão aberta pelo + do grupo nasce na primeira pasta e trabalha também nas outras.'}
		</p>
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
			<button type="submit" class="go" disabled={busy}>{group ? 'Salvar' : 'Criar o grupo'}</button>
		</footer>
	</form>
</dialog>

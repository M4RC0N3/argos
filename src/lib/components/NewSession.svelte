<script lang="ts">
	// Cmd+N: the folder (starting at the chosen session's, with "Escolher…" for the folder picker)
	// and the name, already holding the suggestion from the folder; a conversation id, when given,
	// makes the session born resuming it. "Escolher…" takes several folders at once: the first is
	// the session's own, in the field, and the others (Claude Code's --add-dir) go each on a line
	// under it, with "principal" to be the session's own instead and "tirar". Enter opens the
	// session; a refusal, from the rules here or from the background process, is said under the name.
	import { onMount } from 'svelte';
	import { open as pickFolder } from '@tauri-apps/plugin-dialog';

	import { checkConversation, checkFolders, checkName, expandFolder, extraFolders, suggestion } from '$lib/newSession';
	import type { SessionView } from '$lib/types';

	interface Props {
		sessions: SessionView[];
		home: string;
		/** Where the folder field starts. */
		folder: string;
		/** The folders beyond it the dialog starts with: the chosen session's, for another session in the same ones. */
		folders?: string[];
		/** The name the field starts with: a post to hire is opened with the post's. */
		name?: string;
		/** Asks the background process; its refusal, or null once the session is open. */
		onCreate: (name: string, cwd: string, resume?: string, folders?: string[]) => Promise<string | null>;
		onClose: () => void;
	}

	let { sessions, home, folder: startFolder, folders: startMore = [], name: startName = '', onCreate, onClose }: Props =
		$props();

	let dialog: HTMLDialogElement | undefined = $state();
	let nameField: HTMLInputElement | undefined = $state();
	let folder = $state('');
	/** The folders beyond the session's own, as he picked them. */
	let more: string[] = $state([]);
	let name = $state('');
	let conversation = $state('');
	let error: string | null = $state(null);
	let busy = $state(false);

	onMount(() => {
		folder = startFolder;
		more = extraFolders(expandFolder(startFolder, home), startMore);
		name = startName || suggestion(expandFolder(folder, home), home);
		dialog?.showModal();
		nameField?.focus();
		nameField?.setSelectionRange(name.length, name.length);
	});

	/** A new folder brings its suggestion, unless he already wrote a name of his own. */
	function folderChanged(next: string) {
		const before = suggestion(expandFolder(folder, home), home);
		folder = next;
		if (name === before || name === '') name = suggestion(expandFolder(next, home), home);
		error = null;
	}

	/** One picker for every folder: the first picked is the session's own, the others go with it. */
	async function choose() {
		const picked = await pickFolder({
			directory: true,
			multiple: true,
			defaultPath: expandFolder(folder, home) || home || undefined,
			title: 'Pastas da sessão'
		});
		const list = typeof picked === 'string' ? [picked] : Array.isArray(picked) ? picked : [];
		if (list.length) {
			folderChanged(list[0]);
			more = extraFolders(list[0], list.slice(1));
		}
		nameField?.focus();
	}

	function drop(path: string) {
		more = more.filter((f) => f !== path);
		error = null;
	}

	/** The session is born in `path`, and the folder it was born in before goes with it. */
	function lead(path: string) {
		const before = expandFolder(folder, home);
		folderChanged(path);
		more = extraFolders(path, more.map((f) => (f === path ? before : f)));
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (busy) return;
		const resume = conversation.trim();
		const cwd = expandFolder(folder, home);
		const extra = extraFolders(cwd, more);
		error = (resume && checkConversation(resume)) || checkName(name, sessions) || checkFolders(extra);
		if (error) return;
		busy = true;
		error = await onCreate(name, cwd, resume || undefined, extra);
		busy = false;
		if (!error) dialog?.close();
	}
</script>

<dialog class="sheet" bind:this={dialog} onclose={onClose} aria-labelledby="new-session-title">
	<form onsubmit={submit}>
		<h2 id="new-session-title">Nova sessão</h2>
		<label for="new-session-folder">Pastas</label>
		<div class="folder">
			<input
				id="new-session-folder"
				value={folder}
				oninput={(e) => folderChanged(e.currentTarget.value)}
				spellcheck="false"
				autocomplete="off"
				aria-describedby="new-session-folders"
			/>
			<button type="button" class="word" onclick={choose}>Escolher…</button>
		</div>
		{#if more.length}
			<ul class="more" aria-label="Pastas a mais">
				{#each more as path (path)}
					<li>
						<span class="path" title={path}>{path}</span>
						<button type="button" class="word" onclick={() => lead(path)} aria-label="Tornar {path} a principal"
							>principal</button
						>
						<button type="button" class="word" onclick={() => drop(path)} aria-label="Tirar {path}">tirar</button>
					</li>
				{/each}
			</ul>
		{/if}
		<p class="hint" id="new-session-folders">
			Escolha uma pasta ou várias de uma vez: a sessão nasce na primeira e trabalha também nas outras.
		</p>
		<label for="new-session-conversation">Retomar a conversa (opcional)</label>
		<input
			id="new-session-conversation"
			bind:value={conversation}
			oninput={() => (error = null)}
			placeholder="id da conversa"
			spellcheck="false"
			autocomplete="off"
		/>
		<label for="new-session-name">Nome</label>
		<input
			id="new-session-name"
			bind:this={nameField}
			bind:value={name}
			oninput={() => (error = null)}
			spellcheck="false"
			autocomplete="off"
			aria-invalid={error ? 'true' : undefined}
			aria-describedby="new-session-error"
		/>
		<p class="error" id="new-session-error" role="alert">{error ?? ''}</p>
		<footer>
			<button type="button" class="word" onclick={() => dialog?.close()}>Cancelar</button>
			<button type="submit" class="go" disabled={busy}>Abrir a sessão</button>
		</footer>
	</form>
</dialog>

<script lang="ts">
	// "Novo perfil", drawn as
	// the sample he approved on 24/11, over the Nova sessão's sheet: the name, the folders (the first
	// is the main one, where the central opens; "Escolher…" takes several at once, and each other one
	// can be the main one or go), and the Claude Code account, a new one (`~/.claude-<nome>`) or one
	// that exists. An account another profile uses is said under it, never refused. Every refusal is
	// argosd's, said under the fields, and the button waits until he changes one of them.
	import { onMount, tick } from 'svelte';
	import { open as pickFolder } from '@tauri-apps/plugin-dialog';

	import { newAccount, profileRequest, refusedField, sharedLine, sharedWith } from '$lib/newProfile';
	import { expandFolder, extraFolders } from '$lib/newSession';
	import type { ProfileView } from '$lib/types';

	interface Props {
		profiles: ProfileView[];
		home: string;
		/** Where the folder field starts. */
		folder: string;
		/** Asks the background process; its refusal, or null once the profile is in the table. */
		onCreate: (body: ReturnType<typeof profileRequest>) => Promise<string | null>;
		onClose: () => void;
	}

	let { profiles, home, folder: startFolder, onCreate, onClose }: Props = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let nameField: HTMLInputElement | undefined = $state();
	let folderField: HTMLInputElement | undefined = $state();
	let accountField: HTMLInputElement | undefined = $state();
	let name = $state('');
	let folder = $state('');
	let more = $state<string[]>([]);
	let kind = $state<'new' | 'existing'>('new');
	let existing = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	const account = $derived(kind === 'new' ? newAccount(home, name) : existing);
	const shared = $derived(kind === 'existing' ? sharedWith(existing, profiles, home) : null);
	const hint = $derived(
		kind === 'new'
			? 'A pasta nasce vazia. A primeira sessão deste perfil pede o /login do Claude Code.'
			: shared
				? sharedLine(shared)
				: ''
	);
	/** The field a refusal names, for its border. */
	const bad = $derived(refusedField(error));

	onMount(() => {
		folder = startFolder;
		dialog?.showModal();
		nameField?.focus();
	});

	function changed() {
		error = null;
	}

	async function chooseFolders() {
		const picked = await pickFolder({
			directory: true,
			multiple: true,
			defaultPath: expandFolder(folder, home) || home || undefined,
			title: 'Pastas do perfil'
		});
		const list = typeof picked === 'string' ? [picked] : Array.isArray(picked) ? picked : [];
		if (list.length) {
			folder = list[0];
			more = extraFolders(list[0], list.slice(1));
			changed();
		}
	}

	async function chooseAccount() {
		const picked = await pickFolder({
			directory: true,
			defaultPath: expandFolder(existing, home) || home || undefined,
			title: 'Conta do Claude Code'
		});
		if (typeof picked === 'string') {
			existing = picked;
			changed();
		}
	}

	/** `path` is the main folder, and the main one of before goes with the others. */
	function lead(path: string) {
		const before = expandFolder(folder, home);
		folder = path;
		more = extraFolders(path, more.map((f) => (f === path ? before : f)));
		changed();
	}

	function drop(path: string) {
		more = more.filter((f) => f !== path);
		changed();
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (busy || error) return;
		busy = true;
		error = await onCreate(profileRequest(name, folder, more, kind === 'new' ? null : existing, home));
		busy = false;
		if (!error) return dialog?.close();
		// The held button lets the focus fall out of the dialog: the keys go to the field it names.
		await tick();
		(bad === 'folder' ? folderField : bad === 'account' ? accountField : nameField)?.focus();
	}
</script>

<dialog class="sheet" bind:this={dialog} onclose={onClose} aria-labelledby="new-profile-title">
	<form onsubmit={submit}>
		<h2 id="new-profile-title">Novo perfil</h2>
		<label for="new-profile-name">Nome</label>
		<input
			id="new-profile-name"
			bind:this={nameField}
			bind:value={name}
			oninput={changed}
			spellcheck="false"
			autocomplete="off"
			aria-invalid={bad === 'name' ? 'true' : undefined}
			aria-describedby="new-profile-name-hint"
		/>
		<p class="hint" id="new-profile-name-hint">
			Letras minúsculas, números e hífen. É o nome do perfil no trilho e o da pasta da conta.
		</p>
		<label for="new-profile-folder">Pastas</label>
		<div class="folder">
			<input
				id="new-profile-folder"
				bind:this={folderField}
				bind:value={folder}
				oninput={changed}
				spellcheck="false"
				autocomplete="off"
				aria-invalid={bad === 'folder' ? 'true' : undefined}
				aria-describedby="new-profile-folders-hint"
			/>
			<span class="mark">principal</span>
			<button type="button" class="word" onclick={chooseFolders}>Escolher…</button>
		</div>
		{#if more.length}
			<ul class="more" aria-label="Pastas a mais">
				{#each more as path (path)}
					<li>
						<span class="path" title={path}>{path}</span>
						<button type="button" class="word" onclick={() => lead(path)} aria-label="Tornar {path} a principal"
							>tornar principal</button
						>
						<button type="button" class="word" onclick={() => drop(path)} aria-label="Tirar {path}">tirar</button>
					</li>
				{/each}
			</ul>
		{/if}
		<p class="hint" id="new-profile-folders-hint">
			Uma sessão aberta numa destas pastas é deste perfil. A central dele abre na primeira.
		</p>
		<span class="label" id="new-profile-account-label">Conta do Claude Code</span>
		<div class="choice" role="radiogroup" aria-labelledby="new-profile-account-label">
			<label><input type="radio" name="new-profile-kind" value="new" bind:group={kind} onchange={changed} /> Nova</label>
			<label
				><input type="radio" name="new-profile-kind" value="existing" bind:group={kind} onchange={changed} /> Uma que já
				existe</label
			>
		</div>
		{#if kind === 'new'}
			<input
				id="new-profile-account"
				bind:this={accountField}
				value={account}
				readonly
				aria-label="Pasta da conta"
				aria-invalid={bad === 'account' ? 'true' : undefined}
				aria-describedby="new-profile-account-hint"
			/>
		{:else}
			<div class="folder">
				<input
					id="new-profile-account"
					bind:this={accountField}
					bind:value={existing}
					oninput={changed}
					spellcheck="false"
					autocomplete="off"
					aria-label="Pasta da conta"
					aria-invalid={bad === 'account' ? 'true' : undefined}
					aria-describedby="new-profile-account-hint"
				/>
				<button type="button" class="word" onclick={chooseAccount}>Escolher…</button>
			</div>
		{/if}
		<p class="hint" id="new-profile-account-hint">{hint}</p>
		<p class="error" id="new-profile-error" role="alert">{error ?? ''}</p>
		<footer>
			<button type="button" class="word" onclick={() => dialog?.close()}>Cancelar</button>
			<button type="submit" class="go" disabled={busy || !!error}>Criar o perfil</button>
		</footer>
	</form>
</dialog>

<style lang="scss">
	// What the Nova sessão's sheet does not have, as the sample draws it.
	.label {
		display: block;
		margin: 16px 0 7px;
		font-size: 13px;
		font-weight: 600;
		color: var(--soft);
	}

	.mark {
		font-size: 13.5px;
		font-weight: 500;
		color: var(--faint);
	}

	.choice {
		display: flex;
		gap: 22px;
		margin: 0 0 9px;

		label {
			display: flex;
			align-items: center;
			gap: 7px;
			margin: 0;
			font-size: 14.5px;
			font-weight: 400;
			color: var(--ink);
			cursor: pointer;
		}

		input {
			width: auto;
			margin: 0;
			padding: 0;
			accent-color: var(--call);
		}
	}

	input[readonly] {
		color: var(--soft);
	}
</style>

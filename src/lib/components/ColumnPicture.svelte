<script lang="ts">
	// A picture in a tab of the reading column (his idea of 23/11: "quão dificil é renderizar a
	// imagem direto aqui no terminal?"), drawn by the window itself, duck-os or not. The page never
	// hands the file's path to the engine: it asks the shell for the bytes, once, with the folders of
	// the session whose tab this is, and draws an address that carries them. What the shell refuses
	// (a file out of those folders, one that is no picture, one too big: `argos_core::picture`) is
	// said in a line, and nothing is drawn. The bytes live only while this tab is on screen.
	import { onMount } from 'svelte';

	import type { Link } from '$lib/links';
	import { NO_PICTURE_SHELL, pictureMime, pictureUrl } from '$lib/picture';
	import type { Transport } from '$lib/transport';

	interface Props {
		/** The file, as the shell found it on disk. */
		path: string;
		/** The folder of the session whose tab this is, and the ones it has beyond it. */
		cwd: string;
		folders: string[];
		transport: Transport;
		/** A link for the window to open: the picture's place in the Finder. */
		onLink: (link: Link) => void;
	}

	let { path, cwd, folders, transport, onLink }: Props = $props();

	/** The address that carries the bytes; null until they come, and for a refusal. */
	let url: string | null = $state(null);
	let refusal: string | null = $state(null);
	/** At its own size, scrolling, in place of fitted to the column. */
	let whole = $state(false);

	const name = $derived(path.split('/').pop() ?? path);

	onMount(() => {
		let alive = true;
		const mime = pictureMime(path);
		if (!transport.picture || !mime) {
			refusal = NO_PICTURE_SHELL;
			return;
		}
		void transport.picture(path, cwd, folders).then(({ bytes, error }) => {
			// The tab left while the shell read: nothing of it is kept.
			if (!alive) return;
			if (bytes) url = pictureUrl(bytes, mime);
			else refusal = error ?? NO_PICTURE_SHELL;
		});
		return () => {
			alive = false;
		};
	});
</script>

<div class="pane">
	<header>
		<span class="where" title={path}>{path}</span>
		<button type="button" class="word" title="Mostrar no Finder" onclick={() => onLink({ kind: 'reveal', path })}>Finder</button>
	</header>
	{#if url}
		<div class="stage" class:whole>
			<button
				type="button"
				class="picture"
				class:whole
				title={whole ? 'Ajustar à coluna' : 'Ampliar'}
				aria-pressed={whole}
				onclick={() => (whole = !whole)}
			>
				<img src={url} alt={name} draggable="false" />
			</button>
		</div>
	{:else if refusal}
		<p class="line">{refusal}</p>
	{/if}
</div>

<style lang="scss">
	.pane {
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

	// Fitted: the picture whole inside the column, never larger than it is. At its own size the
	// stage scrolls, from the picture's top left corner.
	.stage {
		flex: 1;
		min-height: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 20px;
		overflow: hidden;

		&.whole {
			display: block;
			overflow: auto;
		}
	}

	.picture {
		display: flex;
		max-width: 100%;
		max-height: 100%;
		border: 0;
		padding: 0;
		background: none;
		cursor: zoom-in;

		img {
			display: block;
			max-width: 100%;
			max-height: 100%;
			object-fit: contain;
			border-radius: 4px;
			box-shadow: 0 0 0 1px var(--line);
		}

		&.whole {
			display: block;
			max-width: none;
			max-height: none;
			cursor: zoom-out;

			img {
				max-width: none;
				max-height: none;
			}
		}
	}

	.line {
		max-width: 460px;
		margin: 0;
		padding: 48px 32px 0;
		font-size: 17px;
		line-height: 1.55;
		color: var(--soft);
	}
</style>

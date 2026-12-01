// A picture an answer names, shown in a tab of the reading column and drawn by the window itself
// (his idea of 23/11). The window only knows a picture by its name: whether the column may show
// the file (the session's folders, Claude Code's temporary one, its first bytes, its size) is the
// shell's to decide (`argos_core::picture`), and nothing here asks the network for anything.

/**
 * The pictures the column shows, by the extension in lower case, and what each is to the page.
 * The same list as the core's (`picture::PICTURES`, held equal by `core/tests/pictures.rs`). A
 * drawing (`svg`) is out on purpose.
 */
export const PICTURES: Record<string, string> = {
	png: 'image/png',
	jpg: 'image/jpeg',
	jpeg: 'image/jpeg',
	gif: 'image/gif',
	webp: 'image/webp'
};

/** What a picture is to the page, by the extension of the path's last part; null for anything else. */
export function pictureMime(path: string): string | null {
	const name = path.slice(path.lastIndexOf('/') + 1);
	const dot = name.lastIndexOf('.');
	if (dot <= 0) return null;
	const extension = name.slice(dot + 1).toLowerCase();
	// Only the list's own names: `constructor` is no kind of picture.
	return Object.prototype.hasOwnProperty.call(PICTURES, extension) ? PICTURES[extension] : null;
}

/** What the tab says when the window's shell is one of before the pictures. */
export const NO_PICTURE_SHELL = 'Reabra a janela do Argos para ver a imagem.';

/** The bytes the shell handed over, as an address that carries them: the page fetches nothing. */
export function pictureUrl(bytes: ArrayBuffer | Uint8Array, mime: string): string {
	const view = ArrayBuffer.isView(bytes)
		? new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength)
		: new Uint8Array(bytes);
	// In pieces: a call with every byte as an argument would pass what a call may take.
	const PIECE = 0x8000;
	let text = '';
	for (let i = 0; i < view.length; i += PIECE) text += String.fromCharCode(...view.subarray(i, i + PIECE));
	return `data:${mime};base64,${btoa(text)}`;
}

// A picture an answer names, in a tab of the reading column (his idea of 23/11): what the window
// knows of it before the click, and how the bytes the shell hands over become what the page draws.
import { expect, test } from 'vitest';

import { PICTURES, pictureMime, pictureUrl } from '../src/lib/picture';

test('a picture is known by the extension of its last part', () => {
	expect(pictureMime('/w/obra/tela.png')).toBe('image/png');
	expect(pictureMime('docs/foto.jpg')).toBe('image/jpeg');
	expect(pictureMime('docs/foto.jpeg')).toBe('image/jpeg');
	expect(pictureMime('anim.gif')).toBe('image/gif');
	expect(pictureMime('arte.webp')).toBe('image/webp');
	expect(pictureMime('/w/obra/TELA.PNG')).toBe('image/png');
	// His yes left the drawing out.
	expect(pictureMime('/w/obra/logo.svg')).toBeNull();
	expect(pictureMime('/w/obra/plano.md')).toBeNull();
	expect(pictureMime('/w/obra/tela')).toBeNull();
	// Mutation: the extension read anywhere in the path -> a folder's name makes a picture.
	expect(pictureMime('/w/fotos.png/leia')).toBeNull();
	expect(pictureMime('/w/obra/.png')).toBeNull();
	// Mutation: a name of Object's own read as a kind -> `tela.constructor` is a picture.
	expect(pictureMime('/w/obra/tela.constructor')).toBeNull();
	expect(Object.keys(PICTURES).sort()).toEqual(['gif', 'jpeg', 'jpg', 'png', 'webp']);
});

test('the bytes become an address that carries them, with nothing to fetch', () => {
	const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47]);
	expect(pictureUrl(png.buffer, 'image/png')).toBe('data:image/png;base64,iVBORw==');
	expect(pictureUrl(png, 'image/png')).toBe('data:image/png;base64,iVBORw==');
	// More than one chunk of the encoder, whole and in order.
	const big = new Uint8Array(100_000).map((_, i) => i % 251);
	const url = pictureUrl(big, 'image/webp');
	expect(url.startsWith('data:image/webp;base64,')).toBe(true);
	const back = Uint8Array.from(atob(url.slice(url.indexOf(',') + 1)), (c) => c.charCodeAt(0));
	expect(back).toEqual(big);
});

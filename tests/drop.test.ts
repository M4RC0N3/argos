import { describe, expect, test } from 'vitest';

import { afterDrop, dropNotice, droppedText } from '../src/lib/drop';

describe('files dropped on the window', () => {
	test('a file is its path and a space, for the message to go on', () => {
		expect(droppedText(['/tmp/a.png'])).toBe('/tmp/a.png ');
	});

	test('spaces and the shell specials go escaped, as iTerm pastes a path', () => {
		expect(droppedText(['/tmp/Captura de Tela (1).png'])).toBe('/tmp/Captura\\ de\\ Tela\\ \\(1\\).png ');
		expect(droppedText(["/tmp/it's $a&b.png"])).toBe("/tmp/it\\'s\\ \\$a\\&b.png ");
	});

	test('an accent and the narrow space of a macOS screenshot name stay as they are', () => {
		expect(droppedText(['/tmp/às 14.png'])).toBe('/tmp/às 14.png ');
	});

	test('several files go in one line', () => {
		expect(droppedText(['/tmp/a.png', '/tmp/b c.png'])).toBe('/tmp/a.png /tmp/b\\ c.png ');
	});

	test('no file is no text', () => {
		expect(droppedText([])).toBe('');
	});
});

describe('what a drag says before it lands', () => {
	const open = { name: 'argos', open: true };

	test('a file over an open session says where it goes', () => {
		expect(dropNotice(['/a.png'], open, false)).toBe('Solte para anexar à sessão argos');
	});

	test('a drag with no file says so', () => {
		expect(dropNotice([], open, false)).toBe('Esse arraste não traz um arquivo');
	});

	test('a closed session cannot take it', () => {
		expect(dropNotice(['/a.png'], { name: 'argos', open: false }, false)).toBe('A sessão argos está fechada');
	});

	test('with no session chosen it asks for one', () => {
		expect(dropNotice(['/a.png'], null, false)).toBe('Escolha uma sessão para anexar');
	});

	test('with a dialog open nothing is said, because nothing lands', () => {
		expect(dropNotice(['/a.png'], open, true)).toBeNull();
		expect(dropNotice([], open, true)).toBeNull();
	});
});

describe('what a drop does once it lands', () => {
	const open = { name: 'argos', open: true };

	test('a file over an open session is pasted, and nothing is left on screen', () => {
		expect(afterDrop(['/d/1-a b.png'], open, false)).toEqual({ paste: '/d/1-a\\ b.png ', line: null, note: null });
	});

	test('a drop with no file pastes nothing and says why', () => {
		expect(afterDrop([], open, false)).toEqual({ paste: null, line: 'Esse arraste não traz um arquivo', note: 'empty' });
	});

	test('a closed session keeps the line that says so', () => {
		expect(afterDrop(['/a.png'], { name: 'argos', open: false }, false)).toEqual({
			paste: null,
			line: 'A sessão argos está fechada',
			note: 'refused'
		});
	});

	test('with no session chosen it pastes nowhere', () => {
		expect(afterDrop(['/a.png'], null, false)).toEqual({ paste: null, line: 'Escolha uma sessão para anexar', note: 'refused' });
	});

	test('with a dialog open the drop lands nowhere and says nothing', () => {
		expect(afterDrop(['/a.png'], open, true)).toEqual({ paste: null, line: null, note: 'blocked' });
	});
});

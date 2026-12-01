const SHELL_SPECIAL = /[ \t\\'"`$&|;<>()[\]{}*?!#]/g;

/**
 * What files dropped on the window paste in the terminal, as iTerm does: each path with the shell's
 * specials escaped, a space after each. Claude Code reads a pasted image path as the image.
 */
export function droppedText(paths: string[]): string {
	return paths.map((path) => `${path.replace(SHELL_SPECIAL, '\\$&')} `).join('');
}

/**
 * What a drag over the window says before it lands; null where it would land nowhere and nothing
 * should be promised. Which line shows also tells why a drag failed: none, the event never came;
 * "não traz um arquivo", it came with no path.
 */
export function dropNotice(
	paths: string[],
	session: { name: string; open: boolean } | null,
	blocked: boolean
): string | null {
	if (blocked) return null;
	if (!paths.length) return 'Esse arraste não traz um arquivo';
	if (!session) return 'Escolha uma sessão para anexar';
	if (!session.open) return `A sessão ${session.name} está fechada`;
	return `Solte para anexar à sessão ${session.name}`;
}

/** A drop's outcome as the drop log names it, said by the page to the shell. */
export type DropNote = 'empty' | 'refused' | 'blocked';

/**
 * What a drop that landed does: the text to paste, or the line that stays on screen to say why
 * nothing was pasted, and the word the drop log keeps when nothing was.
 */
export function afterDrop(
	paths: string[],
	session: { name: string; open: boolean } | null,
	blocked: boolean
): { paste: string | null; line: string | null; note: DropNote | null } {
	if (blocked) return { paste: null, line: null, note: 'blocked' };
	if (!paths.length) return { paste: null, line: dropNotice(paths, session, blocked), note: 'empty' };
	if (!session?.open) return { paste: null, line: dropNotice(paths, session, blocked), note: 'refused' };
	return { paste: droppedText(paths), line: null, note: null };
}

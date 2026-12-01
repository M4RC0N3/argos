// The colors of a shell command's words, as the rich pieces mockup paints them (spec 2026-11-04,
// peças ricas, the `sh` of the mockup): the program, its options, what is quoted, the paths and the
// operators. Pure, and no parser: a word's kind comes from its shape and from what came before it.

import { isPath, linkSpanAt } from './links';

export type ShellKind = 'program' | 'option' | 'string' | 'path' | 'operator' | 'plain';

/** A word of the command, by its place in the text: `end` past its last character. */
export interface ShellToken {
	start: number;
	end: number;
	kind: ShellKind;
}

/** A quote (to its end, or to the end of the text), an operator, a new line, spaces, or a word. */
const WORD = /'[^']*'?|"[^"]*"?|&&|\|\||>>|2>|[;|&<>]|\n|[^\S\n]+|[^\s;|&<>'"]+/g;
const OPERATOR = /^(&&|\|\||;|\||&)$/;
const REDIRECT = /^(>>|2>|>|<)$/;
const ASSIGNMENT = /^[A-Za-z_][A-Za-z0-9_]*=/;
const PATH = /^[~/.$]|\//;

export function shellTokens(text: string): ShellToken[] {
	const tokens: ShellToken[] = [];
	// The next word is the program: at the start, after an operator or a new line.
	let program = true;
	// The next word is what a redirection reads or writes, never a program.
	let target = false;
	for (const m of text.matchAll(WORD)) {
		const word = m[0];
		const start = m.index;
		const end = start + word.length;
		if (/^\s+$/.test(word)) {
			if (word === '\n') program = true;
			continue;
		}
		let kind: ShellKind;
		if (OPERATOR.test(word)) {
			kind = 'operator';
			program = true;
		} else if (REDIRECT.test(word)) {
			kind = 'operator';
			target = true;
		} else if (word.startsWith("'") || word.startsWith('"')) {
			kind = 'string';
			if (!target) program = false;
			target = false;
		} else if (target) {
			kind = PATH.test(word) ? 'path' : 'plain';
			target = false;
		} else if (program && ASSIGNMENT.test(word)) {
			kind = 'plain';
		} else if (program) {
			kind = 'program';
			program = false;
		} else if (word.startsWith('-')) kind = 'option';
		else if (PATH.test(word)) kind = 'path';
		else kind = 'plain';
		tokens.push({ start, end, kind });
	}
	return tokens;
}

/**
 * What inline code alone on its rows reads as (10/11): something to run, a file's path, or a text
 * to copy. Until then every lone code was a command, and an address came out with "Av." in a
 * program's color.
 */
export type Reads = 'command' | 'file' | 'text';

/** Programs whose name is enough: `make test` has no option, operator or path to say it is a command. */
const KNOWN = new Set(
	(
		'make git cargo npm npx node docker gh bash sh zsh ssh scp rsync curl wget cd ls pwd cat cp mv rm mkdir touch chmod chown ' +
		'echo printf python python3 pip pip3 uv bun deno brew open pbcopy pbpaste osascript launchctl claude perfis argosd rtk ' +
		'sudo kill pkill ps top df du tail head grep rg find sed awk sort wc tar zip unzip tee xargs export source test which env ' +
		'terraform kubectl psql sqlite3 ruby go rustc rustup pnpm yarn tmux code jq'
	).split(' ')
);
/** A slash command of Claude Code: one lowercase word after the slash. */
const SLASH = /^\/[a-z][a-z-]*$/;
/** The folders at the root that a slash and one lowercase word name: a path, never a slash command. */
const ROOTS = new Set(['tmp', 'usr', 'etc', 'var', 'opt', 'bin', 'sbin', 'lib', 'dev', 'home', 'mnt', 'root', 'private']);
/** A program by its name: lowercase, as the programs of a shell are. "Rua", "Av." and "40000-000" are none. */
const PROGRAM = /^[a-z_][a-z0-9_.+-]*$/;
/** A program by its path: from the root, the home, here, a variable, or a folder of two letters or more ("e/ou" is a word). */
const PROGRAM_PATH = /^(?:\.{1,2}\/|~\/|\/|\$[A-Za-z_{]|[a-z][a-z0-9_.+-]+\/)[\p{L}\p{N}_.@+~\-/${}]*$/u;
/**
 * An assignment before the program, with its value: quoted, or up to the next blank. One character
 * of the value at each repeat: a run of them inside the repeat has as many ways to be cut as it has
 * letters to the power of two, and a key with nothing after it would try them all.
 */
const LEADING_ASSIGNMENT = /^[A-Za-z_][A-Za-z0-9_]*=(?:"[^"]*"|'[^']*'|[^\s"'])*\s+/;
const OPTION = /^--?[A-Za-z]/;
const JOINS = /^(?:&&|\|\||>>|2>&1|2>|[|;<>])$/;
/**
 * A word that names a place: the home, a variable, or a path as a Cmd+click reads one (`isPath`).
 * A slash alone says nothing: "15/11", "e/ou" and a web address have one, and a sentence with one
 * of them is no command.
 */
const placed = (word: string) => word.startsWith('~') || word.startsWith('$') || isPath(word);

/**
 * What a lone inline code reads as. A command only by a sign of one, since a text in a program's
 * colors is the worse mistake and a command in plain words still has its box and its copy: a slash
 * command; `!` or an assignment before a program; a known program; a program given by its path
 * with something after it; or a lowercase word with an option, an operator or a place after it.
 * One path and nothing else is a file. The first line says it for the lines after it.
 */
export function readsAs(text: string): Reads {
	const whole = text.trim();
	if (!whole) return 'text';
	if (SLASH.test(whole) && !ROOTS.has(whole.slice(1))) return 'command';
	if (!/\s/.test(whole)) {
		const span = linkSpanAt(whole, 0);
		if (span?.link.kind === 'path' && span.end === whole.length) return 'file';
	}
	let line = whole.split('\n')[0].trim();
	const bang = line.startsWith('!');
	if (bang) line = line.slice(1).trimStart();
	let assigned = false;
	for (let m = LEADING_ASSIGNMENT.exec(line); m; m = LEADING_ASSIGNMENT.exec(line)) {
		line = line.slice(m[0].length);
		assigned = true;
	}
	const [first, ...rest] = line.split(/\s+/).filter(Boolean);
	if (!first) return 'text';
	const byPath = PROGRAM_PATH.test(first);
	if (!PROGRAM.test(first) && !byPath) return 'text';
	if (bang || assigned || KNOWN.has(first)) return 'command';
	if (byPath) return rest.length ? 'command' : 'text';
	return rest.some((word) => OPTION.test(word) || JOINS.test(word) || placed(word)) ? 'command' : 'text';
}

/**
 * The words of a lone inline code, by what it reads as: a command's by their kinds, a file's as
 * one path and a text's as one plain run, the blanks at its ends left out.
 */
export function loneTokens(text: string, reads: Reads = readsAs(text)): ShellToken[] {
	if (reads === 'command') return shellTokens(text);
	const start = text.length - text.trimStart().length;
	const end = text.trimEnd().length;
	return end > start ? [{ start, end, kind: reads === 'file' ? 'path' : 'plain' }] : [];
}

/**
 * The files an `open` clicked in an answer opens in their app, by their extension: the list of
 * `argos_core::link::DOCUMENTS`, which decides. Here it only says, before the click, what the click
 * will do; `core/tests/open_documents.rs` holds the two equal. A page (`html`) is in it by his
 * decision of 10/11; a drawing (`svg`), `htm` and the old Office formats are out of it on purpose:
 * they may carry something that runs when opened.
 */
export const DOCUMENTS = new Set(
	(
		'pdf png jpg jpeg gif webp heic tiff bmp txt md markdown csv tsv json log rtf docx xlsx pptx pages numbers key ' +
		'odt ods odp epub mp3 m4a wav mp4 mov m4v html'
	).split(' ')
);

/** What a click on an `open` will do: a web address in the browser, a document in its app, anything else shown in the Finder. */
export type OpensAs = 'web' | 'document' | 'finder';

/** A target with no quotes: nothing in it that would make a shell read two words, or another word in its place. */
const BARE_TARGET = /^[^\s"'\\$`;&|<>(){}*[\]!]+$/;
/** A target in double quotes, with nothing in it the shell would expand. */
const DOUBLE_QUOTED = /^"([^"\\$`\n]+)"$/;
const SINGLE_QUOTED = /^'([^'\n]+)'$/;
/** A target that names its scheme, as an address does. */
const SCHEME = /^[a-z][a-z0-9+.-]*:/i;
const WEB_TARGET = /^https?:\/\//i;

/**
 * The one target of an `open` command, or null (10/11, his request: an `open` in an answer opens
 * on a click). Only when the line is `open` and one target and nothing else, with `!` before it or
 * not: no option, no second target, no operator, no variable, no substitution, no pattern, no
 * second line. A target with a scheme is a web address or none. The window never runs the text:
 * it hands this target to the shell, which decides what `open` does with it (`argos_core::link`).
 */
export function openTarget(text: string): string | null {
	if (text.includes('\n')) return null;
	const rest = /^!?\s*open\s+(\S.*)$/.exec(text.trim())?.[1].trim();
	if (!rest) return null;
	const target = DOUBLE_QUOTED.exec(rest)?.[1] ?? SINGLE_QUOTED.exec(rest)?.[1] ?? (BARE_TARGET.test(rest) ? rest : null);
	if (target === null || !target.trim() || target.startsWith('-')) return null;
	if (SCHEME.test(target) && !WEB_TARGET.test(target)) return null;
	return target;
}

/** What a click on an `open` of this target will do, by its shape. The shell decides; where it finds more than the shape says, it does less: it shows. */
export function opensAs(target: string): OpensAs {
	if (WEB_TARGET.test(target)) return 'web';
	const name = target.slice(target.lastIndexOf('/') + 1);
	const dot = name.lastIndexOf('.');
	return dot > 0 && DOCUMENTS.has(name.slice(dot + 1).toLowerCase()) ? 'document' : 'finder';
}

/** Characters a command placed in a row's column terminal may have (`argos_core::terminal::PLACE_MAX`). */
const PLACE_MAX = 2000;
/** A `!` zsh reads as a mark of his history: one with anything after it but a blank, `=`, `(` or the end. */
const HISTORY_MARK = /!(?![ \t=(]|$)/;

/** Claude Code's own command, with what comes after it or not: its first word is a slash command. */
function slashCommand(text: string): boolean {
	const first = text.trim().split(/\s+/)[0];
	return SLASH.test(first) && !ROOTS.has(first.slice(1));
}

/**
 * What the column terminal's button takes from a lone code (slice C), or null for no button: the
 * text argosd places at the prompt of the row's shell, never run. Only a command, and one line for
 * the shell: not a slash command (Claude Code's own), not the `open` of one target (that has its
 * own button, whatever ends its line), not two lines, and not over the core's ceiling. The text
 * is the one the core's `text` gives for the same code, since argosd applies it to whatever the
 * window sends: one `!` in front goes, with the spaces right after it, and so do the line breaks
 * at the end; the ceiling counts characters (code points, not UTF-16 units) of that text.
 *
 * A history mark gives nothing: zsh expands a `!` from his history at his Enter and, by default,
 * runs what it made without showing it first, so the line that runs would not be the one he saw.
 * That is a `!` left in the text (the one in front, Claude Code's shell prefix, is gone) with
 * anything after it but a blank, `=`, `(` or the end; quotes and a backslash are not read, since
 * refusing more is safe (he has copiar). A `!` after a leading blank gives nothing either: the
 * core keeps it there. A character he cannot see is argosd's to refuse, with its own phrase.
 */
export function takeText(copy: string): string | null {
	if (readsAs(copy) !== 'command' || slashCommand(copy)) return null;
	const lead = copy.trimStart();
	if (lead !== copy && lead.startsWith('!')) return null;
	const line = copy.startsWith('!') ? copy.slice(1).replace(/^ +/, '') : copy;
	// A loop, not `/[\n\r]+$/`: that one tries again from every line break of a long run.
	let end = line.length;
	while (end > 0 && (line[end - 1] === '\n' || line[end - 1] === '\r')) end -= 1;
	const text = line.slice(0, end);
	if (text.includes('\n') || text.includes('\r') || [...text].length > PLACE_MAX) return null;
	if (HISTORY_MARK.test(text)) return null;
	return openTarget(text) === null ? text : null;
}

/**
 * Argosd's refusal to take a row off the rail while its column terminal runs a command
 * (`argos_core::terminal::RUNNING`): the one refusal of Tirar do trilho that his yes overrules,
 * with force. The window compares argosd's answer with it; `core/tests/terminal_phrases.rs`
 * holds the two equal, as it does the two phrases below.
 */
export const RUNNING = 'O terminal desta sessão está rodando um comando.';

/**
 * Argosd's phrase for a column terminal whose shell is not at its prompt
 * (`argos_core::terminal::BUSY`); the window says it too for a second take of a row while one is
 * on its way, so a command lands once.
 */
export const TERMINAL_BUSY = 'O terminal está ocupado.';

/**
 * Argosd's phrase for a column terminal whose shell has not reached its first prompt yet
 * (`argos_core::terminal::STARTING`): a card hears it as busy, since a later click may place.
 */
export const TERMINAL_STARTING = 'O terminal ainda está abrindo.';

/**
 * Argosd's refusal to a client it does not read as the window
 * (`argos_core::terminal::NOT_THE_WINDOW`): the window tells him to reopen it instead.
 */
export const NOT_THE_WINDOW = 'Só a janela do Argos fala com o terminal da coluna.';

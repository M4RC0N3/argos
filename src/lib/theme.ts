// The terminal reads like the iTerm Leitura profile (his comfort: moderate contrast, large type).
// The 16 ANSI colors stay xterm.js's own: Claude Code paints with the RGB of its `custom:leitura`
// theme, and the ANSI ones barely show in it.

import type { ITerminalOptions } from '@xterm/xterm';

import type { ShellKind } from './shell';

export const TERMINAL_OPTIONS = {
	fontFamily: "'JetBrains Mono', Menlo, monospace",
	fontSize: 16,
	lineHeight: 1.4,
	// A session keeps 200 lines, about four screens, as argosd does (core/src/history.rs
	// SESSION_LINES), which replays no more on attach. His words of 26/11: "nao preciso dessas
	// mensagem AQUI NO MEU TERMINAL". Claude Code keeps the conversation; the terminal does not.
	scrollback: 200,
	// Option+drag selects text while Claude Code takes the mouse (its full screen asks for every
	// motion), as in iTerm.
	macOptionClickForcesSelection: true,
	// The unicode 11 widths are a proposed API of xterm.js.
	allowProposedApi: true,
	theme: {
		background: '#2a2825',
		foreground: '#d4cdbe',
		cursor: '#d98b5f',
		cursorAccent: '#2a2825',
		selectionBackground: '#4a4036'
	}
} satisfies ITerminalOptions;

/**
 * The shell of the column: the terminal's options with a smaller letter and the longer history of
 * a shell (core/src/history.rs SHELL_LINES), since what scrolls by there is command output.
 */
export const SHELL_OPTIONS = {
	...TERMINAL_OPTIONS,
	theme: { ...TERMINAL_OPTIONS.theme },
	fontSize: 13,
	scrollback: 2000
} satisfies ITerminalOptions;

/**
 * The reading's colors for the pieces painted in the terminal (spec 2026-11-04): the `--leitura-*`
 * tones of the duck-os reading and the background of its callout. An xterm decoration takes only
 * `#RRGGBB`.
 */
export const PIECE_COLORS = {
	surface: '#2f2d29',
	label: '#93cbc2',
	attention: '#e3c98d',
	state: '#a39b8d',
	feito: '#a9c79b',
	aberto: '#e3c98d',
	bloqueado: '#e39a86',
	dot: '#a39b8d',
	rule: '#4a463f',
	background: '#2a2825',
	/** Behind a command: the mockup's black at 16% over the terminal's background. */
	box: '#23221f'
} as const;

/** The colors of a command's words, from the rich pieces mockup (`.prog`, `.flag`, `.str`, `.path`, `.op`). */
export const WORD_COLORS = {
	program: '#93cbc2',
	option: '#e3c98d',
	string: '#a9c79b',
	path: '#d4cdbe',
	operator: '#979080',
	plain: '#d4cdbe'
} as const satisfies Record<ShellKind, string>;

/** The line under a path in a command, as the mockup draws it. */
export const PATH_LINE = 'rgb(255 255 255 / 0.22)';

/**
 * The mermaid theme of the diagrams drawn in the terminal, from the rich pieces mockup (spec
 * 2026-11-04): the terminal's background, the sheet's raised tone for the boxes, the reading's
 * soft tone for the lines, and the interface's font.
 */
export const DIAGRAM_THEME = {
	darkMode: true,
	background: '#2a2825',
	primaryColor: '#34312c',
	primaryTextColor: '#ede7db',
	primaryBorderColor: '#5c574d',
	lineColor: '#a39b8d',
	secondaryColor: '#3a362f',
	tertiaryColor: '#2a2825',
	edgeLabelBackground: '#2a2825',
	fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif",
	fontSize: '15.5px'
} as const;

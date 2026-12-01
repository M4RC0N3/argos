import { expect, test } from 'vitest';

import { loneTokens, openTarget, opensAs, readsAs, shellTokens, takeText } from '../src/lib/shell';

/** Each word of the command with its kind, in order. */
const words = (text: string) => shellTokens(text).map((t) => [text.slice(t.start, t.end), t.kind]);

test('the program, its options, a path and a plain word', () => {
	expect(words('git -C ~/x pull --ff-only')).toEqual([
		['git', 'program'],
		['-C', 'option'],
		['~/x', 'path'],
		['pull', 'plain'],
		['--ff-only', 'option']
	]);
});

test('after each operator comes a program', () => {
	expect(words('a && b | c; d').filter(([, kind]) => kind !== 'operator')).toEqual([
		['a', 'program'],
		['b', 'program'],
		['c', 'program'],
		['d', 'program']
	]);
	expect(words('a && b').map(([, kind]) => kind)).toEqual(['program', 'operator', 'program']);
});

test('after a new line comes a program', () => {
	expect(words("printf 'um\\n'\nprintf x")).toEqual([
		['printf', 'program'],
		["'um\\n'", 'string'],
		['printf', 'program'],
		['x', 'plain']
	]);
});

test('a redirection is an operator, and what it writes to is no program', () => {
	expect(words('ls > ~/s.txt 2> erro.log')).toEqual([
		['ls', 'program'],
		['>', 'operator'],
		['~/s.txt', 'path'],
		['2>', 'operator'],
		['erro.log', 'plain']
	]);
});

test('a variable set before the program leaves the program its color', () => {
	expect(words('FRONT_MEM=2g docker compose')).toEqual([
		['FRONT_MEM=2g', 'plain'],
		['docker', 'program'],
		['compose', 'plain']
	]);
});

test('a quote with no end runs to the end, spaces and all', () => {
	expect(words('echo "aberto ate o fim')).toEqual([
		['echo', 'program'],
		['"aberto ate o fim', 'string']
	]);
	expect(words(`grep "a b" 'c d'`).map(([w]) => w)).toEqual(['grep', '"a b"', "'c d'"]);
});

test('a variable or a dot path is a path', () => {
	expect(words('cd $HOME && ./run.sh').map(([, kind]) => kind)).toEqual(['program', 'path', 'operator', 'program']);
});

// What inline code alone on its rows reads as (10/11): of the lone codes of five days of answers,
// one in six was no command, and came out with a program's colors: a file's path, an address, a
// postal code. The samples here are invented, in the shapes of those.

test('a known program, a `!`, an assignment, an option, an operator or a path after a word reads as a command', () => {
	for (const text of [
		'make test',
		'git status',
		'ls',
		'! gh pr merge 12 --squash',
		'!rodar agora',
		'PATH="$HOME/bin:$PATH" subir ~/kit/tudo.sh',
		'NIVEL=3 medir',
		'medir --tudo',
		'medir -n 3',
		'conferir | contar',
		'gravar > saida.txt',
		'forja-up ~/kit/etapa.sh',
		'./roda.sh --tudo',
		'~/bin/medir um dois',
		'$HOME/bin/medir um',
		"ssh forja 'bash -s' < ~/a.sh",
		'cd ~/x\nmedir tudo',
		'/reload-plugins',
		'/compact'
	])
		expect(readsAs(text), text).toBe('command');
});

test('one path and nothing else reads as a file, with its line or not', () => {
	for (const text of [
		'/tmp/entrega/relatorio-final.pdf',
		'~/notas/plano.md',
		'src/lib/links.ts:42',
		'./roda.sh',
		'../docs/guia.md',
		'/tmp',
		'/Users',
		'  ~/notas/plano.md  '
	])
		expect(readsAs(text), text).toBe('file');
});

test('everything else reads as text: an address, a number, a word, a sentence, a menu', () => {
	// Mutation: any first word is a program -> "Rua" and "pode" take a program's color, as "Av." did.
	for (const text of [
		'Rua das Flores, 120, Sala 3, Centro',
		'Salvador (BA)',
		'40000-000',
		'aconteceu',
		'reiniciar',
		'O',
		'pode seguir com o plano',
		'Ajustes › Privacidade › Histórico',
		'A entrega muda hoje às 22:10. Ninguém precisa fazer nada.',
		'sim, pode',
		'',
		'   '
	])
		expect(readsAs(text), JSON.stringify(text)).toBe('text');
});

test('a slash inside a word is no sign of a command: only a word that names a place is', () => {
	// Mutation: any word with a "/" names a place -> a sentence with a date or an "e/ou" in it takes a
	// program's colors, the mistake the three readings exist to avoid (his yes of 10/11). The same
	// cases hold in the duck-os (`reads_as` in its `terminal/links.py`), so the two read alike.
	for (const text of [
		'pagar a fatura até 15/11',
		'confira e/ou anote',
		'veja https://exemplo.com/pagina',
		'veja https://exemplo.com/pagina.html',
		'dividir a / b',
		'ligar 24/7 no suporte',
		'entregar em 10/11/2026 sem falta'
	])
		expect(readsAs(text), text).toBe('text');
	for (const text of [
		'copiar ~/notas',
		'limpar $HOME',
		'rodar src/app.py',
		'servir ./pasta',
		'gerar /tmp/leitura/saida.txt',
		'compilar ../outro/main.c --rapido'
	])
		expect(readsAs(text), text).toBe('command');
});

test('the words of a lone code: a command by their kinds, a file as one path, a text as one plain run', () => {
	const kinds = (text: string) => loneTokens(text).map((t) => [text.slice(t.start, t.end), t.kind]);
	expect(kinds('make -C ~/x install')).toEqual(words('make -C ~/x install'));
	expect(kinds('/tmp/entrega/relatorio-final.pdf')).toEqual([['/tmp/entrega/relatorio-final.pdf', 'path']]);
	expect(kinds('Rua das Flores, 120, Sala 3')).toEqual([['Rua das Flores, 120, Sala 3', 'plain']]);
	// The blanks at its ends are no word.
	expect(kinds('  40000-000  ')).toEqual([['40000-000', 'plain']]);
	expect(kinds('   ')).toEqual([]);
});

test('a long assignment with nothing after it is read at once, as text', () => {
	// Mutation: a repeat inside a repeat in the assignment's value -> each letter more doubles the time,
	// and a key alone on its row freezes the window (the security review of 10/11).
	const text = `CHAVE=${'a'.repeat(26)}`;
	const before = performance.now();
	expect(readsAs(text)).toBe('text');
	expect(readsAs(`${text}"`)).toBe('text');
	expect(performance.now() - before).toBeLessThan(50);
	// With a program after it, it is still a command, quoted value or not.
	expect(readsAs(`${text} medir`)).toBe('command');
	expect(readsAs(`CHAVE="um dois" OUTRA='três' medir`)).toBe('command');
});

// The `open` of an answer that a click may carry out (10/11): the window never runs the text. It
// reads one target out of it, and only when the line is `open` and that target and nothing else.

test('open and one target, with `!` or not, quoted or not, gives the target', () => {
	for (const [text, target] of [
		['open ~/entrega/relatorio-final.pdf', '~/entrega/relatorio-final.pdf'],
		['! open ~/entrega/relatorio-final.pdf', '~/entrega/relatorio-final.pdf'],
		['!open docs/guia.md', 'docs/guia.md'],
		['  open   /tmp/leitura/pagina.html  ', '/tmp/leitura/pagina.html'],
		['open https://exemplo.com/entrar', 'https://exemplo.com/entrar'],
		['open http://localhost:3200/wiki/open?path=/Users/v/plano.md#fatia', 'http://localhost:3200/wiki/open?path=/Users/v/plano.md#fatia'],
		['open "https://exemplo.com/novo?a=1&b=2"', 'https://exemplo.com/novo?a=1&b=2'],
		["open 'minha proposta (final).pdf'", 'minha proposta (final).pdf'],
		['open "~/entrega/minha proposta.pdf"', '~/entrega/minha proposta.pdf']
	])
		expect(openTarget(text), text).toBe(target);
});

test('anything else on the line, and the line gives no target', () => {
	// Mutation: the first word after open -> a click on `open x.pdf && rm -rf ~/y` opens x.pdf as if that were all the line did.
	for (const text of [
		'open',
		'open ',
		'opener x.pdf',
		'sudo open x.pdf',
		'make open x.pdf',
		'cd x && open y.pdf',
		'open -a Terminal x.command',
		'open -R x.pdf',
		'open --args x',
		'open x.pdf y.pdf',
		'open x.pdf && rm -rf ~/y',
		'open x.pdf; ls',
		'open x.pdf | cat',
		'open x.pdf > y',
		'open x.pdf &',
		'open https://exemplo.com/a?b=1&c=2',
		'open $HOME/x.pdf',
		'open `pwd`/x.pdf',
		'open "$(pwd)/x.pdf"',
		'open "`pwd`/x.pdf"',
		'open "a\\b.pdf"',
		'open a\\ b.pdf',
		'open *.pdf',
		'open {a,b}.pdf',
		'open (x)',
		'open [ab].pdf',
		'open "a.pdf" "b.pdf"',
		'open "a"b.pdf',
		"open 'a'b.pdf",
		'open x.pdf\nrm y',
		'open "a\nb.pdf"',
		'OPEN x.pdf'
	])
		expect(openTarget(text), JSON.stringify(text)).toBeNull();
});

test('a target with a scheme that is no web address gives none: the window has no button for it', () => {
	for (const text of [
		'open file:///Users/v/baixados/instalar.command',
		'open vscode://file/Users/v/x.md',
		'open x-apple.systempreferences:com.apple.preference.security',
		'open "javascript:alert(1)"',
		'open ssh://forja'
	])
		expect(openTarget(text), text).toBeNull();
});

test('what the click will do, by the shape of the target', () => {
	expect(opensAs('https://exemplo.com/entrar')).toBe('web');
	expect(opensAs('http://localhost:3200/wiki/open?path=/a.md')).toBe('web');
	for (const target of ['~/entrega/relatorio-final.pdf', 'docs/captura.PNG', '/tmp/notas.txt', 'notas/plano.md', '/tmp/proposta final.docx', '/tmp/pagina.html'])
		expect(opensAs(target), target).toBe('document');
	// Mutation: any file -> the button says "abrir" and the shell only shows it.
	for (const target of ['/tmp/instalar.command', '/tmp/roda.sh', '/Applications/Calculator.app', '~/entrega/', '/tmp/sem-extensao', '/tmp/.oculto', '/tmp/arquivo.zip'])
		expect(opensAs(target), target).toBe('finder');
	// What may carry something that runs when opened is shown too: a macro, a drawing's scripts (the security review of 10/11).
	// A page (`html`) opens since his decision of 10/11; `htm` was not asked for.
	for (const target of ['/tmp/pagina.htm', '/tmp/desenho.svg', '/tmp/carta.doc', '/tmp/planilha.xls', '/tmp/slides.ppt'])
		expect(opensAs(target), target).toBe('finder');
});

// What the column terminal's button may take from a lone code (slice C): the text argosd places at
// the row shell's prompt, never run, or nothing. The text is the one the core's `text` gives for
// the same code, since argosd applies it to whatever the window sends.

test('a command gives its text, without the `!` in front and the line breaks at the end', () => {
	for (const [copy, text] of [
		['! make install', 'make install'],
		['!make install', 'make install'],
		['!   make install', 'make install'],
		['make install\n', 'make install'],
		['! git status\r\n\n', 'git status'],
		['/usr/local/bin/medir --tudo', '/usr/local/bin/medir --tudo'],
		// Nothing else is trimmed, as in the core: the text placed is the text he saw.
		['make install  ', 'make install  '],
		// Only spaces go after the bang, as in the core: a tab stays, and argosd refuses it.
		['!\tmake install', '\tmake install']
	])
		expect(takeText(copy), JSON.stringify(copy)).toBe(text);
});

test('anything but one line for the shell gives nothing', () => {
	// Mutation: no slash rule -> "/model opus", which reads as a program by its path, goes to zsh.
	for (const copy of [
		'/model opus',
		'/reload-plugins',
		'/compact\n',
		// An `open` of one target has its own button.
		'open relatorio.html',
		'! open relatorio.html',
		// A file, a sentence, an address.
		'/tmp/entrega/relatorio-final.pdf',
		'~/notas/plano.md',
		'pode seguir com o plano',
		'Rua das Flores, 120, Sala 3',
		// Two lines, as the core counts them.
		'cd ~/x\nmedir tudo',
		'make\rinstall',
		// Nothing to place: the core would refuse it as empty.
		'',
		'   ',
		'!',
		'! ',
		'!  \n'
	])
		expect(takeText(copy), JSON.stringify(copy)).toBeNull();
});

test('a blank before the `!` gives nothing: the core keeps that `!`, and zsh would expand it at his Enter', () => {
	// Review of C1, Mi2. Mutation: the bang stripped only at the start -> `  !make install` is
	// placed as it is, and his Enter runs his last `make …` from history instead.
	expect(takeText('  !make install')).toBeNull();
	expect(takeText(' ! make install')).toBeNull();
	expect(takeText('!make install')).toBe('make install');
	expect(takeText('!   make install')).toBe('make install');
});

test('a `!` inside the line that zsh reads as history gives nothing; one before a blank, `=`, `(` or the end is taken', () => {
	// Final review, M7. Mutation: only the leading shape refused -> his Enter runs the line zsh
	// made from his history, not the one he saw at the prompt.
	for (const copy of ['sudo !!', 'echo !make', 'echo "done!"x', 'git commit -m "fix!: x"', "echo '!x'", 'echo \\!x', '! sudo !!'])
		expect(takeText(copy), JSON.stringify(copy)).toBeNull();
	for (const [copy, text] of [
		['test ! -f x && make x', 'test ! -f x && make x'],
		['test 1 != 2', 'test 1 != 2'],
		['echo hi!', 'echo hi!'],
		['echo !(x)', 'echo !(x)'],
		['! make test', 'make test']
	])
		expect(takeText(copy), JSON.stringify(copy)).toBe(text);
	// As today: `[` is no program, so this line reads as text and gets no word for that reason.
	expect(takeText('[ ! -f x ] && make x')).toBeNull();
});

test('an `open` of one target with line breaks at the end has its own button, as it has without them', () => {
	// Review of C1, Mi3. Mutation: `openTarget` asked before the line breaks at the end go -> the
	// same `open` gets the terminal's button or the open's by how its line ends.
	for (const copy of ['open relatorio.html\n', 'open relatorio.html\r\n', '! open relatorio.html\n'])
		expect(takeText(copy), JSON.stringify(copy)).toBeNull();
});

test('a `!` before a slash makes it a line for the shell, as Claude Code reads it', () => {
	// Claude Code runs `! /model opus` in its shell, not as its command, and `readsAs` reads the
	// `!` before anything else: the row shell gets the same line.
	expect(readsAs('! /model opus')).toBe('command');
	expect(takeText('! /model opus')).toBe('/model opus');
});

test('the ceiling is 2000 characters of the text placed, counted as the core counts them', () => {
	// Mutation: `.length` -> 2000 emoji, 3995 UTF-16 units, are refused, and the core takes them.
	const command = (characters: number, c: string) => `echo ${c.repeat(characters - 'echo '.length)}`;
	// One character and one UTF-16 unit.
	const accent = 'é';
	expect(takeText(command(2000, accent))).toBe(command(2000, accent));
	expect(takeText(command(2001, accent))).toBeNull();
	// Outside the BMP: one character and two UTF-16 units.
	const emoji = '\u{1f600}';
	expect(command(2000, emoji).length).toBe(3995);
	expect(takeText(command(2000, emoji))).toBe(command(2000, emoji));
	expect(takeText(command(2001, emoji))).toBeNull();
	// The `!` and the line breaks at the end go before the count, as in the core.
	expect(takeText(`! ${command(2000, accent)}\n`)).toBe(command(2000, accent));
	expect(takeText(`! ${command(2001, accent)}\n`)).toBeNull();
});

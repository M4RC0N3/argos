#!/bin/bash
# The Mac sample, on a fresh GitHub macOS
# runner, never on his Mac: the runner's account is new in every job, with no ~/.argos and no
# LaunchAgent. Each step says what it saw; the pictures go to OUT.
#
#   sample.sh ONE TWO OUT
#
# ONE and TWO are folders with one .dmg each, of two builds. The window of ONE, opened from the
# disk image, installs nothing; dragged to ~/Applications, it installs argosd and its LaunchAgent;
# a session lives past the window. The window of TWO, put over it, says a newer argosd is in the
# package and changes nothing: the same argosd process, the same binary. Then argosd upgrade, from
# TWO's app: refused through a pipe, done with "reiniciar" typed at a terminal. Last, ONE's window
# over TWO's argosd, and the app menu's update item: "Agora não" and another word change nothing,
# "reiniciar" swaps it. Then the app menu's remove item: a pause on disk refuses after the word,
# "Agora não" and another word change nothing, "remover" boots argosd out, deletes the plist and
# puts the app in the Trash with ~/.argos whole; TWO's package put back writes the plist and loads
# the job without putting its own argosd.
set -euo pipefail

one=$(ls "${1:?pasta do primeiro .dmg}"/*.dmg)
two=$(ls "${2:?pasta do segundo .dmg}"/*.dmg)
out=${3:?pasta das capturas}
mkdir -p "$out"

argos_home="$HOME/.argos"
argosd="$argos_home/bin/argosd"
plist="$HOME/Library/LaunchAgents/com.melo.argosd.plist"
job="gui/$(id -u)/com.melo.argosd"
apps="$HOME/Applications"

say() { printf '\n== %s\n' "$*"; }
fail() { printf 'FALHOU: %s\n' "$*" >&2; exit 1; }
shot() { screencapture -x "$out/$1.png" && echo "captura: $1.png"; }
# Waits up to $1 seconds for a command to succeed.
within() {
	local limit=$1
	shift
	for _ in $(seq "$limit"); do
		"$@" >/dev/null 2>&1 && return 0
		sleep 1
	done
	return 1
}
mode() { stat -f '%Lp' "$1"; }
quit_window() {
	osascript -e 'quit app "Argos"' >/dev/null 2>&1 || true
	within 20 bash -c '! pgrep -x argos' || pkill -x argos || true
}
argosd_pid() { launchctl print "$job" | awk '/^\tpid = / { print $3 }'; }
has_pid() { [ -n "$(argosd_pid)" ]; }

say "o Claude Code nativo, para a sessão, na versão da amostra do Windows (2.1.332)"
curl -fsSL https://claude.ai/install.sh | bash -s 2.1.332
# The sessions are born by a login zsh, which builds its PATH from the account's own files.
echo 'export PATH="$HOME/.local/bin:$PATH"' >>"$HOME/.zshrc"
"$HOME/.local/bin/claude" --version

say "1. a janela aberta de dentro do .dmg não instala nada"
mnt=$(mktemp -d)
hdiutil attach "$one" -nobrowse -readonly -mountpoint "$mnt" >/dev/null
ls "$mnt"
test -x "$mnt/Argos.app/Contents/MacOS/argosd" || fail "o .dmg não leva o argosd dentro do app"
open "$mnt/Argos.app"
sleep 15
shot 1-do-dmg
[ ! -e "$argosd" ] || fail "a janela do .dmg instalou o argosd"
[ ! -e "$plist" ] || fail "a janela do .dmg escreveu o LaunchAgent"
quit_window
echo "nada instalado: certo"

say "2. arrastada para ~/Applications, ela instala o argosd e o LaunchAgent"
mkdir -p "$apps"
ditto "$mnt/Argos.app" "$apps/Argos.app"
hdiutil detach "$mnt" >/dev/null
open "$apps/Argos.app"
within 60 test -S "$argos_home/argosd.sock" || fail "o socket do argosd não apareceu"
launchctl print "$job" >/dev/null || fail "o job não está carregado"
[ "$(mode "$argos_home")" = 700 ] || fail "~/.argos não é 0700: $(mode "$argos_home")"
[ "$(mode "$argos_home/argosd.sock")" = 600 ] || fail "o socket não é 0600"
window=$(/usr/libexec/PlistBuddy -c 'Print :EnvironmentVariables:ARGOS_WINDOW' "$plist")
echo "ARGOS_WINDOW: $window"
[ "$window" = "$(cd "$apps/Argos.app/Contents/MacOS" && pwd -P)/argos" ] || fail "o ARGOS_WINDOW não é a janela instalada"
# His phone's passkey is his Mac's: a package leaves it off, with both values empty.
for key in ARGOS_REMOTE_RP_ID ARGOS_REMOTE_ORIGIN; do
	[ -z "$(/usr/libexec/PlistBuddy -c "Print :EnvironmentVariables:$key" "$plist")" ] || fail "o $key do pacote não está vazio"
done
codesign -dv "$argosd" 2>&1 | grep -E 'Identifier|Signature' || true
grep -q '^Identifier=com.melo.argosd$' <<<"$(codesign -dv "$argosd" 2>&1)" ||
	fail "o argosd instalado não tem o identificador com.melo.argosd"
pid=$(argosd_pid)
sum=$(shasum -a 256 "$argosd" | cut -d' ' -f1)
echo "argosd de pé: pid $pid"
sleep 5
shot 2-instalado

say "3. uma sessão, que vive depois da janela"
"$argosd" open amostra "$HOME"
sleep 20
"$argosd" list
"$argosd" screen amostra --lines 20 | tee "$out/3-tela-da-sessao.txt"
[ -s "$out/3-tela-da-sessao.txt" ] || fail "a sessão não desenhou nada"
shot 3-sessao
quit_window
sleep 3
[ "$(argosd_pid)" = "$pid" ] || fail "o argosd mudou com a janela fechada"
grep -q '"name":"amostra"' <<<"$("$argosd" list --json)" || fail "a sessão sumiu com a janela fechada"
open "$apps/Argos.app"
sleep 15
shot 4-janela-de-novo
quit_window

say "4. o pacote de outro build por cima: a linha diz, e nada muda"
mnt=$(mktemp -d)
hdiutil attach "$two" -nobrowse -readonly -mountpoint "$mnt" >/dev/null
rm -rf "$apps/Argos.app"
ditto "$mnt/Argos.app" "$apps/Argos.app"
hdiutil detach "$mnt" >/dev/null
open "$apps/Argos.app"
sleep 20
shot 5-linha-de-atualizacao
[ "$(argosd_pid)" = "$pid" ] || fail "o argosd foi reiniciado pelo pacote novo"
[ "$(shasum -a 256 "$argosd" | cut -d' ' -f1)" = "$sum" ] || fail "o binário do argosd foi trocado"
grep -q '"name":"amostra"' <<<"$("$argosd" list --json)" || fail "a sessão fechou com o pacote novo"
echo "o mesmo argosd (pid $pid) e o mesmo binário: certo"

say "5. o argosd upgrade: recusado por um cano, feito com \"reiniciar\" num terminal"
new_argosd="$apps/Argos.app/Contents/MacOS/argosd"
if printf 'reiniciar\n' | "$new_argosd" upgrade 2>"$out/5-cano.txt"; then
	fail "o upgrade aceitou o reiniciar de um cano"
fi
cat "$out/5-cano.txt"
[ "$(argosd_pid)" = "$pid" ] || fail "a recusa reiniciou o argosd"
# script(1) gives it a terminal, as the Terminal does for him. The line goes in once the question
# is on the screen (-F writes the typescript as it comes), and the pipe stays open until the
# upgrade has gone: closed before, script(1) sends the terminal an end of input (^D), and the
# upgrade hears no "reiniciar". The [C] keeps pgrep from finding the bash that runs it.
types_reiniciar() {
	within 30 grep -q 'Digite reiniciar' "$out/5-upgrade.txt" || return 0
	printf 'reiniciar\n'
	within 90 bash -c '! pgrep -f "[C]ontents/MacOS/argosd upgrade"' || true
}
types_reiniciar | script -qF "$out/5-upgrade.txt" "$new_argosd" upgrade ||
	fail "o upgrade saiu com erro: $(cat "$out/5-upgrade.txt")"
cat "$out/5-upgrade.txt"
within 30 has_pid || fail "o argosd não voltou depois do upgrade"
within 30 test -S "$argos_home/argosd.sock" || fail "o socket não voltou depois do upgrade"
new_pid=$(argosd_pid)
[ "$new_pid" != "$pid" ] || fail "o argosd não foi reiniciado"
cmp -s "$new_argosd" "$argosd" || fail "o binário instalado não é o do pacote novo"
sleep 15
shot 6-depois-do-upgrade
grep -q '"open":false' <<<"$("$argosd" list --json)" || fail "a sessão não voltou fechada"
echo "argosd novo (pid $new_pid), binário do pacote novo, a sessão fechada com retomar: certo"
quit_window

say "6. o item do menu: a conta na hora, \"reiniciar\" digitado e a troca"
# The first package over the second's argosd: the window sees another build again.
mnt=$(mktemp -d)
hdiutil attach "$one" -nobrowse -readonly -mountpoint "$mnt" >/dev/null
rm -rf "$apps/Argos.app"
ditto "$mnt/Argos.app" "$apps/Argos.app"
hdiutil detach "$mnt" >/dev/null
"$argosd" open amostra-dois "$HOME"
open "$apps/Argos.app"
sleep 20
shot 7-linha-de-novo
pid=$(argosd_pid)
sum=$(shasum -a 256 "$argosd" | cut -d' ' -f1)
# The runner's System Events clicks the native menu and answers the osascript dialog, as he does.
# $1: the item, the update's by default.
menu_click() {
	osascript - "${1:-Atualizar o processo de fundo…}" >/dev/null <<'EOF'
on run argv
	tell application "System Events" to tell process "Argos"
		set frontmost to true
		click menu item (item 1 of argv) of menu 1 of menu bar item "Argos" of menu bar 1
	end tell
end run
EOF
}
# $1: the word typed (or none), $2: the button clicked, in the dialog osascript shows. This
# answer runs in an osascript too: the dialog's is the osascript process with that button.
answer() {
	osascript - "$1" "$2" >/dev/null <<'EOF'
on run argv
	tell application "System Events"
		repeat 40 times
			repeat with p in (every process whose name is "osascript")
				if exists (button (item 2 of argv) of window 1 of p) then
					if (item 1 of argv) is not "" then set value of text field 1 of window 1 of p to (item 1 of argv)
					click button (item 2 of argv) of window 1 of p
					return
				end if
			end repeat
			delay 0.5
		end repeat
	end tell
	error "no dialog"
end run
EOF
}
same_argosd() {
	[ "$(argosd_pid)" = "$pid" ] && [ "$(shasum -a 256 "$argosd" | cut -d' ' -f1)" = "$sum" ]
}
pid_changed() { [ -n "$(argosd_pid)" ] && [ "$(argosd_pid)" != "$pid" ]; }

menu_click || fail "o runner não deixa o System Events clicar o menu (Acessibilidade)"
sleep 3
shot 8-dialogo
answer "" "Agora não" || fail "não achei o diálogo do osascript"
sleep 5
same_argosd || fail "o Agora não trocou o argosd"
echo "Agora não: nada mudou, certo"

menu_click
answer "sim" "Atualizar" || fail "não achei o diálogo do osascript"
sleep 5
same_argosd || fail "outra palavra trocou o argosd"
echo "Atualizar com outra palavra: nada mudou, certo"

menu_click
answer "reiniciar" "Atualizar" || fail "não achei o diálogo do osascript"
within 60 pid_changed || fail "o argosd não foi trocado pelo menu"
within 30 test -S "$argos_home/argosd.sock" || fail "o socket não voltou depois do menu"
sleep 3
shot 9-alerta
answer "" "OK" || true
cmp -s "$apps/Argos.app/Contents/MacOS/argosd" "$argosd" || fail "o binário instalado não é o do pacote"
sleep 15
shot 10-depois-do-menu
! grep -q '"open":true' <<<"$("$argosd" list --json)" || fail "uma sessão seguiu aberta depois da troca"
echo "reiniciar pelo menu: argosd novo (pid $(argosd_pid)), binário do pacote, sessões fechadas, certo"
quit_window

say "7. Remover o Argos…: a pausa recusa, Agora não e outra palavra não mudam nada, remover remove"
"$argosd" open amostra-tres "$HOME"
open "$apps/Argos.app"
sleep 15
pid=$(argosd_pid)
sum=$(shasum -a 256 "$argosd" | cut -d' ' -f1)
remove="Remover o Argos…"
untouched() {
	same_argosd && [ -e "$plist" ] && [ -d "$apps/Argos.app" ]
}

# A pause on disk refuses after the word, before any bootout; any file there counts.
printf '{}' >"$argos_home/paused.json"
menu_click "$remove" || fail "não achei o item $remove"
sleep 3
shot 11-dialogo-remover
answer "remover" "Remover" || fail "não achei o diálogo de remover"
sleep 5
shot 12-pausa-recusa
answer "" "OK" || fail "a pausa não deu o alerta da recusa"
untouched || fail "a pausa no disco não segurou a remoção"
rm "$argos_home/paused.json"
echo "pausa no disco: recusou, nada mudou, certo"

menu_click "$remove"
answer "" "Agora não" || fail "não achei o diálogo de remover"
sleep 5
untouched || fail "o Agora não removeu algo"
echo "Agora não: nada mudou, certo"

menu_click "$remove"
answer "sim" "Remover" || fail "não achei o diálogo de remover"
sleep 5
untouched || fail "outra palavra removeu algo"
echo "Remover com outra palavra: nada mudou, certo"

menu_click "$remove"
answer "remover" "Remover" || fail "não achei o diálogo de remover"
within 60 bash -c "! launchctl print '$job'" || fail "o job seguiu carregado"
within 20 bash -c '! pgrep -x argosd' || fail "um argosd seguiu rodando depois de remover"
within 30 test -d "$HOME/.Trash/Argos.app" || fail "o app não foi para o Lixo"
sleep 2
shot 13-removido
answer "" "OK" || fail "não veio o alerta do fim"
within 20 bash -c '! pgrep -x argos' || fail "a janela não fechou depois de remover"
[ ! -e "$plist" ] || fail "o LaunchAgent ficou"
[ ! -e "$apps/Argos.app" ] || fail "o app ficou em ~/Applications"
[ "$(shasum -a 256 "$argosd" | cut -d' ' -f1)" = "$sum" ] || fail "a remoção mexeu no ~/.argos/bin/argosd"
grep -q 'amostra-tres' "$argos_home/sessions.json" || fail "o registro perdeu a sessão"
echo "remover: o job saiu, o plist sumiu, o app no Lixo, ~/.argos inteiro, certo"

# The other build's package: binary without plist, so the window writes the plist and loads the
# job, never putting its own argosd.
mnt=$(mktemp -d)
hdiutil attach "$two" -nobrowse -readonly -mountpoint "$mnt" >/dev/null
ditto "$mnt/Argos.app" "$apps/Argos.app"
hdiutil detach "$mnt" >/dev/null
open "$apps/Argos.app"
# Not the socket file: a bootout kills argosd without its unlink, so the old one is still there. The
# job was unloaded, so a pid means the window wrote the plist and loaded it.
within 60 has_pid || fail "o argosd não voltou com o pacote de novo"
within 30 "$argosd" list --json || fail "o socket do argosd não respondeu depois de instalar de novo"
[ -e "$plist" ] || fail "a janela não escreveu o LaunchAgent"
[ "$(shasum -a 256 "$argosd" | cut -d' ' -f1)" = "$sum" ] || fail "a reinstalação trocou o binário"
grep -q '"name":"amostra-tres"' <<<"$("$argosd" list --json)" || fail "a sessão não voltou ao trilho"
sleep 15
shot 14-instalado-de-novo
echo "de novo: o plist escrito, o mesmo binário, a sessão no trilho com retomar, certo"
quit_window

say "a amostra passou"

#!/usr/bin/env bash
# The Linux sample, on a GitHub runner under
# Xvfb: the AppImage installing itself in the account (no root), the
# window starting argosd, one Claude Code session (its first screen, no account), the column
# Terminal running the account's login shell, and the window closed and opened again with argosd
# and the session alive. Each step says what it saw; the pictures and logs go to $2.
set -euo pipefail
appimage=$(readlink -f "$1")
out=$(mkdir -p "$2" && readlink -f "$2")
# A second build (another version) for the update step; optional.
update=${3:+$(readlink -f "$3")}

step() { printf '\n== %s\n' "$*"; }
fail() { echo "FALHOU: $*" >&2; exit 1; }
shot() { import -window root "$out/$1.png" && echo "captura: $1.png"; }

step 'o Claude Code nativo'
# One version of Claude Code, so a new one cannot change the screen the sample checks.
curl -fsSL https://claude.ai/install.sh | bash -s "${CLAUDE_VERSION:-2.1.332}"
export PATH="$HOME/.local/bin:$PATH"
claude --version

step 'o shell de login da conta'
login=$(getent passwd "$(id -un)" | cut -d: -f7)
echo "shell de login: $login"
[ -n "$login" ] || fail 'a conta nao tem shell de login'

step 'a AppImage se instala sozinha, sem root'
# No FUSE on the runner: the AppImage's runtime takes itself apart in /tmp and runs from there,
# with APPIMAGE set, as a mount would.
export APPIMAGE_EXTRACT_AND_RUN=1
"$appimage" >>"$out/janela.log" 2>&1 &
data="$HOME/.local/share/argos"
for _ in $(seq 60); do [ -L "$data/atual" ] && [ -x "$data/atual/AppRun" ] && break; sleep 1; done
[ -L "$data/atual" ] || fail 'a AppImage nao se instalou em ~/.local/share/argos'
app=$(readlink -f "$data/atual")
echo "instalada em $app"
ls -l "$data" "$app/usr/bin"
argosd="$app/usr/bin/argosd"
[ -x "$argosd" ] && [ -x "$app/usr/bin/argos" ] || fail 'a instalacao nao trouxe argos e argosd'
[ -d "$app/usr/lib/Argos/plugin/argos-session" ] || fail 'a instalacao nao trouxe o plugin'
desktop="$HOME/.local/share/applications/argos.desktop"
unit="$HOME/.config/systemd/user/argosd.service"
cat "$desktop" "$unit"
grep -q "^Exec=\"$data/atual/AppRun\"\$" "$desktop" || fail 'a entrada do menu nao abre a janela instalada'
grep -q "^ExecStart=\"$data/atual/usr/bin/argosd\"\$" "$unit" || fail 'a unidade nao roda o argosd instalado'
desktop-file-validate "$desktop" || fail 'a entrada do menu nao passa no desktop-file-validate'
# systemd's own reading of the unit, offline (the system mode needs no running manager or bus;
# the user mode stops at the missing bus in a container): nothing but its note on the program's
# path may come out. A copy with a broken key must be refused, so the reading really happened.
# Only the lines that name our unit count: on a GitHub runner, verify also reads the machine's own
# units and complains about them (netplan, snapd), which says nothing of ours.
verify=$(systemd-analyze verify "$unit" 2>&1) || true
printf '%s\n' "$verify" | tee "$out/unidade.txt"
ours=$(grep -F 'argosd.service' <<<"$verify" || true)
if grep -v 'not executable' <<<"$ours" | grep '[^[:space:]]' >/dev/null; then
  fail 'o systemd-analyze disse algo da unidade alem do "not executable"'
fi
broken="$(mktemp -d)/argosd.service"
sed 's/^UMask=/UMaskx=/' "$unit" > "$broken"
refused=$(systemd-analyze verify "$broken" 2>&1) || true
grep "Unknown key name 'UMaskx'" <<<"$refused" >/dev/null \
  || fail 'o systemd-analyze nao leu a unidade (uma chave errada passou)'
[ "$(readlink -f "$HOME/.argos/bin/argosd")" = "$argosd" ] || fail '~/.argos/bin/argosd nao leva ao argosd instalado'
[ "$(stat -c %a "$HOME/.argos/argosd.log")" = 600 ] || fail 'o log do argosd nao e 0600'
cp "$desktop" "$unit" "$out/"

window() {
  "$app/AppRun" >>"$out/janela.log" 2>&1 &
  echo "janela: pid $!"
}
window_id() {
  xdotool search --sync --onlyvisible --name '^Argos$' | head -1
}
# The processes of this account whose program is $1, by /proc/<pid>/exe (a command line can say
# anything).
by_program() {
  local p
  for p in $(pgrep -u "$(id -u)" .); do
    [ "$(readlink -f "/proc/$p/exe" 2>/dev/null)" = "$1" ] && echo "$p"
  done
  true
}
argosd_pid() {
  by_program "$argosd" | head -1
}

step 'a janela instalada sobe o argosd'
for _ in $(seq 30); do "$argosd" status >/dev/null 2>&1 && break; sleep 1; done
"$argosd" status || { shot 0-sem-argosd; fail 'a janela nao subiu o argosd'; }
first=$(argosd_pid)
[ -n "$first" ] || { ps -eo pid,ppid,args | grep -i '[a]rgos'; fail "nenhum processo roda $argosd"; }
echo "argosd: pid $first"
ps -o pid,ppid,sid,args -p "$first"
stat -c '%a %n' "$HOME/.argos" "$HOME/.argos/argosd.sock"
[ "$(stat -c %a "$HOME/.argos")" = 700 ] || fail '~/.argos nao e 0700'
[ "$(stat -c %a "$HOME/.argos/argosd.sock")" = 600 ] || fail 'o socket nao e 0600'

step 'uma sessao do Claude Code'
mkdir -p "$HOME/trabalho"
"$argosd" open amostra "$HOME/trabalho"
sleep 20
"$argosd" list
"$argosd" list --json | python3 -c '
import json, sys
rows = json.load(sys.stdin)
print("sessoes:", ", ".join(r["name"] for r in rows))
assert any(r["name"] == "amostra" and r["open"] for r in rows), "nenhuma sessao amostra aberta"
'
echo 'a tela da sessao:'
"$argosd" screen amostra | tee "$out/tela-1.txt"
# Claude Code's own first screen, not a shell's question before it (the runner's zsh asked about
# insecure completion folders in the first run, 45909706484).
grep -q 'Welcome to Claude Code' "$out/tela-1.txt" || fail 'o Claude Code nao desenhou a tela dele'
echo 'o plugin na conta, instalado pela primeira sessao:'
claude plugin list | tee "$out/plugins.txt"
grep -q 'argos-session' "$out/plugins.txt" || fail 'a primeira sessao nao instalou o plugin argos-session'
echo 'o processo da sessao:'
ps -o pid,args --ppid "$first" | tee "$out/filhos-1.txt"

wid=$(window_id)
eval "$(xdotool getwindowgeometry --shell "$wid")"
echo "janela: ${X},${Y} ${WIDTH}x${HEIGHT}"
shot 1-janela

# The session on the rail, then the column's Terminal lens (the last chip of the lens switch),
# where the window draws them; there is no title bar under Xvfb with no window manager.
step 'a sessao no trilho'
xdotool mousemove $((X + 81)) $((Y + 96)) click 1
sleep 8
shot 2-sessao

step 'o Terminal da coluna'
xdotool mousemove $((X + WIDTH - 79)) $((Y + 62)) click 1
sleep 6
shot 3-terminal-da-coluna
"$argosd" list --json | python3 -c '
import json, sys
rows = json.load(sys.stdin)
row = next(r for r in rows if r["name"] == "amostra")
print("terminal da coluna:", row.get("terminal"))
assert (row.get("terminal") or {}).get("open"), "o terminal da coluna nao abriu"
'
echo 'os shells que o argosd hospeda:'
ps -o pid,args --ppid "$first" | tee "$out/filhos-2.txt"
grep -qE " $login -l -i\$" "$out/filhos-2.txt" \
  || fail "o terminal da coluna nao e o shell de login ($login)"

step 'a janela fecha; o argosd e a sessao ficam'
by_program "$app/usr/bin/argos" | xargs -r kill -TERM
sleep 5
[ -z "$(by_program "$app/usr/bin/argos")" ] || fail 'a janela nao fechou'
"$argosd" list || fail 'o argosd caiu com a janela'
[ "$(argosd_pid)" = "$first" ] || fail 'o argosd nao e mais o mesmo'

step 'a janela abre de novo'
window
sleep 15
wid=$(window_id)
eval "$(xdotool getwindowgeometry --shell "$wid")"
xdotool mousemove $((X + 81)) $((Y + 96)) click 1
sleep 8
shot 4-janela-de-novo
"$argosd" list
"$argosd" list --json | python3 -c '
import json, sys
rows = json.load(sys.stdin)
assert any(r["name"] == "amostra" and r["open"] for r in rows), "a sessao amostra nao sobreviveu"
'
[ "$(argosd_pid)" = "$first" ] || fail 'o argosd nao e mais o mesmo'
"$argosd" screen amostra | tee "$out/tela-2.txt"
grep -q 'Welcome to Claude Code' "$out/tela-2.txt" || fail 'a sessao reaberta nao mostra o Claude Code'
echo "argosd: o mesmo pid $first; a sessao amostra segue aberta"

if [ -n "$update" ]; then
  step 'atualizar: a versao B por cima da A, com o argosd de pe'
  old_dir=$app
  by_program "$app/usr/bin/argos" | xargs -r kill -TERM
  sleep 3
  "$update" >>"$out/janela.log" 2>&1 &
  for _ in $(seq 60); do [ "$(readlink -f "$data/atual")" != "$old_dir" ] && break; sleep 1; done
  app=$(readlink -f "$data/atual")
  [ "$app" != "$old_dir" ] || fail 'a versao B nao se instalou'
  echo "versao B em $app"
  ls -l "$data"
  [ -d "$old_dir" ] || fail 'a versao A saiu com o argosd rodando dela'
  [ "$(argosd_pid)" = "$first" ] || fail 'atualizar trocou o argosd'
  for _ in $(seq 30); do [ -n "$(by_program "$app/usr/bin/argos")" ] && break; sleep 1; done
  [ -n "$(by_program "$app/usr/bin/argos")" ] || fail 'a janela B nao abriu'
  sleep 10
  # The new window is accepted by the argosd of A: a new session's column terminal is born, which
  # only the window's own lock lets through.
  "$argosd" open amostra-b "$HOME/trabalho"
  sleep 15
  wid=$(window_id)
  eval "$(xdotool getwindowgeometry --shell "$wid")"
  xdotool mousemove $((X + 81)) $((Y + 120)) click 1
  sleep 6
  xdotool mousemove $((X + WIDTH - 79)) $((Y + 62)) click 1
  sleep 6
  shot 5-atualizada
  "$argosd" list --json | python3 -c '
import json, sys
rows = json.load(sys.stdin)
row = next(r for r in rows if r["name"] == "amostra-b")
print("terminal da amostra-b:", row.get("terminal"))
assert (row.get("terminal") or {}).get("open"), "a janela B nao foi aceita pelo argosd de A"
assert any(r["name"] == "amostra" and r["open"] for r in rows), "a sessao amostra caiu na atualizacao"
'
  [ "$(argosd_pid)" = "$first" ] || fail 'o argosd nao e mais o mesmo'
  echo "atualizada: o mesmo argosd ($first), a janela B aceita"
fi
cp "$HOME/.argos/argosd.log" "$out/" 2>/dev/null || true

step 'desinstalar: pede remover digitado, tira tudo menos ~/.argos'
echo nao | "$app/usr/bin/argos" --desinstalar && fail 'desinstalou sem o remover digitado'
[ -L "$data/atual" ] || fail 'uma recusa tirou a instalacao'
by_program "$app/usr/bin/argos" | xargs -r kill -TERM
echo remover | "$app/usr/bin/argos" --desinstalar | tee "$out/desinstalar.txt"
grep -q '^Remover fecha as [0-9]* sessões abertas' "$out/desinstalar.txt" || fail 'a desinstalacao nao disse quantas sessoes fecham'
for f in "$data" "$desktop" "$unit" "$HOME/.argos/bin/argosd"; do
  [ -e "$f" ] || [ -L "$f" ] && fail "a desinstalacao deixou $f"
done
[ -d "$HOME/.argos" ] || fail 'a desinstalacao levou ~/.argos'
echo 'amostra: ok'

# A tabela de perfis do Argos: `~/.argos/profiles.json`

O formato que o `argosd profiles set` lê pela entrada padrão e grava em `~/.argos/profiles.json`. É o mesmo que fica no arquivo, para quem escreve ler de volta o que escreveu. A regra mora em `from_argos` e em `set_from_outside` (`core/src/profile.rs`); as frases de recusa são as delas.

## Exemplo (inventado)

```json
{
  "padrao": "casa",
  "perfis": [
    {
      "id": "casa",
      "rotulo": "Casa",
      "pastas": ["/Users/alguem/casa", "/Users/alguem/notas"],
      "claude": "/Users/alguem/.claude",
      "codex": "/Users/alguem/.codex",
      "papel_central": "/Users/alguem/papeis/central.md",
      "dono": "perfis"
    },
    {
      "id": "loja",
      "rotulo": "Loja",
      "claude": "/Users/alguem/.claude-loja",
      "preparado": true,
      "dono": "perfis"
    }
  ]
}
```

## Os campos

| Campo | Obrigatório | O que é |
|---|---|---|
| `padrao` | sim | O perfil das pastas fora de todas as raízes. Precisa estar na tabela e não ser preparado. |
| `perfis[].id` | sim | `^[a-z0-9-]{1,40}$`, uma vez só na tabela. |
| `perfis[].rotulo` | não | A palavra do perfil na janela; sem ela, o id. |
| `perfis[].pastas` | sim, menos para o preparado | Caminhos inteiros. A primeira é onde a central abre. Cada pasta vale pelo caminho que nomeia (`.`, `..` e `//` lidos pelo texto, a barra do fim tirada), e uma raiz pode ser de mais de um perfil quando um deles é `dono: argos` (dois `dono: perfis` nunca dividem uma). Numa raiz dividida, a sessão é do perfil em que foi aberta, e a pasta sozinha vale pelo primeiro da tabela. A raiz do disco não vale. |
| `perfis[].claude` | sim | A pasta da conta do Claude Code, caminho inteiro. |
| `perfis[].codex` | não | A pasta da conta do Codex, caminho inteiro. |
| `perfis[].papel_central` | não | O arquivo do papel da central do perfil (fatia 3, parte C). |
| `perfis[].preparado` | não | `true` para um perfil sem pasta ainda: entra na lista dos perfis, sem central. |
| `perfis[].dono` | sim | `perfis` (escrito de fora da janela) ou `argos` (criado na janela). |

Um campo que não está nesta tabela é recusado, assim como um caractere de controle numa pasta ou numa conta.

## Quem escreve

- **De fora da janela** (o passo `raizes` do `infra/perfis`): `argosd profiles set < tabela.json`. Todo perfil da entrada diz `dono: perfis`. A entrada troca todos os perfis de fora: um que não vem sai. Os criados na janela ficam, depois dos de fora. Um id de um perfil da janela na entrada é recusado; uma raiz que um perfil da janela também tem fica dividida entre os dois. A entrada vai até 256 KiB, em UTF-8. Uma recusa sai 1, com a frase no stderr.
- **A janela** ("Novo perfil", parte D): grava um perfil `dono: argos`, sob a mesma tranca.
- Os dois pegam `flock` exclusivo em `~/.argos/profiles.json.lock` antes de ler a tabela de agora, e só soltam depois da troca atômica (`0600`). Nenhum escreve o arquivo à mão.

`argosd profiles` imprime a tabela gravada.

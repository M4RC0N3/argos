# Manifesto de plugin do Argos · contrato 0

Na raiz do pacote, `argos-plugin.json` descreve o que o plugin oferece. Hoje, **só a leitura do manifesto está implementada**: `argos_core::plugin_contract::parse_manifest(text, platform)` valida o JSON e devolve os dados ou um motivo de recusa. Não instala, não concede acesso por perfil e não chama método algum. O host não anuncia nenhuma das ofertas abaixo. Este não é o manifesto de plugin do Claude Code.

### Duas formas de pacote

Um MCP que também oferece uma lente:

```json
{"id":"caderno","name":"Caderno","version":"0.1.0","contract":0,
 "command":{"macos":["bin/caderno"]},"offers":{"tools":true,"lenses":[{"id":"dia","name":"Dia"}]},
 "permissions":[]}
```

Um servidor MCP comum não precisa implementar extensão do Argos: declara só as ferramentas. Aqui `--colecao` e `notas locais` são dois argumentos, não três palavras de shell.

```json
{"id":"indice","name":"Índice","version":"2.3","contract":0,
 "command":{"macos":["bin/indice","--colecao","notas locais"]},"offers":{"tools":true}}
```

`id`, `name`, `version`, `contract` e `offers` são obrigatórios. O id do pacote e cada id de lente seguem `^[a-z0-9-]{1,40}$`; o id de lente é único dentro do pacote. `version` é o rótulo da versão do pacote, não o número do contrato nem um caminho de instalação. Campos desconhecidos são recusados, inclusive `views`: páginas estáticas não fazem parte da v0.

`command` associa uma plataforma ao vetor `[programa, ...argumentos]`. O primeiro elemento nomeia um arquivo relativo à raiz do pacote, não um programa a procurar no `PATH`. Use `bin/programa`, sem componente vazio, `.` ou `..`, barra invertida ou `:`. Nenhum elemento admite NUL. Todos os vetores são validados; o retorno guarda apenas o da plataforma pedida. Não há divisão por espaços, expansão de variáveis ou shell. A validação é textual: conferir o destino real de links e a presença do arquivo cabe ao futuro instalador, não a esta função sem I/O.

### O que se anuncia não é o que se autoriza

Em `offers`, um campo omitido não oferece nada. As declarações reconhecidas são:

| Campo | Significado no contrato |
|---|---|
| `tools: true` | Ferramentas MCP (`tools/list`, `tools/call`); não implica nenhum método `argos/*`. |
| `lenses: [{"id":"dia","name":"Dia"}]` | `argos/lens.render` devolve peças; `argos/lens.changed` invalida a lente. Botão envia `argos/action {id,args}`, nunca instrução de shell. |
| `pending: true` | Oferece itens identificados por perfil, plugin e id local; não autoriza tirar um pedido. Só a pessoa tira. |
| `events: [...]` | Assina `session.opened`, `session.closed`, `session.stateChanged`, `pending.added` ou `pending.removed`, sem texto de turno. |
| `centralRole`, `vocabulary` | Textos para o papel da central e o vocabulário, respectivamente: no máximo 2 KiB UTF-8 **cada**, sem truncar. São propostas para mostrar antes do aceite, não instruções já aplicadas. |

`permissions` lista **pedidos**, nunca autorizações. O único nome reconhecido é `turnText`, para receber o texto de um turno terminado. Omitido ou `[]`, não pede texto. Nem assinar todos os eventos nem pedir `turnText` dá acesso ao texto: a aprovação pertence ao perfil, fora do manifesto. Uma permissão desconhecida recusa o manifesto inteiro.

Ferramentas, lentes, itens de Pendências, assinatura de eventos ou pedido de texto exigem comando na plataforma selecionada. Um pacote só declarativo, por exemplo `"offers":{"vocabulary":"Dia é uma lente."}`, dispensa `command`. Nenhuma dessas formas inicia um processo hoje.

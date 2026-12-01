# A fila de trabalhos

Todo trabalho que uma sessão ou uma rotina dispara no Mac, e que não é o turno dela, espera a vez numa fila única do `argosd`, com vagas fixas por classe. A memória é só um freio a mais. O pedido é dele, de 28/11/2026, com o Mac travado: "uma fila padrao de trabalhos com workers simultaneos". O desenho é `~/workspace/docs/superpowers/specs/2026-11-28-argos-fila-de-trabalhos-design.md`, e o plano, `~/workspace/docs/superpowers/plans/2026-11-28-argos-fila-de-trabalhos.md`.

- A regra mora em `core/src/queue.rs`, sem IO. São bilhetes por classe e empréstimos por classe. A porta de memória é a das ondas (`waves::admit_in`: o nível, o compressor e o swap, e uma passa depois de 60 s fechada sem nada rodando).
- As classes são duas:
  - `sessao`: 3 abrindo e até 20 acordadas, servida em `daemon/src/waves.rs`. Ver `docs/agentes/sessoes.md`.
  - `fundo`: 1 de cada vez, servida em `daemon/src/jobs.rs`. As classes `local` e `lemnos` são da fatia 4.
- A ordem: a central nunca espera. Depois vem o que é dele (`--ele`, ou o que a janela pediu). Depois, a ordem das ondas e a chegada. A central é a sessão cujo processo está acima de quem pede, nunca um campo do pedido.
- Um bilhete com a mesma classe e chave de um que ainda espera junta-se a ele: quem chega sai 0 com `já na fila (<chave>)`. Isso não vale para um que já roda, que pode ter começado antes do que este traz.
- Uma vaga da `fundo` é um empréstimo com o pid do trabalho. Ela volta:
  - quando o `vaga` diz que o trabalho acabou;
  - quando o pid some ou foi reusado (`pid::reused`), conferido a cada 2 s (`REAP_EVERY_MS`);
  - sem pid ainda, quando a conexão cai.

  Uma conexão que cai com o trabalho rodando não devolve a vaga, porque o trabalho segue pesando.
- Nada fica em disco. Um `argosd` novo começa sem fila, e um `vaga` que esperava e perdeu a conexão pede de novo por até 60 s. Um `vaga` que chega com o `argosd` fora (no meio de um reinício) não espera: diz `argosd sem fila` e roda na hora, sem vaga.
- A vaga é do cliente a quem ela saiu: só ele diz o pid (`vaga_started`) e a devolve (`vaga_done`). Se ele sai com o trabalho rodando, a vaga fica com o trabalho até o pid sumir.
- A colheita lê os processos fora da tranca do `argosd`, porque o início de um processo pode vir do `ps`, e só lê o início de um pid vivo.
- Com alguém esperando, a fila `fundo` é servida de novo a cada 2 s (`REAP_EVERY_MS`), mesmo sem vaga devolvida. Um bilhete que a memória segurou com a vaga livre não tem outra coisa que o mova: ele passa quando a memória volta, ou depois de 60 s com a porta fechada e nada rodando.
- A classe `fundo` lê a memória só com alguém esperando. A leitura alimenta as mesmas janelas de 10 s que a porta das ondas lê; uma leitura a mais no meio não muda a conta, que compara a leitura de agora com a mais velha dentro dos 10 s.
- Um bilhete com 30 min ou mais na fila sai atrasado na lista, com o motivo: `vagas cheias`, `memória` ou `20 acordadas`. O `vaga` só desiste com `--desiste <min>` (sai 75).

## Os comandos

- `argosd vaga <classe> [--chave K] [--ele] [--desiste <min>] -- <comando> [args…]`. Espera a vez e roda o comando, com a entrada e a saída dele. Depois devolve a vaga e sai com o código do comando (um sinal vira 128 + n). Escreve uma linha no stderr a cada mudança da posição: `na fila, 2 na frente`.
  - Sem `argosd`, ou com um de antes da fila (que responde "não entendeu o pedido"), ele diz `argosd sem fila (<motivo>); rodo sem vaga.` e roda o comando assim mesmo. Por isso um produtor pode passar a usar o `vaga` antes do `restart-daemon` dele.
  - Lê a conexão enquanto o trabalho roda, porque o `argosd` fecha um cliente cujas mensagens se acumulam sem leitura.
- `argosd fila`: as classes, quem segura cada vaga e há quanto tempo, e quem espera.
- `argos_queue` (MCP): a mesma lista, com o nome da sessão no lugar da chave da linha e os atrasados contados no topo.

## O socket

O protocolo segue na versão 2. As operações novas:

- `vaga {class, key?, his}`: a resposta vem quando a vaga sai, com o bilhete na `key`; ou na hora, com `junta`, ou com a recusa. Enquanto isso chega `Message::VagaAhead {ticket, ahead}`.
- `vaga_started {ticket, pid}` e `vaga_done {ticket}`: só o cliente a quem a vaga saiu; o `vaga_done` também vale depois do pid dito.
- `queue {}`: `Message::Queue {classes}`.

Cada uma entra no `sealed` de `src-tauri/src/client.rs` (o teste `window_seals_every_request` confere).

## O log

O log diz só eventos: `vaga <id> concedida` e `vaga <id> devolvida (o processo saiu)`. Nunca o comando nem a saída dele.

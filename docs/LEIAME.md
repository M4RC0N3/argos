# argos

O app de Mac onde vivem as sessões do Claude Code: o trilho das sessões, a coluna de leitura e o terminal da sessão escolhida, numa janela só. Trocar de sessão troca o terminal e a leitura juntos, e nenhuma sessão morre na troca. O nome vem do gigante de cem olhos, que via tudo ao mesmo tempo.

As sessões vivem num processo de fundo (`argosd`, socket Unix em `~/.argos/`), e a janela (Tauri 2, Svelte 5, xterm.js) é só uma vista dele: fechar ou atualizar a janela não perde sessão.

**Estado:** a versão zero está no ar desde 29/10/2026. Cada perfil tem a sua central, a sessão número 1 do trilho dele, e a do iTerm saiu. Atualizar a janela é `make install`. Atualizar o processo de fundo é `make install-daemon` e `make restart-daemon`, que fecha todas as sessões.

## Instalar

Num Mac com macOS 14 ou mais novo. Testado só em Apple Silicon. Você compila no próprio Mac, então o macOS não mostra aviso de app desconhecido.

Antes, tenha:

- as Xcode Command Line Tools (`xcode-select --install`);
- o Rust pelo [rustup](https://rustup.rs), 1.90 ou mais novo (o Tauri do `Cargo.lock` pede o 1.90; `rustup update` atualiza);
- o `cargo tauri`: `cargo install tauri-cli --version "^2"`;
- o Docker com o `docker compose` rodando (Docker Desktop, OrbStack, ou Colima com o plugin compose), ou então o Node 22 ou mais novo;
- o Claude Code instalado, com login, e achado pelo zsh de login a partir do ambiente vazio em que as sessões nascem. A última linha que este comando imprime tem de ser um caminho ou o nome `claude`; se não for, as sessões não vão achar o `claude`:

  ```sh
  env -i HOME="$HOME" USER="$USER" PATH=/usr/bin:/bin:/usr/sbin:/sbin TERM=xterm-256color /bin/zsh -l -i -c 'command -v claude'
  ```

Depois:

```sh
git clone https://github.com/vinimlo/argos.git && cd argos
make install-daemon      # o processo de fundo, em ~/.argos/bin, com o LaunchAgent
make install             # a janela, em /Applications/Argos.app
```

Sem Docker, a última linha é `make install UI=host`. A primeira build leva alguns minutos, e a pasta `target/` chega a uns 9 GB. O `make install-daemon` avisa que assina o `argosd` só pelo hash. Isso só pesa se você der a ele permissões do macOS (Acessibilidade, Gravação de Tela), que caem a cada instalação. Para evitar, rode `make signing-identity` uma vez, antes do `make install-daemon` (depois dele, a assinatura nova vale no próximo `make install-daemon` com `make restart-daemon`).

Abra o Argos por `/Applications`. Cmd+N pede a pasta e o nome da sessão. A pasta sugerida é `~/workspace`; se ela não existir, escolha outra em "Escolher…".

Para atualizar: `git pull` e `make install`, e reabra a janela; nenhuma sessão fecha. Quando o `git pull` muda `core/`, `daemon/` ou `launchd/` (`git diff --stat ORIG_HEAD -- core daemon launchd` mostra), o processo de fundo também mudou: `make install-daemon` e `make restart-daemon`, num terminal de fora do Argos (o iTerm, o Terminal). O reinício fecha todas as sessões, e elas voltam ao trilho fechadas. O Argos escolhe o id de uma sessão nova ao abri-la; depois da primeira mensagem, ela tem uma conversa para retomar mesmo sem os hooks de estado. Uma linha antiga sem id não ganha uma conversa com a atualização.

O que você vai estranhar num Mac novo, e por quê:

- **Sem perfil não há central.** Use Perfis → Novo perfil… para escolher as pastas e a conta. O Argos traz um papel de central para o perfil criado na janela.
- **Estado e ferramentas vêm com o `argos-session`.** Na primeira sessão de uma conta nova criada pela janela, o shell instala esse plugin do Claude Code. Ele registra o estado e oferece as ferramentas `argos_*`; não cadastre o mesmo servidor MCP de novo. A instalação automática não mexe na conta padrão nem numa conta administrada pelo perfis. Sem o plugin, o Janus ainda pode fornecer o estado.
- **Sem duck-os a coluna continua lá.** As Pendências do Argos mostram os Para você e Decisão sua da sessão; o Terminal continua sendo o shell da linha. O Panorama usa as linhas de Estado que o Argos conhece. Os pedidos externos do Panorama e as páginas de leitura de documentos precisam do duck-os. Onde o duck-os já fornece as Pendências, a lente continua sendo a dele; Sessões → Pendências do Argos (Cmd+Alt+P) abre a lista local para comparar.

O [manifesto v0 de plugin do Argos](plugin-v0.md) já pode ser validado pelo `core`; não instala nem liga plugins. Ele é separado do `argos-session` do Claude Code.

Das peças de fora, só o Claude Code é obrigatório. Sem o duck-os, o perfis ou o Janus, o Argos abre, funciona e diz o que falta, como a lista acima mostra.

## Rodar

```sh
make help        # os alvos
make dev         # frontend no Docker (5185) e a janela em modo de desenvolvimento
make test        # Rust, vitest e svelte-check
make lint        # clippy e formato
```

Para desenvolver, precisa do Rust (`rustup`), do `cargo tauri` e do Docker: o frontend de desenvolvimento (`make dev`, `make test-ui`) roda só no contêiner, mesmo num Mac que instalou com `UI=host`.

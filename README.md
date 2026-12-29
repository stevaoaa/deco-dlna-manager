# Deco DLNA Manager

App Android (e desktop) para controlar o que aparece no servidor DLNA do roteador **TP-Link Deco**,
direto pelo celular ou pelo computador. No desktop dá também para enviar os downloads do PC para o HD.

<p align="center">
  <img src="docs/screenshots/android/01-biblioteca.png" width="24%" alt="Biblioteca com o contador de vídeos visíveis">
  <img src="docs/screenshots/android/02-pasta.png" width="24%" alt="Dentro de uma pasta: filmes por gênero">
  <img src="docs/screenshots/android/03-limite.png" width="24%" alt="Confirmação avisando que a mudança passa do limite">
  <img src="docs/screenshots/android/04-execucao.png" width="24%" alt="Resultado da execução, item a item">
</p>

## Por que existe

O Deco tem um servidor de mídia (DLNA) que compartilha os vídeos de um HD externo ligado nele.
Na prática, percebi que ele **não indexava todo o conteúdo do HD**: parte das séries e filmes
simplesmente não aparecia na TV. Investigando, vi que o indexador parece ter um **limite de
arquivos** (na casa de ~5.600 vídeos): passou disso, ele trava ou para no meio.

Depois percebi também que ele **ignora arquivos e pastas ocultos** (nome começando com ponto).
Daí veio a ideia: em vez de apagar coisas do HD, manter tudo lá e só **esconder** o que não está
sendo assistido, movendo pastas entre `Videos/` e uma pasta oculta `.Arquivo/`. Assim o que fica
visível cabe no limite.

Primeiro isso virou um script em Python, rodando no PC com o HD montado via SMB
(está em [`scripts/`](#scripts-de-pc)). Funcionava, mas exigia ligar o computador para trocar o que
aparece na TV. O app leva o mesmo controle para o celular, mais flexível e na palma da mão.

## Como funciona

O app esconde e mostra séries e filmes movendo pastas entre:

| Pasta        | Papel                                                        |
|--------------|--------------------------------------------------------------|
| `Videos/`    | visível pro DLNA                                             |
| `.Arquivo/`  | oculto (o Deco ignora pastas que começam com ponto)          |

Tudo é feito pelo SMB (acesso como convidado por padrão, ou com usuário e senha). Mover
uma pasta é um rename feito no próprio Deco, então nenhum dado passa pelo celular.
Depois de qualquer mudança, basta sair e entrar de novo no app de mídia da TV para a lista atualizar.

## Funções

- **Biblioteca:** séries e subpastas (qualquer profundidade) com status visível / parcial / oculto,
  contador `visíveis / limite`, busca e filtros. Tocar abre a pasta, a chave mostra/oculta e o
  ícone à esquerda seleciona várias.
- **Arquivos soltos:** vídeos que ficam direto num nível (ex.: os episódios dentro de `S01/`) aparecem
  juntos numa linha "(arquivos soltos)". Tocar nela lista cada arquivo com tamanho e status, para ver
  exatamente o que a chave vai mostrar ou ocultar (sem acessar a rede: vem do índice em memória).
- **Confirmação com impacto:** antes de mover, mostra como fica o contador; passar do limite exige confirmação extra.
- **Execução item a item:** cada pasta aparece com ok ou com o motivo da falha (ex.: em uso no Deco); dá para parar no meio.
- **Manutenção:** corrigir e desfazer nomes de pastas com caracteres que travam o DLNA (com prévia),
  ocultar tudo, reset completo e o estado das pastas no HD.
- **Configurações:** IP, compartilhamento, usuário, senha (criptografada com o Android Keystore),
  limite, teste de conexão e tema Sistema / Claro / Escuro.

O mapa de renomeações (`.deco-manager-renames.json`) usa o mesmo formato do script de PC,
então os dois podem ser usados alternadamente.

<p align="center">
  <img src="docs/screenshots/android/05-manutencao.png" width="24%" alt="Manutenção e estado das pastas no HD">
  <img src="docs/screenshots/android/06-corrigir-nomes.png" width="24%" alt="Prévia da correção de nomes de pastas">
  <img src="docs/screenshots/android/07-tema-claro.png" width="24%" alt="Biblioteca no tema claro com o lembrete de reabrir o app da TV">
  <img src="docs/screenshots/android/08-configuracoes.png" width="24%" alt="Configurações no tema claro">
</p>

<sub>Prints feitos no emulador com uma biblioteca de demonstração (servidor Samba local), não com um HD real.</sub>

## Scripts de PC

`scripts/deco-manager.py` é o script original, que deu origem ao app (guardado para histórico
e para uso no PC). Ele faz o mesmo pelo terminal, com o HD do Deco montado em `/mnt/deco`, e
usa o mesmo `.env` e o mesmo mapa de renomeações do app.

```sh
sudo mkdir -p /mnt/deco
sudo mount -t cifs //$DECO_HOST/$DECO_SHARE /mnt/deco -o guest,uid=$(id -u),gid=$(id -g)
python3 scripts/deco-manager.py
```

`scripts/mkv_manager.py` deu origem ao "Ajustar legendas" do app desktop e também fica como histórico.
Pelo terminal, troca a legenda padrão e remove faixas de MKVs, um a um ou em lote, gravando cópias em
`_processados/`. Precisa do MKVToolNix.

```sh
python3 scripts/mkv_manager.py ~/Vídeos/Serie
```

## Estrutura do repositório

| Pasta            | O que é                                                        |
|------------------|----------------------------------------------------------------|
| `android/`       | app Android (Kotlin + Jetpack Compose, projeto Gradle)         |
| `core/`          | núcleo em Rust (`deco-core`): a mesma lógica, sem UI, para o app desktop |
| `desktop/`       | app desktop em Rust + [GPUI](https://www.gpui.rs) (Linux, Windows e macOS) |
| `scripts/`       | scripts de PC originais, em Python                             |
| `system-design/` | protótipo da interface e gerador da paleta de cores            |
| `docs/`          | prints e biblioteca de demonstração (Samba em Docker)          |

O `.env` fica na raiz e vale para todos os projetos.

### Núcleo em Rust (`core/`)

Mesma lógica do app (índice, mostrar/ocultar, corrigir/desfazer nomes, reset), com o mesmo
mapa de renomeações, sobre SMB ([smb-rs](https://github.com/afiffon/smb-rs)) ou uma pasta local.

```sh
cargo test -p deco-core     # testes numa pasta temporária
```

Os mesmos cenários rodam via SMB contra um Samba de teste vazio em Docker (instruções no topo de
`core/tests/repo_smb.rs`).

### App desktop (`desktop/`)

As mesmas funções do app Android (biblioteca, mostrar/ocultar, limite, manutenção, tema claro/escuro)
e mais a página **Enviar**: arraste séries e filmes do PC (ou escolha no seletor de arquivos), escolha a
pasta e se ficam visíveis ou ocultos, e acompanhe a fila com progresso, velocidade e tempo restante.

<p align="center">
  <img src="docs/screenshots/desktop/01-biblioteca.png" width="32%" alt="App desktop: biblioteca com o contador de visíveis">
  <img src="docs/screenshots/desktop/06-downloads-no-pc.png" width="32%" alt="App desktop: o que está na pasta de downloads e ainda não está no HD">
  <img src="docs/screenshots/desktop/03-enviar-fila.png" width="32%" alt="App desktop: fila de envio para o HD">
</p>

- A página mostra o que está na pasta de downloads do PC (por padrão, a pasta **Vídeos** do sistema) e
  ainda não está no HD, para pôr na fila com um clique.
- **Ajustar legendas** deixa a legenda PT-BR como padrão nos MKVs antes do envio, com prévia por arquivo.
  Ela é reconhecida pela marcação do arquivo ou, se faltar, pelo texto. Precisa do
  [MKVToolNix](https://mkvtoolnix.download/) instalado; nenhuma legenda é removida nem o vídeo é regravado.
- Cada arquivo é gravado como `.parcial` e renomeado no fim: a TV nunca vê vídeo pela metade.
- Se o envio parar (pausa, queda do Wi-Fi, app fechado), ele continua de onde parou. A fila fica salva.
- Nomes de pastas com `( ) [ ] ! …` são corrigidos no envio, e a fila mostra o impacto no limite do DLNA.
- O envio usa uma conexão própria: dá para continuar mexendo na biblioteca enquanto ele roda.

```sh
cargo run -p deco-desktop --release     # lê DECO_HOST/DECO_SHARE do .env como padrão
```

A configuração fica na pasta de configuração do sistema (`~/.config/deco-dlna-manager` no Linux) e a
senha do SMB, se houver, no chaveiro do sistema. No Linux o GPUI precisa de Vulkan e das bibliotecas
de Wayland/X11 (`libxkbcommon`, `libwayland`, `libxcb`).

Os prints são gerados sem abrir janela, contra a biblioteca de demonstração
(veja `docs/demo/README.md`).

## Atalhos (`make`)

`make` lista os atalhos. Os principais:

```sh
make apk              # APK em dist/DecoDLNA.apk
make install          # compila e instala no celular via adb
make desktop          # roda o app desktop
make desktop-dist     # binário otimizado em dist/deco-dlna
make desktop-install  # instala o desktop: comando `deco` e "Deco DLNA" no menu de apps
make check            # formatação, clippy e todos os testes locais
make smb-test         # testes do core contra um Samba vazio em Docker
make demo             # biblioteca fictícia num Samba em Docker (make demo-stop para parar)
```

## Build

Requer JDK 17+ e Android SDK (platform `android-37.2`, build-tools 36.1.0).

### Configuração

O endereço do Deco não fica no código. Copie `.env.example` para `.env` e preencha:

```sh
cp .env.example .env    # DECO_HOST, DECO_SHARE, DECO_MAX_VIDEOS
```

Esses valores entram no APK como padrão da tela de Configurações. Variáveis de ambiente
com o mesmo nome têm prioridade sobre o `.env`. Sem eles, o app abre as Configurações
no primeiro uso. Usuário e senha do SMB nunca entram no build: são informados só no app.

### Compilar

```sh
cd android
echo "sdk.dir=/caminho/do/android-sdk" > local.properties
./gradlew dist
# APK: dist/DecoDLNA.apk (assinado com a chave de debug)
```

### Testes

```sh
cd android
./gradlew testDebugUnitTest                         # lógica e paths
DECO_IT=1 ./gradlew testDebugUnitTest               # contra o Deco real, usando o .env (veja os comentários em DecoRepoIntegrationTest)
```

## Design

O protótipo da interface fica em `system-design/prototipo.html`. As cores vêm de
`system-design/paleta/gerar.mjs` (Material Color Utilities), que gera o CSS do protótipo e o
`android/.../ui/theme/Palette.kt` do app, e confere o contraste (WCAG AA):

```sh
cd system-design/paleta && npm install && npm run gerar
```

## Stack

Android: Kotlin, Jetpack Compose (Material 3), [smbj](https://github.com/hierynomus/smbj).
Desktop: Rust, [GPUI](https://www.gpui.rs), [gpui-component](https://github.com/longbridge/gpui-component),
[smb-rs](https://github.com/afiffon/smb-rs).

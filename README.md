# Deco DLNA Manager (Android)

App Android para controlar o que aparece no servidor DLNA do roteador **TP-Link Deco**,
direto pelo celular. É o port do script `deco-manager.py`, que fazia isso pelo PC
com o HD do Deco montado via SMB.

## Como funciona

O Deco indexa só a pasta `Videos/` do HD USB e trava se passar de ~5600 vídeos.
O app esconde e mostra séries movendo pastas entre:

| Pasta        | Papel                                                        |
|--------------|--------------------------------------------------------------|
| `Videos/`    | visível pro DLNA (ativo)                                     |
| `.Arquivo/`  | oculto                                                       |

Tudo é feito pelo SMB (acesso como convidado por padrão, ou com usuário e senha). Mover
uma pasta é um rename feito no próprio Deco, então nenhum dado passa pelo celular.
Depois de qualquer mudança, basta sair e entrar de novo no app de mídia da TV para a lista atualizar.

## Funções

- **Biblioteca:** séries e subpastas (qualquer profundidade) com status visível / parcial / oculto,
  contador `visíveis / limite`, busca e filtros. Tocar abre a pasta, a chave mostra/oculta e o
  ícone à esquerda seleciona várias.
- **Confirmação com impacto:** antes de mover, mostra como fica o contador; passar do limite exige confirmação extra.
- **Execução item a item:** cada pasta aparece com ok ou com o motivo da falha (ex.: em uso no Deco); dá para parar no meio.
- **Manutenção:** corrigir e desfazer nomes de pastas com caracteres que travam o DLNA (com prévia),
  ocultar tudo, reset completo e o estado das pastas no HD.
- **Configurações:** IP, compartilhamento, usuário, senha (criptografada com o Android Keystore),
  limite, teste de conexão e tema Sistema / Claro / Escuro.

O mapa de renomeações (`.deco-manager-renames.json`) usa o mesmo formato do script de PC,
então os dois podem ser usados alternadamente.

## Script de PC

`scripts/deco-manager.py` é o script original, que deu origem ao app (guardado para histórico
e para uso no PC). Ele faz o mesmo pelo terminal, com o HD do Deco montado em `/mnt/deco`, e
usa o mesmo `.env` e o mesmo mapa de renomeações do app.

```sh
sudo mkdir -p /mnt/deco
sudo mount -t cifs //$DECO_HOST/$DECO_SHARE /mnt/deco -o guest,uid=$(id -u),gid=$(id -g)
python3 scripts/deco-manager.py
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
echo "sdk.dir=/caminho/do/android-sdk" > local.properties
./gradlew dist
# APK: dist/DecoDLNA.apk (assinado com a chave de debug)
```

### Testes

```sh
./gradlew testDebugUnitTest                         # lógica e paths
DECO_IT=1 ./gradlew testDebugUnitTest               # contra o Deco real, usando o .env (veja os comentários em DecoRepoIntegrationTest)
```

## Design

O protótipo da interface fica em `system-design/prototipo.html`. As cores vêm de
`system-design/paleta/gerar.mjs` (Material Color Utilities), que gera o CSS do protótipo e o
`ui/theme/Palette.kt` do app, e confere o contraste (WCAG AA):

```sh
cd system-design/paleta && npm install && npm run gerar
```

## Stack

Kotlin, Jetpack Compose (Material 3), [smbj](https://github.com/hierynomus/smbj).

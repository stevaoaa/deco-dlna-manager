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
| `.HEVC/`     | quarentena de arquivos HEVC, que travam o indexador          |

Tudo é feito pelo SMB (acesso como convidado por padrão, ou com usuário e senha). Mover
uma pasta é um rename feito no próprio Deco, então nenhum dado passa pelo celular.
Depois de qualquer mudança, é preciso desativar e reativar o Media Sharing no app do Deco.

## Funções

- Lista séries e subpastas com status ativo / parcial / desativado e o contador `ativos / limite`
- Ativar e desativar em qualquer nível, uma pasta ou várias (segure para selecionar)
- Quarentena e restauração de HEVC (detecta o codec lendo só o cabeçalho de MKV/MP4/M4V/TS)
- Corrigir e desfazer nomes de pastas com caracteres que travam o DLNA
- Reset completo e estado das pastas
- IP, compartilhamento, usuário e limite configuráveis

O mapa de renomeações (`.deco-manager-renames.json`) usa o mesmo formato do script de PC,
então os dois podem ser usados alternadamente. A conversão HEVC → H.264 continua só no PC.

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
./gradlew assembleRelease
# APK: app/build/outputs/apk/release/app-release.apk (assinado com a chave de debug)
```

### Testes

```sh
./gradlew testDebugUnitTest                         # lógica e paths
CLIPS_DIR=/pasta/com/clipes ./gradlew testDebugUnitTest   # detecção de HEVC; nome do clipe começa com o codec (hevc*.mkv, h264*.mp4…)
DECO_IT=1 ./gradlew testDebugUnitTest               # contra o Deco real, usando o .env (veja os comentários em DecoRepoIntegrationTest)
```

## Stack

Kotlin, Jetpack Compose (Material 3), [smbj](https://github.com/hierynomus/smbj).

# Biblioteca de demonstração (para os prints)

Os prints do app Android no README (`docs/screenshots/android/`) são feitos no emulador contra um servidor Samba local com uma biblioteca
fictícia (animes, séries e filmes), nunca contra um HD real.

```sh
cd docs/demo
python3 gerar_demo.py /tmp/deco-demo         # ~7.600 vídeos em arquivos esparsos (não ocupam disco)
chmod -R a+rwX /tmp/deco-demo
docker build -t deco-demo-smb .
docker run -d --rm --name deco-demo-smb -p 445:445 -v /tmp/deco-demo:/share deco-demo-smb
```

No emulador, o computador é `10.0.2.2`. Compile o app já apontando para lá (sem o IP real do `.env`):

```sh
cd android && DECO_HOST=10.0.2.2 DECO_SHARE=HD ./gradlew assembleDebug
```

## App desktop

O desktop roda no próprio PC, então o servidor é `127.0.0.1`. Os prints saem sem abrir janela
(renderização headless) e **mexem de verdade na biblioteca fictícia** (mostram um arco e enviam uma
pasta de downloads falsa). Por isso rode com uma biblioteca recém-gerada, numa porta livre:

```sh
docker run -d --rm --name deco-demo-smb -p 4445:445 -v /tmp/deco-demo:/share deco-demo-smb
cargo run -p deco-desktop --features prints --bin prints -- /tmp/prints-desktop 127.0.0.1:4445 HD
```

Os arquivos enviados ficam com dono root no container: para gerar a biblioteca de novo, apague-os
por um container (`docker run --rm -v /tmp/deco-demo:/share --entrypoint sh deco-demo-smb -c 'rm -rf /share/* /share/.[!.]*'`).
Os prints do README (`docs/screenshots/desktop/`) são uma seleção reduzida com
`magick in.png -resize 1416x -strip PNG8:out.png`.

# Biblioteca de demonstração (para os prints)

Os prints do README são feitos no emulador contra um servidor Samba local com uma biblioteca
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

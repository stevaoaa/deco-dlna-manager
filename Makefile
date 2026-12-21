# Atalhos do projeto. `make` (ou `make help`) lista tudo.
#
# Variáveis que dá para trocar na linha de comando, ex.: `make demo DEMO_DIR=/tmp/outra`.

DEMO_DIR    ?= /tmp/deco-demo
DEMO_PORT   ?= 4445
DEMO_IMAGE  ?= deco-demo-smb
DEMO_NAME   ?= deco-demo-smb
SMBTEST_DIR ?= /tmp/deco-smbtest
SMBTEST_PORT ?= 4446
PRINTS_DIR  ?= /tmp/deco-prints-desktop
BIN_DIR     ?= $(HOME)/.local/bin
APPS_DIR    ?= $(HOME)/.local/share/applications
ICONS_DIR   ?= $(HOME)/.local/share/icons/hicolor/scalable/apps
APK         := dist/DecoDLNA.apk

# Rust: usa o `cargo` do PATH; se não houver, procura uma instalação em ~/Ferramentas.
FERRAMENTAS ?= $(HOME)/Ferramentas
ifeq ($(shell command -v cargo 2>/dev/null),)
  ifneq ($(wildcard $(FERRAMENTAS)/cargo/bin/cargo),)
    export RUSTUP_HOME ?= $(FERRAMENTAS)/rustup
    export CARGO_HOME ?= $(FERRAMENTAS)/cargo
    export PATH := $(CARGO_HOME)/bin:$(PATH)
  endif
endif

GRADLE := cd android && ./gradlew

.DEFAULT_GOAL := help
.PHONY: help apk install android-test android-it desktop desktop-release desktop-dist desktop-install desktop-uninstall \
        core-test test smb-test fmt lint check demo demo-stop demo-clean demo-image \
        prints-desktop paleta clean

help: ## Mostra esta ajuda
	@awk 'BEGIN {FS = ":.*## "; printf "Uso: make <alvo>\n"} \
	     /^##@/ {printf "\n\033[1m%s\033[0m\n", substr($$0, 5)} \
	     /^[a-zA-Z_-]+:.*## / {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

##@ Android

apk: ## Compila o APK de release em dist/DecoDLNA.apk
	$(GRADLE) -q dist
	@ls -lh $(APK)

install: apk ## Compila e instala no celular conectado (adb, mantém os dados)
	adb install -r $(APK)

android-test: ## Testes de unidade do Android
	$(GRADLE) -q testDebugUnitTest

android-it: ## Testes contra o Deco REAL (usa o .env; precisa da série falsa, ver CLAUDE.md)
	cd android && DECO_IT=1 ./gradlew testDebugUnitTest

##@ Desktop

desktop: ## Roda o app desktop (debug)
	cargo run -p deco-desktop

desktop-release: ## Roda o app desktop otimizado
	cargo run -p deco-desktop --release

desktop-dist: ## Compila o desktop otimizado e copia para dist/
	cargo build -p deco-desktop --release
	@mkdir -p dist
	cp target/release/deco-dlna dist/
	@ls -lh dist/deco-dlna

desktop-install: desktop-dist ## Instala o desktop: comando `deco` e atalho no menu de apps
	@mkdir -p $(BIN_DIR) $(APPS_DIR) $(ICONS_DIR)
	install -m 755 dist/deco-dlna $(BIN_DIR)/deco
	install -m 644 desktop/assets/deco-dlna-manager.svg $(ICONS_DIR)/
	sed 's|@BIN@|$(BIN_DIR)/deco|' desktop/assets/deco-dlna-manager.desktop > $(APPS_DIR)/deco-dlna-manager.desktop
	-@command -v update-desktop-database >/dev/null && update-desktop-database -q $(APPS_DIR)
	-@command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t $(dir $(ICONS_DIR:/=)) 2>/dev/null; true
	@echo "Instalado: $(BIN_DIR)/deco e o atalho \"Deco DLNA\" no menu de apps"

desktop-uninstall: ## Remove o comando `deco` e o atalho do menu
	rm -f $(BIN_DIR)/deco $(APPS_DIR)/deco-dlna-manager.desktop $(ICONS_DIR)/deco-dlna-manager.svg

prints-desktop: ## Prints do desktop sem janela, contra a demo (rode `make demo` antes; mexe na demo)
	cargo run -p deco-desktop --features prints --bin prints -- $(PRINTS_DIR) 127.0.0.1:$(DEMO_PORT) HD
	@echo "Prints em $(PRINTS_DIR)"

##@ Rust (core e desktop)

core-test: ## Testes do core numa pasta temporária
	cargo test -p deco-core

smb-test: demo-image ## Testes do core via SMB num Samba vazio em Docker (sobe e derruba)
	@docker rm -f deco-core-smbtest >/dev/null 2>&1 || true
	@mkdir -p $(SMBTEST_DIR) && chmod 777 $(SMBTEST_DIR)
	@docker run --rm -v $(SMBTEST_DIR):/share --entrypoint sh $(DEMO_IMAGE) -c 'rm -rf /share/* /share/.[!.]*'
	docker run -d --rm --name deco-core-smbtest -p $(SMBTEST_PORT):445 -v $(SMBTEST_DIR):/share $(DEMO_IMAGE) >/dev/null
	@sleep 3
	DECO_SMB_TEST=127.0.0.1:$(SMBTEST_PORT)/HD cargo test -p deco-core --all-features --test repo_smb -- --ignored --test-threads=1; \
	  status=$$?; docker stop deco-core-smbtest >/dev/null; exit $$status

fmt: ## Formata o código Rust
	cargo fmt --all

lint: ## Confere formatação e roda o clippy
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --all-features -- -D warnings

test: core-test android-test ## Testes do core e do Android
	cargo test -p deco-desktop

check: lint test ## lint + todos os testes locais

##@ Biblioteca de demonstração (Samba em Docker, só dados fictícios)

demo-image:
	@docker image inspect $(DEMO_IMAGE) >/dev/null 2>&1 || docker build -t $(DEMO_IMAGE) docs/demo

demo: demo-image demo-clean ## Gera a biblioteca fictícia e sobe o Samba (127.0.0.1:4445 por padrão)
	python3 -I docs/demo/gerar_demo.py $(DEMO_DIR)
	chmod -R a+rwX $(DEMO_DIR)
	docker run -d --rm --name $(DEMO_NAME) -p $(DEMO_PORT):445 -v $(DEMO_DIR):/share $(DEMO_IMAGE) >/dev/null
	@echo "Samba de demonstração em //127.0.0.1:$(DEMO_PORT)/HD (no emulador: 10.0.2.2)"

demo-stop: ## Derruba o Samba de demonstração
	@docker stop $(DEMO_NAME) >/dev/null 2>&1 && echo "Samba parado" || echo "Samba não estava rodando"

demo-clean: demo-image demo-stop ## Apaga a biblioteca fictícia (inclusive o que o Samba gravou como root)
	@if [ -d $(DEMO_DIR) ]; then \
	  docker run --rm -v $(DEMO_DIR):/share --entrypoint sh $(DEMO_IMAGE) -c 'rm -rf /share/* /share/.[!.]*'; \
	fi

##@ Design

paleta: ## Regera a paleta (CSS do protótipo e Palette.kt) e confere o contraste
	cd system-design/paleta && npm install --silent && npm run gerar

##@ Limpeza

clean: ## Apaga builds (target/, android/app/build) e dist/
	cargo clean
	$(GRADLE) -q clean
	rm -rf dist

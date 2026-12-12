# Paleta do Deco DLNA Manager

> Gerado por `gerar.mjs` — não editar à mão. Para mudar, troque as sementes e rode `npm run gerar`.

Esquema **Tonal Spot** do Material 3 (o padrão do Android), contraste padrão, gerado a partir de:

| Semente | Cor | Uso |
|---|---|---|
| marca | `#3F6FB0` | cor principal (botões, links, chaves ligadas) |
| visivel | `#2E8B57` | pasta visível no DLNA, contagem dentro do limite |
| parcial | `#D08A00` | pasta parcialmente visível, contagem perto do teto |

As cores semânticas são **harmonizadas** com a marca (o matiz é puxado levemente na direção do azul),
para não brigarem com o resto da interface. Erro usa o vermelho padrão do Material 3.
Os fundos de status (containers) usam saturação menor que o texto, para não ficarem berrantes no tema claro.
O aviso para reabrir o app de mídia da TV usa o âmbar (`parcialContainer`): é um pedido de atenção.

O app segue o tema do sistema por padrão, com opção **Sistema / Claro / Escuro** nas Configurações.

## Tokens

| Token | Claro | Escuro |
|---|---|---|
| `primary` | ![](https://placehold.co/14x14/3d5f90/3d5f90.png) `#3d5f90` | ![](https://placehold.co/14x14/a7c8ff/a7c8ff.png) `#a7c8ff` |
| `onPrimary` | ![](https://placehold.co/14x14/ffffff/ffffff.png) `#ffffff` | ![](https://placehold.co/14x14/03305f/03305f.png) `#03305f` |
| `primaryContainer` | ![](https://placehold.co/14x14/d5e3ff/d5e3ff.png) `#d5e3ff` | ![](https://placehold.co/14x14/234777/234777.png) `#234777` |
| `onPrimaryContainer` | ![](https://placehold.co/14x14/234777/234777.png) `#234777` | ![](https://placehold.co/14x14/d5e3ff/d5e3ff.png) `#d5e3ff` |
| `secondary` | ![](https://placehold.co/14x14/555f71/555f71.png) `#555f71` | ![](https://placehold.co/14x14/bdc7dc/bdc7dc.png) `#bdc7dc` |
| `onSecondary` | ![](https://placehold.co/14x14/ffffff/ffffff.png) `#ffffff` | ![](https://placehold.co/14x14/273141/273141.png) `#273141` |
| `secondaryContainer` | ![](https://placehold.co/14x14/d9e3f8/d9e3f8.png) `#d9e3f8` | ![](https://placehold.co/14x14/3d4758/3d4758.png) `#3d4758` |
| `onSecondaryContainer` | ![](https://placehold.co/14x14/3d4758/3d4758.png) `#3d4758` | ![](https://placehold.co/14x14/d9e3f8/d9e3f8.png) `#d9e3f8` |
| `tertiary` | ![](https://placehold.co/14x14/6e5676/6e5676.png) `#6e5676` | ![](https://placehold.co/14x14/dbbde2/dbbde2.png) `#dbbde2` |
| `onTertiary` | ![](https://placehold.co/14x14/ffffff/ffffff.png) `#ffffff` | ![](https://placehold.co/14x14/3e2845/3e2845.png) `#3e2845` |
| `tertiaryContainer` | ![](https://placehold.co/14x14/f8d8fe/f8d8fe.png) `#f8d8fe` | ![](https://placehold.co/14x14/553f5d/553f5d.png) `#553f5d` |
| `onTertiaryContainer` | ![](https://placehold.co/14x14/553f5d/553f5d.png) `#553f5d` | ![](https://placehold.co/14x14/f8d8fe/f8d8fe.png) `#f8d8fe` |
| `error` | ![](https://placehold.co/14x14/ba1a1a/ba1a1a.png) `#ba1a1a` | ![](https://placehold.co/14x14/ffb4ab/ffb4ab.png) `#ffb4ab` |
| `onError` | ![](https://placehold.co/14x14/ffffff/ffffff.png) `#ffffff` | ![](https://placehold.co/14x14/690005/690005.png) `#690005` |
| `errorContainer` | ![](https://placehold.co/14x14/ffdad6/ffdad6.png) `#ffdad6` | ![](https://placehold.co/14x14/93000a/93000a.png) `#93000a` |
| `onErrorContainer` | ![](https://placehold.co/14x14/93000a/93000a.png) `#93000a` | ![](https://placehold.co/14x14/ffdad6/ffdad6.png) `#ffdad6` |
| `background` | ![](https://placehold.co/14x14/f9f9ff/f9f9ff.png) `#f9f9ff` | ![](https://placehold.co/14x14/111318/111318.png) `#111318` |
| `onBackground` | ![](https://placehold.co/14x14/191c20/191c20.png) `#191c20` | ![](https://placehold.co/14x14/e1e2e9/e1e2e9.png) `#e1e2e9` |
| `surface` | ![](https://placehold.co/14x14/f9f9ff/f9f9ff.png) `#f9f9ff` | ![](https://placehold.co/14x14/111318/111318.png) `#111318` |
| `surfaceDim` | ![](https://placehold.co/14x14/d9dae0/d9dae0.png) `#d9dae0` | ![](https://placehold.co/14x14/111318/111318.png) `#111318` |
| `surfaceBright` | ![](https://placehold.co/14x14/f9f9ff/f9f9ff.png) `#f9f9ff` | ![](https://placehold.co/14x14/37393e/37393e.png) `#37393e` |
| `surfaceVariant` | ![](https://placehold.co/14x14/e0e2ec/e0e2ec.png) `#e0e2ec` | ![](https://placehold.co/14x14/43474e/43474e.png) `#43474e` |
| `surfaceTint` | ![](https://placehold.co/14x14/3d5f90/3d5f90.png) `#3d5f90` | ![](https://placehold.co/14x14/a7c8ff/a7c8ff.png) `#a7c8ff` |
| `surfaceContainerLowest` | ![](https://placehold.co/14x14/ffffff/ffffff.png) `#ffffff` | ![](https://placehold.co/14x14/0c0e13/0c0e13.png) `#0c0e13` |
| `surfaceContainerLow` | ![](https://placehold.co/14x14/f3f3fa/f3f3fa.png) `#f3f3fa` | ![](https://placehold.co/14x14/191c20/191c20.png) `#191c20` |
| `surfaceContainer` | ![](https://placehold.co/14x14/ededf4/ededf4.png) `#ededf4` | ![](https://placehold.co/14x14/1d2024/1d2024.png) `#1d2024` |
| `surfaceContainerHigh` | ![](https://placehold.co/14x14/e7e8ee/e7e8ee.png) `#e7e8ee` | ![](https://placehold.co/14x14/282a2f/282a2f.png) `#282a2f` |
| `surfaceContainerHighest` | ![](https://placehold.co/14x14/e1e2e9/e1e2e9.png) `#e1e2e9` | ![](https://placehold.co/14x14/32353a/32353a.png) `#32353a` |
| `onSurface` | ![](https://placehold.co/14x14/191c20/191c20.png) `#191c20` | ![](https://placehold.co/14x14/e1e2e9/e1e2e9.png) `#e1e2e9` |
| `onSurfaceVariant` | ![](https://placehold.co/14x14/43474e/43474e.png) `#43474e` | ![](https://placehold.co/14x14/c4c6cf/c4c6cf.png) `#c4c6cf` |
| `outline` | ![](https://placehold.co/14x14/74777f/74777f.png) `#74777f` | ![](https://placehold.co/14x14/8d9199/8d9199.png) `#8d9199` |
| `outlineVariant` | ![](https://placehold.co/14x14/c4c6cf/c4c6cf.png) `#c4c6cf` | ![](https://placehold.co/14x14/43474e/43474e.png) `#43474e` |
| `inverseSurface` | ![](https://placehold.co/14x14/2e3035/2e3035.png) `#2e3035` | ![](https://placehold.co/14x14/e1e2e9/e1e2e9.png) `#e1e2e9` |
| `inverseOnSurface` | ![](https://placehold.co/14x14/f0f0f7/f0f0f7.png) `#f0f0f7` | ![](https://placehold.co/14x14/2e3035/2e3035.png) `#2e3035` |
| `inversePrimary` | ![](https://placehold.co/14x14/a7c8ff/a7c8ff.png) `#a7c8ff` | ![](https://placehold.co/14x14/3d5f90/3d5f90.png) `#3d5f90` |
| `scrim` | ![](https://placehold.co/14x14/000000/000000.png) `#000000` | ![](https://placehold.co/14x14/000000/000000.png) `#000000` |
| `visivel` | ![](https://placehold.co/14x14/006c53/006c53.png) `#006c53` | ![](https://placehold.co/14x14/63dbb5/63dbb5.png) `#63dbb5` |
| `onVisivel` | ![](https://placehold.co/14x14/ffffff/ffffff.png) `#ffffff` | ![](https://placehold.co/14x14/00382a/00382a.png) `#00382a` |
| `visivelContainer` | ![](https://placehold.co/14x14/bfecd9/bfecd9.png) `#bfecd9` | ![](https://placehold.co/14x14/254e40/254e40.png) `#254e40` |
| `onVisivelContainer` | ![](https://placehold.co/14x14/002117/002117.png) `#002117` | ![](https://placehold.co/14x14/81f8d0/81f8d0.png) `#81f8d0` |
| `parcial` | ![](https://placehold.co/14x14/904d00/904d00.png) `#904d00` | ![](https://placehold.co/14x14/ffb77c/ffb77c.png) `#ffb77c` |
| `onParcial` | ![](https://placehold.co/14x14/ffffff/ffffff.png) `#ffffff` | ![](https://placehold.co/14x14/4d2700/4d2700.png) `#4d2700` |
| `parcialContainer` | ![](https://placehold.co/14x14/ffdcc2/ffdcc2.png) `#ffdcc2` | ![](https://placehold.co/14x14/623f20/623f20.png) `#623f20` |
| `onParcialContainer` | ![](https://placehold.co/14x14/2e1500/2e1500.png) `#2e1500` | ![](https://placehold.co/14x14/ffdcc2/ffdcc2.png) `#ffdcc2` |

## Contraste (WCAG 2.x)

Mínimo **4,5:1** para texto e **3:1** para elementos gráficos (ícones grandes, bordas, barras).

| Uso | Texto/elemento sobre fundo | Mín. | Claro | Escuro |
|---|---|---|---|---|
| texto principal | `onSurface` / `surface` | 4,5 | 16,30:1 ✅ | 14,38:1 ✅ |
| nome da pasta na lista | `onSurface` / `surfaceContainerLow` | 4,5 | 15,48:1 ✅ | 13,24:1 ✅ |
| subtexto da lista | `onSurfaceVariant` / `surfaceContainerLow` | 4,5 | 8,45:1 ✅ | 10,03:1 ✅ |
| subtexto em cards | `onSurfaceVariant` / `surfaceContainer` | 4,5 | 8,01:1 ✅ | 9,60:1 ✅ |
| links / caminho | `primary` / `surface` | 4,5 | 6,18:1 ✅ | 10,93:1 ✅ |
| "Selecionar tudo" na barra de seleção | `primary` / `surfaceContainerHigh` | 4,5 | 5,30:1 ✅ | 8,44:1 ✅ |
| botão principal | `onPrimary` / `primary` | 4,5 | 6,49:1 ✅ | 7,76:1 ✅ |
| chip de filtro selecionado | `onSecondaryContainer` / `secondaryContainer` | 4,5 | 7,27:1 ✅ | 7,27:1 ✅ |
| contador e "Dentro do limite" | `visivel` / `surfaceContainer` | 4,5 | 5,51:1 ✅ | 9,60:1 ✅ |
| subtexto "Parcial" | `parcial` / `surfaceContainerLow` | 4,5 | 5,85:1 ✅ | 10,03:1 ✅ |
| "Próximo do teto" | `parcial` / `surfaceContainer` | 4,5 | 5,55:1 ✅ | 9,59:1 ✅ |
| "Acima do limite" | `error` / `surfaceContainer` | 4,5 | 5,54:1 ✅ | 9,63:1 ✅ |
| ícone/selo de pasta visível | `onVisivelContainer` / `visivelContainer` | 4,5 | 13,18:1 ✅ | 7,26:1 ✅ |
| ícone/selo de pasta parcial | `onParcialContainer` / `parcialContainer` | 4,5 | 13,30:1 ✅ | 7,23:1 ✅ |
| aviso de erro | `onErrorContainer` / `errorContainer` | 4,5 | 7,24:1 ✅ | 7,24:1 ✅ |
| aviso de reabrir o app da TV | `onParcialContainer` / `parcialContainer` | 4,5 | 13,30:1 ✅ | 7,23:1 ✅ |
| borda da chave desligada | `outline` / `surfaceContainerLow` | 3 | 4,06:1 ✅ | 5,41:1 ✅ |
| barra de progresso (visível) | `visivel` / `surfaceContainerHighest` | 3 | 4,97:1 ✅ | 7,23:1 ✅ |

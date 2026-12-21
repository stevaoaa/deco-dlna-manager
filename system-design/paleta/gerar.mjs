// Gera a paleta do Deco DLNA Manager (claro e escuro) com o algoritmo oficial do Material 3.
//
//   cd system-design/paleta && npm install && npm run gerar
//
// Para mudar a identidade visual, troque só as SEMENTES abaixo e rode de novo.
// Saídas (na mesma pasta):
//   paleta.css   → variáveis CSS usadas pelo protótipo (claro em :root, escuro em [data-theme="dark"])
//   paleta.json  → todos os tokens em hex, para gerar o Color.kt do app
//   PALETA.md    → tabela de tokens + verificação de contraste (WCAG)
//   ../../android/app/src/main/java/app/decomanager/ui/theme/Palette.kt → esquemas do app (Compose)
import {
  argbFromHex, hexFromArgb, Hct, SchemeTonalSpot, MaterialDynamicColors, Blend, TonalPalette,
} from '@material/material-color-utilities';
import { writeFileSync, mkdirSync } from 'node:fs';

// ── Sementes ───────────────────────────────────────────────────────────────
const SEMENTES = {
  marca: '#3F6FB0',     // azul calmo: cor principal do app
  visivel: '#2E8B57',   // verde: "visível no DLNA" / dentro do limite
  parcial: '#D08A00',   // âmbar: "parcialmente visível" / próximo do teto
};
const CONTRASTE = 0; // 0 = padrão do Material 3 (o Android também oferece médio/alto)
// Saturação das cores de status. O padrão do Material para cores customizadas (48 no texto e no fundo)
// deixa os fundos "container" berrantes no tema claro; aqui o fundo fica mais calmo que o texto.
const CROMA_STATUS = 48, CROMA_STATUS_CONTAINER = 24;

// ── Papéis do Material 3 que o app usa ────────────────────────────────────
const PAPEIS = [
  'primary', 'onPrimary', 'primaryContainer', 'onPrimaryContainer',
  'secondary', 'onSecondary', 'secondaryContainer', 'onSecondaryContainer',
  'tertiary', 'onTertiary', 'tertiaryContainer', 'onTertiaryContainer',
  'error', 'onError', 'errorContainer', 'onErrorContainer',
  'background', 'onBackground', 'surface', 'surfaceDim', 'surfaceBright', 'surfaceVariant', 'surfaceTint',
  'surfaceContainerLowest', 'surfaceContainerLow', 'surfaceContainer', 'surfaceContainerHigh', 'surfaceContainerHighest',
  'onSurface', 'onSurfaceVariant', 'outline', 'outlineVariant',
  'inverseSurface', 'inverseOnSurface', 'inversePrimary', 'scrim',
];

const fonte = argbFromHex(SEMENTES.marca);
const temas = {};
for (const [nome, dark] of [['claro', false], ['escuro', true]]) {
  const s = new SchemeTonalSpot(Hct.fromInt(fonte), dark, CONTRASTE);
  const t = {};
  for (const p of PAPEIS) t[p] = hexFromArgb(MaterialDynamicColors[p].getArgb(s));
  // Cores semânticas, harmonizadas com a marca (matiz puxado levemente na direção do azul).
  // Tons seguem os papéis do M3: cor 40/80, on 100/20, container 90/30, on-container 10/90 (claro/escuro).
  for (const k of ['visivel', 'parcial']) {
    const hue = Hct.fromInt(Blend.harmonize(argbFromHex(SEMENTES[k]), fonte)).hue;
    const forte = TonalPalette.fromHueAndChroma(hue, CROMA_STATUS);
    const suave = TonalPalette.fromHueAndChroma(hue, CROMA_STATUS_CONTAINER);
    t[k] = hexFromArgb(forte.tone(dark ? 80 : 40));
    t[`on${cap(k)}`] = hexFromArgb(forte.tone(dark ? 20 : 100));
    t[`${k}Container`] = hexFromArgb(suave.tone(dark ? 30 : 90));
    t[`on${cap(k)}Container`] = hexFromArgb(forte.tone(dark ? 90 : 10));
  }
  temas[nome] = t;
}
function cap(s) { return s[0].toUpperCase() + s.slice(1); }

// ── Contraste WCAG ─────────────────────────────────────────────────────────
function lum(hex) {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map(v => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function ratio(a, b) { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); }

// Pares realmente usados na interface. "min" = 4.5 para texto, 3 para ícone/elemento gráfico.
const PARES = [
  ['onSurface', 'surface', 4.5, 'texto principal'],
  ['onSurface', 'surfaceContainerLow', 4.5, 'nome da pasta na lista'],
  ['onSurfaceVariant', 'surfaceContainerLow', 4.5, 'subtexto da lista'],
  ['onSurfaceVariant', 'surfaceContainer', 4.5, 'subtexto em cards'],
  ['primary', 'surface', 4.5, 'links / caminho'],
  ['primary', 'surfaceContainerHigh', 4.5, '"Selecionar tudo" na barra de seleção'],
  ['onPrimary', 'primary', 4.5, 'botão principal'],
  ['onSecondaryContainer', 'secondaryContainer', 4.5, 'chip de filtro selecionado'],
  ['visivel', 'surfaceContainer', 4.5, 'contador e "Dentro do limite"'],
  ['parcial', 'surfaceContainerLow', 4.5, 'subtexto "Parcial"'],
  ['parcial', 'surfaceContainer', 4.5, '"Próximo do teto"'],
  ['error', 'surfaceContainer', 4.5, '"Acima do limite"'],
  ['onVisivelContainer', 'visivelContainer', 4.5, 'ícone/selo de pasta visível'],
  ['onParcialContainer', 'parcialContainer', 4.5, 'ícone/selo de pasta parcial'],
  ['onErrorContainer', 'errorContainer', 4.5, 'aviso de erro'],
  ['onParcialContainer', 'parcialContainer', 4.5, 'aviso de reabrir o app da TV'],
  ['outline', 'surfaceContainerLow', 3, 'borda da chave desligada'],
  ['visivel', 'surfaceContainerHighest', 3, 'barra de progresso (visível)'],
];

const verif = {};
let falhas = 0;
for (const [nome, t] of Object.entries(temas)) {
  verif[nome] = PARES.map(([fg, bg, min, uso]) => {
    const r = ratio(t[fg], t[bg]);
    if (r < min) falhas++;
    return { fg, bg, uso, min, ratio: +r.toFixed(2), ok: r >= min };
  });
}

// ── Saídas ─────────────────────────────────────────────────────────────────
const kebab = s => s.replace(/[A-Z]/g, m => '-' + m.toLowerCase());
const cssVars = t => Object.entries(t).map(([k, v]) => `  --c-${kebab(k)}: ${v};`).join('\n');
writeFileSync('paleta.css',
`/* GERADO por gerar.mjs — não editar à mão. Sementes: ${JSON.stringify(SEMENTES)} */
:root, [data-theme="light"] {
${cssVars(temas.claro)}
}
[data-theme="dark"] {
${cssVars(temas.escuro)}
}
`);

writeFileSync('paleta.json', JSON.stringify({ sementes: SEMENTES, contraste: CONTRASTE, temas, verificacao: verif }, null, 2) + '\n');

const sw = hex => `![](https://placehold.co/14x14/${hex.slice(1)}/${hex.slice(1)}.png) \`${hex}\``;
let md = `# Paleta do Deco DLNA Manager

> Gerado por \`gerar.mjs\` — não editar à mão. Para mudar, troque as sementes e rode \`npm run gerar\`.

Esquema **Tonal Spot** do Material 3 (o padrão do Android), contraste padrão, gerado a partir de:

| Semente | Cor | Uso |
|---|---|---|
| marca | \`${SEMENTES.marca}\` | cor principal (botões, links, chaves ligadas) |
| visivel | \`${SEMENTES.visivel}\` | pasta visível no DLNA, contagem dentro do limite |
| parcial | \`${SEMENTES.parcial}\` | pasta parcialmente visível, contagem perto do teto |

As cores semânticas são **harmonizadas** com a marca (o matiz é puxado levemente na direção do azul),
para não brigarem com o resto da interface. Erro usa o vermelho padrão do Material 3.
Os fundos de status (containers) usam saturação menor que o texto, para não ficarem berrantes no tema claro.
O aviso para reabrir o app de mídia da TV usa o âmbar (\`parcialContainer\`): é um pedido de atenção.

O app segue o tema do sistema por padrão, com opção **Sistema / Claro / Escuro** nas Configurações.

## Tokens

| Token | Claro | Escuro |
|---|---|---|
${Object.keys(temas.claro).map(k => `| \`${k}\` | ${sw(temas.claro[k])} | ${sw(temas.escuro[k])} |`).join('\n')}

## Contraste (WCAG 2.x)

Mínimo **4,5:1** para texto e **3:1** para elementos gráficos (ícones grandes, bordas, barras).

| Uso | Texto/elemento sobre fundo | Mín. | Claro | Escuro |
|---|---|---|---|---|
${PARES.map(([fg, bg, min, uso], i) => {
  const c = verif.claro[i], e = verif.escuro[i];
  const f = x => `${x.ratio.toFixed(2).replace('.', ',')}:1 ${x.ok ? '✅' : '❌'}`;
  return `| ${uso} | \`${fg}\` / \`${bg}\` | ${String(min).replace('.', ',')} | ${f(c)} | ${f(e)} |`;
}).join('\n')}
`;
writeFileSync('PALETA.md', md);

// Kotlin (Compose): ColorScheme do Material 3 + cores de status
const KT_DIR = '../../android/app/src/main/java/app/decomanager/ui/theme';
const argb = hex => '0xFF' + hex.slice(1).toUpperCase();
const STATUS = ['visivel', 'onVisivel', 'visivelContainer', 'onVisivelContainer', 'parcial', 'onParcial', 'parcialContainer', 'onParcialContainer'];
const ktScheme = (fn, t) => `${fn}(\n${PAPEIS.map(k => `    ${k} = Color(${argb(t[k])}),`).join('\n')}\n)`;
const ktStatus = t => `StatusColors(\n${STATUS.map(k => `    ${k} = Color(${argb(t[k])}),`).join('\n')}\n)`;
mkdirSync(KT_DIR, { recursive: true });
writeFileSync(`${KT_DIR}/Palette.kt`,
`// GERADO por system-design/paleta/gerar.mjs — não editar à mão.
// Sementes: marca ${SEMENTES.marca}, visível ${SEMENTES.visivel}, parcial ${SEMENTES.parcial}
package app.decomanager.ui.theme

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color

/** Cores de status do app (fora do ColorScheme padrão do Material 3). */
data class StatusColors(
${STATUS.map(k => `    val ${k}: Color,`).join('\n')}
)

val LightColors = ${ktScheme('lightColorScheme', temas.claro)}

val DarkColors = ${ktScheme('darkColorScheme', temas.escuro)}

val LightStatus = ${ktStatus(temas.claro)}

val DarkStatus = ${ktStatus(temas.escuro)}
`);

console.log(`paleta gerada · ${falhas === 0 ? 'todos os pares de contraste OK' : falhas + ' par(es) abaixo do mínimo'}`);
for (const [nome, v] of Object.entries(verif)) for (const x of v) if (!x.ok) console.log(`  ✗ ${nome}: ${x.uso} (${x.fg}/${x.bg}) = ${x.ratio}:1 < ${x.min}`);
process.exitCode = falhas ? 1 : 0;

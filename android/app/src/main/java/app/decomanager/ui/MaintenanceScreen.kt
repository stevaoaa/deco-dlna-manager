@file:OptIn(ExperimentalMaterial3Api::class)

package app.decomanager.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.decomanager.Area
import app.decomanager.MainViewModel
import app.decomanager.PROBLEM_CHARS
import app.decomanager.UiState
import app.decomanager.baseName
import app.decomanager.cleanFolderName
import app.decomanager.fmtCount
import app.decomanager.humanSize
import app.decomanager.ui.theme.AppIcons
import app.decomanager.ui.theme.statusColors

@Composable
fun MaintenanceScreen(ui: UiState, vm: MainViewModel, snackbar: SnackbarHostState, onBack: () -> Unit) {
    val idx = ui.index
    var query by rememberSaveable { mutableStateOf("") }
    var bySize by rememberSaveable { mutableStateOf(false) }

    val stats = remember(idx) {
        idx?.let { i ->
            Area.entries.associateWith { a -> i.files.filter { it.area == a }.let { f -> f.size to f.sumOf { it.size } } }
        }
    }
    val problemDirs = remember(idx) {
        idx?.dirs?.count { d ->
            val n = baseName(d.rel)
            !n.startsWith('.') && PROBLEM_CHARS.containsMatchIn(n) && cleanFolderName(n) != n
        } ?: 0
    }
    val top = remember(idx) { idx?.level("").orEmpty() }
    val rows = remember(top, query, bySize) {
        top.filter { query.isBlank() || it.name.contains(query.trim(), ignoreCase = true) }
            .let { r -> if (bySize) r.sortedByDescending { it.total } else r }
    }
    val maxTotal = (top.maxOfOrNull { it.total } ?: 1).coerceAtLeast(1)
    val active = idx?.count(Area.VIDEOS) ?: 0

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Manutenção", fontWeight = FontWeight.SemiBold) },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Voltar") } },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { pad ->
        Column(Modifier.fillMaxSize().padding(pad)) {
            if (ui.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (idx == null) {
                Text(
                    "Faça um scan da biblioteca primeiro.",
                    Modifier.padding(24.dp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                return@Column
            }
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = 4.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                item { SectionTitle("Nomes de pastas") }
                item {
                    ActionCard(
                        AppIcons.Edit, statusColors.parcialContainer, statusColors.onParcialContainer,
                        "Corrigir nomes incompatíveis",
                        if (problemDirs > 0) "$problemDirs pasta(s) com ( ) [ ] ! … no nome" else "Nenhuma pasta com problema",
                        enabled = ui.canAct && problemDirs > 0,
                        onClick = vm::requestFixNames,
                    )
                }
                item {
                    ActionCard(
                        AppIcons.Undo, MaterialTheme.colorScheme.secondaryContainer, MaterialTheme.colorScheme.onSecondaryContainer,
                        "Desfazer renomeações",
                        if (ui.renames.isNotEmpty()) "${ui.renames.size} registrada(s), compatível com o script de PC"
                        else "Nenhuma renomeação registrada",
                        enabled = ui.canAct && ui.renames.isNotEmpty(),
                        onClick = vm::requestUndoNames,
                    )
                }
                item { SectionTitle("Ações globais", Modifier.padding(top = 8.dp)) }
                item {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        GlobalCard(
                            "Ocultar tudo", "${fmtCount(active)} → 0 visíveis",
                            MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.onSurface,
                            enabled = ui.canAct, onClick = vm::requestHideAll, modifier = Modifier.weight(1f),
                        )
                        GlobalCard(
                            "Reset completo", "${fmtCount(active)} → ${fmtCount(idx.files.size)} visíveis",
                            MaterialTheme.colorScheme.errorContainer, MaterialTheme.colorScheme.onErrorContainer,
                            enabled = ui.canAct, onClick = vm::requestReset, modifier = Modifier.weight(1f),
                        )
                    }
                }
                item { SectionTitle("Estado das pastas no HD", Modifier.padding(top = 8.dp)) }
                item {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        AreaBox(
                            "Videos/", stats?.get(Area.VIDEOS), statusColors.visivelContainer, statusColors.onVisivelContainer, Modifier.weight(1f),
                        )
                        AreaBox(
                            ".Arquivo/", stats?.get(Area.ARQUIVO),
                            MaterialTheme.colorScheme.surfaceContainerHighest, MaterialTheme.colorScheme.onSurfaceVariant, Modifier.weight(1f),
                        )
                    }
                }
                item {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            query, { query = it },
                            placeholder = { Text("Filtrar por série…") },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.weight(1f),
                        )
                        FilledTonalButton(onClick = { bySize = !bySize }, modifier = Modifier.height(48.dp)) {
                            Text(if (bySize) "Maiores" else "A-Z")
                        }
                    }
                }
                items(rows, key = { "row-" + it.name }) { r ->
                    Column(Modifier.padding(horizontal = 4.dp, vertical = 2.dp)) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Text(
                                r.name, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall,
                                fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                (if (r.active > 0) fmtCount(r.active) + "/" else "") + fmtCount(r.total),
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = if (r.active > 0) statusColors.visivel else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        // Barra proporcional à maior série: parte visível em verde, oculta em cinza.
                        Row(
                            Modifier.padding(top = 4.dp).fillMaxWidth().height(6.dp).clip(RoundedCornerShape(50))
                                .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                        ) {
                            val a = r.active.toFloat() / maxTotal
                            val h = r.inactive.toFloat() / maxTotal
                            if (a > 0) Box(Modifier.weight(a).fillMaxHeight().background(statusColors.visivel))
                            if (h > 0) Box(Modifier.weight(h).fillMaxHeight().background(MaterialTheme.colorScheme.outline))
                            val rest = 1f - a - h
                            if (rest > 0.001f) Box(Modifier.weight(rest).fillMaxHeight())
                        }
                    }
                }
                if (ui.renames.isNotEmpty()) {
                    item { SectionTitle("Renomeações ativas", Modifier.padding(top = 8.dp)) }
                    items(ui.renames, key = { "ren-" + it.first }) { (now, orig) ->
                        Text(
                            "$now  ←  $orig",
                            Modifier.padding(horizontal = 4.dp),
                            style = MaterialTheme.typography.labelSmall,
                            fontFamily = FontFamily.Monospace,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ActionCard(
    icon: ImageVector, toneBg: Color, toneFg: Color, title: String, desc: String,
    enabled: Boolean, onClick: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth()
            .outlinedCard(MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.outlineVariant, 16.dp)
            .clickable(enabled = enabled, onClick = onClick)
            .alpha(if (enabled) 1f else 0.45f)
            .padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(toneBg), contentAlignment = Alignment.Center) {
            Icon(icon, null, tint = toneFg, modifier = Modifier.size(20.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall)
            Text(desc, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun GlobalCard(
    title: String, desc: String, bg: Color, fg: Color,
    enabled: Boolean, onClick: () -> Unit, modifier: Modifier,
) {
    Column(
        modifier.clip(RoundedCornerShape(16.dp)).background(bg)
            .clickable(enabled = enabled, onClick = onClick)
            .alpha(if (enabled) 1f else 0.45f)
            .padding(12.dp),
    ) {
        Text(title, style = MaterialTheme.typography.labelLarge, color = fg)
        Text(desc, style = MaterialTheme.typography.labelSmall, color = fg.copy(alpha = 0.85f))
    }
}

@Composable
private fun AreaBox(name: String, stat: Pair<Int, Long>?, bg: Color, fg: Color, modifier: Modifier) {
    Column(modifier.clip(RoundedCornerShape(12.dp)).background(bg).padding(10.dp)) {
        Text(name, style = MaterialTheme.typography.labelMedium, fontFamily = FontFamily.Monospace, color = fg)
        Text("${fmtCount(stat?.first ?: 0)} vídeos", style = MaterialTheme.typography.labelLarge, color = fg)
        Text(humanSize(stat?.second ?: 0), style = MaterialTheme.typography.labelSmall, color = fg.copy(alpha = 0.8f))
    }
}

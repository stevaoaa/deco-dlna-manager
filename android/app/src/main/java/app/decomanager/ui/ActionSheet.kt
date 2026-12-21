@file:OptIn(ExperimentalMaterial3Api::class)

package app.decomanager.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.decomanager.MainViewModel
import app.decomanager.RunUi
import app.decomanager.SheetUi
import app.decomanager.StepState
import app.decomanager.UiState
import app.decomanager.areaRelOf
import app.decomanager.baseName
import app.decomanager.fmtCount
import app.decomanager.parentRel
import app.decomanager.ui.theme.statusColors
import kotlinx.coroutines.launch

/**
 * Folha inferior das ações: confirmação (com prévia e impacto na cota) →
 * execução item a item → resultado com as falhas. Não fecha enquanto executa.
 */
@Composable
fun ActionSheet(ui: UiState, vm: MainViewModel) {
    val sheet = ui.sheet
    val run = ui.run
    if (sheet == null && run == null) return

    val running by rememberUpdatedState(run?.running == true)
    val state = rememberModalBottomSheetState(
        skipPartiallyExpanded = true,
        confirmValueChange = { it != SheetValue.Hidden || !running },
    )
    val scope = rememberCoroutineScope()
    val close: () -> Unit = { scope.launch { state.hide() }.invokeOnCompletion { vm.dismissSheet() } }

    ModalBottomSheet(
        onDismissRequest = vm::dismissSheet,
        sheetState = state,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 28.dp)) {
            if (run != null) RunContent(run, onStop = vm::requestStop, onClose = close)
            else when (sheet) {
                is SheetUi.Move -> MoveContent(sheet, ui.config.maxVideos, close, vm::confirm)
                is SheetUi.HideAll -> {
                    Title("Ocultar tudo?")
                    Body("Move todas as pastas de Videos/ para .Arquivo/. O DLNA fica vazio até você tornar algo visível.")
                    Spacer(Modifier.height(14.dp))
                    ImpactBlock(sheet.from, 0, ui.config.maxVideos)
                    Buttons(close, vm::confirm, "Ocultar tudo", danger = true)
                }
                is SheetUi.Fix -> {
                    Title("Renomear ${sheet.plan.size} pasta(s)?")
                    Body("Remove ( ) [ ] { } ! @ # $ % ^ & + = dos nomes. Dá para desfazer depois, inclusive pelo script de PC.")
                    ItemList(sheet.plan) { p ->
                        Text(p.oldName, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text("→ ${p.newName}", style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        // A mesma pasta pode existir nas duas áreas (parte visível, parte oculta).
                        areaRelOf(p.oldPath)?.let { (area, rel) ->
                            val where = (listOf(area.root) + parentRel(rel).split('/').filter { it.isNotEmpty() }).joinToString(" / ")
                            Text("em $where", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.outline, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    Buttons(close, vm::confirm, "Renomear")
                }
                is SheetUi.Undo -> {
                    Title("Desfazer ${sheet.entries.size} renomeação(ões)?")
                    Body("Volta as pastas para o nome original.")
                    ItemList(sheet.entries) { e ->
                        Text(
                            "${baseName(e.newPath)} → ${baseName(e.oldPath)}",
                            style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Buttons(close, vm::confirm, "Restaurar nomes")
                }
                is SheetUi.ClearMap -> {
                    Title("Limpar o mapa de renomeações?")
                    Body("Há ${sheet.count} registro(s), mas nenhuma dessas pastas existe mais com o nome novo.")
                    Buttons(close, vm::confirm, "Limpar mapa")
                }
                is SheetUi.Reset -> ResetContent(sheet, ui.config.maxVideos, close, vm::confirm)
                null -> {}
            }
        }
    }
}

@Composable
private fun MoveContent(s: SheetUi.Move, limit: Int, onCancel: () -> Unit, onConfirm: () -> Unit) {
    var ack by remember(s) { mutableStateOf(false) }
    val exceeds = s.to > limit
    Title(if (s.visible) "Tornar visível no DLNA?" else "Ocultar do DLNA?")
    Body("Move ${s.items.size} item(ns) para ${if (s.visible) "Videos/" else ".Arquivo/"} no HD do Deco.")
    Spacer(Modifier.height(14.dp))
    ImpactBlock(s.from, s.to, limit)
    ItemList(s.items) { it ->
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(it.name, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                "${fmtCount(if (s.visible) it.inactive else it.active)} vídeos",
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
    if (exceeds) Ack("Entendo que o DLNA vai passar do limite e pode travar.", ack) { ack = it }
    Buttons(onCancel, onConfirm, if (s.visible) "Tornar visível" else "Ocultar", enabled = !exceeds || ack)
}

@Composable
private fun ResetContent(s: SheetUi.Reset, limit: Int, onCancel: () -> Unit, onConfirm: () -> Unit) {
    var ack by remember(s) { mutableStateOf(false) }
    val exceeds = s.to > limit
    Title("Reset completo?")
    Body("1. Desfaz ${s.renames} renomeação(ões) de pastas\n2. Move tudo de .Arquivo/ para Videos/")
    Spacer(Modifier.height(14.dp))
    ImpactBlock(s.from, s.to, limit)
    if (exceeds) Ack("Entendo que o DLNA vai passar do limite e pode travar.", ack) { ack = it }
    Buttons(onCancel, onConfirm, "Executar reset", danger = true, enabled = !exceeds || ack)
}

@Composable
private fun ColumnScope.RunContent(run: RunUi, onStop: () -> Unit, onClose: () -> Unit) {
    val total = run.steps.size
    val title = when {
        run.running -> "${run.title}…"
        run.fatal != null -> "Interrompido por erro"
        run.failed > 0 -> "Concluído com falhas"
        run.stopped -> "Interrompido"
        else -> "Concluído"
    }
    Title(title)
    Body(
        if (run.running) "${run.done} de $total…"
        else "${run.ok} de $total ok" + (if (run.failed > 0) " · ${run.failed} falhou" else "") + (if (run.stopped) " · parado por você" else "")
    )
    val barColor = if (run.failed > 0 || run.fatal != null) statusColors.parcial else MaterialTheme.colorScheme.primary
    Spacer(Modifier.height(12.dp))
    if (total == 0 && run.running) LinearProgressIndicator(Modifier.fillMaxWidth())
    else Bar(if (total > 0) run.done.toFloat() / total else 1f, barColor, height = 6.dp)

    run.fatal?.let {
        Text(
            it,
            Modifier.padding(top = 12.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp))
                .background(MaterialTheme.colorScheme.errorContainer).padding(12.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onErrorContainer,
        )
    }

    val list = rememberLazyListState()
    val current = run.steps.indexOfFirst { it.state == StepState.RUNNING }
    LaunchedEffect(current) { if (current > 2) list.animateScrollToItem(current - 2) }
    LazyColumn(
        Modifier.padding(top = 12.dp).fillMaxWidth().heightIn(max = 300.dp),
        state = list,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        itemsIndexed(run.steps) { _, st ->
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainer).padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) {
                    when (st.state) {
                        StepState.OK -> Icon(Icons.Filled.Check, "ok", tint = statusColors.visivel, modifier = Modifier.size(18.dp))
                        StepState.FAILED -> Icon(Icons.Filled.Close, "falhou", tint = MaterialTheme.colorScheme.error, modifier = Modifier.size(18.dp))
                        StepState.RUNNING -> CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                        StepState.PENDING -> {}
                    }
                }
                Column(Modifier.weight(1f)) {
                    Text(st.label, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    st.error?.let {
                        Text(it, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.error, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }

    Spacer(Modifier.height(20.dp))
    if (run.running) {
        OutlinedButton(onClick = onStop, enabled = !run.stopRequested, modifier = Modifier.fillMaxWidth().height(48.dp)) {
            Text(if (run.stopRequested) "Parando após a atual…" else "Parar após a atual")
        }
    } else {
        Button(onClick = onClose, modifier = Modifier.fillMaxWidth().height(48.dp)) { Text("Fechar") }
    }
}

// ── Peças ────────────────────────────────────────────────────────

@Composable
private fun Title(text: String) = Text(text, style = MaterialTheme.typography.titleLarge)

@Composable
private fun Body(text: String) = Text(
    text, Modifier.padding(top = 4.dp),
    style = MaterialTheme.typography.bodyMedium,
    color = MaterialTheme.colorScheme.onSurfaceVariant,
)

@Composable
private fun <T> ItemList(items: List<T>, row: @Composable ColumnScope.(T) -> Unit) {
    LazyColumn(
        Modifier.padding(top = 12.dp).fillMaxWidth().heightIn(max = 240.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        items(items.size) { i ->
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainer).padding(horizontal = 12.dp, vertical = 8.dp),
            ) { row(items[i]) }
        }
    }
}

@Composable
private fun Ack(text: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.padding(top = 10.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable { onChange(!checked) },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(checked, onChange, colors = CheckboxDefaults.colors(checkedColor = MaterialTheme.colorScheme.error))
        Text(text, style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun Buttons(onCancel: () -> Unit, onConfirm: () -> Unit, label: String, danger: Boolean = false, enabled: Boolean = true) {
    Row(Modifier.padding(top = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        OutlinedButton(onClick = onCancel, modifier = Modifier.weight(1f).height(48.dp)) { Text("Cancelar") }
        Button(
            onClick = onConfirm,
            enabled = enabled,
            colors = if (danger) ButtonDefaults.buttonColors(
                containerColor = MaterialTheme.colorScheme.error, contentColor = MaterialTheme.colorScheme.onError,
            ) else ButtonDefaults.buttonColors(),
            modifier = Modifier.weight(1f).height(48.dp),
        ) { Text(label) }
    }
}

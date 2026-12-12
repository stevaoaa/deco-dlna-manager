@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)

package app.decomanager.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomAppBar
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.foundation.text.KeyboardOptions
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.decomanager.Area
import app.decomanager.ConfirmUi
import app.decomanager.LevelItem
import app.decomanager.MainViewModel
import app.decomanager.ServerConfig
import app.decomanager.TaskUi
import app.decomanager.UiState
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

private val Green = Color(0xFF43A047)
private val Yellow = Color(0xFFF9A825)
private val Red = Color(0xFFE53935)

@Composable
fun MainScreen(vm: MainViewModel) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val view = LocalView.current
    val snackbar = remember { SnackbarHostState() }
    var showMenu by remember { mutableStateOf(false) }
    var showSettings by rememberSaveable { mutableStateOf(false) }

    val items = remember(ui.index, ui.path) { ui.index?.level(ui.pathString).orEmpty() }
    val selecting = ui.selected.isNotEmpty()

    LaunchedEffect(ui.busy) { view.keepScreenOn = ui.busy }
    LaunchedEffect(Unit) { if (!ui.config.isComplete) showSettings = true }
    LaunchedEffect(ui.message) {
        ui.message?.let { snackbar.showSnackbar(it); vm.consumeMessage() }
    }
    BackHandler(enabled = selecting || ui.path.isNotEmpty()) {
        if (selecting) vm.clearSelection() else vm.navigateUp()
    }

    Scaffold(
        topBar = {
            if (selecting) {
                TopAppBar(
                    title = { Text("${ui.selected.size} selecionado(s)") },
                    navigationIcon = {
                        IconButton(onClick = vm::clearSelection) { Icon(Icons.Filled.Close, "Cancelar seleção") }
                    },
                    actions = {
                        TextButton(onClick = { vm.selectAll(items.map { it.name }) }) { Text("Todos") }
                    },
                )
            } else {
                TopAppBar(
                    title = {
                        Text(
                            if (ui.path.isEmpty()) "Deco DLNA" else ui.path.last(),
                            maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    },
                    navigationIcon = {
                        if (ui.path.isNotEmpty()) {
                            IconButton(onClick = vm::navigateUp) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Voltar") }
                        }
                    },
                    actions = {
                        IconButton(onClick = vm::rescan, enabled = !ui.busy) { Icon(Icons.Filled.Refresh, "Reescanear") }
                        Box {
                            IconButton(onClick = { showMenu = true }) { Icon(Icons.Filled.MoreVert, "Mais") }
                            ToolsMenu(
                                expanded = showMenu,
                                busy = ui.busy || ui.index == null,
                                atRoot = ui.path.isEmpty(),
                                onDismiss = { showMenu = false },
                                vm = vm,
                                onSettings = { showSettings = true },
                                onOpenDeco = { openDecoApp(ctx) },
                            )
                        }
                    },
                )
            }
        },
        bottomBar = {
            if (selecting) {
                BottomAppBar {
                    val sel = items.filter { it.name in ui.selected }
                    Spacer(Modifier.width(8.dp))
                    OutlinedButton(
                        onClick = { vm.requestToggle(sel, activate = false) },
                        enabled = !ui.busy, modifier = Modifier.weight(1f),
                    ) { Text("Desativar") }
                    Spacer(Modifier.width(12.dp))
                    Button(
                        onClick = { vm.requestToggle(sel, activate = true) },
                        enabled = !ui.busy, modifier = Modifier.weight(1f),
                    ) { Text("Ativar") }
                    Spacer(Modifier.width(8.dp))
                }
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { pad ->
        PullToRefreshBox(
            isRefreshing = ui.scanning,
            onRefresh = vm::rescan,
            modifier = Modifier.fillMaxSize().padding(pad),
        ) {
            LazyColumn(Modifier.fillMaxSize()) {
                if (ui.scanning) item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
                item { HeaderCard(ui) }
                if (ui.pendingRestart) item {
                    RestartBanner(onOpen = { openDecoApp(ctx) }, onDismiss = vm::dismissRestart)
                }
                ui.error?.let { err ->
                    item { ErrorCard(err, onRetry = vm::rescan, onSettings = { showSettings = true }) }
                }
                if (ui.path.isNotEmpty()) item {
                    Breadcrumb(ui.path, items, onNavigate = vm::navigateTo)
                }
                items(items, key = { it.name }) { item ->
                    ItemRow(
                        item = item,
                        selecting = selecting,
                        selected = item.name in ui.selected,
                        enabled = !ui.busy,
                        onClick = {
                            when {
                                selecting -> vm.toggleSelect(item.name)
                                !item.isLoose -> vm.navigateInto(item.name)
                            }
                        },
                        onLongClick = { vm.toggleSelect(item.name) },
                        onToggle = { vm.requestToggle(listOf(item), it) },
                    )
                    HorizontalDivider()
                }
                if (items.isEmpty() && ui.index != null && !ui.scanning) item {
                    Text(
                        "Nenhum vídeo aqui.",
                        Modifier.padding(24.dp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                if (items.isNotEmpty() && !selecting && ui.path.isEmpty()) item {
                    Text(
                        "Toque numa pasta para abrir · segure para selecionar várias",
                        Modifier.padding(16.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }

    ui.confirm?.let { c -> ConfirmDialog(c, onDismiss = vm::dismissConfirm) { vm.dismissConfirm(); c.onConfirm?.invoke() } }
    ui.task?.let { t -> TaskDialog(t, onCancel = vm::cancelTask, onClose = vm::dismissTask) }
    if (showSettings) {
        SettingsDialog(ui.config, onDismiss = { showSettings = false }) {
            showSettings = false
            vm.saveConfig(it)
        }
    }
}

@Composable
private fun ToolsMenu(
    expanded: Boolean,
    busy: Boolean,
    atRoot: Boolean,
    onDismiss: () -> Unit,
    vm: MainViewModel,
    onSettings: () -> Unit,
    onOpenDeco: () -> Unit,
) {
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
        fun entry(label: String, needsIdle: Boolean = true, action: () -> Unit): @Composable () -> Unit = {
            DropdownMenuItem(
                text = { Text(label) },
                enabled = !needsIdle || !busy,
                onClick = { onDismiss(); action() },
            )
        }
        entry(if (atRoot) "Desativar todas" else "Desativar tudo deste nível") { vm.requestDeactivateAll() }()
        HorizontalDivider()
        entry("🔒 Quarentenar HEVC") { vm.quarantineHevc() }()
        entry("🔓 Restaurar HEVC") { vm.restoreHevc() }()
        HorizontalDivider()
        entry("📝 Corrigir nomes de pastas") { vm.fixNames() }()
        entry("↩ Desfazer renomeações") { vm.unfixNames() }()
        HorizontalDivider()
        entry("ℹ Estado das pastas") { vm.showInfo() }()
        entry("⟲ Reset completo") { vm.requestReset() }()
        HorizontalDivider()
        entry("Abrir app do Deco", needsIdle = false) { onOpenDeco() }()
        entry("Configurações", needsIdle = false) { onSettings() }()
    }
}

@Composable
private fun HeaderCard(ui: UiState) {
    val idx = ui.index
    Card(Modifier.fillMaxWidth().padding(12.dp)) {
        Column(Modifier.padding(16.dp)) {
            if (idx == null) {
                Text(if (ui.scanning) ui.scanMessage ?: "Escaneando…" else "Sem dados ainda.")
                return@Column
            }
            val active = idx.count(Area.VIDEOS)
            val all = active + idx.count(Area.ARQUIVO)
            val max = ui.config.maxVideos
            val pct = if (max > 0) (active.toFloat() / max).coerceIn(0f, 1f) else 0f
            val color = when {
                active >= max -> Red
                pct >= 0.8f -> Yellow
                else -> Green
            }
            Row(verticalAlignment = Alignment.Bottom) {
                Text("$active", style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold, color = color)
                Text(" / $max ativos", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(bottom = 4.dp))
            }
            Spacer(Modifier.size(8.dp))
            LinearProgressIndicator(
                progress = { pct },
                color = color,
                modifier = Modifier.fillMaxWidth().heightIn(min = 8.dp),
            )
            Spacer(Modifier.size(8.dp))
            Text("Total no HD: $all", style = MaterialTheme.typography.bodyMedium)
            val hevc = idx.count(Area.HEVC)
            val chips = buildList {
                if (hevc > 0) add("🔒 $hevc HEVC em quarentena")
                if (ui.renameCount > 0) add("📝 ${ui.renameCount} renomeação(ões)")
            }
            if (chips.isNotEmpty()) {
                Text(chips.joinToString("  ·  "), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.primary)
            }
            val status = if (ui.scanning) ui.scanMessage ?: "Escaneando…"
            else "Escaneado em " + SimpleDateFormat("dd/MM HH:mm", Locale.getDefault()).format(Date(idx.scannedAt))
            Text(status, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun RestartBanner(onOpen: () -> Unit, onDismiss: () -> Unit) {
    Card(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.tertiaryContainer),
    ) {
        Column(Modifier.padding(16.dp)) {
            Text("Pra o Deco reindexar", fontWeight = FontWeight.Bold)
            Text("Desative e reative o Media Sharing no app do Deco.", style = MaterialTheme.typography.bodyMedium)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = onDismiss) { Text("Já fiz") }
                FilledTonalButton(onClick = onOpen) { Text("Abrir app do Deco") }
            }
        }
    }
}

@Composable
private fun ErrorCard(msg: String, onRetry: () -> Unit, onSettings: () -> Unit) {
    Card(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
    ) {
        Column(Modifier.padding(16.dp)) {
            Text(msg, color = MaterialTheme.colorScheme.onErrorContainer)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = onSettings) { Text("Configurações") }
                TextButton(onClick = onRetry) { Text("Tentar de novo") }
            }
        }
    }
}

@Composable
private fun Breadcrumb(path: List<String>, items: List<LevelItem>, onNavigate: (Int) -> Unit) {
    Column(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) {
        Row(Modifier.horizontalScroll(rememberScrollState())) {
            Text(
                "Início", color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.combinedClickable(onClick = { onNavigate(0) }),
            )
            path.forEachIndexed { i, seg ->
                Text("  /  ", color = MaterialTheme.colorScheme.onSurfaceVariant)
                val last = i == path.lastIndex
                Text(
                    seg,
                    color = if (last) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.primary,
                    modifier = if (last) Modifier else Modifier.combinedClickable(onClick = { onNavigate(i + 1) }),
                )
            }
        }
        val a = items.sumOf { it.active }
        val t = items.sumOf { it.total }
        Text("Ativos neste nível: $a/$t", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun StatusDot(item: LevelItem) {
    val outline = MaterialTheme.colorScheme.outline
    Canvas(Modifier.size(18.dp)) {
        val r = size.minDimension / 2
        when {
            item.fullyActive -> drawCircle(Green, r)
            item.partial -> {
                drawCircle(Yellow, r - 1.5f, style = Stroke(3f))
                drawArc(Yellow, 90f, 180f, useCenter = true, topLeft = Offset.Zero, size = Size(size.width, size.height))
            }
            else -> drawCircle(outline, r - 1.5f, style = Stroke(3f))
        }
    }
}

@Composable
private fun ItemRow(
    item: LevelItem,
    selecting: Boolean,
    selected: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    onToggle: (Boolean) -> Unit,
) {
    val dim = !item.fullyActive && !item.partial
    ListItem(
        modifier = Modifier
            .combinedClickable(onClick = onClick, onLongClick = onLongClick)
            .then(if (selected) Modifier.background(MaterialTheme.colorScheme.secondaryContainer) else Modifier),
        leadingContent = {
            if (selecting) Checkbox(checked = selected, onCheckedChange = { onClick() })
            else StatusDot(item)
        },
        headlineContent = {
            Text(
                item.name,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
                color = when {
                    item.partial -> Yellow
                    dim -> MaterialTheme.colorScheme.onSurfaceVariant
                    else -> MaterialTheme.colorScheme.onSurface
                },
                fontStyle = if (item.isLoose) androidx.compose.ui.text.font.FontStyle.Italic else null,
            )
        },
        supportingContent = {
            Text(
                if (item.partial) "${item.active}/${item.total} ativos" else "${item.total} vídeo(s)",
                style = MaterialTheme.typography.bodySmall,
            )
        },
        trailingContent = {
            if (!selecting) {
                Switch(
                    checked = item.fullyActive,
                    enabled = enabled,
                    onCheckedChange = onToggle,
                )
            }
        },
    )
}

@Composable
private fun ConfirmDialog(c: ConfirmUi, onDismiss: () -> Unit, onConfirm: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(c.title) },
        text = {
            Column {
                c.message?.let { Text(it) }
                c.warning?.let { Text(it, color = Red, fontWeight = FontWeight.Bold, modifier = Modifier.padding(top = 8.dp)) }
                if (c.lines.isNotEmpty()) {
                    LazyColumn(
                        Modifier.padding(top = 12.dp).heightIn(max = 320.dp)
                            .background(MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(8.dp))
                            .padding(8.dp)
                    ) {
                        items(c.lines) { Text(it, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(vertical = 2.dp)) }
                    }
                }
            }
        },
        confirmButton = { Button(onClick = onConfirm, enabled = c.onConfirm != null) { Text(c.confirmLabel) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancelar") } },
    )
}

@Composable
private fun TaskDialog(t: TaskUi, onCancel: () -> Unit, onClose: () -> Unit) {
    Dialog(
        onDismissRequest = { if (!t.running) onClose() },
        properties = DialogProperties(dismissOnBackPress = !t.running, dismissOnClickOutside = false, usePlatformDefaultWidth = false),
    ) {
        Card(Modifier.fillMaxWidth().padding(16.dp)) {
            Column(Modifier.padding(16.dp)) {
                Text(t.title, style = MaterialTheme.typography.titleLarge)
                Spacer(Modifier.size(12.dp))
                if (t.running) {
                    val p = t.progress
                    if (p != null) LinearProgressIndicator(progress = { p }, modifier = Modifier.fillMaxWidth())
                    else LinearProgressIndicator(Modifier.fillMaxWidth())
                    t.status?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
                    }
                    Spacer(Modifier.size(8.dp))
                }
                val listState = rememberLazyListState()
                LaunchedEffect(t.lines.size) { if (t.lines.isNotEmpty()) listState.animateScrollToItem(t.lines.lastIndex) }
                LazyColumn(
                    state = listState,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 80.dp, max = 420.dp)
                        .background(MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(8.dp))
                        .padding(8.dp),
                ) {
                    items(t.lines) {
                        Text(it, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
                    }
                }
                Row(Modifier.fillMaxWidth().padding(top = 12.dp), horizontalArrangement = Arrangement.End) {
                    if (t.running) TextButton(onClick = onCancel) { Text("Cancelar") }
                    else Button(onClick = onClose) { Text("Fechar") }
                }
            }
        }
    }
}

@Composable
private fun SettingsDialog(cfg: ServerConfig, onDismiss: () -> Unit, onSave: (ServerConfig) -> Unit) {
    var host by remember { mutableStateOf(cfg.host) }
    var share by remember { mutableStateOf(cfg.share) }
    var user by remember { mutableStateOf(cfg.user) }
    var pass by remember { mutableStateOf(cfg.password) }
    var max by remember { mutableStateOf(cfg.maxVideos.toString()) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Configurações") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(host, { host = it }, label = { Text("IP do Deco") }, singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
                OutlinedTextField(share, { share = it }, label = { Text("Compartilhamento") }, singleLine = true)
                OutlinedTextField(user, { user = it }, label = { Text("Usuário (vazio = convidado)") }, singleLine = true)
                OutlinedTextField(pass, { pass = it }, label = { Text("Senha") }, singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password))
                OutlinedTextField(max, { max = it.filter(Char::isDigit) }, label = { Text("Limite de vídeos do DLNA") }, singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number))
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    onSave(ServerConfig(host.trim(), share.trim(), user.trim(), pass, max.toIntOrNull() ?: cfg.maxVideos))
                },
                enabled = host.isNotBlank() && share.isNotBlank(),
            ) { Text("Salvar") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancelar") } },
    )
}

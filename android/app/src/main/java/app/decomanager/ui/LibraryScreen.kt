@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)

package app.decomanager.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.decomanager.Area
import app.decomanager.LevelItem
import app.decomanager.MainViewModel
import app.decomanager.UiState
import app.decomanager.fmtCount
import app.decomanager.ui.theme.AppIcons
import app.decomanager.ui.theme.statusColors

private enum class Filter(val label: String) { ALL("Todos"), VISIBLE("Visíveis"), PARTIAL("Parciais"), HIDDEN("Ocultos") }

private fun LevelItem.matches(f: Filter) = when (f) {
    Filter.ALL -> true
    Filter.VISIBLE -> fullyActive
    Filter.PARTIAL -> partial
    Filter.HIDDEN -> active == 0
}

@Composable
fun LibraryScreen(
    ui: UiState,
    vm: MainViewModel,
    snackbar: SnackbarHostState,
    onMaintenance: () -> Unit,
    onSettings: () -> Unit,
) {
    var searching by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableStateOf(Filter.ALL) }
    var showLoose by rememberSaveable { mutableStateOf(false) }

    // Busca e filtro valem só para o nível atual (e sobrevivem à rotação da tela).
    var filterPath by rememberSaveable { mutableStateOf(ui.pathString) }
    LaunchedEffect(ui.pathString) {
        if (filterPath != ui.pathString) {
            filterPath = ui.pathString
            searching = false; query = ""; filter = Filter.ALL; showLoose = false
        }
    }

    val level = remember(ui.index, ui.path) { ui.index?.level(ui.pathString).orEmpty() }
    val items = remember(level, query, filter) {
        level.filter { it.matches(filter) && (query.isBlank() || it.name.contains(query.trim(), ignoreCase = true)) }
    }
    val selecting = ui.selected.isNotEmpty()

    BackHandler(enabled = selecting || searching || ui.path.isNotEmpty()) {
        when {
            selecting -> vm.clearSelection()
            searching -> { searching = false; query = "" }
            else -> vm.navigateUp()
        }
    }

    Scaffold(
        topBar = {
            when {
                selecting -> SelectionTopBar(
                    count = ui.selected.size,
                    allSelected = items.isNotEmpty() && items.all { it.name in ui.selected },
                    onClose = vm::clearSelection,
                    onToggleAll = {
                        if (items.all { it.name in ui.selected }) vm.clearSelection() else vm.selectAll(items.map { it.name })
                    },
                )
                searching -> SearchTopBar(query, { query = it }, onClose = { searching = false; query = "" })
                else -> LibraryTopBar(
                    ui,
                    onBack = vm::navigateUp,
                    onSearch = { searching = true },
                    onRescan = vm::rescan,
                    onMaintenance = onMaintenance,
                    onSettings = onSettings,
                )
            }
        },
        bottomBar = {
            if (selecting) {
                val chosen = level.filter { it.name in ui.selected }
                SelectionBottomBar(
                    count = chosen.size,
                    videos = chosen.sumOf { it.total },
                    enabled = ui.canAct,
                    onHide = { vm.requestMove(chosen, visible = false) },
                    onShow = { vm.requestMove(chosen, visible = true) },
                )
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { pad ->
        if (showLoose) {
            val loose = remember(ui.index, ui.path) { ui.index?.looseFiles(ui.pathString).orEmpty() }
            if (loose.isEmpty()) showLoose = false
            else LooseFilesSheet(
                folder = ui.path.lastOrNull() ?: "Início",
                files = loose,
                onDismiss = { showLoose = false },
            )
        }
        Column(Modifier.fillMaxSize().padding(pad)) {
            if (ui.scanning) ScanBanner(ui, onStop = vm::stopScan)
            if (ui.preparing) LinearProgressIndicator(Modifier.fillMaxWidth())
            ui.error?.let { ErrorBanner(ui, onSettings = onSettings, onRetry = vm::rescan) }
            if (ui.pendingRestart && ui.error == null && ui.config.isComplete && !selecting) {
                TvRefreshBanner(onDismiss = vm::dismissRestart)
            }

            if (!ui.config.isComplete) {
                EmptyConfig(onSettings)
                return@Column
            }
            val idx = ui.index
            if (idx == null) {
                if (ui.scanning) {
                    Text(
                        "Lendo a biblioteca pela primeira vez…",
                        Modifier.fillMaxWidth().padding(32.dp),
                        textAlign = TextAlign.Center,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                return@Column
            }

            PullToRefreshBox(isRefreshing = false, onRefresh = vm::rescan, modifier = Modifier.fillMaxSize()) {
                LazyColumn(
                    Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = 4.dp, bottom = 24.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    item(key = "quota") {
                        if (ui.path.isEmpty()) QuotaCard(ui)
                        else CompactQuota(ui, level, onCrumb = vm::navigateTo)
                    }
                    item(key = "filters") { FilterRow(filter) { filter = it } }
                    items(items, key = { it.name }) { item ->
                        ItemCard(
                            item = item,
                            selecting = selecting,
                            selected = item.name in ui.selected,
                            canAct = ui.canAct,
                            onOpen = {
                                when {
                                    selecting -> vm.toggleSelect(item.name)
                                    item.isLoose -> showLoose = true
                                    else -> vm.navigateInto(item.name)
                                }
                            },
                            onSelect = { vm.toggleSelect(item.name) },
                            onToggle = { vm.requestMove(listOf(item), visible = !item.fullyActive) },
                        )
                    }
                    if (items.isEmpty()) item(key = "empty") {
                        Column(
                            Modifier.fillMaxWidth().padding(top = 8.dp)
                                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(16.dp))
                                .padding(vertical = 40.dp, horizontal = 16.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Text("Nada por aqui", style = MaterialTheme.typography.titleSmall)
                            if (level.isNotEmpty()) {
                                Text(
                                    "Limpe o filtro ou a busca.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    } else if (!selecting) item(key = "hint") {
                        Text(
                            "Toque para abrir · ícone à esquerda seleciona · chave mostra/oculta",
                            Modifier.fillMaxWidth().padding(top = 8.dp),
                            textAlign = TextAlign.Center,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
    }
}

// ── Barras superiores ────────────────────────────────────────────

@Composable
private fun LibraryTopBar(
    ui: UiState,
    onBack: () -> Unit,
    onSearch: () -> Unit,
    onRescan: () -> Unit,
    onMaintenance: () -> Unit,
    onSettings: () -> Unit,
) {
    val inFolder = ui.path.isNotEmpty()
    TopAppBar(
        title = {
            Text(
                if (inFolder) ui.path.last() else "Deco DLNA",
                maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold,
            )
        },
        navigationIcon = {
            if (inFolder) {
                IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Voltar") }
            } else {
                Box(
                    Modifier.padding(start = 12.dp, end = 4.dp).size(32.dp).clip(RoundedCornerShape(10.dp))
                        .background(MaterialTheme.colorScheme.primaryContainer),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(AppIcons.Server, null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onPrimaryContainer)
                }
            }
        },
        actions = {
            if (ui.config.isComplete) {
                IconButton(onClick = onSearch, enabled = ui.index != null) { Icon(Icons.Filled.Search, "Buscar") }
                IconButton(onClick = onRescan, enabled = !ui.busy) { Icon(Icons.Filled.Refresh, "Reescanear") }
            }
            // Dentro das pastas a barra fica enxuta para o título caber.
            if (!inFolder) {
                IconButton(onClick = onMaintenance) { Icon(Icons.Filled.Build, "Manutenção") }
                IconButton(onClick = onSettings) { Icon(Icons.Filled.Settings, "Configurações") }
            }
        },
    )
}

@Composable
private fun SelectionTopBar(count: Int, allSelected: Boolean, onClose: () -> Unit, onToggleAll: () -> Unit) {
    TopAppBar(
        title = { Text("$count selecionado(s)", fontWeight = FontWeight.SemiBold) },
        navigationIcon = { IconButton(onClick = onClose) { Icon(Icons.Filled.Close, "Sair da seleção") } },
        actions = { TextButton(onClick = onToggleAll) { Text(if (allSelected) "Limpar" else "Selecionar tudo") } },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
    )
}

@Composable
private fun SearchTopBar(query: String, onQuery: (String) -> Unit, onClose: () -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    TopAppBar(
        title = {
            TextField(
                value = query,
                onValueChange = onQuery,
                placeholder = { Text("Buscar neste nível…") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                shape = RoundedCornerShape(50),
                colors = TextFieldDefaults.colors(
                    focusedIndicatorColor = Color.Transparent,
                    unfocusedIndicatorColor = Color.Transparent,
                    focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                    unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                ),
                modifier = Modifier.fillMaxWidth().padding(end = 12.dp).focusRequester(focus),
            )
        },
        navigationIcon = { IconButton(onClick = onClose) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Fechar busca") } },
    )
}

@Composable
private fun SelectionBottomBar(count: Int, videos: Int, enabled: Boolean, onHide: () -> Unit, onShow: () -> Unit) {
    Surface(color = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Column(
            Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                "$count item(ns) · ${fmtCount(videos)} vídeo(s)",
                Modifier.fillMaxWidth(),
                textAlign = TextAlign.Center,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedButton(onClick = onHide, enabled = enabled, modifier = Modifier.weight(1f).height(48.dp)) { Text("Ocultar") }
                Button(onClick = onShow, enabled = enabled, modifier = Modifier.weight(1f).height(48.dp)) { Text("Tornar visível") }
            }
        }
    }
}

// ── Avisos ───────────────────────────────────────────────────────

@Composable
private fun ScanBanner(ui: UiState, onStop: () -> Unit) {
    Column {
        LinearProgressIndicator(Modifier.fillMaxWidth().height(3.dp))
        Row(
            Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.primaryContainer).padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    ui.scanMessage ?: "Escaneando…",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                ui.index?.let {
                    Text(
                        "Mostrando dados de ${fmtDate(it.scannedAt)} até terminar",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onPrimaryContainer.copy(alpha = 0.8f),
                    )
                }
            }
            TextButton(onClick = onStop) { Text("Parar", color = MaterialTheme.colorScheme.onPrimaryContainer) }
        }
    }
}

@Composable
private fun ErrorBanner(ui: UiState, onSettings: () -> Unit, onRetry: () -> Unit) {
    val err = ui.error ?: return
    val on = MaterialTheme.colorScheme.onErrorContainer
    Column(
        Modifier.padding(horizontal = 14.dp, vertical = 6.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp))
            .background(MaterialTheme.colorScheme.errorContainer).padding(start = 14.dp, end = 8.dp, top = 12.dp, bottom = 4.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Icon(if (err.connection) AppIcons.WifiOff else Icons.Filled.Info, null, tint = on, modifier = Modifier.size(20.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    if (err.connection) "Não consegui conectar ao Deco" else "Algo deu errado",
                    style = MaterialTheme.typography.titleSmall, color = on,
                )
                val cached = ui.index?.let { " Os dados abaixo são de ${fmtDate(it.scannedAt)}." } ?: ""
                Text(
                    err.message + cached + " As ações ficam bloqueadas até reconectar.",
                    style = MaterialTheme.typography.bodySmall, color = on,
                )
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton(onClick = onSettings) { Text("Configurações", color = on) }
            TextButton(onClick = onRetry, enabled = !ui.busy) { Text("Tentar de novo", color = on, fontWeight = FontWeight.Bold) }
        }
    }
}

@Composable
/** Lembrete depois de mover/renomear: o app de mídia da TV só relê a lista quando é reaberto. */
private fun TvRefreshBanner(onDismiss: () -> Unit) {
    val st = statusColors
    Row(
        Modifier.padding(horizontal = 14.dp, vertical = 6.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp))
            .background(st.parcialContainer).padding(start = 14.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(Icons.Filled.Info, null, tint = st.onParcialContainer, modifier = Modifier.size(20.dp))
        Text(
            "Para ver as mudanças na TV, saia e entre de novo no app de mídia.",
            Modifier.weight(1f),
            style = MaterialTheme.typography.bodySmall,
            fontWeight = FontWeight.Medium,
            color = st.onParcialContainer,
        )
        IconButton(onClick = onDismiss, modifier = Modifier.size(36.dp)) {
            Icon(Icons.Filled.Close, "Entendi", tint = st.onParcialContainer, modifier = Modifier.size(18.dp))
        }
    }
}

@Composable
private fun EmptyConfig(onSettings: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            Modifier.size(56.dp).clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.primaryContainer),
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Filled.Settings, null, tint = MaterialTheme.colorScheme.onPrimaryContainer, modifier = Modifier.size(28.dp)) }
        Spacer(Modifier.height(16.dp))
        Text("Conecte ao seu Deco", style = MaterialTheme.typography.titleLarge)
        Spacer(Modifier.height(8.dp))
        Text(
            "Informe o IP do Deco e o nome do compartilhamento do HD USB para começar.",
            textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(20.dp))
        Button(onClick = onSettings, modifier = Modifier.height(48.dp)) { Text("Configurar conexão") }
    }
}

// ── Cota ─────────────────────────────────────────────────────────

@Composable
private fun QuotaCard(ui: UiState) {
    val idx = ui.index ?: return
    val active = idx.count(Area.VIDEOS)
    val limit = ui.config.maxVideos
    val st = limitState(active, limit)
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Column(
        Modifier.fillMaxWidth().padding(bottom = 6.dp)
            .outlinedCard(MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.outlineVariant)
            .padding(16.dp),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text("Visíveis no DLNA", style = MaterialTheme.typography.labelMedium, color = muted)
            Text(st.label, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.SemiBold, color = st.color)
        }
        Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.SpaceBetween) {
            Row(verticalAlignment = Alignment.Bottom) {
                Text(fmtCount(active), style = MaterialTheme.typography.displaySmall, fontWeight = FontWeight.Bold, color = st.color)
                Text(" / ${fmtCount(limit)}", style = MaterialTheme.typography.titleSmall, color = muted, modifier = Modifier.padding(bottom = 6.dp))
            }
            Text(
                "${if (limit > 0) active * 100 / limit else 0}%",
                style = MaterialTheme.typography.labelMedium, color = muted, modifier = Modifier.padding(bottom = 6.dp),
            )
        }
        Bar(if (limit > 0) active.toFloat() / limit else 0f, st.color, Modifier.padding(vertical = 10.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text("Total no HD: ${fmtCount(idx.files.size)}", style = MaterialTheme.typography.labelSmall, color = muted)
            Text("Último scan: ${fmtDate(idx.scannedAt)}", style = MaterialTheme.typography.labelSmall, color = muted)
        }
    }
}

@Composable
private fun CompactQuota(ui: UiState, level: List<LevelItem>, onCrumb: (Int) -> Unit) {
    val idx = ui.index ?: return
    val active = idx.count(Area.VIDEOS)
    val limit = ui.config.maxVideos
    val st = limitState(active, limit)
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Column {
        Row(
            Modifier.fillMaxWidth()
                .outlinedCard(MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.outlineVariant, 16.dp)
                .padding(horizontal = 14.dp, vertical = 12.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column {
                Text("Visíveis no DLNA", style = MaterialTheme.typography.labelSmall, color = muted)
                Row(verticalAlignment = Alignment.Bottom) {
                    Text(fmtCount(active), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = st.color)
                    Text(" / ${fmtCount(limit)}", style = MaterialTheme.typography.labelMedium, color = muted, modifier = Modifier.padding(bottom = 2.dp))
                }
            }
            Column(horizontalAlignment = Alignment.End) {
                Text("Nesta pasta", style = MaterialTheme.typography.labelSmall, color = muted)
                Text(
                    "${fmtCount(level.sumOf { it.active })} / ${fmtCount(level.sumOf { it.total })}",
                    style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold,
                )
            }
        }
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "Início", color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge,
                modifier = Modifier.clip(RoundedCornerShape(6.dp)).clickable { onCrumb(0) }.padding(4.dp),
            )
            ui.path.forEachIndexed { i, seg ->
                Text("/", color = MaterialTheme.colorScheme.outline, style = MaterialTheme.typography.labelLarge)
                val last = i == ui.path.lastIndex
                Text(
                    seg,
                    color = if (last) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.primary,
                    style = MaterialTheme.typography.labelLarge,
                    modifier = (if (last) Modifier else Modifier.clip(RoundedCornerShape(6.dp)).clickable { onCrumb(i + 1) }).padding(4.dp),
                )
            }
        }
    }
}

@Composable
private fun FilterRow(current: Filter, onSelect: (Filter) -> Unit) {
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(bottom = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Filter.entries.forEach { f ->
            FilterChip(
                selected = current == f,
                onClick = { onSelect(f) },
                label = { Text(f.label) },
                leadingIcon = if (current == f) {
                    { Icon(Icons.Filled.Check, null, Modifier.size(FilterChipDefaults.IconSize)) }
                } else null,
            )
        }
    }
}

// ── Item da lista ────────────────────────────────────────────────

@Composable
private fun ItemCard(
    item: LevelItem,
    selecting: Boolean,
    selected: Boolean,
    canAct: Boolean,
    onOpen: () -> Unit,
    onSelect: () -> Unit,
    onToggle: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val st = statusColors
    val (toneBg, toneFg) = when {
        item.fullyActive -> st.visivelContainer to st.onVisivelContainer
        item.partial -> st.parcialContainer to st.onParcialContainer
        else -> cs.surfaceContainerHighest to cs.onSurfaceVariant
    }
    val subtitle = when {
        item.fullyActive -> "${fmtCount(item.total)} vídeo(s) · Visível"
        item.partial -> "${fmtCount(item.active)}/${fmtCount(item.total)} visíveis · Parcial"
        else -> "${fmtCount(item.total)} vídeo(s) · Oculto"
    }
    val shape = RoundedCornerShape(16.dp)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 68.dp).clip(shape)
            .background(if (selected) cs.primaryContainer else cs.surfaceContainerLow)
            .then(if (selected) Modifier.border(1.dp, cs.primary, shape) else Modifier)
            .combinedClickable(onClick = onOpen, onLongClick = onSelect)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Ícone de status; tocar nele seleciona.
        Box(
            Modifier.size(44.dp).clip(RoundedCornerShape(16.dp))
                .background(
                    when {
                        selected -> cs.primary
                        selecting -> cs.surfaceContainerHighest
                        else -> toneBg
                    }
                )
                .clickable(role = Role.Checkbox, onClick = onSelect)
                .semantics { contentDescription = "Selecionar ${item.name}" },
            contentAlignment = Alignment.Center,
        ) {
            when {
                selected -> Icon(Icons.Filled.Check, null, tint = cs.onPrimary)
                selecting -> Box(Modifier.size(16.dp).border(2.dp, cs.onSurfaceVariant, RoundedCornerShape(4.dp)))
                else -> Icon(
                    when {
                        item.isLoose -> AppIcons.File
                        item.fullyActive -> Icons.Filled.Check
                        item.partial -> AppIcons.Partial
                        else -> AppIcons.Folder
                    },
                    null, tint = toneFg, modifier = Modifier.size(20.dp),
                )
            }
        }
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    item.name,
                    Modifier.weight(1f, fill = false),
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = FontWeight.Medium,
                    fontStyle = if (item.isLoose) FontStyle.Italic else null,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, Modifier.size(18.dp), tint = cs.onSurfaceVariant)
            }
            Text(
                subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = if (item.partial) st.parcial else cs.onSurfaceVariant,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (!selecting) {
            Switch(
                checked = item.fullyActive,
                onCheckedChange = { onToggle() },
                enabled = canAct,
                thumbContent = if (item.fullyActive) {
                    { Icon(Icons.Filled.Check, null, Modifier.size(SwitchDefaults.IconSize)) }
                } else null,
                modifier = Modifier.semantics {
                    contentDescription = (if (item.fullyActive) "Ocultar " else "Tornar visível ") + item.name
                },
            )
        } else Spacer(Modifier.width(4.dp))
    }
}

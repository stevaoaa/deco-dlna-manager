package app.decomanager

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import kotlin.coroutines.coroutineContext

data class ConfirmUi(
    val title: String,
    val message: String? = null,
    val warning: String? = null,
    val lines: List<String> = emptyList(),
    val confirmLabel: String = "Confirmar",
    val extraLabel: String? = null,
    val onExtra: (() -> Unit)? = null,
    val onConfirm: (() -> Unit)?,
)

data class TaskUi(
    val title: String,
    val lines: List<String> = emptyList(),
    val progress: Float? = null,
    val status: String? = null,
    val running: Boolean = true,
)

data class UiState(
    val config: ServerConfig,
    val index: MediaIndex? = null,
    val path: List<String> = emptyList(),
    val scanning: Boolean = false,
    val scanMessage: String? = null,
    val error: String? = null,
    val selected: Set<String> = emptySet(),
    val pendingRestart: Boolean = false,
    val renameCount: Int = 0,
    val task: TaskUi? = null,
    val confirm: ConfirmUi? = null,
    val message: String? = null,
) {
    val pathString get() = path.joinToString("/")
    val busy get() = scanning || task?.running == true
}

class MainViewModel(app: Application) : AndroidViewModel(app) {

    private val prefs = app.getSharedPreferences("config", 0)
    private val _ui = MutableStateFlow(UiState(config = loadConfig()))
    val ui: StateFlow<UiState> = _ui.asStateFlow()

    private var repo = newRepo(_ui.value.config)
    private val mutex = Mutex()
    private var taskJob: Job? = null

    init {
        viewModelScope.launch(Dispatchers.IO) {
            mutex.withLock {
                val cached = repo.loadCache()
                if (cached != null) _ui.update { it.copy(index = cached) }
            }
            rescan()
        }
    }

    override fun onCleared() {
        val r = repo
        Thread { r.close() }.start()
    }

    private fun newRepo(cfg: ServerConfig) = DecoRepo(SmbFs(cfg), cfg, getApplication<Application>().filesDir)

    // ── Config ───────────────────────────────────────────────────

    private fun loadConfig(): ServerConfig {
        val d = ServerConfig()
        return ServerConfig(
            host = prefs.getString("host", d.host)!!,
            share = prefs.getString("share", d.share)!!,
            user = prefs.getString("user", d.user)!!,
            password = prefs.getString("password", d.password)!!,
            maxVideos = prefs.getInt("maxVideos", d.maxVideos),
        )
    }

    fun saveConfig(cfg: ServerConfig) {
        prefs.edit()
            .putString("host", cfg.host.trim())
            .putString("share", cfg.share.trim())
            .putString("user", cfg.user.trim())
            .putString("password", cfg.password)
            .putInt("maxVideos", cfg.maxVideos)
            .apply()
        val old = _ui.value.config
        _ui.update { it.copy(config = cfg) }
        if (old.host != cfg.host || old.share != cfg.share || old.user != cfg.user || old.password != cfg.password) {
            viewModelScope.launch(Dispatchers.IO) {
                mutex.withLock {
                    repo.close()
                    repo = newRepo(cfg)
                    val cached = repo.loadCache()
                    _ui.update { it.copy(index = cached, path = emptyList(), selected = emptySet(), error = null) }
                }
                rescan()
            }
        }
    }

    // ── Scan ─────────────────────────────────────────────────────

    fun rescan() {
        if (_ui.value.busy) return
        if (!_ui.value.config.isComplete) {
            _ui.update { it.copy(error = "Informe o IP do Deco e o nome do compartilhamento nas Configurações.") }
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            mutex.withLock {
                _ui.update { it.copy(scanning = true, scanMessage = "Conectando em ${it.config.host}…", error = null) }
                try {
                    val idx = repo.fullScan(cancelled = { false }) { msg -> _ui.update { it.copy(scanMessage = msg) } }
                    _ui.update { it.copy(index = idx, renameCount = repo.renameMap.size).fixPath() }
                } catch (e: Throwable) {
                    _ui.update { it.copy(error = friendly(e)) }
                } finally {
                    _ui.update { it.copy(scanning = false, scanMessage = null) }
                }
            }
        }
    }

    /** Se a pasta atual sumiu (ex: tudo foi movido), sobe até um nível que exista. */
    private fun UiState.fixPath(): UiState {
        val idx = index ?: return this
        var p = path
        while (p.isNotEmpty() && idx.level(p.joinToString("/")).isEmpty()) p = p.dropLast(1)
        return copy(path = p, selected = if (p == path) selected else emptySet())
    }

    private fun friendly(e: Throwable): String {
        val host = _ui.value.config.host
        var c: Throwable? = e
        while (c != null) {
            when (c) {
                is ConnectException, is NoRouteToHostException, is SocketTimeoutException, is UnknownHostException ->
                    return "Não consegui conectar em $host. Você está no Wi-Fi de casa?\n(${c.message})"
            }
            c = c.cause
        }
        return e.message ?: e.toString()
    }

    // ── Navegação / seleção ──────────────────────────────────────

    fun navigateInto(name: String) = _ui.update { it.copy(path = it.path + name, selected = emptySet()) }
    fun navigateUp() = _ui.update { it.copy(path = it.path.dropLast(1), selected = emptySet()) }
    fun navigateTo(depth: Int) = _ui.update { it.copy(path = it.path.take(depth), selected = emptySet()) }

    fun toggleSelect(name: String) = _ui.update {
        it.copy(selected = if (name in it.selected) it.selected - name else it.selected + name)
    }

    fun selectAll(names: List<String>) = _ui.update { it.copy(selected = names.toSet()) }
    fun clearSelection() = _ui.update { it.copy(selected = emptySet()) }
    fun dismissConfirm() = _ui.update { it.copy(confirm = null) }
    fun dismissRestart() = _ui.update { it.copy(pendingRestart = false) }
    fun consumeMessage() = _ui.update { it.copy(message = null) }
    fun dismissTask() = _ui.update { it.copy(task = null) }
    fun cancelTask() { taskJob?.cancel() }

    private fun currentItems() = _ui.value.index?.level(_ui.value.pathString).orEmpty()

    // ── Execução de tarefas ──────────────────────────────────────

    inner class TaskCtx {
        fun log(line: String) = _ui.update { s -> s.copy(task = s.task?.copy(lines = s.task.lines + line)) }
        fun progress(p: Float?, status: String?) =
            _ui.update { s -> s.copy(task = s.task?.copy(progress = p, status = status)) }
    }

    /**
     * Roda [block] em segundo plano mostrando o diálogo de progresso.
     * Se o bloco devolver um ConfirmUi, o diálogo fecha e a confirmação aparece.
     */
    private fun runTask(title: String, block: suspend TaskCtx.(cancelled: Cancelled) -> ConfirmUi?) {
        if (_ui.value.busy) return
        _ui.update { it.copy(task = TaskUi(title), confirm = null) }
        taskJob = viewModelScope.launch(Dispatchers.IO) {
            val ctx = TaskCtx()
            val scope = coroutineContext
            var next: ConfirmUi? = null
            mutex.withLock {
                try {
                    next = ctx.block { !scope.isActive }
                    if (!scope.isActive) ctx.log("⏹ Cancelado.")
                } catch (e: Throwable) {
                    ctx.log("❌ Erro: ${friendly(e)}")
                } finally {
                    repo.persist()
                    _ui.update {
                        it.copy(
                            index = repo.index ?: it.index,
                            renameCount = repo.renameMap.size,
                            task = it.task?.copy(running = false, progress = null, status = null),
                        ).fixPath()
                    }
                }
            }
            if (next != null && scope.isActive) _ui.update { it.copy(task = null, confirm = next) }
        }
    }

    // ── Ativar / desativar ───────────────────────────────────────

    fun requestToggle(items: List<LevelItem>, activate: Boolean) {
        val s = _ui.value
        val idx = s.index ?: return
        val toMove = if (activate) items.filter { it.inactive > 0 } else items.filter { it.active > 0 }
        if (toMove.isEmpty()) {
            _ui.update { it.copy(message = if (activate) "Já está ativo." else "Já está desativado.") }
            return
        }
        val activeTotal = idx.count(Area.VIDEOS)
        val delta = toMove.sumOf { if (activate) it.inactive else it.active }
        val newTotal = if (activate) activeTotal + delta else activeTotal - delta
        val max = s.config.maxVideos
        val path = s.pathString
        _ui.update {
            it.copy(
                confirm = ConfirmUi(
                    title = if (activate) "Ativar ${toMove.size} item(ns)?" else "Desativar ${toMove.size} item(ns)?",
                    message = "Vídeos ativos após a mudança: $newTotal / $max",
                    warning = if (activate && newTotal > max) "⚠ Excede o limite em ${newTotal - max} vídeos!" else null,
                    lines = toMove.map { i -> "${i.name}  (${if (activate) i.inactive else i.active} vídeos)" },
                    confirmLabel = if (activate) "Ativar" else "Desativar",
                ) { doToggle(path, toMove, activate) }
            )
        }
    }

    fun requestDeactivateAll() {
        val items = currentItems().filter { it.active > 0 }
        if (items.isEmpty()) {
            _ui.update { it.copy(message = "Nada ativo neste nível.") }
            return
        }
        requestToggle(items, activate = false)
    }

    private fun doToggle(path: String, items: List<LevelItem>, activate: Boolean) {
        _ui.update { it.copy(selected = emptySet()) }
        runTask(if (activate) "Ativando" else "Desativando") { cancelled ->
            var ok = 0
            for ((i, item) in items.withIndex()) {
                if (cancelled()) break
                progress(i.toFloat() / items.size, item.name)
                val good = repo.moveItem(path, item, activate)
                if (good) ok++
                log("${if (activate) "📂" else "📦"} ${item.name}… ${if (good) "ok" else "falhou"}")
            }
            log("")
            log("✔ $ok de ${items.size} movido(s).")
            if (ok > 0) {
                log("→ Desative e reative o Media Sharing no app do Deco.")
                _ui.update { it.copy(pendingRestart = true) }
            }
            null
        }
    }

    // ── HEVC ─────────────────────────────────────────────────────

    fun quarantineHevc() = runTask("Procurando HEVC") { cancelled ->
        log("Analisando cabeçalhos em Videos/ e .Arquivo/…")
        log("(arquivos já analisados antes ficam em cache)")
        val found = repo.findHevc(
            setOf(Area.VIDEOS, Area.ARQUIVO), cancelled,
            progress = { d, t, n -> progress(if (t == 0) 1f else d.toFloat() / t, if (n.isEmpty()) null else "[$d/$t] $n") },
            log = this::log,
        )
        if (cancelled()) return@runTask null
        if (found.isEmpty()) {
            log("✔ Nenhum arquivo HEVC encontrado.")
            return@runTask null
        }
        val mb = found.sumOf { it.size } / (1024.0 * 1024.0)
        ConfirmUi(
            title = "Quarentenar ${found.size} arquivo(s) HEVC?",
            message = "${"%,.0f".format(mb)} MB serão movidos pra .HEVC/",
            lines = found.map { "${it.area.root}/${it.rel}" },
            confirmLabel = "Quarentenar",
        ) {
            runTask("Quarentenando HEVC") { c ->
                val n = repo.quarantine(found, c, this::log)
                log("")
                log("✔ $n arquivo(s) movido(s) pra .HEVC/")
                if (n > 0) _ui.update { it.copy(pendingRestart = true) }
                null
            }
        }
    }

    fun restoreHevc() {
        val list = repo.quarantined()
        if (list.isEmpty()) {
            _ui.update { it.copy(message = "Nenhum arquivo em quarentena.") }
            return
        }
        _ui.update {
            it.copy(
                confirm = ConfirmUi(
                    title = "Restaurar ${list.size} arquivo(s) da quarentena?",
                    warning = "⚠ Lembre que HEVC pode travar o indexador!",
                    lines = list.map { f -> f.rel },
                    confirmLabel = "Restaurar",
                ) {
                    runTask("Restaurando HEVC") { c ->
                        val n = repo.restoreHevc(c, this::log)
                        log("")
                        log("✔ $n arquivo(s) restaurado(s).")
                        if (n > 0) _ui.update { it.copy(pendingRestart = true) }
                        null
                    }
                }
            )
        }
    }

    // ── Nomes ────────────────────────────────────────────────────

    fun fixNames() = runTask("Buscando pastas problemáticas") {
        val plan = repo.planFix()
        if (plan.isEmpty()) {
            log("✔ Nenhuma pasta problemática encontrada.")
            return@runTask null
        }
        ConfirmUi(
            title = "Renomear ${plan.size} pasta(s)?",
            message = "Remove ( ) [ ] { } ! @ # $ % ^ & + = dos nomes. Dá pra desfazer depois.",
            lines = plan.map { "${it.oldName}  →  ${it.newName}" },
            confirmLabel = "Renomear",
        ) {
            runTask("Renomeando pastas") {
                val n = repo.applyFix(plan, this::log)
                log("")
                log("✔ $n pasta(s) renomeada(s). Mapa salvo em $RENAME_MAP_FILE")
                if (n > 0) _ui.update { it.copy(pendingRestart = true) }
                null
            }
        }
    }

    fun unfixNames() = runTask("Lendo renomeações") {
        val entries = repo.planUnfix()
        if (entries.isEmpty()) {
            log("Nenhuma renomeação registrada.")
            return@runTask null
        }
        val active = entries.filter { it.exists }
        if (active.isEmpty()) {
            return@runTask ConfirmUi(
                title = "Limpar mapa de renomeações?",
                message = "${entries.size} renomeação(ões) no mapa, mas os caminhos não existem mais.",
                confirmLabel = "Limpar mapa",
            ) {
                runTask("Limpando mapa") { repo.clearRenameMap(); log("✔ Mapa limpo."); null }
            }
        }
        ConfirmUi(
            title = "Desfazer ${entries.size} renomeação(ões)?",
            lines = entries.map { "${if (it.exists) "" else "(✘) "}${baseName(it.newPath)}  →  ${baseName(it.oldPath)}" },
            confirmLabel = "Restaurar nomes",
        ) {
            runTask("Restaurando nomes") {
                val n = repo.applyUnfix(this::log)
                log("")
                log("✔ $n nome(s) restaurado(s).")
                if (n > 0) _ui.update { it.copy(pendingRestart = true) }
                null
            }
        }
    }

    // ── Reset / info ─────────────────────────────────────────────

    fun requestReset() {
        val s = _ui.value
        val hevc = s.index?.count(Area.HEVC) ?: 0
        val arquivo = s.index?.count(Area.ARQUIVO) ?: 0
        _ui.update {
            it.copy(
                confirm = ConfirmUi(
                    title = "Reset completo?",
                    message = "1. Desfazer renomeações de pastas (${s.renameCount})\n" +
                        "2. Restaurar HEVC da quarentena ($hevc)\n" +
                        "3. Mover tudo de .Arquivo/ de volta pra Videos/ ($arquivo vídeos)",
                    warning = if ((s.index?.count(Area.VIDEOS) ?: 0) + arquivo + hevc > s.config.maxVideos)
                        "⚠ O total vai passar do limite de ${s.config.maxVideos} vídeos ativos." else null,
                    confirmLabel = "Executar reset",
                ) {
                    runTask("Reset completo") { c ->
                        repo.resetAll(c, this::log)
                        log("")
                        log("Reescaneando…")
                        repo.fullScan(c) { m -> progress(null, m) }
                        log("✔ Reset completo!")
                        _ui.update { it.copy(pendingRestart = true) }
                        null
                    }
                }
            )
        }
    }

    fun showInfo() = runTask("Estado das pastas") {
        repo.info().forEach(this::log)
        null
    }
}

package app.decomanager

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

enum class ThemePref { SYSTEM, LIGHT, DARK }

/** Erro da última tentativa de falar com o Deco. Enquanto existir, as ações ficam bloqueadas. */
data class ErrorUi(val connection: Boolean, val message: String)

/** Confirmação mostrada na folha inferior, antes de executar uma ação. */
sealed interface SheetUi {
    data class Move(val levelPath: String, val items: List<LevelItem>, val visible: Boolean, val from: Int, val to: Int) : SheetUi
    data class Fix(val plan: List<DecoRepo.RenamePlan>) : SheetUi
    data class Undo(val entries: List<DecoRepo.UnfixEntry>) : SheetUi
    data class ClearMap(val count: Int) : SheetUi
    data class HideAll(val items: List<LevelItem>, val from: Int) : SheetUi
    data class Reset(val renames: Int, val from: Int, val to: Int) : SheetUi
}

enum class StepState { PENDING, RUNNING, OK, FAILED }

data class StepUi(val label: String, val state: StepState = StepState.PENDING, val error: String? = null)

/** Execução em andamento (ou terminada) de uma ação, item por item. */
data class RunUi(
    val title: String,
    val steps: List<StepUi>,
    val running: Boolean = true,
    val stopRequested: Boolean = false,
    val stopped: Boolean = false,
    val fatal: String? = null,
) {
    val done get() = steps.count { it.state == StepState.OK || it.state == StepState.FAILED }
    val failed get() = steps.count { it.state == StepState.FAILED }
    val ok get() = steps.count { it.state == StepState.OK }
}

data class ConnTestUi(val running: Boolean, val ok: Boolean = false, val message: String = "")

data class UiState(
    val config: ServerConfig,
    val themePref: ThemePref = ThemePref.SYSTEM,
    val index: MediaIndex? = null,
    val path: List<String> = emptyList(),
    val scanning: Boolean = false,
    val scanMessage: String? = null,
    val preparing: Boolean = false,
    val error: ErrorUi? = null,
    val selected: Set<String> = emptySet(),
    val pendingRestart: Boolean = false,
    /** Renomeações registradas: nome atual → nome original. */
    val renames: List<Pair<String, String>> = emptyList(),
    val sheet: SheetUi? = null,
    val run: RunUi? = null,
    val connTest: ConnTestUi? = null,
    val message: String? = null,
) {
    val pathString get() = path.joinToString("/")
    val busy get() = scanning || preparing || run?.running == true
    /** Dá para mover/renomear agora? */
    val canAct get() = config.isComplete && index != null && !busy && error == null
}

class MainViewModel(app: Application) : AndroidViewModel(app) {

    private val prefs = app.getSharedPreferences("config", 0)
    private val _ui = MutableStateFlow(
        UiState(
            config = loadConfig(),
            themePref = runCatching { ThemePref.valueOf(prefs.getString("theme", "")!!) }.getOrDefault(ThemePref.SYSTEM),
            pendingRestart = prefs.getBoolean("pendingRestart", false),
        )
    )
    val ui: StateFlow<UiState> = _ui.asStateFlow()

    private var repo = newRepo(_ui.value.config)
    private val mutex = Mutex()
    @Volatile private var stopFlag = false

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
        // Migração: versões antigas guardavam a senha em texto puro.
        prefs.getString("password", null)?.let { plain ->
            val e = prefs.edit().remove("password")
            if (plain.isNotEmpty()) e.putString("passwordEnc", SecretBox.encrypt(plain))
            e.apply()
        }
        return ServerConfig(
            host = prefs.getString("host", d.host)!!,
            share = prefs.getString("share", d.share)!!,
            user = prefs.getString("user", d.user)!!,
            password = prefs.getString("passwordEnc", null)?.let(SecretBox::decrypt) ?: "",
            maxVideos = prefs.getInt("maxVideos", d.maxVideos),
        )
    }

    fun saveConfig(cfg: ServerConfig) {
        val e = prefs.edit()
            .putString("host", cfg.host.trim())
            .putString("share", cfg.share.trim())
            .putString("user", cfg.user.trim())
            .putInt("maxVideos", cfg.maxVideos)
        if (cfg.password.isEmpty()) e.remove("passwordEnc") else e.putString("passwordEnc", SecretBox.encrypt(cfg.password))
        e.apply()
        val old = _ui.value.config
        _ui.update { it.copy(config = cfg, connTest = null) }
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

    fun setThemePref(p: ThemePref) {
        prefs.edit().putString("theme", p.name).apply()
        _ui.update { it.copy(themePref = p) }
    }

    fun testConnection(cfg: ServerConfig) {
        if (_ui.value.connTest?.running == true) return
        _ui.update { it.copy(connTest = ConnTestUi(running = true)) }
        viewModelScope.launch(Dispatchers.IO) {
            val result = runCatching {
                SmbFs(cfg).use { fs ->
                    fs.connect()
                    val areas = Area.entries.filter { fs.exists(it.root) }.map { it.root + "/" }
                    val who = cfg.user.ifBlank { "convidado" }
                    if (areas.isEmpty()) ConnTestUi(false, false, "Conectado como $who, mas não achei Videos/ nem .Arquivo/ em '${cfg.share}'.")
                    else ConnTestUi(false, true, "Conectado a //${cfg.host}/${cfg.share} como $who. Encontrei ${areas.joinToString(" e ")}.")
                }
            }.getOrElse { ConnTestUi(false, false, friendly(it, cfg.host).message) }
            _ui.update { it.copy(connTest = result) }
        }
    }

    fun clearConnTest() = _ui.update { it.copy(connTest = null) }

    // ── Scan ─────────────────────────────────────────────────────

    fun rescan() {
        if (_ui.value.busy) return
        if (!_ui.value.config.isComplete) return
        stopFlag = false
        viewModelScope.launch(Dispatchers.IO) {
            mutex.withLock {
                _ui.update { it.copy(scanning = true, scanMessage = "Conectando em ${it.config.host}…") }
                try {
                    val idx = repo.fullScan(cancelled = { stopFlag }) { msg -> _ui.update { it.copy(scanMessage = msg) } }
                    _ui.update { it.copy(index = idx, error = null, renames = renamesOf(repo)).fixPath() }
                } catch (e: InterruptedException) {
                    _ui.update { it.copy(message = "Varredura cancelada. Os dados anteriores foram mantidos.") }
                } catch (e: Throwable) {
                    _ui.update { it.copy(error = friendly(e, it.config.host)) }
                } finally {
                    _ui.update { it.copy(scanning = false, scanMessage = null) }
                }
            }
        }
    }

    fun stopScan() { stopFlag = true }

    private fun renamesOf(r: DecoRepo) = r.renameMap.map { (newPc, oldPc) -> baseName(newPc) to baseName(oldPc) }

    /** Se a pasta atual sumiu (ex: tudo foi movido), sobe até um nível que exista. */
    private fun UiState.fixPath(): UiState {
        val idx = index ?: return this
        var p = path
        while (p.isNotEmpty() && idx.level(p.joinToString("/")).isEmpty()) p = p.dropLast(1)
        return copy(path = p, selected = if (p == path) selected else emptySet())
    }

    private fun friendly(e: Throwable, host: String): ErrorUi {
        var c: Throwable? = e
        while (c != null) {
            when (c) {
                is ConnectException, is NoRouteToHostException, is SocketTimeoutException, is UnknownHostException ->
                    return ErrorUi(true, "Sem resposta de $host. Você está no Wi-Fi de casa?")
            }
            c = c.cause
        }
        return ErrorUi(false, e.message ?: e.toString())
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
    fun consumeMessage() = _ui.update { it.copy(message = null) }

    fun dismissRestart() {
        prefs.edit().putBoolean("pendingRestart", false).apply()
        _ui.update { it.copy(pendingRestart = false) }
    }

    private fun markRestart() {
        prefs.edit().putBoolean("pendingRestart", true).apply()
        _ui.update { it.copy(pendingRestart = true) }
    }

    // ── Confirmações ─────────────────────────────────────────────

    fun dismissSheet() = _ui.update { if (it.run?.running == true) it else it.copy(sheet = null, run = null) }

    private val activeTotal get() = _ui.value.index?.count(Area.VIDEOS) ?: 0

    fun requestMove(items: List<LevelItem>, visible: Boolean) {
        val s = _ui.value
        if (!s.canAct) return
        val toMove = items.filter { if (visible) it.inactive > 0 else it.active > 0 }
        if (toMove.isEmpty()) {
            _ui.update { it.copy(message = if (visible) "Já está tudo visível." else "Já está tudo oculto.") }
            return
        }
        val delta = toMove.sumOf { if (visible) it.inactive else -it.active }
        _ui.update { it.copy(sheet = SheetUi.Move(s.pathString, toMove, visible, activeTotal, activeTotal + delta)) }
    }

    fun requestHideAll() {
        if (!_ui.value.canAct) return
        val items = _ui.value.index?.level("").orEmpty().filter { it.active > 0 }
        if (items.isEmpty()) {
            _ui.update { it.copy(message = "Nada visível no momento.") }
            return
        }
        _ui.update { it.copy(sheet = SheetUi.HideAll(items, activeTotal)) }
    }

    fun requestReset() {
        if (!_ui.value.canAct) return
        val idx = _ui.value.index ?: return
        _ui.update { it.copy(sheet = SheetUi.Reset(it.renames.size, activeTotal, idx.files.size)) }
    }

    /** Monta o plano (precisa consultar o HD) e mostra a prévia. */
    private fun prepare(block: suspend () -> SheetUi?) {
        if (!_ui.value.canAct) return
        _ui.update { it.copy(preparing = true) }
        viewModelScope.launch(Dispatchers.IO) {
            mutex.withLock {
                try {
                    val sheet = block()
                    _ui.update { it.copy(sheet = sheet) }
                } catch (e: Throwable) {
                    _ui.update { it.copy(error = friendly(e, it.config.host)) }
                } finally {
                    _ui.update { it.copy(preparing = false, renames = renamesOf(repo)) }
                }
            }
        }
    }

    fun requestFixNames() = prepare {
        val plan = repo.planFix()
        if (plan.isEmpty()) {
            _ui.update { it.copy(message = "Nenhuma pasta com nome problemático.") }
            null
        } else SheetUi.Fix(plan)
    }

    fun requestUndoNames() = prepare {
        val entries = repo.planUnfix()
        when {
            entries.isEmpty() -> { _ui.update { it.copy(message = "Nenhuma renomeação registrada.") }; null }
            entries.none { it.exists } -> SheetUi.ClearMap(entries.size)
            else -> SheetUi.Undo(entries)
        }
    }

    // ── Execução ─────────────────────────────────────────────────

    inner class RunCtx {
        private var next = 0
        val stop: Boolean get() = stopFlag

        /** Adiciona etapas que só se conhecem durante a execução. */
        fun addSteps(labels: List<String>) =
            _ui.update { s -> s.copy(run = s.run?.copy(steps = s.run.steps + labels.map { StepUi(it) })) }

        /** Executa a próxima etapa; [action] devolve se deu certo. */
        fun step(action: () -> Boolean): Boolean {
            val i = next++
            setStep(i, StepState.RUNNING, null)
            return try {
                val ok = action()
                setStep(i, if (ok) StepState.OK else StepState.FAILED, if (ok) null else repo.lastError ?: "Falhou")
                ok
            } catch (e: Throwable) {
                setStep(i, StepState.FAILED, smbReason(e))
                false
            }
        }

        private fun setStep(i: Int, st: StepState, err: String?) = _ui.update { s ->
            val run = s.run ?: return@update s
            s.copy(run = run.copy(steps = run.steps.mapIndexed { j, x -> if (j == i) x.copy(state = st, error = err) else x }))
        }
    }

    private fun runSteps(title: String, labels: List<String>, block: suspend RunCtx.() -> Unit) {
        if (_ui.value.busy) return
        stopFlag = false
        _ui.update { it.copy(sheet = null, selected = emptySet(), run = RunUi(title, labels.map { l -> StepUi(l) })) }
        viewModelScope.launch(Dispatchers.IO) {
            mutex.withLock {
                var fatal: String? = null
                try {
                    RunCtx().block()
                } catch (e: Throwable) {
                    fatal = friendly(e, _ui.value.config.host).message
                } finally {
                    repo.persist()
                    _ui.update {
                        it.copy(
                            index = repo.index ?: it.index,
                            renames = renamesOf(repo),
                            run = it.run?.copy(running = false, stopped = stopFlag, fatal = fatal),
                        ).fixPath()
                    }
                    if ((_ui.value.run?.ok ?: 0) > 0) markRestart()
                }
            }
        }
    }

    fun requestStop() {
        stopFlag = true
        _ui.update { it.copy(run = it.run?.copy(stopRequested = true)) }
    }

    /** Executa a confirmação aberta. */
    fun confirm() {
        when (val sh = _ui.value.sheet ?: return) {
            is SheetUi.Move -> runSteps(if (sh.visible) "Tornando visível" else "Ocultando", sh.items.map { it.name }) {
                for (item in sh.items) {
                    if (stop) break
                    step { repo.moveItem(sh.levelPath, item, sh.visible) }
                }
            }
            is SheetUi.HideAll -> runSteps("Ocultando tudo", sh.items.map { it.name }) {
                for (item in sh.items) {
                    if (stop) break
                    step { repo.moveItem("", item, activate = false) }
                }
            }
            is SheetUi.Fix -> runSteps("Renomeando", sh.plan.map { "${it.oldName} → ${it.newName}" }) {
                for (p in sh.plan) {
                    if (stop) break
                    step { repo.fixOne(p) }
                }
            }
            is SheetUi.Undo -> {
                // Todas, não só as que existem agora: restaurar a pasta-pai faz o caminho da filha existir.
                val todo = sh.entries
                runSteps("Restaurando nomes", todo.map { "${baseName(it.newPath)} → ${baseName(it.oldPath)}" }) {
                    for (e in todo) {
                        if (stop) break
                        step { repo.unfixOne(e) }
                    }
                }
            }
            is SheetUi.ClearMap -> runSteps("Limpando mapa", listOf("Apagar ${sh.count} registro(s) antigo(s)")) {
                step { repo.clearRenameMap(); true }
            }
            is SheetUi.Reset -> runSteps("Reset completo", emptyList()) {
                val undo = repo.planUnfix()
                addSteps(undo.map { "${baseName(it.newPath)} → ${baseName(it.oldPath)}" })
                for (e in undo) {
                    if (stop) return@runSteps
                    step { repo.unfixOne(e) }
                }
                val entries = repo.resetEntries()
                addSteps(entries.map { "$it → Videos/" } + "Atualizar o índice")
                for (name in entries) {
                    if (stop) return@runSteps
                    step { repo.resetOne(name) }
                }
                step { repo.fullScan({ stopFlag }) {}; true }
            }
        }
    }
}

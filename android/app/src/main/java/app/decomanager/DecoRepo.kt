package app.decomanager

import org.json.JSONObject
import java.io.File

typealias Cancelled = () -> Boolean

/**
 * Port das operações do deco-manager.py sobre o SMB.
 *
 * Mantém um índice em memória (todos os vídeos de Videos/ e .Arquivo/), assim
 * navegar entre níveis não precisa reescanear o HD; depois de cada operação só as
 * pastas afetadas são relidas.
 *
 * Nenhum método é thread-safe: o ViewModel serializa as chamadas.
 */
class DecoRepo(private val fs: SmbFs, private val cfg: ServerConfig, private val dataDir: File) {

    var index: MediaIndex? = null
        private set
    var renameMap: LinkedHashMap<String, String> = LinkedHashMap()
        private set

    /** Motivo da última falha de uma operação de item (mostrado na lista de execução). */
    var lastError: String? = null
        private set

    private val indexFile get() = File(dataDir, "index-${cfg.cacheKey.hashCode()}.json")

    fun close() = fs.close()

    // ── Cache local ──────────────────────────────────────────────

    fun loadCache(): MediaIndex? {
        index = runCatching { if (indexFile.exists()) MediaIndex.fromJson(indexFile.readText()) else null }.getOrNull()
        return index
    }

    private fun saveIndex() {
        index?.let { idx -> runCatching { indexFile.writeText(idx.toJson()) } }
    }

    // ── Scan ─────────────────────────────────────────────────────

    fun fullScan(cancelled: Cancelled, progress: (String) -> Unit): MediaIndex {
        fs.connect()
        if (!fs.exists(Area.VIDEOS.root) && !fs.exists(Area.ARQUIVO.root)) {
            throw IllegalStateException(
                "Não encontrei as pastas Videos/ nem .Arquivo/ no compartilhamento '${cfg.share}'."
            )
        }
        fs.mkdirs(Area.VIDEOS.root)

        val files = ArrayList<VideoFile>()
        val dirs = HashSet<DirRef>()
        val counter = intArrayOf(0)
        for (area in Area.entries) {
            if (!fs.exists(area.root)) continue
            walk(area, "", files, dirs, prune = true, cancelled) {
                counter[0]++
                if (counter[0] % 5 == 0) progress("Escaneando… ${counter[0]} pastas, ${files.size} vídeos")
            }
            if (cancelled()) throw InterruptedException("Cancelado")
        }
        renameMap = loadRenameMap()
        val idx = MediaIndex(files, dirs, System.currentTimeMillis())
        index = idx
        saveIndex()
        return idx
    }

    /**
     * Percorre area/rel recursivamente, acumulando vídeos e pastas.
     * Com prune=true remove pastas vazias (ou só com arquivos ocultos), como o prune_empty_dirs.
     * Retorna se a pasta tem conteúdo "real".
     */
    private fun walk(
        area: Area,
        rel: String,
        files: MutableList<VideoFile>,
        dirs: MutableSet<DirRef>,
        prune: Boolean,
        cancelled: Cancelled,
        onDir: () -> Unit = {},
    ): Boolean {
        if (cancelled()) return true
        val path = smbPath(area, rel)
        val entries = fs.listOrNull(path) ?: return true
        onDir()
        var hasContent = false
        val hidden = ArrayList<String>()
        for (e in entries) {
            val childRel = joinRel(rel, e.name)
            if (e.isDir) {
                dirs += DirRef(area, childRel)
                if (walk(area, childRel, files, dirs, prune, cancelled, onDir)) hasContent = true
            } else {
                if (e.name.startsWith('.')) hidden += e.name else hasContent = true
                if (isIndexedVideo(childRel)) files += VideoFile(area, childRel, e.size, e.mtime)
            }
        }
        if (prune && rel.isNotEmpty() && !hasContent && !cancelled()) {
            hidden.forEach { runCatching { fs.rm("$path\\$it") } }
            if (runCatching { fs.rmdir(path) }.isSuccess) {
                dirs.remove(DirRef(area, rel))
                files.removeAll { it.area == area && it.parent == rel }
                return false
            }
            return true
        }
        return hasContent
    }

    // ── Atualizações parciais do índice ──────────────────────────

    private fun updateIndex(block: (MutableList<VideoFile>, MutableSet<DirRef>) -> Unit) {
        val idx = index ?: return
        val files = idx.files.toMutableList()
        val dirs = idx.dirs.toMutableSet()
        block(files, dirs)
        index = idx.copy(files = files, dirs = dirs)
    }

    /** Relê area/rel (pasta inteira) nas áreas indicadas. */
    private fun refreshSubtree(rel: String, areas: List<Area>) = updateIndex { files, dirs ->
        val pre = "$rel/"
        files.removeAll { it.area in areas && it.rel.startsWith(pre) }
        dirs.removeAll { it.area in areas && (it.rel == rel || it.rel.startsWith(pre)) }
        for (a in areas) {
            if (fs.isDir(smbPath(a, rel))) {
                dirs += DirRef(a, rel)
                walk(a, rel, files, dirs, prune = false, cancelled = { false })
            }
        }
    }

    /** Relê só os arquivos soltos de area/rel. */
    private fun refreshLoose(rel: String, areas: List<Area>) = updateIndex { files, _ ->
        files.removeAll { it.area in areas && it.parent == rel }
        for (a in areas) {
            val entries = fs.listOrNull(smbPath(a, rel)) ?: continue
            for (e in entries) if (!e.isDir && isIndexedVideo(joinRel(rel, e.name))) {
                files += VideoFile(a, joinRel(rel, e.name), e.size, e.mtime)
            }
        }
    }

    private fun renamePrefixInIndex(area: Area, oldRel: String, newRel: String) = updateIndex { files, dirs ->
        val pre = "$oldRel/"
        files.replaceAll {
            if (it.area == area && it.rel.startsWith(pre)) it.copy(rel = newRel + "/" + it.rel.substring(pre.length)) else it
        }
        val changed = dirs.filter { it.area == area && (it.rel == oldRel || it.rel.startsWith(pre)) }
        dirs.removeAll(changed.toSet())
        changed.forEach { dirs += DirRef(area, newRel + it.rel.substring(oldRel.length)) }
    }

    private fun addDirChain(files: MutableSet<DirRef>, area: Area, rel: String) {
        var r = rel
        while (r.isNotEmpty()) { files += DirRef(area, r); r = parentRel(r) }
    }

    /** Sobe a partir de area/rel removendo pastas que ficaram vazias. */
    private fun pruneUp(area: Area, rel: String) {
        var r = rel
        val removed = ArrayList<String>()
        while (r.isNotEmpty()) {
            val p = smbPath(area, r)
            val entries = fs.listOrNull(p) ?: break
            if (entries.any { it.isDir || !it.name.startsWith('.') }) break
            entries.forEach { runCatching { fs.rm("$p\\${it.name}") } }
            if (runCatching { fs.rmdir(p) }.isFailure) break
            removed += r
            r = parentRel(r)
        }
        if (removed.isNotEmpty()) updateIndex { _, dirs -> removed.forEach { dirs.remove(DirRef(area, it)) } }
    }

    /** Remove pastas vazias dentro de sharePath (inclusive ela mesma). Retorna se sobrou conteúdo. */
    private fun pruneTree(sharePath: String): Boolean {
        val entries = fs.listOrNull(sharePath) ?: return true
        var has = false
        val hidden = ArrayList<String>()
        for (e in entries) {
            val child = "$sharePath\\${e.name}"
            if (e.isDir) { if (pruneTree(child)) has = true }
            else if (e.name.startsWith('.')) hidden += child
            else has = true
        }
        if (!has) {
            hidden.forEach { runCatching { fs.rm(it) } }
            return runCatching { fs.rmdir(sharePath) }.isFailure
        }
        return true
    }

    private fun tryMove(src: String, dest: String): Boolean = try {
        fs.move(src, dest); true
    } catch (e: Exception) {
        lastError = smbReason(e)
        false
    }

    /** Move todos os arquivos de src pra dest preservando estrutura; pula os que já existem. */
    private fun mergeMoveTree(src: String, dest: String): Int {
        var moved = 0
        val made = HashSet<String>()
        fun rec(s: String, d: String) {
            val entries = fs.listOrNull(s) ?: return
            for (e in entries) {
                val sp = "$s\\${e.name}"
                val dp = "$d\\${e.name}"
                if (e.isDir) { rec(sp, dp); continue }
                if (fs.exists(dp)) continue
                if (made.add(d)) fs.mkdirs(d)
                if (tryMove(sp, dp)) moved++
            }
        }
        rec(src, dest)
        pruneTree(src)
        return moved
    }

    // ── Ativar / desativar ───────────────────────────────────────

    /** Move uma pasta (ou os arquivos soltos de um nível) entre Videos/ e .Arquivo/. */
    fun moveItem(levelPath: String, item: LevelItem, activate: Boolean): Boolean {
        val src = if (activate) Area.ARQUIVO else Area.VIDEOS
        val dst = if (activate) Area.VIDEOS else Area.ARQUIVO
        val both = listOf(Area.VIDEOS, Area.ARQUIVO)
        lastError = null

        if (item.isLoose) {
            val srcDir = smbPath(src, levelPath)
            val entries = fs.listOrNull(srcDir) ?: return fail("Pasta não encontrada no HD")
            fs.mkdirs(smbPath(dst, levelPath))
            var moved = 0
            for (e in entries) {
                if (e.isDir || e.name.startsWith('.') || !isVideo(e.name)) continue
                val d = smbPath(dst, joinRel(levelPath, e.name))
                if (!fs.exists(d) && tryMove("$srcDir\\${e.name}", d)) moved++
            }
            refreshLoose(levelPath, both)
            updateIndex { _, dirs -> addDirChain(dirs, dst, levelPath) }
            pruneUp(src, levelPath)
            return moved > 0 || fail(lastError ?: "Nenhum arquivo movido")
        }

        val rel = joinRel(levelPath, item.name)
        val s = smbPath(src, rel)
        val d = smbPath(dst, rel)
        if (!fs.exists(s)) return fail("Pasta não encontrada no HD (rode um novo scan)")
        val ok = if (!fs.exists(d)) {
            fs.mkdirs(parentShare(d))
            tryMove(s, d)
        } else {
            val moved = mergeMoveTree(s, d)
            moved > 0 || !fs.exists(s)
        }
        refreshSubtree(rel, both)
        updateIndex { _, dirs -> addDirChain(dirs, dst, levelPath) }
        pruneUp(src, levelPath)
        return ok || fail(lastError ?: "Nada foi movido")
    }

    private fun fail(reason: String): Boolean {
        lastError = reason
        return false
    }

    fun persist() = saveIndex()

    // ── Nomes problemáticos ──────────────────────────────────────

    data class RenamePlan(val oldPath: String, val newPath: String) {
        val oldName get() = baseName(oldPath)
        val newName get() = baseName(newPath)
    }

    private fun loadRenameMap(): LinkedHashMap<String, String> {
        val map = LinkedHashMap<String, String>()
        runCatching {
            val txt = fs.readText(RENAME_MAP_FILE) ?: return map
            val o = JSONObject(txt)
            o.keys().forEach { map[it] = o.getString(it) }
        }
        return map
    }

    private fun saveRenameMap(map: Map<String, String>) {
        val o = JSONObject()
        map.forEach { (k, v) -> o.put(k, v) }
        // Mesmo formato do script (indent=2); paths no formato /mnt/deco/... pra manter compatibilidade
        fs.writeText(RENAME_MAP_FILE, o.toString(2).replace("\\/", "/"))
        renameMap = LinkedHashMap(map)
    }

    fun planFix(): List<RenamePlan> {
        val idx = index ?: return emptyList()
        return idx.dirs
            .filter { (it.area == Area.VIDEOS || it.area == Area.ARQUIVO) }
            .filter { val n = baseName(it.rel); !n.startsWith('.') && PROBLEM_CHARS.containsMatchIn(n) }
            .sortedByDescending { depthOf(it.rel) } // mais fundas primeiro
            .mapNotNull { d ->
                val old = smbPath(d.area, d.rel)
                val newName = cleanFolderName(baseName(d.rel))
                if (newName == baseName(d.rel)) return@mapNotNull null
                val new = smbPath(d.area, joinRel(parentRel(d.rel), newName))
                if (fs.exists(new)) null else RenamePlan(old, new)
            }
    }

    /** Renomeia uma pasta e registra no mapa (salvo a cada item: se parar no meio, o mapa continua certo). */
    fun fixOne(p: RenamePlan): Boolean {
        lastError = null
        if (!tryMove(p.oldPath, p.newPath)) return false
        val map = loadRenameMap()
        map[pcPathOf(p.newPath)] = pcPathOf(p.oldPath)
        saveRenameMap(map)
        val (a, oldRel) = areaRelOf(p.oldPath)!!
        renamePrefixInIndex(a, oldRel, areaRelOf(p.newPath)!!.second)
        return true
    }

    data class UnfixEntry(val newPath: String, val oldPath: String, val exists: Boolean)

    fun planUnfix(): List<UnfixEntry> {
        renameMap = loadRenameMap()
        return renameMap.map { (newPc, oldPc) ->
            val n = sharePathOfPc(newPc)
            UnfixEntry(n, sharePathOfPc(oldPc), fs.exists(n))
        }.sortedBy { depthOf(it.newPath) } // mais rasas primeiro
    }

    /**
     * Desfaz uma renomeação. Chame na ordem de [planUnfix] (mais rasas primeiro): a existência
     * é checada na hora, porque restaurar a pasta-pai muda o caminho das filhas.
     */
    fun unfixOne(e: UnfixEntry): Boolean {
        lastError = null
        if (!fs.exists(e.newPath)) return fail("Pasta não existe mais")
        if (fs.exists(e.oldPath)) return fail("Já existe uma pasta com o nome original")
        if (!tryMove(e.newPath, e.oldPath)) return false
        val map = loadRenameMap()
        map.remove(pcPathOf(e.newPath))
        saveRenameMap(map)
        areaRelOf(e.newPath)?.let { (a, nr) -> areaRelOf(e.oldPath)?.let { renamePrefixInIndex(a, nr, it.second) } }
        return true
    }

    fun clearRenameMap() = saveRenameMap(emptyMap())

    // ── Reset ────────────────────────────────────────────────────

    /** Itens de .Arquivo/ que o reset move de volta para Videos/: cada pasta e, juntos, os vídeos soltos. */
    fun resetEntries(): List<String> {
        val entries = fs.listOrNull(Area.ARQUIVO.root).orEmpty()
        val dirs = entries.filter { it.isDir && !it.name.startsWith('.') }.map { it.name }.sortedBy { it.lowercase() }
        val loose = entries.any { !it.isDir && isVideo(it.name) }
        return if (loose) dirs + MediaIndex.LOOSE_NAME else dirs
    }

    /** Move um item de [resetEntries] para Videos/, mesclando se já existir lá. */
    fun resetOne(name: String): Boolean {
        lastError = null
        if (name == MediaIndex.LOOSE_NAME) {
            var ok = true
            for (e in fs.listOrNull(Area.ARQUIVO.root).orEmpty()) {
                if (e.isDir || !isVideo(e.name)) continue
                val dest = smbPath(Area.VIDEOS, e.name)
                if (!fs.exists(dest) && !tryMove(smbPath(Area.ARQUIVO, e.name), dest)) ok = false
            }
            return ok
        }
        val src = smbPath(Area.ARQUIVO, name)
        val dest = smbPath(Area.VIDEOS, name)
        if (!fs.exists(dest)) return tryMove(src, dest)
        return mergeMoveTree(src, dest) > 0 || !fs.exists(src) || fail(lastError ?: "Nada foi mesclado")
    }
}

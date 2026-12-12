package app.decomanager

import org.json.JSONObject
import java.io.File

typealias Log = (String) -> Unit
typealias Cancelled = () -> Boolean

/**
 * Port das operações do deco-manager.py sobre o SMB.
 *
 * Mantém um índice em memória (todos os vídeos de Videos/, .Arquivo/ e .HEVC/), assim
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

    private val indexFile get() = File(dataDir, "index-${cfg.cacheKey.hashCode()}.json")
    private val hevcCacheFile get() = File(dataDir, "hevc-cache-${cfg.cacheKey.hashCode()}.json")
    private val hevcCache = HashMap<String, Boolean>()

    fun close() = fs.close()

    // ── Cache local ──────────────────────────────────────────────

    fun loadCache(): MediaIndex? {
        runCatching {
            if (hevcCacheFile.exists()) {
                val o = JSONObject(hevcCacheFile.readText())
                o.keys().forEach { hevcCache[it] = o.getBoolean(it) }
            }
        }
        index = runCatching { if (indexFile.exists()) MediaIndex.fromJson(indexFile.readText()) else null }.getOrNull()
        return index
    }

    private fun saveIndex() {
        index?.let { idx -> runCatching { indexFile.writeText(idx.toJson()) } }
    }

    private fun saveHevcCache() {
        runCatching {
            val o = JSONObject()
            hevcCache.forEach { (k, v) -> o.put(k, v) }
            hevcCacheFile.writeText(o.toString())
        }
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
                if (isVideo(e.name)) files += VideoFile(area, childRel, e.size, e.mtime)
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
            for (e in entries) if (!e.isDir && isVideo(e.name)) {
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

        if (item.isLoose) {
            val srcDir = smbPath(src, levelPath)
            val entries = fs.listOrNull(srcDir) ?: return false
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
            return moved > 0
        }

        val rel = joinRel(levelPath, item.name)
        val s = smbPath(src, rel)
        val d = smbPath(dst, rel)
        if (!fs.exists(s)) return false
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
        return ok
    }

    fun persist() = saveIndex()

    // ── HEVC ─────────────────────────────────────────────────────

    fun findHevc(
        areas: Set<Area>,
        cancelled: Cancelled,
        progress: (done: Int, total: Int, name: String) -> Unit,
        log: Log,
    ): List<VideoFile> {
        val idx = index ?: return emptyList()
        val candidates = idx.files.filter { it.area in areas && extOf(it.name) in PROBE_EXTS }
        val found = ArrayList<VideoFile>()
        var errors = 0
        for ((i, f) in candidates.withIndex()) {
            if (cancelled()) break
            progress(i, candidates.size, f.name)
            val key = "${f.area.root}/${f.rel}|${f.size}|${f.mtime}"
            val hevc = hevcCache[key] ?: try {
                fs.withReader(smbPath(f.area, f.rel)) { VideoProbe.isHevc(f.name, it) }
                    .also { hevcCache[key] = it }
            } catch (e: Exception) {
                errors++
                if (errors <= 5) log("⚠ não consegui ler ${f.rel}: ${e.message}")
                false
            }
            if (hevc) found += f
            if (i % 50 == 49) saveHevcCache()
        }
        progress(candidates.size, candidates.size, "")
        saveHevcCache()
        if (errors > 5) log("⚠ … e mais ${errors - 5} arquivo(s) ilegível(is)")
        return found
    }

    fun quarantine(files: List<VideoFile>, cancelled: Cancelled, log: Log): Int {
        var ok = 0
        for (f in files) {
            if (cancelled()) break
            val destRel = "${f.area.root}/${f.rel}"
            val dest = smbPath(Area.HEVC, destRel)
            fs.mkdirs(smbPath(Area.HEVC, parentRel(destRel)))
            if (tryMove(smbPath(f.area, f.rel), dest)) {
                ok++
                log("🔒 ${f.rel}… ok")
                updateIndex { list, dirs ->
                    list.remove(f)
                    list += f.copy(area = Area.HEVC, rel = destRel)
                    addDirChain(dirs, Area.HEVC, parentRel(destRel))
                }
                pruneUp(f.area, f.parent)
            } else {
                log("🔒 ${f.rel}… falhou")
            }
        }
        saveIndex()
        return ok
    }

    fun quarantined(): List<VideoFile> = index?.files?.filter { it.area == Area.HEVC } ?: emptyList()

    /** Pra onde volta um arquivo de .HEVC/ (o 1º nível indica a origem). */
    private fun restoreTarget(f: VideoFile): Pair<Area, String> {
        val first = f.rel.substringBefore('/')
        val rest = f.rel.substringAfter('/', "")
        return when {
            rest.isEmpty() -> Area.VIDEOS to f.rel
            first == Area.ARQUIVO.root -> Area.ARQUIVO to rest
            first == Area.VIDEOS.root -> Area.VIDEOS to rest
            else -> Area.VIDEOS to f.rel
        }
    }

    fun restoreHevc(cancelled: Cancelled, log: Log): Int {
        var ok = 0
        for (f in quarantined()) {
            if (cancelled()) break
            val (area, rel) = restoreTarget(f)
            fs.mkdirs(smbPath(area, parentRel(rel)))
            if (tryMove(smbPath(Area.HEVC, f.rel), smbPath(area, rel))) {
                ok++
                log("🔓 $rel… ok")
                updateIndex { list, dirs ->
                    list.remove(f)
                    list += f.copy(area = area, rel = rel)
                    addDirChain(dirs, area, parentRel(rel))
                }
                pruneUp(Area.HEVC, f.parent)
            } else {
                log("🔓 $rel… falhou")
            }
        }
        saveIndex()
        return ok
    }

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

    fun applyFix(plan: List<RenamePlan>, log: Log): Int {
        val map = loadRenameMap()
        var ok = 0
        for (p in plan) {
            if (tryMove(p.oldPath, p.newPath)) {
                map[pcPathOf(p.newPath)] = pcPathOf(p.oldPath)
                val (a, oldRel) = areaRelOf(p.oldPath)!!
                renamePrefixInIndex(a, oldRel, areaRelOf(p.newPath)!!.second)
                log("📝 ${p.oldName} → ${p.newName}… ok")
                ok++
            } else {
                log("📝 ${p.oldName} → ${p.newName}… falhou")
            }
        }
        if (ok > 0) saveRenameMap(map)
        saveIndex()
        return ok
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
     * Desfaz renomeações, das mais rasas pras mais fundas. A existência é checada
     * na hora (restaurar a pasta-pai pode "ressuscitar" o caminho de uma filha).
     */
    fun applyUnfix(log: Log): Int {
        val map = loadRenameMap()
        val ordered = map.entries.sortedBy { depthOf(it.key) }.map { it.key to it.value }
        var ok = 0
        for ((newPc, oldPc) in ordered) {
            val n = sharePathOfPc(newPc)
            val o = sharePathOfPc(oldPc)
            if (!fs.exists(n)) continue
            if (tryMove(n, o)) {
                map.remove(newPc)
                areaRelOf(n)?.let { (a, nr) -> areaRelOf(o)?.let { renamePrefixInIndex(a, nr, it.second) } }
                log("📝 ${baseName(n)} → ${baseName(o)}… ok")
                ok++
            } else {
                log("📝 ${baseName(n)} → ${baseName(o)}… falhou")
            }
        }
        saveRenameMap(map)
        saveIndex()
        return ok
    }

    fun clearRenameMap() = saveRenameMap(emptyMap())

    // ── Reset ────────────────────────────────────────────────────

    /** Reset completo: desfaz renomeações, restaura HEVC e move tudo de .Arquivo/ pra Videos/. */
    fun resetAll(cancelled: Cancelled, log: Log) {
        log("[1/3] Restaurando nomes…")
        val n = applyUnfix { log("   $it") }
        log("   ✔ $n nome(s) restaurado(s)")

        log("[2/3] Restaurando HEVC…")
        val h = restoreHevc(cancelled) { log("   $it") }
        log("   ✔ $h arquivo(s) restaurado(s)")

        log("[3/3] Movendo .Arquivo/ → Videos/…")
        var series = 0
        var merged = 0
        for (e in fs.listOrNull(Area.ARQUIVO.root).orEmpty().sortedBy { it.name.lowercase() }) {
            if (cancelled()) break
            val src = smbPath(Area.ARQUIVO, e.name)
            val dest = smbPath(Area.VIDEOS, e.name)
            if (e.isDir) {
                if (!fs.exists(dest)) {
                    val ok = tryMove(src, dest)
                    log("   📂 ${e.name}… ${if (ok) "ok" else "falhou"}")
                    if (ok) series++
                } else {
                    val m = mergeMoveTree(src, dest)
                    log("   📂 ${e.name} (mesclando)… $m arquivo(s)")
                    merged += m
                    if (m > 0) series++
                }
            } else if (isVideo(e.name) && !fs.exists(dest)) {
                if (tryMove(src, dest)) merged++
            }
        }
        log("   ✔ $series série(s), $merged arquivo(s) mesclado(s)")
    }

    // ── Info ─────────────────────────────────────────────────────

    fun info(): List<String> {
        val idx = index ?: return listOf("Sem dados — faça um scan.")
        val out = ArrayList<String>()
        for (area in Area.entries) {
            val files = idx.files.filter { it.area == area }
            if (files.isEmpty()) {
                out += "${area.root}/ — vazio"
                out += ""
                continue
            }
            val mb = files.sumOf { it.size } / (1024.0 * 1024.0)
            out += "${area.root}/ — ${files.size} vídeo(s), ${"%,.0f".format(mb)} MB"
            files.groupingBy { it.rel.substringBefore('/').let { t -> if (t == it.rel) "(raiz)" else t } }
                .eachCount().toSortedMap(String.CASE_INSENSITIVE_ORDER)
                .forEach { (folder, c) -> out += "   $folder: $c arquivo(s)" }
            out += ""
        }
        val map = loadRenameMap()
        renameMap = map
        if (map.isNotEmpty()) {
            out += "Renomeações ativas:"
            map.forEach { (newPc, oldPc) ->
                val ok = if (fs.exists(sharePathOfPc(newPc))) "✔" else "✘"
                out += "   $ok ${baseName(oldPc)} → ${baseName(newPc)}"
            }
        }
        return out
    }
}

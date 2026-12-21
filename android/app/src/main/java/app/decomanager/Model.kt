package app.decomanager

import org.json.JSONArray
import org.json.JSONObject

/**
 * Pastas na raiz do compartilhamento — mesmas do deco-manager.py:
 *   Videos/    → visível pro DLNA (ativo)
 *   .Arquivo/  → oculto
 */
enum class Area(val root: String) {
    VIDEOS("Videos"),
    ARQUIVO(".Arquivo");

    companion object {
        fun fromRoot(root: String): Area? = entries.firstOrNull { it.root == root }
    }
}

val VIDEO_EXTS = setOf("mkv", "avi", "mp4", "ts", "wmv", "flv", "mov", "m4v", "mpg", "mpeg", "vob")

/** Caracteres que podem travar o indexador DLNA em nomes de pasta. */
val PROBLEM_CHARS = Regex("""[()\[\]{}!@#$%^&+=]""")

/** Ponto de montagem usado pelo script no PC: o mapa de renomeações guarda caminhos nesse formato. */
const val PC_MOUNT = "/mnt/deco"
const val RENAME_MAP_FILE = ".deco-manager-renames.json"

/** Padrões vêm do .env na hora do build (BuildConfig); o usuário pode alterar na tela de Configurações. */
data class ServerConfig(
    val host: String = BuildConfig.DECO_HOST,
    val share: String = BuildConfig.DECO_SHARE,
    val user: String = "",
    val password: String = "",
    val maxVideos: Int = BuildConfig.DECO_MAX_VIDEOS,
) {
    val cacheKey get() = "$host/$share"
    val isComplete get() = host.isNotBlank() && share.isNotBlank()
}

// ── Helpers de caminho ─────────────────────────────────────────
// "rel" = caminho relativo à raiz de uma Area, separado por '/'.
// "share path" = caminho relativo à raiz do compartilhamento SMB, separado por '\'.

fun extOf(name: String) = name.substringAfterLast('.', "").lowercase()
fun isVideo(name: String) = extOf(name) in VIDEO_EXTS
/** Vídeo que o DLNA do Deco enxerga: extensão de vídeo e nenhum trecho do caminho oculto
 *  (o Deco ignora `.x.mkv`, `._x.mkv` do macOS e pastas `.x/`). Só esses entram no índice. */
fun isIndexedVideo(rel: String) = isVideo(rel.substringAfterLast('/')) && rel.split('/').none { it.startsWith('.') }
fun joinRel(a: String, b: String) = if (a.isEmpty()) b else "$a/$b"
fun parentRel(r: String) = r.substringBeforeLast('/', "")
fun baseName(r: String) = r.substringAfterLast('/').substringAfterLast('\\')
fun depthOf(p: String) = if (p.isEmpty()) 0 else p.count { it == '/' || it == '\\' } + 1

fun smbPath(area: Area, rel: String) =
    if (rel.isEmpty()) area.root else area.root + "\\" + rel.replace('/', '\\')

fun parentShare(p: String) = p.substringBeforeLast('\\', "")
fun pcPathOf(sharePath: String) = "$PC_MOUNT/" + sharePath.replace('\\', '/')
fun sharePathOfPc(pc: String) = pc.removePrefix("$PC_MOUNT/").replace('/', '\\')

/** Converte um share path em (Area, rel), se estiver dentro de uma das áreas conhecidas. */
fun areaRelOf(sharePath: String): Pair<Area, String>? {
    val norm = sharePath.replace('\\', '/')
    val area = Area.fromRoot(norm.substringBefore('/')) ?: return null
    val rel = if ('/' in norm) norm.substringAfter('/') else ""
    return area to rel
}

fun cleanFolderName(name: String): String {
    var cleaned = PROBLEM_CHARS.replace(name, "")
    cleaned = cleaned.replace(Regex("""\s+"""), " ").trim()
    cleaned = cleaned.trim('.', ' ')
    return cleaned.ifEmpty { name }
}

// ── Índice em memória ──────────────────────────────────────────

data class VideoFile(val area: Area, val rel: String, val size: Long, val mtime: Long) {
    val parent get() = parentRel(rel)
    val name get() = baseName(rel)
}

data class DirRef(val area: Area, val rel: String)

data class LevelItem(
    val name: String,
    val active: Int,
    val inactive: Int,
    val isLoose: Boolean,
) {
    val total get() = active + inactive
    val fullyActive get() = inactive == 0 && active > 0
    val partial get() = active > 0 && inactive > 0
}

data class MediaIndex(
    val files: List<VideoFile>,
    val dirs: Set<DirRef>,
    val scannedAt: Long,
) {
    fun count(area: Area) = files.count { it.area == area }

    /**
     * Conteúdo de um nível, mesclando Videos/ e .Arquivo/ (igual ao scan_dir_level do script).
     * Só aparecem pastas que têm vídeos; nomes ocultos (".x") são ignorados.
     */
    fun level(path: String): List<LevelItem> {
        val prefix = if (path.isEmpty()) "" else "$path/"
        val dirs = HashMap<String, IntArray>()
        var looseActive = 0
        var looseInactive = 0
        for (f in files) {
            if (!f.rel.startsWith(prefix)) continue
            val rest = f.rel.substring(prefix.length)
            val slash = rest.indexOf('/')
            val active = f.area == Area.VIDEOS
            if (slash < 0) {
                if (rest.startsWith('.')) continue
                if (active) looseActive++ else looseInactive++
            } else {
                val name = rest.substring(0, slash)
                if (name.startsWith('.')) continue
                val c = dirs.getOrPut(name) { IntArray(2) }
                if (active) c[0]++ else c[1]++
            }
        }
        val items = dirs.map { (n, c) -> LevelItem(n, c[0], c[1], false) }
            .sortedBy { it.name.lowercase() }
            .toMutableList()
        if (looseActive + looseInactive > 0) {
            items += LevelItem(LOOSE_NAME, looseActive, looseInactive, true)
        }
        return items
    }

    /** Vídeos soltos de um nível (as duas áreas), na mesma regra do level(): ocultos (".x") ficam de fora. */
    fun looseFiles(path: String): List<VideoFile> =
        files.filter { it.parent == path && !it.name.startsWith('.') }
            .sortedBy { it.name.lowercase() }

    fun toJson(): String {
        val o = JSONObject()
        o.put("scannedAt", scannedAt)
        val fa = JSONArray()
        for (f in files) fa.put(JSONArray().put(f.area.ordinal).put(f.rel).put(f.size).put(f.mtime))
        o.put("files", fa)
        val da = JSONArray()
        for (d in dirs) da.put(JSONArray().put(d.area.ordinal).put(d.rel))
        o.put("dirs", da)
        return o.toString()
    }

    companion object {
        const val LOOSE_NAME = "(arquivos soltos)"

        fun fromJson(s: String): MediaIndex {
            val o = JSONObject(s)
            val areas = Area.entries
            val fa = o.getJSONArray("files")
            val files = ArrayList<VideoFile>(fa.length())
            for (i in 0 until fa.length()) {
                val a = fa.getJSONArray(i)
                files += VideoFile(areas[a.getInt(0)], a.getString(1), a.getLong(2), a.getLong(3))
            }
            val da = o.getJSONArray("dirs")
            val dirs = HashSet<DirRef>(da.length())
            for (i in 0 until da.length()) {
                val a = da.getJSONArray(i)
                dirs += DirRef(areas[a.getInt(0)], a.getString(1))
            }
            return MediaIndex(files, dirs, o.getLong("scannedAt"))
        }
    }
}

private val PT_BR = java.util.Locale.forLanguageTag("pt-BR")

/** Tamanho em GB (ou MB, se pequeno), no formato brasileiro. */
fun humanSize(bytes: Long): String {
    val gb = bytes / (1024.0 * 1024.0 * 1024.0)
    return if (gb >= 1) String.format(PT_BR, "%.1f GB", gb)
    else String.format(PT_BR, "%.0f MB", bytes / (1024.0 * 1024.0))
}

/** Número com separador de milhar brasileiro (5.600). */
fun fmtCount(n: Int): String = String.format(PT_BR, "%,d", n)

package app.decomanager

import com.hierynomus.mserref.NtStatus
import com.hierynomus.msdtyp.AccessMask
import com.hierynomus.msfscc.FileAttributes
import com.hierynomus.mssmb2.SMB2CreateDisposition
import com.hierynomus.mssmb2.SMB2ShareAccess
import com.hierynomus.mssmb2.SMBApiException
import com.hierynomus.security.bc.BCSecurityProvider
import com.hierynomus.smbj.SMBClient
import com.hierynomus.smbj.SmbConfig
import com.hierynomus.smbj.auth.AuthenticationContext
import com.hierynomus.smbj.connection.Connection
import com.hierynomus.smbj.session.Session
import com.hierynomus.smbj.share.DiskShare
import java.io.Closeable
import java.util.EnumSet
import java.util.concurrent.TimeUnit
import com.hierynomus.smbj.share.File as SmbFile

/**
 * Acesso ao compartilhamento SMB do Deco. Todos os caminhos são relativos à raiz
 * do compartilhamento e usam '\' como separador.
 * Todas as chamadas são bloqueantes: use fora da main thread.
 */
class SmbFs(private val cfg: ServerConfig) : Closeable {

    data class Entry(val name: String, val isDir: Boolean, val size: Long, val mtime: Long)

    class Reader internal constructor(private val f: SmbFile, val size: Long) {
        fun read(offset: Long, length: Int): ByteArray {
            if (offset >= size || length <= 0) return ByteArray(0)
            val len = minOf(length.toLong(), size - offset).toInt()
            val buf = ByteArray(len)
            var total = 0
            while (total < len) {
                val n = f.read(buf, offset + total, total, len - total)
                if (n <= 0) break
                total += n
            }
            return if (total == len) buf else buf.copyOf(total)
        }
    }

    private val client = SMBClient(
        SmbConfig.builder()
            .withSecurityProvider(BCSecurityProvider())
            .withTimeout(30, TimeUnit.SECONDS)
            .withSoTimeout(60, TimeUnit.SECONDS)
            .build()
    )
    private var connection: Connection? = null
    private var session: Session? = null
    private var share: DiskShare? = null

    @Synchronized
    private fun share(): DiskShare {
        share?.let { if (it.isConnected) return it }
        disconnect()
        val conn = client.connect(cfg.host)
        connection = conn
        val sess = if (cfg.user.isBlank()) {
            try {
                conn.authenticate(AuthenticationContext.guest())
            } catch (e: Exception) {
                conn.authenticate(AuthenticationContext.anonymous())
            }
        } else {
            val user = cfg.user.substringAfter('\\')
            val domain = if ('\\' in cfg.user) cfg.user.substringBefore('\\') else ""
            conn.authenticate(AuthenticationContext(user, cfg.password.toCharArray(), domain))
        }
        session = sess
        val s = sess.connectShare(cfg.share) as? DiskShare
            ?: throw IllegalStateException("'${cfg.share}' não é um compartilhamento de disco")
        share = s
        return s
    }

    /** Executa a operação; se a conexão caiu (não um erro do servidor), reconecta e tenta uma vez mais. */
    private fun <T> op(block: (DiskShare) -> T): T = try {
        block(share())
    } catch (e: SMBApiException) {
        throw e
    } catch (e: Exception) {
        disconnect()
        block(share())
    }

    fun connect() {
        op { it.isConnected }
    }

    fun list(path: String): List<Entry> = op { s ->
        s.list(path).asSequence()
            .filter { it.fileName != "." && it.fileName != ".." }
            .map {
                Entry(
                    name = it.fileName,
                    isDir = (it.fileAttributes and FileAttributes.FILE_ATTRIBUTE_DIRECTORY.value) != 0L,
                    size = it.endOfFile,
                    mtime = it.lastWriteTime.toEpochMillis(),
                )
            }
            .toList()
    }

    fun listOrNull(path: String): List<Entry>? = try {
        list(path)
    } catch (e: SMBApiException) {
        null
    }

    fun exists(path: String): Boolean = try {
        op { it.getFileInformation(path) }
        true
    } catch (e: SMBApiException) {
        false
    }

    fun isDir(path: String): Boolean = try {
        op { it.getFileInformation(path).standardInformation.isDirectory }
    } catch (e: SMBApiException) {
        false
    }

    fun mkdirs(path: String) {
        var cur = ""
        for (seg in path.split('\\').filter { it.isNotEmpty() }) {
            cur = if (cur.isEmpty()) seg else "$cur\\$seg"
            if (!exists(cur)) op { it.mkdir(cur) }
        }
    }

    /** Move/renomeia dentro do compartilhamento (feito no próprio Deco, sem copiar dados). Não sobrescreve. */
    fun move(src: String, dest: String) {
        op { s ->
            s.open(
                src,
                EnumSet.of(AccessMask.DELETE, AccessMask.FILE_READ_ATTRIBUTES, AccessMask.SYNCHRONIZE),
                null,
                SMB2ShareAccess.ALL,
                SMB2CreateDisposition.FILE_OPEN,
                null,
            ).use { it.rename(dest, false) }
        }
    }

    fun rm(path: String) = op { it.rm(path) }
    fun rmdir(path: String) = op { it.rmdir(path, false) }

    fun <T> withReader(path: String, block: (Reader) -> T): T = op { s ->
        s.openFile(
            path,
            EnumSet.of(AccessMask.GENERIC_READ),
            null,
            SMB2ShareAccess.ALL,
            SMB2CreateDisposition.FILE_OPEN,
            null,
        ).use { f -> block(Reader(f, f.fileInformation.standardInformation.endOfFile)) }
    }

    fun readText(path: String): String? {
        if (!exists(path)) return null
        return withReader(path) { r -> String(r.read(0, r.size.toInt()), Charsets.UTF_8) }
    }

    fun writeText(path: String, text: String) {
        val bytes = text.toByteArray(Charsets.UTF_8)
        op { s ->
            s.openFile(
                path,
                EnumSet.of(AccessMask.GENERIC_WRITE),
                null,
                SMB2ShareAccess.ALL,
                SMB2CreateDisposition.FILE_OVERWRITE_IF,
                null,
            ).use { it.write(bytes, 0L) }
        }
    }

    @Synchronized
    private fun disconnect() {
        runCatching { share?.close() }
        runCatching { session?.close() }
        runCatching { connection?.close() }
        share = null
        session = null
        connection = null
    }

    override fun close() {
        disconnect()
        runCatching { client.close() }
    }
}

/** Motivo legível de uma falha de SMB, para mostrar ao lado do item que falhou. */
fun smbReason(e: Throwable): String {
    if (e is SMBApiException) {
        return when (e.status) {
            NtStatus.STATUS_SHARING_VIOLATION -> "Em uso no Deco (alguém assistindo?)"
            NtStatus.STATUS_ACCESS_DENIED -> "Sem permissão no compartilhamento"
            NtStatus.STATUS_OBJECT_NAME_COLLISION -> "Já existe um item com esse nome no destino"
            NtStatus.STATUS_OBJECT_NAME_NOT_FOUND, NtStatus.STATUS_OBJECT_PATH_NOT_FOUND -> "Não encontrado no HD (rode um novo scan)"
            NtStatus.STATUS_DISK_FULL -> "HD cheio"
            else -> e.status.name
        }
    }
    var c: Throwable? = e
    while (c != null) {
        if (c is java.io.IOException && c !is SMBApiException) return "Conexão com o Deco caiu"
        c = c.cause
    }
    return e.message ?: e.toString()
}

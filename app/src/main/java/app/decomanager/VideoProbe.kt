package app.decomanager

/**
 * Detecta se o vídeo principal é HEVC lendo só o cabeçalho do arquivo pela rede
 * (substitui o ffprobe do script, que não existe no Android).
 *  - MKV: procura o CodecID "V_MPEGH/ISO/HEVC" no início do arquivo
 *  - MP4/M4V: localiza a caixa "moov" (início ou fim) e procura hvc1/hev1/dvh1/dvhe
 *  - TS: lê PAT → PMT e procura stream_type 0x24 (HEVC)
 */
/** Leitura aleatória de bytes (SMB no app, arquivo local nos testes). */
interface ByteReader {
    val size: Long
    fun read(offset: Long, length: Int): ByteArray
}

object VideoProbe {

    fun isHevc(name: String, r: ByteReader): Boolean = when (extOf(name)) {
        "mkv" -> mkv(r)
        "mp4", "m4v" -> mp4(r)
        "ts" -> ts(r)
        else -> false
    }

    private val MKV_HEVC = "V_MPEGH/ISO/HEVC".toByteArray()
    private val MKV_OTHER = listOf(
        "V_MPEG4/ISO/", "V_VP9", "V_VP8", "V_AV1", "V_MPEG2", "V_MPEG1",
        "V_MS/VFW/FOURCC", "V_THEORA", "V_REAL/", "V_QUICKTIME", "V_PRORES",
    ).map { it.toByteArray() }

    private fun mkv(r: ByteReader): Boolean {
        for (len in intArrayOf(64 shl 10, 1 shl 20, 4 shl 20)) {
            val buf = r.read(0, len)
            if (indexOf(buf, MKV_HEVC) >= 0) return true
            if (MKV_OTHER.any { indexOf(buf, it) >= 0 }) return false
            if (buf.size < len) return false
        }
        return false
    }

    private val MP4_HEVC = listOf("hvc1", "hev1", "dvh1", "dvhe").map { it.toByteArray() }

    private fun mp4(r: ByteReader): Boolean {
        var pos = 0L
        var guard = 0
        while (pos + 8 <= r.size && guard++ < 128) {
            val h = r.read(pos, 16)
            if (h.size < 8) return false
            var size = u32(h, 0)
            val type = String(h, 4, 4, Charsets.ISO_8859_1)
            var hdr = 8
            when (size) {
                1L -> { if (h.size < 16) return false; size = u64(h, 8); hdr = 16 }
                0L -> size = r.size - pos
            }
            if (size < hdr) return false
            if (type == "moov") {
                val moov = r.read(pos, minOf(size, 16L shl 20).toInt())
                return MP4_HEVC.any { indexOf(moov, it) >= 0 }
            }
            pos += size
        }
        return false
    }

    private fun ts(r: ByteReader): Boolean {
        val buf = r.read(0, 2 shl 20)
        val pk = 188
        var start = -1
        for (i in 0 until minOf(pk, buf.size)) {
            if (i + 2 * pk < buf.size && buf[i] == 0x47.toByte() &&
                buf[i + pk] == 0x47.toByte() && buf[i + 2 * pk] == 0x47.toByte()
            ) { start = i; break }
        }
        if (start < 0) return false

        var pmtPid = -1
        var i = start
        while (i + pk <= buf.size) {
            val b1 = buf[i + 1].toInt() and 0xff
            val b2 = buf[i + 2].toInt() and 0xff
            val b3 = buf[i + 3].toInt() and 0xff
            val pid = ((b1 and 0x1f) shl 8) or b2
            val pusi = (b1 and 0x40) != 0
            val afc = (b3 shr 4) and 3
            var p = i + 4
            if (afc == 2 || afc == 3) p += 1 + (buf[p].toInt() and 0xff)
            if (pusi && (afc == 1 || afc == 3) && p < i + pk) {
                val s = p + 1 + (buf[p].toInt() and 0xff) // pointer_field
                val end = i + pk
                if (pid == 0 && pmtPid < 0 && s + 8 < end && buf[s].toInt() == 0x00) {
                    val secLen = ((buf[s + 1].toInt() and 0x0f) shl 8) or (buf[s + 2].toInt() and 0xff)
                    var j = s + 8
                    val stop = minOf(s + 3 + secLen - 4, end)
                    while (j + 4 <= stop) {
                        val prog = ((buf[j].toInt() and 0xff) shl 8) or (buf[j + 1].toInt() and 0xff)
                        val ppid = ((buf[j + 2].toInt() and 0x1f) shl 8) or (buf[j + 3].toInt() and 0xff)
                        if (prog != 0) { pmtPid = ppid; break }
                        j += 4
                    }
                } else if (pid == pmtPid && s + 12 < end && buf[s].toInt() == 0x02) {
                    val secLen = ((buf[s + 1].toInt() and 0x0f) shl 8) or (buf[s + 2].toInt() and 0xff)
                    val progInfoLen = ((buf[s + 10].toInt() and 0x0f) shl 8) or (buf[s + 11].toInt() and 0xff)
                    var j = s + 12 + progInfoLen
                    val stop = minOf(s + 3 + secLen - 4, end)
                    while (j + 5 <= stop) {
                        val streamType = buf[j].toInt() and 0xff
                        if (streamType == 0x24) return true
                        val esLen = ((buf[j + 3].toInt() and 0x0f) shl 8) or (buf[j + 4].toInt() and 0xff)
                        j += 5 + esLen
                    }
                    return false
                }
            }
            i += pk
        }
        return false
    }

    private fun u32(b: ByteArray, o: Int): Long =
        ((b[o].toLong() and 0xff) shl 24) or ((b[o + 1].toLong() and 0xff) shl 16) or
            ((b[o + 2].toLong() and 0xff) shl 8) or (b[o + 3].toLong() and 0xff)

    private fun u64(b: ByteArray, o: Int): Long = (u32(b, o) shl 32) or u32(b, o + 4)

    private fun indexOf(hay: ByteArray, needle: ByteArray): Int {
        if (needle.isEmpty() || hay.size < needle.size) return -1
        val first = needle[0]
        outer@ for (i in 0..hay.size - needle.size) {
            if (hay[i] != first) continue
            for (k in 1 until needle.size) if (hay[i + k] != needle[k]) continue@outer
            return i
        }
        return -1
    }
}

package app.decomanager

import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.io.RandomAccessFile

class LogicTest {

    private class FileReader(f: File) : ByteReader {
        private val raf = RandomAccessFile(f, "r")
        override val size = raf.length()
        override fun read(offset: Long, length: Int): ByteArray {
            val n = minOf(length.toLong(), size - offset).toInt().coerceAtLeast(0)
            val b = ByteArray(n); raf.seek(offset); raf.readFully(b); return b
        }
    }

    /** Compara o VideoProbe com o resultado do ffprobe (nome do arquivo começa com o codec). */
    @Test
    fun probeMatchesFfprobe() {
        val dir = System.getenv("CLIPS_DIR")?.let(::File)
        assumeTrue(dir != null && dir.isDirectory)
        val files = dir!!.listFiles()!!.filter { extOf(it.name) in PROBE_EXTS }.sorted()
        assumeTrue(files.isNotEmpty())
        for (f in files) {
            val expected = f.name.startsWith("hevc")
            val got = VideoProbe.isHevc(f.name, FileReader(f))
            println("${f.name}: hevc=$got")
            assertEquals(f.name, expected, got)
        }
    }

    @Test
    fun cleanFolderNameMatchesScript() {
        assertEquals("Show 2020", cleanFolderName("Show (2020)"))
        assertEquals("Anime Sub", cleanFolderName("[Anime] Sub!"))
        assertEquals("A B", cleanFolderName("A  +  B"))
        assertEquals("x", cleanFolderName("..x.."))
        assertEquals("()", cleanFolderName("()"))   // vazio → mantém original
    }

    @Test
    fun levelMergesActiveAndArchive() {
        val idx = MediaIndex(
            files = listOf(
                VideoFile(Area.VIDEOS, "Serie A/S01/e1.mkv", 1, 0),
                VideoFile(Area.VIDEOS, "Serie A/S01/e2.mkv", 1, 0),
                VideoFile(Area.ARQUIVO, "Serie A/S02/e1.mkv", 1, 0),
                VideoFile(Area.ARQUIVO, "Serie B/e1.mkv", 1, 0),
                VideoFile(Area.VIDEOS, "filme.mp4", 1, 0),
                VideoFile(Area.VIDEOS, ".oculta/x.mkv", 1, 0),
                VideoFile(Area.HEVC, "Videos/Serie C/e1.mkv", 1, 0),
            ),
            dirs = emptySet(), scannedAt = 0,
        )
        val root = idx.level("")
        assertEquals(listOf("Serie A", "Serie B", MediaIndex.LOOSE_NAME), root.map { it.name })
        assertEquals(2, root[0].active); assertEquals(1, root[0].inactive)
        assertEquals(true, root[0].partial)
        assertEquals(false, root[1].fullyActive)
        assertEquals(true, root[2].isLoose)
        val a = idx.level("Serie A")
        assertEquals(listOf("S01", "S02"), a.map { it.name })
        assertEquals(true, a[0].fullyActive)
    }

    @Test
    fun pathConversionsMatchScriptFormat() {
        val share = smbPath(Area.ARQUIVO, "Serie/S01")
        assertEquals(".Arquivo\\Serie\\S01", share)
        assertEquals("/mnt/deco/.Arquivo/Serie/S01", pcPathOf(share))
        assertEquals(share, sharePathOfPc("/mnt/deco/.Arquivo/Serie/S01"))
        assertEquals(Area.ARQUIVO to "Serie/S01", areaRelOf(share))
        assertEquals(Area.VIDEOS to "", areaRelOf("Videos"))
    }
}

package app.decomanager

import org.junit.Assert.assertEquals
import org.junit.Test

class LogicTest {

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

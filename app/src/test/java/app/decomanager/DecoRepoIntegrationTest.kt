package app.decomanager

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.nio.file.Files

/**
 * Fluxo completo com uma série falsa "zz-teste-app" (criada pelo script de teste em .Arquivo/):
 *   .Arquivo/zz-teste-app/S01/{ep1 h264, ep2 hevc}.mkv
 *   .Arquivo/zz-teste-app/S02/ep3.mkv
 */
class DecoRepoIntegrationTest {
    private val T = "zz-teste-app"

    @Test
    fun fullFlowOnDummySeries() {
        assumeTrue(System.getenv("DECO_IT") == "1")
        val cfg = ServerConfig()
        val fs = SmbFs(cfg)
        val repo = DecoRepo(fs, cfg, Files.createTempDirectory("deco").toFile())
        val log: Log = { println("   $it") }

        fun item(path: String, name: String) = repo.index!!.level(path).first { it.name == name }

        repo.fullScan({ false }) {}
        val before = repo.index!!.count(Area.VIDEOS)
        var t = item("", T)
        println("inicial: $t")
        assertEquals(0, t.active); assertEquals(3, t.inactive)

        // A) ativa só S01 → parcial
        assertTrue(repo.moveItem(T, item(T, "S01"), activate = true))
        t = item("", T)
        println("após ativar S01: $t")
        assertTrue(t.partial); assertEquals(2, t.active)
        assertEquals(before + 2, repo.index!!.count(Area.VIDEOS))

        // B) ativa a série inteira → destino já existe → mescla
        assertTrue(repo.moveItem("", t, activate = true))
        t = item("", T)
        println("após ativar tudo (mescla): $t")
        assertTrue(t.fullyActive); assertEquals(3, t.active)
        assertFalse("sobra em .Arquivo", fs.exists(smbPath(Area.ARQUIVO, T)))

        // C) quarentena do ep2 (HEVC) e restauração
        val ep2 = repo.index!!.files.first { it.area == Area.VIDEOS && it.rel == "$T/S01/ep2.mkv" }
        val found = fs.withReader(smbPath(ep2.area, ep2.rel)) { VideoProbe.isHevc(ep2.name, it) }
        assertTrue("ep2 deveria ser HEVC", found)
        assertEquals(1, repo.quarantine(listOf(ep2), { false }, log))
        assertTrue(fs.exists(smbPath(Area.HEVC, "Videos/$T/S01/ep2.mkv")))
        assertEquals(2, item("", T).active)
        assertEquals(1, repo.restoreHevc({ false }, log))
        assertEquals(3, item("", T).active)

        // D) desativa → volta pra .Arquivo
        assertTrue(repo.moveItem("", item("", T), activate = false))
        t = item("", T)
        println("após desativar: $t")
        assertEquals(0, t.active); assertEquals(3, t.inactive)
        assertFalse(fs.exists(smbPath(Area.VIDEOS, T)))
        assertEquals(before, repo.index!!.count(Area.VIDEOS))

        // Índice incremental == scan do zero?
        val incremental = repo.index!!.files.map { it.area to it.rel }.toSet()
        repo.fullScan({ false }) {}
        val fresh = repo.index!!.files.map { it.area to it.rel }.toSet()
        assertEquals(fresh, incremental)
        println("índice incremental confere com scan completo (${fresh.size} vídeos)")
        fs.close()
    }
}

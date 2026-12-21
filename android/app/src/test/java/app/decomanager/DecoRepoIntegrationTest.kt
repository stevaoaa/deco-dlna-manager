package app.decomanager

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.nio.file.Files

/**
 * Fluxo completo com uma série falsa "zz-teste-app" (criada pelo script de teste em .Arquivo/):
 *   .Arquivo/zz-teste-app/S01/{ep1,ep2}.mkv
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

        // C) desativa → volta pra .Arquivo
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

    /** Renomear e desfazer na série falsa; o mapa de renomeações tem que voltar exatamente ao que era. */
    @Test
    fun renameAndUndoOnDummySeries() {
        assumeTrue(System.getenv("DECO_IT") == "1")
        val cfg = ServerConfig()
        val fs = SmbFs(cfg)
        val repo = DecoRepo(fs, cfg, Files.createTempDirectory("deco").toFile())
        val mapBefore = fs.readText(RENAME_MAP_FILE)
        val old = smbPath(Area.ARQUIVO, "$T/S02")
        val new = smbPath(Area.ARQUIVO, "$T/S02-renomeada")
        try {
            repo.fullScan({ false }) {}
            assertTrue(repo.fixOne(DecoRepo.RenamePlan(old, new)))
            assertTrue(fs.exists(new)); assertFalse(fs.exists(old))
            assertEquals(pcPathOf(old), repo.renameMap[pcPathOf(new)])
            assertTrue(repo.index!!.level(T).any { it.name == "S02-renomeada" })

            val entry = repo.planUnfix().first { it.newPath == new }
            assertTrue(repo.unfixOne(entry))
            assertTrue(fs.exists(old)); assertFalse(fs.exists(new))
            assertFalse(repo.renameMap.containsKey(pcPathOf(new)))

            // Desfazer de novo falha com motivo, sem mexer em nada.
            assertFalse(repo.unfixOne(entry))
            println("motivo da falha esperada: ${repo.lastError}")
        } finally {
            if (fs.exists(new) && !fs.exists(old)) fs.move(new, old)
            // Deixa o mapa exatamente como estava (inclusive inexistente).
            when {
                mapBefore == null -> if (fs.exists(RENAME_MAP_FILE)) fs.rm(RENAME_MAP_FILE)
                fs.readText(RENAME_MAP_FILE) != mapBefore -> fs.writeText(RENAME_MAP_FILE, mapBefore)
            }
            assertEquals("mapa de renomeações alterado", mapBefore, fs.readText(RENAME_MAP_FILE))
            fs.close()
        }
    }
}

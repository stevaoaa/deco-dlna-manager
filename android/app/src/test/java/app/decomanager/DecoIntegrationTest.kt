package app.decomanager

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/**
 * Teste contra o Deco real. Só roda com DECO_IT=1.
 * Só leitura, exceto uma pasta temporária .deco-app-test na raiz (criada e apagada).
 */
class DecoIntegrationTest {

    @Test
    fun smbAgainstRealDeco() {
        assumeTrue(System.getenv("DECO_IT") == "1")
        SmbFs(ServerConfig()).use { fs ->
            val t0 = System.currentTimeMillis()
            fs.connect()
            println("conectado (convidado) em ${System.currentTimeMillis() - t0} ms")
            println("raiz: " + fs.list("").map { (if (it.isDir) "[d] " else "") + it.name })

            for (area in Area.entries) {
                val l = fs.listOrNull(area.root)
                println("${area.root}/: ${l?.size ?: "não existe"} entradas")
            }

            // Varredura completa só-leitura (sem prune), pra medir tempo
            val s0 = System.currentTimeMillis()
            var dirs = 0; var vids = 0
            fun walk(p: String) {
                dirs++
                for (e in fs.listOrNull(p).orEmpty()) {
                    if (e.isDir) walk("$p\\${e.name}") else if (isVideo(e.name)) vids++
                }
            }
            for (area in Area.entries) if (fs.exists(area.root)) walk(area.root)
            println("varredura completa: $dirs pastas, $vids vídeos em ${System.currentTimeMillis() - s0} ms")

            // mkdir → move → rmdir numa pasta temporária
            val a = ".deco-app-test\\origem"
            val b = ".deco-app-test\\destino"
            fs.mkdirs(a)
            assertTrue(fs.isDir(a))
            fs.move(a, b)
            assertFalse(fs.exists(a))
            assertTrue(fs.isDir(b))
            fs.rmdir(b)
            fs.rmdir(".deco-app-test")
            assertFalse(fs.exists(".deco-app-test"))
            println("mkdir/move/rmdir OK")
        }
    }
}

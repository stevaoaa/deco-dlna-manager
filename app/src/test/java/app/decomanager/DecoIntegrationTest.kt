package app.decomanager

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/**
 * Teste contra o Deco real. Só roda com DECO_IT=1.
 * Leitura apenas, exceto uma pasta temporária .deco-app-test na raiz (criada e apagada).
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

            // Lê cabeçalhos de até 6 vídeos e mede o tempo
            val sample = ArrayList<String>()
            fun find(p: String, depth: Int) {
                if (sample.size >= 6 || depth > 4) return
                for (e in fs.listOrNull(p).orEmpty()) {
                    if (sample.size >= 6) return
                    val c = "$p\\${e.name}"
                    if (e.isDir) find(c, depth + 1) else if (extOf(e.name) in PROBE_EXTS) sample += c
                }
            }
            find("Videos", 0)
            for (p in sample) {
                val s = System.currentTimeMillis()
                val h = fs.withReader(p) { VideoProbe.isHevc(p, it) }
                println("probe ${System.currentTimeMillis() - s} ms  hevc=$h  $p")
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

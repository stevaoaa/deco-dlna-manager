package app.decomanager.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp

/**
 * Ícones de traço que não existem em material-icons-core (mesmos do protótipo).
 * Evita a dependência material-icons-extended, que é enorme.
 */
object AppIcons {
    val Folder = stroke("Folder", "M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z")
    val File = stroke("File", "M7 3h7l5 5v13H7zM14 3v5h5")
    val Undo = stroke("Undo", "M3 10h10a8 8 0 018 8v2M3 10l6 6m-6-6l6-6")
    val Edit = stroke("Edit", "M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z")
    val Eye = stroke(
        "Eye",
        "M15 12a3 3 0 11-6 0 3 3 0 016 0z",
        "M2.458 12C3.732 7.943 7.523 5 12 5c4.478 0 8.268 2.943 9.542 7-1.274 4.057-5.064 7-9.542 7-4.477 0-8.268-2.943-9.542-7z",
    )
    val EyeOff = stroke(
        "EyeOff",
        "M3 3l18 18M10.6 10.6a2 2 0 002.8 2.8M9.9 5.1A9.8 9.8 0 0112 5c4.5 0 8.3 2.9 9.5 7a10 10 0 01-2.9 4.3M6.2 6.2A10 10 0 002.5 12c1.3 4.1 5 7 9.5 7 1.6 0 3.1-.4 4.4-1",
    )
    val WifiOff = stroke(
        "WifiOff",
        "M3 3l18 18M8.1 16.4a5.5 5.5 0 017.8 0M12 20h.01M5 12.9a10 10 0 015.2-2.7M1.4 9.4A15 15 0 016.3 6.2M17.7 10.8A10 10 0 0119 12.9M14.2 6.4a15 15 0 018.4 3",
    )
    val Server = stroke(
        "Server",
        "M5 12h14M5 12a2 2 0 01-2-2V6a2 2 0 012-2h14a2 2 0 012 2v4a2 2 0 01-2 2M5 12a2 2 0 00-2 2v4a2 2 0 002 2h14a2 2 0 002-2v-4a2 2 0 00-2-2",
    )
    /** Círculo meio preenchido: "parcialmente visível". */
    val Partial: ImageVector = ImageVector.Builder("Partial", 24.dp, 24.dp, 24f, 24f).apply {
        addPath(PathParser().parsePathString("M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z").toNodes(), stroke = SolidColor(Color.Black), strokeLineWidth = 2f)
        addPath(PathParser().parsePathString("M12 3a9 9 0 0 1 0 18z").toNodes(), fill = SolidColor(Color.Black))
    }.build()

    private fun stroke(name: String, vararg paths: String): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            paths.forEach {
                addPath(
                    PathParser().parsePathString(it).toNodes(),
                    stroke = SolidColor(Color.Black),
                    strokeLineWidth = 2f,
                    strokeLineCap = StrokeCap.Round,
                    strokeLineJoin = StrokeJoin.Round,
                )
            }
        }.build()
}

// GERADO por system-design/paleta/gerar.mjs — não editar à mão.
// Sementes: marca #3F6FB0, visível #2E8B57, parcial #D08A00
package app.decomanager.ui.theme

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color

/** Cores de status do app (fora do ColorScheme padrão do Material 3). */
data class StatusColors(
    val visivel: Color,
    val onVisivel: Color,
    val visivelContainer: Color,
    val onVisivelContainer: Color,
    val parcial: Color,
    val onParcial: Color,
    val parcialContainer: Color,
    val onParcialContainer: Color,
)

val LightColors = lightColorScheme(
    primary = Color(0xFF3D5F90),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFD5E3FF),
    onPrimaryContainer = Color(0xFF234777),
    secondary = Color(0xFF555F71),
    onSecondary = Color(0xFFFFFFFF),
    secondaryContainer = Color(0xFFD9E3F8),
    onSecondaryContainer = Color(0xFF3D4758),
    tertiary = Color(0xFF6E5676),
    onTertiary = Color(0xFFFFFFFF),
    tertiaryContainer = Color(0xFFF8D8FE),
    onTertiaryContainer = Color(0xFF553F5D),
    error = Color(0xFFBA1A1A),
    onError = Color(0xFFFFFFFF),
    errorContainer = Color(0xFFFFDAD6),
    onErrorContainer = Color(0xFF93000A),
    background = Color(0xFFF9F9FF),
    onBackground = Color(0xFF191C20),
    surface = Color(0xFFF9F9FF),
    surfaceDim = Color(0xFFD9DAE0),
    surfaceBright = Color(0xFFF9F9FF),
    surfaceVariant = Color(0xFFE0E2EC),
    surfaceTint = Color(0xFF3D5F90),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFF3F3FA),
    surfaceContainer = Color(0xFFEDEDF4),
    surfaceContainerHigh = Color(0xFFE7E8EE),
    surfaceContainerHighest = Color(0xFFE1E2E9),
    onSurface = Color(0xFF191C20),
    onSurfaceVariant = Color(0xFF43474E),
    outline = Color(0xFF74777F),
    outlineVariant = Color(0xFFC4C6CF),
    inverseSurface = Color(0xFF2E3035),
    inverseOnSurface = Color(0xFFF0F0F7),
    inversePrimary = Color(0xFFA7C8FF),
    scrim = Color(0xFF000000),
)

val DarkColors = darkColorScheme(
    primary = Color(0xFFA7C8FF),
    onPrimary = Color(0xFF03305F),
    primaryContainer = Color(0xFF234777),
    onPrimaryContainer = Color(0xFFD5E3FF),
    secondary = Color(0xFFBDC7DC),
    onSecondary = Color(0xFF273141),
    secondaryContainer = Color(0xFF3D4758),
    onSecondaryContainer = Color(0xFFD9E3F8),
    tertiary = Color(0xFFDBBDE2),
    onTertiary = Color(0xFF3E2845),
    tertiaryContainer = Color(0xFF553F5D),
    onTertiaryContainer = Color(0xFFF8D8FE),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF93000A),
    onErrorContainer = Color(0xFFFFDAD6),
    background = Color(0xFF111318),
    onBackground = Color(0xFFE1E2E9),
    surface = Color(0xFF111318),
    surfaceDim = Color(0xFF111318),
    surfaceBright = Color(0xFF37393E),
    surfaceVariant = Color(0xFF43474E),
    surfaceTint = Color(0xFFA7C8FF),
    surfaceContainerLowest = Color(0xFF0C0E13),
    surfaceContainerLow = Color(0xFF191C20),
    surfaceContainer = Color(0xFF1D2024),
    surfaceContainerHigh = Color(0xFF282A2F),
    surfaceContainerHighest = Color(0xFF32353A),
    onSurface = Color(0xFFE1E2E9),
    onSurfaceVariant = Color(0xFFC4C6CF),
    outline = Color(0xFF8D9199),
    outlineVariant = Color(0xFF43474E),
    inverseSurface = Color(0xFFE1E2E9),
    inverseOnSurface = Color(0xFF2E3035),
    inversePrimary = Color(0xFF3D5F90),
    scrim = Color(0xFF000000),
)

val LightStatus = StatusColors(
    visivel = Color(0xFF006C53),
    onVisivel = Color(0xFFFFFFFF),
    visivelContainer = Color(0xFFBFECD9),
    onVisivelContainer = Color(0xFF002117),
    parcial = Color(0xFF904D00),
    onParcial = Color(0xFFFFFFFF),
    parcialContainer = Color(0xFFFFDCC2),
    onParcialContainer = Color(0xFF2E1500),
)

val DarkStatus = StatusColors(
    visivel = Color(0xFF63DBB5),
    onVisivel = Color(0xFF00382A),
    visivelContainer = Color(0xFF254E40),
    onVisivelContainer = Color(0xFF81F8D0),
    parcial = Color(0xFFFFB77C),
    onParcial = Color(0xFF4D2700),
    parcialContainer = Color(0xFF623F20),
    onParcialContainer = Color(0xFFFFDCC2),
)

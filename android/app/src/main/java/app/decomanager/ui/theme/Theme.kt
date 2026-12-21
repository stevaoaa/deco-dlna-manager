package app.decomanager.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import app.decomanager.ThemePref

private val LocalStatusColors = staticCompositionLocalOf { LightStatus }

/** Cores de status (visível/parcial) do tema atual. */
val statusColors: StatusColors
    @Composable @ReadOnlyComposable get() = LocalStatusColors.current

@Composable
fun isDarkTheme(pref: ThemePref): Boolean = when (pref) {
    ThemePref.SYSTEM -> isSystemInDarkTheme()
    ThemePref.LIGHT -> false
    ThemePref.DARK -> true
}

/** Paleta própria (gerada por system-design/paleta/gerar.mjs), sem as cores do papel de parede. */
@Composable
fun AppTheme(dark: Boolean, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalStatusColors provides if (dark) DarkStatus else LightStatus) {
        MaterialTheme(colorScheme = if (dark) DarkColors else LightColors, content = content)
    }
}

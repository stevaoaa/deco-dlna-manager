package app.decomanager.ui

import androidx.activity.compose.BackHandler
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.decomanager.MainViewModel

enum class Screen { LIBRARY, MAINTENANCE, SETTINGS }

/**
 * Raiz da interface: a Biblioteca é a tela principal; Manutenção e Configurações
 * abrem pela barra superior e voltam com o botão voltar.
 */
@Composable
fun MainScreen(vm: MainViewModel) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val view = LocalView.current
    val snackbar = remember { SnackbarHostState() }
    var screen by rememberSaveable { mutableStateOf(Screen.LIBRARY) }

    LaunchedEffect(ui.busy) { view.keepScreenOn = ui.busy }
    LaunchedEffect(ui.message) {
        ui.message?.let { snackbar.showSnackbar(it); vm.consumeMessage() }
    }
    BackHandler(enabled = screen != Screen.LIBRARY) {
        if (screen == Screen.SETTINGS) vm.clearConnTest()
        screen = Screen.LIBRARY
    }

    when (screen) {
        Screen.LIBRARY -> LibraryScreen(
            ui, vm, snackbar,
            onMaintenance = { vm.clearSelection(); screen = Screen.MAINTENANCE },
            onSettings = { vm.clearSelection(); screen = Screen.SETTINGS },
        )
        Screen.MAINTENANCE -> MaintenanceScreen(ui, vm, snackbar, onBack = { screen = Screen.LIBRARY })
        Screen.SETTINGS -> SettingsScreen(ui, vm, snackbar, onBack = { vm.clearConnTest(); screen = Screen.LIBRARY })
    }

    ActionSheet(ui, vm)
}

@file:OptIn(ExperimentalMaterial3Api::class)

package app.decomanager.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.background
import app.decomanager.MainViewModel
import app.decomanager.ServerConfig
import app.decomanager.ThemePref
import app.decomanager.UiState
import app.decomanager.ui.theme.AppIcons
import app.decomanager.ui.theme.statusColors

@Composable
fun SettingsScreen(ui: UiState, vm: MainViewModel, snackbar: SnackbarHostState, onBack: () -> Unit) {
    val cfg = ui.config
    var host by rememberSaveable { mutableStateOf(cfg.host) }
    var share by rememberSaveable { mutableStateOf(cfg.share) }
    var user by rememberSaveable { mutableStateOf(cfg.user) }
    var pass by rememberSaveable { mutableStateOf(cfg.password) }
    var max by rememberSaveable { mutableStateOf(cfg.maxVideos.toString()) }
    var showPass by rememberSaveable { mutableStateOf(false) }

    fun current() = ServerConfig(host.trim(), share.trim(), user.trim(), pass, max.toIntOrNull()?.takeIf { it > 0 } ?: cfg.maxVideos)
    val valid = host.isNotBlank() && share.isNotBlank()

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Configurações", fontWeight = FontWeight.SemiBold) },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Voltar") } },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { pad ->
        Column(
            Modifier.fillMaxSize().padding(pad).imePadding().verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            SettingsCard("Servidor SMB do Deco") {
                OutlinedTextField(
                    host, { host = it }, label = { Text("IP do Deco principal") }, placeholder = { Text("ex.: 192.168.x.x") },
                    singleLine = true, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri), modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    share, { share = it }, label = { Text("Compartilhamento do HD USB") }, placeholder = { Text("nome que aparece na rede") },
                    singleLine = true, modifier = Modifier.fillMaxWidth(),
                )
            }

            SettingsCard("Acesso", trailing = "Vazio = convidado") {
                OutlinedTextField(
                    user, { user = it }, label = { Text("Usuário") }, placeholder = { Text("opcional") },
                    singleLine = true, modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    pass, { pass = it }, label = { Text("Senha") }, placeholder = { Text("opcional") },
                    singleLine = true,
                    visualTransformation = if (showPass) VisualTransformation.None else PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    trailingIcon = {
                        IconButton(onClick = { showPass = !showPass }) {
                            Icon(if (showPass) AppIcons.EyeOff else AppIcons.Eye, if (showPass) "Esconder senha" else "Mostrar senha", Modifier.size(20.dp))
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    "Guardada só neste aparelho, criptografada com uma chave do Android Keystore. Nunca vai para o build nem para o repositório.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            SettingsCard("Limite do DLNA") {
                OutlinedTextField(
                    max, { max = it.filter(Char::isDigit).take(6) }, label = { Text("Máximo de vídeos visíveis") },
                    singleLine = true, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number), modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    "O indexador do Deco trava acima de ~5.600 vídeos em Videos/. O app avisa a partir de ${(NEAR_LIMIT * 100).toInt()}%.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            SettingsCard("Aparência") {
                val opts = listOf(ThemePref.SYSTEM to "Sistema", ThemePref.LIGHT to "Claro", ThemePref.DARK to "Escuro")
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                    opts.forEachIndexed { i, (p, label) ->
                        SegmentedButton(
                            selected = ui.themePref == p,
                            onClick = { vm.setThemePref(p) },
                            shape = SegmentedButtonDefaults.itemShape(i, opts.size),
                        ) { Text(label) }
                    }
                }
            }

            ui.connTest?.takeIf { !it.running }?.let { t ->
                val st = statusColors
                Text(
                    t.message,
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp))
                        .background(if (t.ok) st.visivelContainer else MaterialTheme.colorScheme.errorContainer)
                        .padding(12.dp),
                    style = MaterialTheme.typography.bodySmall,
                    fontWeight = FontWeight.Medium,
                    color = if (t.ok) st.onVisivelContainer else MaterialTheme.colorScheme.onErrorContainer,
                )
            }

            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.padding(bottom = 24.dp)) {
                OutlinedButton(
                    onClick = { vm.testConnection(current()) },
                    enabled = valid && ui.connTest?.running != true,
                    modifier = Modifier.weight(1f).height(48.dp),
                ) {
                    if (ui.connTest?.running == true) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                    else Text("Testar conexão")
                }
                Button(
                    onClick = { vm.saveConfig(current()); onBack() },
                    enabled = valid,
                    modifier = Modifier.weight(1f).height(48.dp),
                ) { Text("Salvar") }
            }
        }
    }
}

@Composable
private fun SettingsCard(title: String, trailing: String? = null, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth()
            .outlinedCard(MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.outlineVariant)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            SectionTitle(title, Modifier.padding(0.dp))
            trailing?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
        content()
    }
}

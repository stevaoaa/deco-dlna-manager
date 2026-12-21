@file:OptIn(ExperimentalMaterial3Api::class)

package app.decomanager.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.decomanager.Area
import app.decomanager.VideoFile
import app.decomanager.fmtCount
import app.decomanager.humanSize
import app.decomanager.ui.theme.statusColors
import kotlinx.coroutines.launch

/**
 * Lista (só leitura) dos vídeos soltos de um nível: o que a chave da linha
 * "(arquivos soltos)" mostra ou oculta. Vem do índice em memória, sem acessar a rede.
 */
@Composable
fun LooseFilesSheet(folder: String, files: List<VideoFile>, onDismiss: () -> Unit) {
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val close: () -> Unit = { scope.launch { state.hide() }.invokeOnCompletion { onDismiss() } }
    val cs = MaterialTheme.colorScheme
    val st = statusColors
    val visible = files.count { it.area == Area.VIDEOS }

    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = state, containerColor = cs.surfaceContainerHigh) {
        Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 16.dp)) {
            Text("Arquivos soltos", style = MaterialTheme.typography.titleLarge)
            Text(
                "${fmtCount(files.size)} vídeo(s) em $folder · ${fmtCount(visible)} visível(is) · " +
                    humanSize(files.sumOf { it.size }),
                style = MaterialTheme.typography.bodyMedium,
                color = cs.onSurfaceVariant,
            )
            Text(
                "A chave da linha mostra ou oculta todos eles juntos.",
                Modifier.padding(top = 4.dp),
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
            HorizontalDivider(Modifier.padding(top = 12.dp), color = cs.outlineVariant)
            LazyColumn(Modifier.weight(1f, fill = false)) {
                items(files, key = { "${it.area}/${it.rel}" }) { f ->
                    val shown = f.area == Area.VIDEOS
                    Row(
                        Modifier.fillMaxWidth().padding(vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Box(
                            Modifier.size(10.dp).clip(CircleShape)
                                .background(if (shown) st.visivel else cs.outline)
                        )
                        Column(Modifier.weight(1f)) {
                            Text(f.name, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
                            Text(
                                humanSize(f.size) + if (shown) " · Visível" else " · Oculto",
                                style = MaterialTheme.typography.bodySmall,
                                color = cs.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
            TextButton(onClick = close, modifier = Modifier.align(Alignment.End)) { Text("Fechar") }
        }
    }
}

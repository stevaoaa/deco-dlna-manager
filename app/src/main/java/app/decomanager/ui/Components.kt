package app.decomanager.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.decomanager.fmtCount
import app.decomanager.ui.theme.statusColors
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** A partir desta fração do limite o contador fica âmbar ("próximo do teto"). */
const val NEAR_LIMIT = 0.8f

data class LimitState(val color: Color, val label: String)

@Composable
fun limitState(active: Int, limit: Int): LimitState = when {
    active > limit -> LimitState(MaterialTheme.colorScheme.error, "Acima do limite")
    active >= limit * NEAR_LIMIT -> LimitState(statusColors.parcial, "Próximo do teto")
    else -> LimitState(statusColors.visivel, "Dentro do limite")
}

fun fmtDate(ms: Long): String = SimpleDateFormat("dd/MM HH:mm", Locale.getDefault()).format(Date(ms))

/** Barra arredondada simples (sem o "stop indicator" do LinearProgressIndicator). */
@Composable
fun Bar(fraction: Float, color: Color, modifier: Modifier = Modifier, height: Dp = 8.dp) {
    Box(
        modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(50))
            .background(MaterialTheme.colorScheme.surfaceContainerHighest)
    ) {
        if (fraction > 0f) {
            Box(Modifier.fillMaxWidth(fraction.coerceIn(0.02f, 1f)).fillMaxHeight().clip(RoundedCornerShape(50)).background(color))
        }
    }
}

@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text.uppercase(),
        modifier.padding(horizontal = 4.dp),
        style = MaterialTheme.typography.labelMedium,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.primary,
    )
}

/** Caixa com borda usada em cards e itens da folha inferior. */
fun Modifier.outlinedCard(color: Color, border: Color, radius: Dp = 24.dp) =
    this.clip(RoundedCornerShape(radius)).background(color).border(1.dp, border, RoundedCornerShape(radius))

/** "Visíveis no DLNA: 89 → 234 / 5.600" com barra e aviso se passar do limite. */
@Composable
fun ImpactBlock(from: Int, to: Int, limit: Int) {
    val st = limitState(to, limit)
    Column(
        Modifier.fillMaxWidth()
            .outlinedCard(MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.outlineVariant, 16.dp)
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text("Visíveis no DLNA", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
                "${fmtCount(from)} → ${fmtCount(to)} / ${fmtCount(limit)}",
                style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.Bold, color = st.color,
            )
        }
        Bar(if (limit > 0) to.toFloat() / limit else 0f, st.color)
    }
    if (to > limit) {
        Text(
            "Passa do limite em ${fmtCount(to - limit)} vídeos: o indexador do Deco tende a travar.",
            Modifier.padding(top = 10.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp))
                .background(MaterialTheme.colorScheme.errorContainer).padding(12.dp),
            style = MaterialTheme.typography.bodySmall,
            fontWeight = FontWeight.Medium,
            color = MaterialTheme.colorScheme.onErrorContainer,
        )
    }
}

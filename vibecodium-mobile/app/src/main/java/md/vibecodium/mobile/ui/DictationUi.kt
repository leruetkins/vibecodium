package md.vibecodium.mobile.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import md.vibecodium.mobile.DictationLevel
import md.vibecodium.mobile.DictationPhase
import md.vibecodium.mobile.DictationProgress
import md.vibecodium.mobile.DictationStatus
import md.vibecodium.mobile.DictationUiState
import md.vibecodium.mobile.EditorMode
import md.vibecodium.mobile.VibecodiumController
import java.util.Locale
import kotlin.math.roundToInt

/** `lucide-mic`, the same glyph the desktop dictation controls use. */
internal val MicIcon: ImageVector = ImageVector.Builder(
    name = "mic",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(12f, 2f)
        curveTo(13.66f, 2f, 15f, 3.34f, 15f, 5f)
        lineTo(15f, 11f)
        curveTo(15f, 12.66f, 13.66f, 14f, 12f, 14f)
        curveTo(10.34f, 14f, 9f, 12.66f, 9f, 11f)
        lineTo(9f, 5f)
        curveTo(9f, 3.34f, 10.34f, 2f, 12f, 2f)
        close()
        moveTo(19f, 10f)
        lineTo(19f, 12f)
        curveTo(19f, 15.87f, 15.87f, 19f, 12f, 19f)
        curveTo(8.13f, 19f, 5f, 15.87f, 5f, 12f)
        lineTo(5f, 10f)
        moveTo(12f, 19f)
        lineTo(12f, 22f)
    }
}.build()

internal val PauseIcon: ImageVector = ImageVector.Builder(
    name = "pause",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes("M6 5h4v14H6z M14 5h4v14h-4z"),
    fill = SolidColor(Color.Black),
).build()

internal val PlayIcon: ImageVector = ImageVector.Builder(
    name = "play",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes("M8 5v14l11-7z"),
    fill = SolidColor(Color.Black),
).build()

internal val StopIcon: ImageVector = ImageVector.Builder(
    name = "stop",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes("M6 6h12v12H6z"),
    fill = SolidColor(Color.Black),
).build()

internal val MicOffIcon: ImageVector = ImageVector.Builder(
    name = "mic-off",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes(
        "M2 2l20 20 " +
            "M18.89 13.23A7.12 7.12 0 0 0 19 12v-2 " +
            "M5 10v2a7 7 0 0 0 12 5 " +
            "M15 9.34V5a3 3 0 0 0-5.68-1.33 " +
            "M9 9v3a3 3 0 0 0 5.12 2.12 " +
            "M12 19v3",
    ),
    stroke = SolidColor(Color.Black),
    strokeLineWidth = 1.75f,
    strokeLineCap = StrokeCap.Round,
    strokeLineJoin = StrokeJoin.Round,
).build()

private val DictationRed = Color(0xFFF44336)
private val DictationAmber = Color(0xFFF8C537)

private fun formatBytes(bytes: Long): String {
    if (bytes <= 0) return "0 MB"
    val units = listOf("B", "KB", "MB", "GB")
    var value = bytes.toDouble()
    var unit = 0
    while (value >= 1024 && unit < units.lastIndex) {
        value /= 1024
        unit++
    }
    return if (unit <= 1) {
        "${value.roundToInt()} ${units[unit]}"
    } else {
        val decimals = if (value < 10) 1 else 0
        "${"%.${decimals}f".format(Locale.US, value)} ${units[unit]}"
    }
}

private fun tierLabel(tier: String): String = when (tier) {
    "light" -> "Light"
    "accurate" -> "Accurate"
    else -> tier
}

@Composable
internal fun DictationSettingsGroup(
    state: md.vibecodium.mobile.UiState,
    controller: VibecodiumController,
) {
    val settings = state.settings
    val status: DictationStatus = controller.dictationStatus
    val selected = settings.dictationModel
    val installedLabel = status.installed?.let(::tierLabel)

    LaunchedEffect(Unit) {
        controller.refreshDictationStatus()
        controller.pollDictationStatus()
    }

    SettingsGroup("Model") {
        SettingsChoiceRow(
            title = "Quality",
            description = "Light is faster; Accurate adds punctuation and understands speech better.",
            value = selected,
            options = listOf("Light" to "light", "Accurate" to "accurate"),
            onSelect = controller::setDictationModel,
            showDivider = true,
        )
        SettingsChoiceRow(
            title = "Recognition language",
            description = "The accurate model understands both; this picks the streaming draft.",
            value = settings.dictationLanguage,
            options = listOf(
                "Automatic" to "auto",
                "Russian" to "ru",
                "English" to "en",
            ),
            onSelect = controller::setDictationLanguage,
        )
    }

    SettingsGroup("Model files") {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 14.dp),
        ) {
            Text("Dictation model", fontSize = 14.sp, fontWeight = FontWeight.Medium)
            Text(
                when {
                    status.installed == null ->
                        "Not installed — download ${formatBytes(status.target)}."
                    status.installed == selected ->
                        "Installed (${tierLabel(status.installed)}), ${formatBytes(status.disk)} on disk."
                    else ->
                        "Installed: $installedLabel. Switching to ${tierLabel(selected)} needs " +
                            "${formatBytes(status.missing)}."
                },
                modifier = Modifier.padding(top = 2.dp),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        when (val progress = status.progress) {
            is DictationProgress.Running -> {
                val fraction = if (progress.total > 0) {
                    (progress.done.toFloat() / progress.total).coerceIn(0f, 1f)
                } else {
                    0f
                }
                LinearProgressIndicator(
                    progress = { fraction },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                )
                Text(
                    "Downloading ${(fraction * 100).roundToInt()}% · " +
                        "${formatBytes(progress.done)} of ${formatBytes(progress.total)}",
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            is DictationProgress.Failed -> {
                Text(
                    progress.message,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.error,
                )
            }
            DictationProgress.Idle -> Unit
        }
        Row(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            when {
                status.progress is DictationProgress.Running -> {
                    OutlinedButton(
                        onClick = controller::cancelDictationDownload,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text("Cancel") }
                }
                status.progress is DictationProgress.Failed -> {
                    Button(
                        onClick = controller::installDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text("Retry") }
                }
                status.installed == null -> {
                    Button(
                        onClick = controller::installDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text("Download") }
                }
                status.installed != selected -> {
                    Button(
                        onClick = controller::installDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text("Apply") }
                    OutlinedButton(
                        onClick = controller::removeDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text("Delete") }
                }
                else -> {
                    OutlinedButton(
                        onClick = controller::removeDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text("Delete") }
                }
            }
        }
    }

    SettingsGroup("Button") {
        SettingsSwitchRow(
            title = "Floating microphone button",
            description = "Record without leaving the editor; the panel shows live text and levels.",
            checked = settings.dictationShowButton,
            onChange = controller::setDictationShowButton,
            showDivider = true,
        )
        SettingsSwitchRow(
            title = "Show live text in the editor",
            description = "The streaming draft appears underlined at the caret and is replaced by the final recognized phrase.",
            checked = settings.dictationInlinePreview,
            onChange = controller::setDictationInlinePreview,
            showDivider = false,
        )
    }
}

/**
 * Floating recorder in the editor's bottom-right corner. It expands in place
 * while recording, keeps the meter during pause, and only changes the pause
 * icon; it never reflows the editor.
 */
@Composable
internal fun DictationOverlay(
    controller: VibecodiumController,
    visible: Boolean,
    imeVisible: Boolean,
    navbarLift: androidx.compose.ui.unit.Dp,
    keyboardButtonVisible: Boolean = false,
) {
    val state = controller.state
    val dictation: DictationUiState = controller.dictation
    val show = state.settings.dictationShowButton || dictation.active
    if (!visible || !show || (state.editorMode != EditorMode.Source && !dictation.active)) return

    val context = LocalContext.current
    val palette = LocalVibecodiumPalette.current
    val density = LocalDensity.current
    // Sit in the bottom-right column above the soft keyboard when open, or
    // directly above the keyboard toggle (which tracks the bottom navbar).
    val imeBottomPx = (WindowInsets.ime.getBottom(density) - WindowInsets.navigationBars.getBottom(density))
        .coerceAtLeast(0)
    val bottom = if (imeVisible) {
        with(density) { imeBottomPx.toDp() } + 16.dp
    } else {
        16.dp + navbarLift + if (keyboardButtonVisible) 60.dp else 0.dp
    }

    val permission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            controller.startDictation()
        } else {
            controller.showMessage("Microphone access is required for dictation")
        }
    }

    fun begin() {
        if (!controller.dictationReady()) {
            // Models are missing: open Settings → Dictation without asking
            // for the microphone before there is anything to record into.
            controller.openSettings("Dictation")
            return
        }
        val granted = ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.RECORD_AUDIO,
        ) == PackageManager.PERMISSION_GRANTED
        if (granted) controller.startDictation() else permission.launch(Manifest.permission.RECORD_AUDIO)
    }

    var handledShortcut by remember { mutableIntStateOf(0) }
    val shortcutRequest = controller.dictationShortcutRequest
    LaunchedEffect(shortcutRequest) {
        if (shortcutRequest > handledShortcut) {
            handledShortcut = shortcutRequest
            if (!dictation.active) begin()
        }
    }

    val currentPath = state.tabs.getOrNull(state.activeTab)?.path
    val awayTitle = dictation.targetTitle?.takeIf {
        dictation.active && dictation.targetPath != null && dictation.targetPath != currentPath
    }

    Box(
        Modifier.fillMaxSize(),
        contentAlignment = Alignment.BottomEnd,
    ) {
        val level = dictation.levels.firstOrNull() ?: DictationLevel()
        Row(
            modifier = Modifier.padding(end = 16.dp, bottom = bottom),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.Bottom,
        ) {
            if (awayTitle != null) {
                Surface(
                    modifier = Modifier
                        .clickable {
                            dictation.targetPath?.let { path ->
                                controller.openNote(
                                    path,
                                    modeOverride = EditorMode.Source,
                                    focusEditor = false,
                                )
                            }
                        },
                    shape = RoundedCornerShape(16.dp),
                    color = palette.surfaceAlt,
                    contentColor = palette.textMuted,
                    tonalElevation = 3.dp,
                    shadowElevation = 4.dp,
                ) {
                    Text(
                        text = "Writing to “$awayTitle”",
                        modifier = Modifier
                            .padding(horizontal = 12.dp, vertical = 8.dp)
                            .heightIn(max = 36.dp),
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Surface(
                modifier = Modifier
                    .width(48.dp)
                    .animateContentSize(),
                shape = RoundedCornerShape(24.dp),
                color = if (dictation.active) palette.surfaceAlt else palette.accent,
                contentColor = if (dictation.active) palette.text else palette.onAccent,
                tonalElevation = if (dictation.active) 3.dp else 0.dp,
                shadowElevation = 6.dp,
            ) {
                if (!dictation.active) {
                    Box(
                        modifier = Modifier
                            .size(48.dp)
                            .clickable(onClick = ::begin),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(MicIcon, contentDescription = "Start dictation", modifier = Modifier.size(24.dp))
                    }
                } else {
                    val micTint = when {
                        level.lost || dictation.phase == DictationPhase.Loading -> palette.textMuted
                        dictation.phase == DictationPhase.Paused -> DictationAmber
                        else -> DictationRed
                    }
                    Column(
                        modifier = Modifier.padding(top = 10.dp, bottom = 6.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        if (dictation.phase == DictationPhase.Loading) {
                            Box(
                                modifier = Modifier.size(38.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                CircularProgressIndicator(
                                    modifier = Modifier.size(18.dp),
                                    strokeWidth = 2.dp,
                                )
                            }
                        } else {
                            Icon(
                                if (level.lost) MicOffIcon else MicIcon,
                                contentDescription = when {
                                    level.lost -> "Microphone signal lost"
                                    dictation.phase == DictationPhase.Paused -> "Dictation paused"
                                    else -> "Dictation listening"
                                },
                                modifier = Modifier.size(20.dp),
                                tint = micTint,
                            )
                            DictationMeter(
                                level = if (dictation.phase == DictationPhase.Listening) {
                                    level
                                } else {
                                    DictationLevel(lost = level.lost)
                                },
                                accent = DictationRed,
                                track = palette.outline,
                            )
                        }
                        IconButton(
                            onClick = controller::stopDictation,
                            modifier = Modifier.size(38.dp),
                        ) {
                            Icon(
                                StopIcon,
                                contentDescription = "Stop dictation",
                                modifier = Modifier.size(20.dp),
                                tint = DictationRed,
                            )
                        }
                        IconButton(
                            onClick = controller::toggleDictationPause,
                            modifier = Modifier.size(38.dp),
                        ) {
                            Icon(
                                if (dictation.phase == DictationPhase.Paused) PlayIcon else PauseIcon,
                                contentDescription = if (dictation.phase == DictationPhase.Paused) {
                                    "Resume dictation"
                                } else {
                                    "Pause dictation"
                                },
                                modifier = Modifier.size(20.dp),
                                tint = palette.textMuted,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DictationMeter(level: DictationLevel, accent: Color, track: Color) {
    Row(
        Modifier.heightIn(min = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        for (segment in 0 until 6) {
            val lit = !level.lost && segment < level.value
            Box(
                Modifier
                    .size(width = 3.dp, height = (4 + segment * 2).dp)
                    .background(if (lit) accent else track, RoundedCornerShape(1.dp)),
            )
        }
    }
}

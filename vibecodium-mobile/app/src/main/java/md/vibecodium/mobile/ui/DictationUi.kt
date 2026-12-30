package md.vibecodium.mobile.ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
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
import kotlinx.coroutines.withTimeoutOrNull
import java.util.Locale
import kotlin.math.abs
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

internal val SpeakerIcon: ImageVector = ImageVector.Builder(
    name = "volume-2",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes(
        "M11 5L6 9H2v6h4l5 4V5z " +
            "M15.54 8.46a5 5 0 0 1 0 7.07",
    ),
    stroke = SolidColor(Color.Black),
    strokeLineWidth = 1.75f,
    strokeLineCap = StrokeCap.Round,
    strokeLineJoin = StrokeJoin.Round,
).build()

internal val SpeakerOffIcon: ImageVector = ImageVector.Builder(
    name = "volume-x",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes(
        "M11 5L6 9H2v6h4l5 4V5z " +
            "M22 9l-6 6 " +
            "M16 9l6 6",
    ),
    stroke = SolidColor(Color.Black),
    strokeLineWidth = 1.75f,
    strokeLineCap = StrokeCap.Round,
    strokeLineJoin = StrokeJoin.Round,
).build()

internal val DiscardIcon: ImageVector = ImageVector.Builder(
    name = "x",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes("M18 6L6 18 M6 6l12 12"),
    stroke = SolidColor(Color.Black),
    strokeLineWidth = 1.9f,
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

private fun tierLabel(tier: String, strings: md.vibecodium.mobile.AppStrings): String = when (tier) {
    "light" -> strings.dictQualityLight
    "accurate" -> strings.dictQualityAccurate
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
    val strings = md.vibecodium.mobile.LocalAppStrings.current
    val installedLabel = status.installed?.let { tierLabel(it, strings) }
    LaunchedEffect(Unit) {
        controller.refreshDictationStatus()
        controller.pollDictationStatus()
    }

    SettingsGroup(strings.dictGroupModel) {
        SettingsChoiceRow(
            title = strings.dictQualityTitle,
            description = strings.dictQualityDesc,
            value = selected,
            options = listOf(
                strings.dictQualityLight to "light",
                strings.dictQualityAccurate to "accurate",
            ),
            onSelect = controller::setDictationModel,
            showDivider = true,
        )
        SettingsChoiceRow(
            title = strings.locDictationLanguageTitle,
            description = strings.locDictationLanguageDesc,
            value = settings.dictationLanguage,
            options = listOf(
                strings.optionAutomatic to "auto",
                strings.optionRussian to "ru",
                strings.optionEnglish to "en",
            ),
            onSelect = controller::setDictationLanguage,
            showDivider = status.playbackSupported,
        )
        if (status.playbackSupported) {
            SettingsChoiceRow(
                title = strings.dictAudioSourceTitle,
                description = strings.dictAudioSourceDesc,
                value = settings.dictationSource,
                options = listOf(
                    strings.dictSourceMic to "microphone",
                    strings.dictSourceSystem to "system",
                    strings.dictSourceBoth to "both",
                ),
                onSelect = controller::setDictationSource,
            )
        }
    }

    SettingsGroup(strings.dictGroupModelFiles) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 14.dp),
        ) {
            Text(strings.dictModelTitle, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            Text(
                when {
                    status.installed == null ->
                        strings.dictNotInstalledTemplate.replace("{size}", formatBytes(status.target))
                    status.installed == selected ->
                        strings.dictInstalledTemplate
                            .replace("{tier}", tierLabel(status.installed, strings))
                            .replace("{size}", formatBytes(status.disk))
                    else ->
                        strings.dictSwitchNeedsTemplate
                            .replace("{installed}", installedLabel.orEmpty())
                            .replace("{selected}", tierLabel(selected, strings))
                            .replace("{missing}", formatBytes(status.missing))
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
                    strings.dictDownloadingTemplate
                        .replace("{percent}", (fraction * 100).roundToInt().toString())
                        .replace("{done}", formatBytes(progress.done))
                        .replace("{total}", formatBytes(progress.total)),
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
                    ) { Text(strings.cancel) }
                }
                status.progress is DictationProgress.Failed -> {
                    Button(
                        onClick = controller::installDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text(strings.retry) }
                }
                status.installed == null -> {
                    Button(
                        onClick = controller::installDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text(strings.download) }
                }
                status.installed != selected -> {
                    Button(
                        onClick = controller::installDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text(strings.apply) }
                    OutlinedButton(
                        onClick = controller::removeDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text(strings.delete) }
                }
                else -> {
                    OutlinedButton(
                        onClick = controller::removeDictation,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) { Text(strings.delete) }
                }
            }
        }
    }

    SettingsGroup(strings.dictGroupButton) {
        SettingsSwitchRow(
            title = strings.dictFloatingBtnTitle,
            description = strings.dictFloatingBtnDesc,
            checked = settings.dictationShowButton,
            onChange = controller::setDictationShowButton,
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.dictLiveTextTitle,
            description = strings.dictLiveTextDesc,
            checked = settings.dictationInlinePreview,
            onChange = controller::setDictationInlinePreview,
            showDivider = false,
        )
    }
}

private enum class PressResult { Released, Moved, Cancelled }

private const val DictationPrefs = "vibecodium"
private const val DictationButtonXKey = "dictation_button_x_dp"
private const val DictationButtonYKey = "dictation_button_y_dp"
private const val DictationPanelHorizontalKey = "dictation_panel_horizontal"

private data class DockPreview(val anchor: Offset, val horizontal: Boolean)

/**
 * Floating recorder that can be dragged anywhere inside the editor. A long
 * press grabs the button; the position is remembered in shared preferences.
 * While recording, the panel expands away from the nearest horizontal edge:
 * on the right half it grows left, on the left half it grows right, so the
 * controls stay on screen near any corner. It never reflows the editor.
 */
@Composable
internal fun DictationOverlay(
    controller: VibecodiumController,
    visible: Boolean,
    imeVisible: Boolean,
    navbarLift: androidx.compose.ui.unit.Dp,
    chromeProgress: State<Float>,
    keyboardButtonVisible: Boolean = false,
    keyboardCapsuleExpanded: Boolean = false,
    nearKeyboardState: MutableState<Boolean>? = null,
) {
    android.util.Log.d("RecompDbg", "DictationOverlay")
    val state = controller.state
    val dictation: DictationUiState = controller.dictation
    val show = state.settings.dictationShowButton || dictation.active
    if (!visible || !show || (state.editorMode != EditorMode.Source && !dictation.active)) {
        LaunchedEffect(Unit) { nearKeyboardState?.value = false }
        return
    }

    val context = LocalContext.current
    val palette = LocalVibecodiumPalette.current
    val density = LocalDensity.current
    val haptic = LocalHapticFeedback.current
    val strings = md.vibecodium.mobile.LocalAppStrings.current
    // Sit above the soft keyboard when open, and by default above the
    // keyboard toggle (which tracks the bottom navbar).
    val imeBottomPx = (WindowInsets.ime.getBottom(density) - WindowInsets.navigationBars.getBottom(density))
        .coerceAtLeast(0)
    val buttonSizePx = with(density) { 48.dp.toPx() }
    val edgeMarginPx = with(density) { 4.dp.toPx() }
    val defaultEdgePx = with(density) { 16.dp.toPx() }
    val dockThresholdPx = with(density) { 64.dp.toPx() }
    val keyboardClearancePx = with(density) { 12.dp.toPx() }
    // The navbar, when shown, lifts the keyboard toggle. Without a navbar the
    // microphone capsule may sit on the bottom grid row again.
    val navbarInsetPx = with(density) { navbarLift.toPx() } * chromeProgress.value.coerceIn(0f, 1f)
    val defaultBottomMarginPx = if (imeVisible) {
        imeBottomPx + defaultEdgePx
    } else {
        defaultEdgePx + navbarInsetPx
    }

    val prefs = remember(context) {
        context.getSharedPreferences(DictationPrefs, Context.MODE_PRIVATE)
    }
    val initialPosition = remember(density) {
        val savedX = prefs.getFloat(DictationButtonXKey, Float.NaN)
        val savedY = prefs.getFloat(DictationButtonYKey, Float.NaN)
        if (savedX.isFinite() && savedY.isFinite()) {
            with(density) { Offset(savedX.dp.toPx(), savedY.dp.toPx()) }
        } else {
            null
        }
    }
    var buttonPosition by remember { mutableStateOf(initialPosition) }
    var dragging by remember { mutableStateOf(false) }
    var panelHorizontal by remember {
        mutableStateOf(prefs.getBoolean(DictationPanelHorizontalKey, false))
    }
    var dockPreview by remember { mutableStateOf<DockPreview?>(null) }
    var verticalPanelSize by remember { mutableStateOf(IntSize.Zero) }
    var horizontalPanelSize by remember { mutableStateOf(IntSize.Zero) }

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

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val overlayWidthPx = with(density) { maxWidth.toPx() }
        val overlayHeightPx = with(density) { maxHeight.toPx() }

        // The grid covers the area a floating button can occupy: below the
        // keyboard when it is open, or above the keyboard toggle when hidden.
        // Its margins are anchored so the original default position (16 dp from
        // the right edge, just above the keyboard) is the bottom-right node.
        val availableHeightPx = (
            overlayHeightPx - if (imeVisible) imeBottomPx.toFloat() else navbarInsetPx
            ).coerceAtLeast(buttonSizePx)
        val gridStartX = defaultEdgePx
        val gridEndX = (overlayWidthPx - defaultEdgePx - buttonSizePx).coerceAtLeast(gridStartX)
        // Keep the first grid row below the floating header as well: one cell
        // down from the top edge, matching the header height plus margin.
        val gridStartY = defaultEdgePx + buttonSizePx
        val gridEndY = (availableHeightPx - defaultEdgePx - buttonSizePx).coerceAtLeast(gridStartY)

        fun defaultPosition(): Offset = Offset(gridEndX, gridEndY)

        fun clampPosition(raw: Offset): Offset = Offset(
            raw.x.coerceIn(gridStartX, gridEndX),
            raw.y.coerceIn(gridStartY, gridEndY),
        )

        fun savePosition(position: Offset) {
            prefs.edit()
                .putFloat(DictationButtonXKey, position.x / density.density)
                .putFloat(DictationButtonYKey, position.y / density.density)
                .apply()
        }

        fun gridAxis(raw: Float, start: Float, end: Float): Float {
            val span = end - start
            if (span <= 0.5f) return start
            val intervals = maxOf(1, (span / buttonSizePx).roundToInt())
            val step = span / intervals
            val index = ((raw - start) / step).roundToInt().coerceIn(0, intervals)
            return start + index * step
        }

        fun snapToGrid(raw: Offset): Offset = Offset(
            gridAxis(raw.x, gridStartX, gridEndX),
            gridAxis(raw.y, gridStartY, gridEndY),
        )

        fun magnetize(raw: Offset): Offset {
            val magnetPx = with(density) { 12.dp.toPx() }
            val grid = snapToGrid(raw)
            return Offset(
                if (abs(raw.x - grid.x) <= magnetPx) grid.x else raw.x,
                if (abs(raw.y - grid.y) <= magnetPx) grid.y else raw.y,
            )
        }

        fun expandsDownAt(pos: Offset): Boolean =
            pos.y + buttonSizePx * 0.5f < availableHeightPx * 0.5f

        fun expandsRightAt(pos: Offset): Boolean =
            pos.x + buttonSizePx * 0.5f < overlayWidthPx * 0.5f

        fun compensateDirectionFlip(
            previousAnchor: Offset,
            candidate: Offset,
            horizontal: Boolean,
        ): Offset {
            if (!dictation.active) return candidate
            return if (horizontal) {
                val wasRight = expandsRightAt(previousAnchor)
                val nowRight = expandsRightAt(candidate)
                if (wasRight == nowRight) {
                    candidate
                } else {
                    val panelWidth = horizontalPanelSize.width.toFloat().takeIf { it > 0f } ?: buttonSizePx
                    val shift = (panelWidth - buttonSizePx).coerceAtLeast(0f)
                    Offset(
                        x = candidate.x + if (nowRight) -shift else shift,
                        y = candidate.y,
                    )
                }
            } else {
                val wasDown = expandsDownAt(previousAnchor)
                val nowDown = expandsDownAt(candidate)
                if (wasDown == nowDown) {
                    candidate
                } else {
                    val panelHeight = verticalPanelSize.height.toFloat().takeIf { it > 0f } ?: buttonSizePx
                    val shift = (panelHeight - buttonSizePx).coerceAtLeast(0f)
                    Offset(
                        x = candidate.x,
                        y = candidate.y + if (nowDown) -shift else shift,
                    )
                }
            }
        }

        fun placeBounds(
            anchorPos: Offset,
            horizontal: Boolean,
            widthPx: Float,
            heightPx: Float,
        ): Rect {
            return if (horizontal) {
                val maxLeft = (overlayWidthPx - widthPx - edgeMarginPx).coerceAtLeast(edgeMarginPx)
                val expandRight = anchorPos.x + buttonSizePx * 0.5f < overlayWidthPx * 0.5f
                val left = (if (expandRight) anchorPos.x else anchorPos.x + buttonSizePx - widthPx)
                    .coerceIn(edgeMarginPx, maxLeft)
                val top = anchorPos.y.coerceIn(0f, (availableHeightPx - heightPx).coerceAtLeast(0f))
                Rect(left, top, left + widthPx, top + heightPx)
            } else {
                val maxTop = (availableHeightPx - heightPx).coerceAtLeast(0f)
                val expandDownLocal = anchorPos.y + buttonSizePx * 0.5f < availableHeightPx * 0.5f
                val top = (if (expandDownLocal) anchorPos.y else anchorPos.y + buttonSizePx - heightPx)
                    .coerceIn(0f, maxTop)
                Rect(anchorPos.x, top, anchorPos.x + widthPx, top + heightPx)
            }
        }

        fun keyboardCapsuleBounds(): Rect? {
            if (!keyboardButtonVisible) return null
            val keyboardWidth = if (keyboardCapsuleExpanded) {
                with(density) { 144.dp.toPx() }
            } else {
                buttonSizePx
            }
            val right = overlayWidthPx - defaultEdgePx
            val bottom = overlayHeightPx - defaultEdgePx - navbarInsetPx
            val left = (right - keyboardWidth).coerceAtLeast(0f)
            return Rect(left, bottom - buttonSizePx, right, bottom)
        }

        fun clearKeyboard(position: Offset, horizontal: Boolean): Offset {
            val keyboard = keyboardCapsuleBounds() ?: return position
            val panelWidth = if (horizontal && dictation.active) {
                horizontalPanelSize.width.toFloat().takeIf { it > 0f } ?: buttonSizePx
            } else {
                buttonSizePx
            }
            val panelHeight = if (!horizontal && dictation.active) {
                verticalPanelSize.height.toFloat().takeIf { it > 0f } ?: buttonSizePx
            } else {
                buttonSizePx
            }
            val bounds = placeBounds(position, horizontal, panelWidth, panelHeight)
            val overlapsX = bounds.right + keyboardClearancePx > keyboard.left &&
                bounds.left - keyboardClearancePx < keyboard.right
            val overlapsY = bounds.bottom + keyboardClearancePx > keyboard.top &&
                bounds.top - keyboardClearancePx < keyboard.bottom
            if (!overlapsX || !overlapsY) return position
            val shiftUp = bounds.bottom + keyboardClearancePx - keyboard.top
            val shiftLeft = bounds.right + keyboardClearancePx - keyboard.left
            if (shiftUp <= 0f && shiftLeft <= 0f) return position
            // On the keyboard's own row (including when its capsule expands
            // left) slide sideways instead of jumping above it; keep the same
            // 12 dp clearance horizontally.
            val onKeyboardRow = position.y >= keyboard.top - 0.5f
            return if (shiftLeft > 0f && (onKeyboardRow || shiftUp <= 0f || shiftLeft < shiftUp)) {
                Offset(
                    x = (position.x - shiftLeft).coerceAtLeast(gridStartX),
                    y = position.y,
                )
            } else {
                Offset(
                    x = position.x,
                    y = (position.y - shiftUp).coerceAtLeast(gridStartY),
                )
            }
        }

        fun dockPreviewFor(position: Offset, dragDelta: Offset): DockPreview? {
            if (!dictation.active) return null
            val clamped = clearKeyboard(clampPosition(position), panelHorizontal)
            val dTop = clamped.y - gridStartY
            val dBottom = gridEndY - clamped.y
            val dLeft = clamped.x - gridStartX
            val dRight = gridEndX - clamped.x
            val horizontalDist = minOf(dTop, dBottom)
            val verticalDist = minOf(dLeft, dRight)
            val dockSlackPx = (dockThresholdPx - defaultEdgePx - buttonSizePx * 0.5f)
                .coerceAtLeast(0f)
            val nearHorizontal = horizontalDist <= dockSlackPx
            val nearVertical = verticalDist <= dockSlackPx
            if (!nearHorizontal && !nearVertical) return null
            val preferHorizontal = when {
                nearHorizontal && !nearVertical -> true
                nearVertical && !nearHorizontal -> false
                horizontalDist < verticalDist -> true
                verticalDist < horizontalDist -> false
                abs(dragDelta.y) > abs(dragDelta.x) -> true
                abs(dragDelta.x) > abs(dragDelta.y) -> false
                else -> panelHorizontal
            }
            return if (preferHorizontal) {
                val topSide = dTop <= dBottom
                val target = Offset(
                    gridAxis(clamped.x, gridStartX, gridEndX),
                    if (topSide) gridStartY else gridEndY,
                )
                DockPreview(
                    anchor = clearKeyboard(target, horizontal = true),
                    horizontal = true,
                )
            } else {
                val leftSide = dLeft <= dRight
                val target = Offset(
                    if (leftSide) gridStartX else gridEndX,
                    gridAxis(clamped.y, gridStartY, gridEndY),
                )
                DockPreview(
                    anchor = clearKeyboard(target, horizontal = false),
                    horizontal = false,
                )
            }
        }

        val activeHorizontal = dictation.active && panelHorizontal
        val anchor = clearKeyboard(
            clampPosition(buttonPosition ?: defaultPosition()),
            activeHorizontal,
        )
        // Expand down when the button is in the upper half, otherwise up.
        val expandDown = expandsDownAt(anchor)
        val expandRight = expandsRightAt(anchor)
        LaunchedEffect(dictation.active, anchor.y, gridEndY) {
            nearKeyboardState?.value = dictation.active && anchor.y >= gridEndY - 0.5f
        }
        val preview = dockPreview
        val ghostBounds = preview?.let { target ->
            val targetWidth: Float
            val targetHeight: Float
            if (target.horizontal) {
                targetWidth = when {
                    horizontalPanelSize.width > 0 -> horizontalPanelSize.width.toFloat()
                    verticalPanelSize.height > 0 -> verticalPanelSize.height.toFloat()
                    else -> with(density) { 168.dp.toPx() }
                }
                targetHeight = buttonSizePx
            } else {
                targetWidth = buttonSizePx
                targetHeight = when {
                    verticalPanelSize.height > 0 -> verticalPanelSize.height.toFloat()
                    horizontalPanelSize.width > 0 -> horizontalPanelSize.width.toFloat()
                    else -> with(density) { 168.dp.toPx() }
                }
            }
            placeBounds(target.anchor, target.horizontal, targetWidth, targetHeight)
        }

        Layout(
            modifier = Modifier.fillMaxSize(),
            content = {
                Surface(
                    modifier = Modifier
                        .then(
                            when {
                                !dictation.active -> Modifier.size(48.dp)
                                activeHorizontal -> Modifier.height(48.dp)
                                else -> Modifier.width(48.dp)
                            },
                        )
                        .onSizeChanged { size ->
                            if (dictation.active) {
                                if (activeHorizontal) {
                                    horizontalPanelSize = size
                                } else {
                                    verticalPanelSize = size
                                }
                            }
                        }
                        .graphicsLayer {
                            if (!imeVisible && buttonPosition == null) {
                                translationY = -(navbarLift * chromeProgress.value.coerceIn(0f, 1f)).toPx()
                            }
                            val scale = if (dragging) 1.06f else 1f
                            scaleX = scale
                            scaleY = scale
                        }
                        .uniformPillShadow()
                        .pointerInput(
                            overlayWidthPx,
                            overlayHeightPx,
                            imeVisible,
                            imeBottomPx,
                            defaultBottomMarginPx,
                            dictation.active,
                            panelHorizontal,
                            keyboardCapsuleExpanded,
                        ) {
                            awaitEachGesture {
                                val down = awaitFirstDown(requireUnconsumed = false)
                                val pointerId = down.id
                                val downPosition = down.position
                                val slop = viewConfiguration.touchSlop
                                val early = withTimeoutOrNull(
                                    viewConfiguration.longPressTimeoutMillis,
                                ) {
                                    while (true) {
                                        val event = awaitPointerEvent()
                                        val change = event.changes.firstOrNull { it.id == pointerId }
                                            ?: return@withTimeoutOrNull PressResult.Cancelled
                                        if (!change.pressed) {
                                            return@withTimeoutOrNull if (
                                                (change.position - downPosition).getDistance() <= slop
                                            ) {
                                                PressResult.Released
                                            } else {
                                                PressResult.Moved
                                            }
                                        }
                                        if ((change.position - downPosition).getDistance() > slop) {
                                            return@withTimeoutOrNull PressResult.Moved
                                        }
                                    }
                                    @Suppress("UNREACHABLE_CODE")
                                    PressResult.Cancelled
                                }
                                when (early) {
                                    PressResult.Released -> if (!dictation.active) begin()
                                    PressResult.Cancelled -> Unit
                                    PressResult.Moved -> {
                                        // Moved before the long press: let it finish as a swipe.
                                        while (true) {
                                            val event = awaitPointerEvent()
                                            val change = event.changes.firstOrNull { it.id == pointerId }
                                                ?: break
                                            if (!change.pressed) break
                                        }
                                    }
                                    null -> {
                                        // Long press: grab the button and follow the finger,
                                        // magnetizing to the grid while moving and snapping on release.
                                        if (overlayWidthPx > 0f && overlayHeightPx > 0f) {
                                            var rawDragPosition = clearKeyboard(
                                                clampPosition(buttonPosition ?: defaultPosition()),
                                                activeHorizontal,
                                            )
                                            var dragVector = Offset.Zero
                                            val startPosition = clearKeyboard(
                                                clampPosition(magnetize(rawDragPosition)),
                                                activeHorizontal,
                                            )
                                            buttonPosition = startPosition
                                            dockPreview = dockPreviewFor(startPosition, Offset.Zero)
                                            dragging = true
                                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                            while (true) {
                                                val event = awaitPointerEvent()
                                                val change = event.changes.firstOrNull { it.id == pointerId }
                                                    ?: break
                                                val delta = change.position - change.previousPosition
                                                if (delta != Offset.Zero) {
                                                    dragVector += delta
                                                    val candidate = clampPosition(rawDragPosition + delta)
                                                    val previousAnchor = buttonPosition ?: candidate
                                                    val flippedCandidate = clampPosition(
                                                        compensateDirectionFlip(
                                                            previousAnchor,
                                                            candidate,
                                                            activeHorizontal,
                                                        ),
                                                    )
                                                    rawDragPosition = clearKeyboard(
                                                        flippedCandidate,
                                                        activeHorizontal,
                                                    )
                                                    val magnetized = clampPosition(
                                                        magnetize(rawDragPosition),
                                                    )
                                                    val flippedMagnetized = clampPosition(
                                                        compensateDirectionFlip(
                                                            previousAnchor,
                                                            magnetized,
                                                            activeHorizontal,
                                                        ),
                                                    )
                                                    if (flippedMagnetized != magnetized) {
                                                        rawDragPosition = clampPosition(
                                                            rawDragPosition +
                                                                (flippedMagnetized - magnetized),
                                                        )
                                                    }
                                                    val nextPosition = clearKeyboard(
                                                        flippedMagnetized,
                                                        activeHorizontal,
                                                    )
                                                    buttonPosition = nextPosition
                                                    dockPreview = dockPreviewFor(nextPosition, dragVector)
                                                }
                                                change.consume()
                                                if (!change.pressed) break
                                            }
                                            if (dragging) {
                                                dragging = false
                                                val target = dockPreview
                                                val settled = target?.anchor
                                                    ?: clearKeyboard(
                                                        clampPosition(snapToGrid(rawDragPosition)),
                                                        activeHorizontal,
                                                    )
                                                if (target != null) {
                                                    panelHorizontal = target.horizontal
                                                    prefs.edit()
                                                        .putBoolean(
                                                            DictationPanelHorizontalKey,
                                                            target.horizontal,
                                                        )
                                                        .apply()
                                                }
                                                buttonPosition = settled
                                                savePosition(settled)
                                                dockPreview = null
                                            }
                                        }
                                    }
                                }
                            }
                        },
                    shape = RoundedCornerShape(24.dp),
                    color = if (dictation.active) palette.surfaceAlt else palette.accent,
                    contentColor = if (dictation.active) palette.text else palette.onAccent,
                    tonalElevation = if (dictation.active) 3.dp else 0.dp,
                    shadowElevation = uniformShadowFallbackElevation(),
                ) {
                    Box(Modifier.animateContentSize()) {
                    if (!dictation.active) {
                        Box(
                            modifier = Modifier.size(48.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(MicIcon, contentDescription = strings.dictStart, modifier = Modifier.size(24.dp))
                        }
                    } else {
                        val displayedLevels = if (dictation.levels.isEmpty()) {
                            listOf(DictationLevel())
                        } else {
                            dictation.levels
                        }
                        val levels: @Composable () -> Unit = {
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(3.dp),
                            ) {
                                if (dictation.phase == DictationPhase.Loading || dictation.stopping) {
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
                                    val meters: @Composable () -> Unit = {
                                        if (displayedLevels.size == 1) {
                                            val laneLevel = displayedLevels[0]
                                            DictationMeter(
                                                level = if (dictation.phase == DictationPhase.Listening) {
                                                    laneLevel
                                                } else {
                                                    DictationLevel(source = laneLevel.source, lost = laneLevel.lost)
                                                },
                                                accent = if (laneLevel.source == "system") palette.accent else DictationRed,
                                                track = palette.outline,
                                            )
                                        } else {
                                            for (laneLevel in displayedLevels) {
                                                DictationMeter(
                                                    level = if (dictation.phase == DictationPhase.Listening) {
                                                        laneLevel
                                                    } else {
                                                        DictationLevel(source = laneLevel.source, lost = laneLevel.lost)
                                                    },
                                                    accent = if (laneLevel.source == "system") palette.accent else DictationRed,
                                                    track = palette.outline,
                                                )
                                            }
                                        }
                                    }
                                    val icons: @Composable () -> Unit = {
                                        Row(
                                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            for (laneLevel in displayedLevels) {
                                                val isSystem = laneLevel.source == "system"
                                                val icon = when {
                                                    isSystem && laneLevel.lost -> SpeakerOffIcon
                                                    isSystem -> SpeakerIcon
                                                    laneLevel.lost -> MicOffIcon
                                                    else -> MicIcon
                                                }
                                                val tint = when {
                                                    laneLevel.lost -> palette.textMuted
                                                    dictation.phase == DictationPhase.Paused -> DictationAmber
                                                    isSystem -> palette.text
                                                    else -> DictationRed
                                                }
                                                Icon(
                                                    icon,
                                                    contentDescription = when {
                                                        laneLevel.lost -> strings.dictSignalLost
                                                        dictation.phase == DictationPhase.Paused -> strings.dictPaused
                                                        isSystem -> strings.dictPhoneListening
                                                        else -> strings.dictMicListening
                                                    },
                                                    modifier = Modifier.size(18.dp),
                                                    tint = tint,
                                                )
                                            }
                                        }
                                    }
                                    // From the anchor outward: strength meter, then mic icon.
                                    // Expanding up mirrors the whole column, so the top-to-bottom
                                    // order flips along with the control buttons.
                                    if (expandDown) {
                                        meters()
                                        icons()
                                    } else {
                                        icons()
                                        meters()
                                    }
                                }
                            }
                        }
                        val discardButton: @Composable () -> Unit = {
                            IconButton(
                                onClick = controller::discardDictation,
                                modifier = Modifier.size(34.dp),
                            ) {
                                Icon(
                                    DiscardIcon,
                                    contentDescription = strings.dictDiscardDraft,
                                    modifier = Modifier.size(16.dp),
                                    tint = palette.textMuted,
                                )
                            }
                        }
                        val stopButton: @Composable () -> Unit = {
                            IconButton(
                                onClick = controller::stopDictation,
                                modifier = Modifier.size(38.dp),
                            ) {
                                Icon(
                                    StopIcon,
                                    contentDescription = strings.dictStop,
                                    modifier = Modifier.size(20.dp),
                                    tint = DictationRed,
                                )
                            }
                        }
                        val pauseButton: @Composable () -> Unit = {
                            IconButton(
                                onClick = controller::toggleDictationPause,
                                modifier = Modifier.size(38.dp),
                            ) {
                                Icon(
                                    if (dictation.phase == DictationPhase.Paused) PlayIcon else PauseIcon,
                                    contentDescription = if (dictation.phase == DictationPhase.Paused) {
                                        strings.dictResume
                                    } else {
                                        strings.dictPause
                                    },
                                    modifier = Modifier.size(20.dp),
                                    tint = palette.textMuted,
                                )
                            }
                        }
                        val items: MutableList<@Composable () -> Unit> = mutableListOf(discardButton)
                        if (!dictation.stopping) {
                            items += stopButton
                            items += pauseButton
                        }
                        items += levels
                        if (activeHorizontal) {
                            Row(
                                modifier = Modifier.height(48.dp).padding(horizontal = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(2.dp),
                            ) {
                                val ordered = if (expandRight) items else items.asReversed()
                                ordered.forEach { item -> item() }
                            }
                        } else {
                            Column(
                                modifier = Modifier.width(48.dp).padding(vertical = 6.dp),
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(2.dp),
                            ) {
                                val ordered = if (expandDown) items else items.asReversed()
                                ordered.forEach { item -> item() }
                            }
                        }
                    }
                    }
                }
                if (awayTitle != null && dictation.active) {
                    Surface(
                        modifier = Modifier
                            .uniformPillShadow()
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
                        shadowElevation = uniformShadowFallbackElevation(),
                    ) {
                        Text(
                            text = strings.dictWritingToTemplate.replace("{title}", awayTitle),
                            modifier = Modifier
                                .padding(horizontal = 12.dp, vertical = 8.dp)
                                .heightIn(max = 36.dp)
                                .widthIn(max = 180.dp),
                            fontSize = 12.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            },
        ) { measurables, constraints ->
            val capsule = measurables.first().measure(
                Constraints(
                    maxWidth = (if (activeHorizontal) overlayWidthPx else buttonSizePx)
                        .roundToInt().coerceAtLeast(0),
                    maxHeight = availableHeightPx.roundToInt().coerceAtLeast(0),
                ),
            )
            val capsuleBounds = placeBounds(
                anchor,
                activeHorizontal,
                capsule.width.toFloat(),
                capsule.height.toFloat(),
            )
            val chip = measurables.getOrNull(1)?.measure(
                Constraints(
                    maxWidth = (overlayWidthPx - buttonSizePx - edgeMarginPx * 3f)
                        .roundToInt().coerceAtLeast(0),
                    maxHeight = availableHeightPx.roundToInt().coerceAtLeast(0),
                ),
            )
            layout(constraints.maxWidth, constraints.maxHeight) {
                capsule.place(capsuleBounds.left.roundToInt(), capsuleBounds.top.roundToInt())
                if (chip != null) {
                    val chipTop = (if (activeHorizontal) {
                        if (capsuleBounds.top + capsuleBounds.height * 0.5f < availableHeightPx * 0.5f) {
                            capsuleBounds.bottom + edgeMarginPx * 2f
                        } else {
                            capsuleBounds.top - edgeMarginPx * 2f - chip.height
                        }
                    } else {
                        anchor.y + (buttonSizePx - chip.height) * 0.5f
                    }).coerceIn(
                        edgeMarginPx,
                        (availableHeightPx - chip.height - edgeMarginPx).coerceAtLeast(edgeMarginPx),
                    )
                    val chipLeft = if (activeHorizontal) {
                        capsuleBounds.left + (capsuleBounds.width - chip.width) * 0.5f
                    } else {
                        val anchorOnRight = anchor.x + buttonSizePx * 0.5f > overlayWidthPx * 0.5f
                        if (anchorOnRight) {
                            anchor.x - edgeMarginPx * 2f - chip.width
                        } else {
                            anchor.x + buttonSizePx + edgeMarginPx * 2f
                        }
                    }
                    val clampedChipLeft = chipLeft.coerceIn(
                        edgeMarginPx,
                        (overlayWidthPx - chip.width - edgeMarginPx).coerceAtLeast(edgeMarginPx),
                    )
                    chip.place(clampedChipLeft.roundToInt(), chipTop.roundToInt())
                }
            }
        }
        if (ghostBounds != null) {
            Box(
                modifier = Modifier
                    .offset {
                        IntOffset(ghostBounds.left.roundToInt(), ghostBounds.top.roundToInt())
                    }
                    .size(
                        width = with(density) { ghostBounds.width.toDp() },
                        height = with(density) { ghostBounds.height.toDp() },
                    )
                    .background(
                        palette.surfaceAlt.copy(alpha = 0.4f),
                        RoundedCornerShape(24.dp),
                    )
                    .border(1.5.dp, palette.accent, RoundedCornerShape(24.dp)),
            )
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

package md.vibecodium.mobile.ui

import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.BitmapFactory
import android.graphics.BlurMaskFilter
import android.os.Build
import android.view.WindowManager
import androidx.core.content.FileProvider
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.ArrowForward
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameMillis
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.invisibleToUser
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import kotlin.math.roundToInt
import androidx.compose.ui.viewinterop.AndroidView
import md.vibecodium.mobile.AppSettingsJson
import md.vibecodium.mobile.Bookmarks
import md.vibecodium.mobile.BuildConfig
import md.vibecodium.mobile.R
import md.vibecodium.mobile.CoreBridge
import md.vibecodium.mobile.CoreJson
import md.vibecodium.mobile.Drawer
import md.vibecodium.mobile.DrawerMode
import md.vibecodium.mobile.KnownVault
import md.vibecodium.mobile.VaultLocator
import md.vibecodium.mobile.AppLanguage
import md.vibecodium.mobile.AppStrings
import md.vibecodium.mobile.DocStats
import md.vibecodium.mobile.EditorMode
import md.vibecodium.mobile.SelectionToolbarState
import md.vibecodium.mobile.EditorFontFace
import md.vibecodium.mobile.FirstDayOfWeek
import md.vibecodium.mobile.HeadingsSettings
import md.vibecodium.mobile.HeadingColors
import md.vibecodium.mobile.HeadingStyle
import md.vibecodium.mobile.LocalAppLocale
import md.vibecodium.mobile.LocalAppStrings
import md.vibecodium.mobile.LocalAppTimePattern
import md.vibecodium.mobile.LocalAppZoneId
import md.vibecodium.mobile.LocalCodeColors
import md.vibecodium.mobile.ThemePalette
import md.vibecodium.mobile.TimeFormatMode
import md.vibecodium.mobile.LIVE_MODEL_CHAR_LIMIT
import md.vibecodium.mobile.MarkdownLine
import md.vibecodium.mobile.MarkdownSpan
import org.json.JSONArray
import org.json.JSONObject
import md.vibecodium.mobile.NativeEditorView
import md.vibecodium.mobile.NativeTreeView
import md.vibecodium.mobile.PropertyContextUi
import md.vibecodium.mobile.PropertyInlineUi
import md.vibecodium.mobile.PropertyTypeMenuUi
import md.vibecodium.mobile.NoteItem
import md.vibecodium.mobile.SyncFileCategory
import md.vibecodium.mobile.SyncProgressKind
import md.vibecodium.mobile.Tab
import md.vibecodium.mobile.TemplateItem
import md.vibecodium.mobile.ThemeEntry
import md.vibecodium.mobile.ThemeMode
import md.vibecodium.mobile.ThemeSlot
import md.vibecodium.mobile.UiState
import md.vibecodium.mobile.VibecodiumController
import md.vibecodium.mobile.SearchFileResult
import md.vibecodium.mobile.SearchMatch
import md.vibecodium.mobile.FindUiState
import md.vibecodium.mobile.ExplorerRow
import md.vibecodium.mobile.appStringsFor
import md.vibecodium.mobile.collectTemplates
import md.vibecodium.mobile.expandDailyNoteFormat
import md.vibecodium.mobile.explorerDisplayName
import md.vibecodium.mobile.filterExplorerTree
import md.vibecodium.mobile.filterTemplates
import md.vibecodium.mobile.filteredAncestorsForQuery
import md.vibecodium.mobile.flattenExplorerTree
import md.vibecodium.mobile.formatDailyTimeText
import md.vibecodium.mobile.formatLocalizedDateTime
import md.vibecodium.mobile.formatLocalizedSyncStamp
import md.vibecodium.mobile.formatLocalizedTime
import md.vibecodium.mobile.indentAtCursor
import md.vibecodium.mobile.localizedDateHeading
import md.vibecodium.mobile.outdentAtCursor
import md.vibecodium.mobile.resolveAppLocale
import md.vibecodium.mobile.resolveAppZoneId
import md.vibecodium.mobile.resolveTimePattern
import md.vibecodium.mobile.timeZoneOptions
import md.vibecodium.mobile.timeZoneSummary
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.collect
import java.io.File
import java.text.SimpleDateFormat
import java.time.LocalDateTime
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.Date
import java.util.Locale

/** `--navbar-height: var(--touch-size-l)` in the Obsidian phone stylesheet. */
private val NavbarHeight = 52.dp

/** `--view-header-height: var(--touch-size-m)` on a phone. */
private val ViewHeaderHeight = 44.dp

/** Top margin for the floating header pills so they hover below the status bar. */
private val ViewHeaderTopPadding = 0.dp

/** Second floating action in the header gutter, right under the explorer toggle. */
private val NoteActionTop = 46.dp

/** Pitch between stacked floating actions, matching the explorer rail's tiles. */
private val NoteActionStep = 46.dp

/** Shell preference: whether the keyboard button shows the Enter/Backspace capsule. */
private const val KeyboardCapsuleExpandedKey = "editor_keyboard_capsule_expanded"

/** `lucide-folder-plus`, Obsidian's new-folder nav action. */
private val NewFolderIcon: ImageVector = ImageVector.Builder(
    name = "folder-plus",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(3f, 18f)
        lineTo(3f, 5f)
        curveTo(3f, 3.9f, 3.9f, 3f, 5f, 3f)
        lineTo(7.9f, 3f)
        curveTo(8.6f, 3f, 9.2f, 3.3f, 9.6f, 3.9f)
        lineTo(10.4f, 5.1f)
        curveTo(10.8f, 5.7f, 11.4f, 6f, 12.1f, 6f)
        lineTo(19f, 6f)
        curveTo(20.1f, 6f, 21f, 6.9f, 21f, 8f)
        lineTo(21f, 18f)
        curveTo(21f, 19.1f, 20.1f, 20f, 19f, 20f)
        lineTo(5f, 20f)
        curveTo(3.9f, 20f, 3f, 19.1f, 3f, 18f)
        close()
    }
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(12f, 10f)
        lineTo(12f, 16f)
        moveTo(9f, 13f)
        lineTo(15f, 13f)
    }
}.build()

/** `lucide-folder`, used for an existing folder (no plus). */
private val FolderIcon: ImageVector = ImageVector.Builder(
    name = "folder",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(3f, 18f)
        lineTo(3f, 5f)
        curveTo(3f, 3.9f, 3.9f, 3f, 5f, 3f)
        lineTo(7.9f, 3f)
        curveTo(8.6f, 3f, 9.2f, 3.3f, 9.6f, 3.9f)
        lineTo(10.4f, 5.1f)
        curveTo(10.8f, 5.7f, 11.4f, 6f, 12.1f, 6f)
        lineTo(19f, 6f)
        curveTo(20.1f, 6f, 21f, 6.9f, 21f, 8f)
        lineTo(21f, 18f)
        curveTo(21f, 19.1f, 20.1f, 20f, 19f, 20f)
        lineTo(5f, 20f)
        curveTo(3.9f, 20f, 3f, 19.1f, 3f, 18f)
        close()
    }
}.build()

/** `lucide-edit`, Obsidian's "new note" nav action. */
private val NewNoteIcon: ImageVector = ImageVector.Builder(
    name = "new-note",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(12f, 3f)
        lineTo(5f, 3f)
        curveTo(3.9f, 3f, 3f, 3.9f, 3f, 5f)
        lineTo(3f, 19f)
        curveTo(3f, 20.1f, 3.9f, 21f, 5f, 21f)
        lineTo(19f, 21f)
        curveTo(20.1f, 21f, 21f, 20.1f, 21f, 19f)
        lineTo(21f, 12f)
    }
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(18.4f, 2.6f)
        curveTo(19.2f, 1.8f, 20.4f, 1.8f, 21.2f, 2.6f)
        curveTo(22f, 3.4f, 22f, 4.6f, 21.2f, 5.4f)
        lineTo(12.2f, 14.4f)
        curveTo(12f, 14.6f, 11.7f, 14.8f, 11.4f, 14.9f)
        lineTo(8.5f, 15.7f)
        lineTo(9.3f, 12.8f)
        curveTo(9.4f, 12.5f, 9.6f, 12.2f, 9.8f, 12f)
        close()
    }
}.build()

/** `lucide-calendar`, the calendar sidebar icon. */
internal val CalendarIcon: ImageVector = ImageVector.Builder(
    name = "calendar",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(5f, 4f)
        curveTo(3.9f, 4f, 3f, 4.9f, 3f, 6f)
        lineTo(3f, 20f)
        curveTo(3f, 21.1f, 3.9f, 22f, 5f, 22f)
        lineTo(19f, 22f)
        curveTo(20.1f, 22f, 21f, 21.1f, 21f, 20f)
        lineTo(21f, 6f)
        curveTo(21f, 4.9f, 20.1f, 4f, 19f, 4f)
        close()
        moveTo(16f, 2f)
        lineTo(16f, 6f)
        moveTo(8f, 2f)
        lineTo(8f, 6f)
        moveTo(3f, 10f)
        lineTo(21f, 10f)
    }
}.build()

/** `lucide-calendar-plus`, the daily-note action (matching desktop `ICON_CALENDAR_PLUS`). */
private val CalendarPlusIcon: ImageVector = ImageVector.Builder(
    name = "calendar-plus",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(5f, 4f)
        curveTo(3.9f, 4f, 3f, 4.9f, 3f, 6f)
        lineTo(3f, 20f)
        curveTo(3f, 21.1f, 3.9f, 22f, 5f, 22f)
        lineTo(19f, 22f)
        curveTo(20.1f, 22f, 21f, 21.1f, 21f, 20f)
        lineTo(21f, 6f)
        curveTo(21f, 4.9f, 20.1f, 4f, 19f, 4f)
        close()
        moveTo(16f, 2f)
        lineTo(16f, 6f)
        moveTo(8f, 2f)
        lineTo(8f, 6f)
        moveTo(3f, 10f)
        lineTo(21f, 10f)
        moveTo(12f, 13.5f)
        lineTo(12f, 18.5f)
        moveTo(9.5f, 16f)
        lineTo(14.5f, 16f)
    }
}.build()

/** `lucide-chevrons-up-down`, Obsidian's collapse/expand-all action. */
private val CollapseAllIcon: ImageVector = ImageVector.Builder(
    name = "chevrons-up-down",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(7f, 15f)
        lineTo(12f, 20f)
        lineTo(17f, 15f)
        moveTo(7f, 9f)
        lineTo(12f, 4f)
        lineTo(17f, 9f)
    }
}.build()

/** `lucide-eye`, the explorer preview toggle. */
private val EyeIcon: ImageVector = ImageVector.Builder(
    name = "eye",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(2f, 12f)
        curveTo(2f, 12f, 5.5f, 5f, 12f, 5f)
        curveTo(18.5f, 5f, 22f, 12f, 22f, 12f)
        curveTo(22f, 12f, 18.5f, 19f, 12f, 19f)
        curveTo(5.5f, 19f, 2f, 12f, 2f, 12f)
        close()
        moveTo(12f, 9f)
        curveTo(13.66f, 9f, 15f, 10.34f, 15f, 12f)
        curveTo(15f, 13.66f, 13.66f, 15f, 12f, 15f)
        curveTo(10.34f, 15f, 9f, 13.66f, 9f, 12f)
        curveTo(9f, 10.34f, 10.34f, 9f, 12f, 9f)
        close()
    }
}.build()

/** Material `sync`: two circular arrows. */
private val SyncArrowsIcon: ImageVector = ImageVector.Builder(
    name = "sync",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = SolidColor(Color.Black)) {
        moveTo(12f, 4f)
        verticalLineTo(1f)
        lineTo(8f, 5f)
        lineTo(12f, 9f)
        verticalLineTo(6f)
        curveTo(15.31f, 6f, 18f, 8.69f, 18f, 12f)
        curveTo(18f, 13.01f, 17.75f, 13.97f, 17.3f, 14.8f)
        lineTo(18.76f, 16.26f)
        curveTo(19.54f, 15.03f, 20f, 13.57f, 20f, 12f)
        curveTo(20f, 7.58f, 16.42f, 4f, 12f, 4f)
        close()
        moveTo(12f, 18f)
        curveTo(8.69f, 18f, 6f, 15.31f, 6f, 12f)
        curveTo(6f, 10.99f, 6.25f, 10.03f, 6.7f, 9.2f)
        lineTo(5.24f, 7.74f)
        curveTo(4.46f, 8.97f, 4f, 10.43f, 4f, 12f)
        curveTo(4f, 16.42f, 7.58f, 20f, 12f, 20f)
        verticalLineTo(23f)
        lineTo(16f, 19f)
        lineTo(12f, 15f)
        close()
    }
}.build()

/** Material `undo`, matching the desktop toolbar action. */
private val UndoIcon: ImageVector = ImageVector.Builder(
    name = "undo",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes(
        "M12.5 8c-2.65 0-5.05.99-6.9 2.6L2 7v9h9l-3.62-3.62c1.39-1.16 3.16-1.88 " +
            "5.12-1.88 3.54 0 6.55 2.31 7.6 5.5l2.37-.78C21.08 11.03 17.15 8 12.5 8z",
    ),
    fill = SolidColor(Color.Black),
).build()

/** Material `redo`, the counterpart of [UndoIcon]. */
private val RedoIcon: ImageVector = ImageVector.Builder(
    name = "redo",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).addPath(
    pathData = addPathNodes(
        "M18.4 10.6C16.55 8.99 14.15 8 11.5 8c-4.65 0-8.58 3.03-9.96 7.22L3.9 16c1.05-3.19 " +
            "4.05-5.5 7.6-5.5 1.95 0 3.73.72 5.12 1.88L13 16h9V7l-3.6 3.6z",
    ),
    fill = SolidColor(Color.Black),
).build()

/** `lucide-history`, the desktop client's recent-files icon. */
private val HistoryIcon: ImageVector = ImageVector.Builder(
    name = "history",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(3f, 12f)
        arcTo(9f, 9f, 0f, true, false, 12f, 3f)
        arcTo(9.75f, 9.75f, 0f, false, false, 5.26f, 5.74f)
        lineTo(3f, 8f)
        moveTo(3f, 3f)
        lineTo(3f, 8f)
        lineTo(8f, 8f)
        moveTo(12f, 7f)
        lineTo(12f, 12f)
        lineTo(16f, 14f)
    }
}.build()

/** `lucide-arrow-right`, the "move to folder" action. */
private val MoveIcon: ImageVector = ImageVector.Builder(
    name = "move-right",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(4f, 12f)
        lineTo(20f, 12f)
        moveTo(14f, 6f)
        lineTo(20f, 12f)
        lineTo(14f, 18f)
    }
}.build()

/** `lucide-copy`, used for "make a copy". */
private val CopyIcon: ImageVector = ImageVector.Builder(
    name = "copy",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(9f, 9f)
        lineTo(20f, 9f)
        lineTo(20f, 20f)
        lineTo(9f, 20f)
        close()
        moveTo(15f, 5f)
        lineTo(15f, 4f)
        lineTo(4f, 4f)
        lineTo(4f, 15f)
        lineTo(5f, 15f)
    }
}.build()

/** `lucide-clipboard`, used for "copy path". */
private val ClipboardIcon: ImageVector = ImageVector.Builder(
    name = "clipboard",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(9f, 4f)
        lineTo(15f, 4f)
        moveTo(9f, 2f)
        lineTo(15f, 2f)
        lineTo(15f, 6f)
        lineTo(9f, 6f)
        close()
        moveTo(7f, 4f)
        lineTo(5f, 4f)
        lineTo(5f, 21f)
        lineTo(19f, 21f)
        lineTo(19f, 4f)
        lineTo(17f, 4f)
    }
}.build()

/** `lucide-trash-2`, the destructive action. */
private val TrashIcon: ImageVector = ImageVector.Builder(
    name = "trash",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(4f, 7f)
        lineTo(20f, 7f)
        moveTo(10f, 7f)
        lineTo(10f, 4f)
        lineTo(14f, 4f)
        lineTo(14f, 7f)
        moveTo(6f, 7f)
        lineTo(7f, 20f)
        lineTo(17f, 20f)
        lineTo(18f, 7f)
        moveTo(10f, 11f)
        lineTo(10f, 16f)
        moveTo(14f, 11f)
        lineTo(14f, 16f)
    }
}.build()

/** A tab with a cross: "close all tabs". */
private val CloseTabsIcon: ImageVector = ImageVector.Builder(
    name = "close-tabs",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(5f, 4f)
        lineTo(19f, 4f)
        quadTo(21f, 4f, 21f, 6f)
        lineTo(21f, 18f)
        quadTo(21f, 20f, 19f, 20f)
        lineTo(5f, 20f)
        quadTo(3f, 20f, 3f, 18f)
        lineTo(3f, 6f)
        quadTo(3f, 4f, 5f, 4f)
        close()
        moveTo(9f, 9f)
        lineTo(15f, 15f)
        moveTo(15f, 9f)
        lineTo(9f, 15f)
    }
}.build()

/** `lucide-keyboard`, shown after placing the caret before the IME opens. */
private val KeyboardIcon: ImageVector = ImageVector.Builder(
    name = "keyboard",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 1.75f,
        strokeLineCap = StrokeCap.Round,
    ) {
        moveTo(5f, 6f)
        lineTo(19f, 6f)
        quadTo(21f, 6f, 21f, 8f)
        lineTo(21f, 16f)
        quadTo(21f, 18f, 19f, 18f)
        lineTo(5f, 18f)
        quadTo(3f, 18f, 3f, 16f)
        lineTo(3f, 8f)
        quadTo(3f, 6f, 5f, 6f)
        close()
        moveTo(6f, 9f)
        lineTo(6.1f, 9f)
        moveTo(10f, 9f)
        lineTo(10.1f, 9f)
        moveTo(14f, 9f)
        lineTo(14.1f, 9f)
        moveTo(18f, 9f)
        lineTo(18.1f, 9f)
        moveTo(8f, 12f)
        lineTo(8.1f, 12f)
        moveTo(12f, 12f)
        lineTo(12.1f, 12f)
        moveTo(16f, 12f)
        lineTo(16.1f, 12f)
        moveTo(7f, 15f)
        lineTo(17f, 15f)
    }
}.build()

/** `lucide-corner-down-left`, the Enter key of the floating keyboard panel. */
private val EnterIcon: ImageVector = ImageVector.Builder(
    name = "return",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 1.75f,
        strokeLineCap = StrokeCap.Round,
        strokeLineJoin = StrokeJoin.Round,
    ) {
        moveTo(20f, 4f)
        lineTo(20f, 11f)
        quadTo(20f, 15f, 16f, 15f)
        lineTo(4f, 15f)
        moveTo(9f, 10f)
        lineTo(4f, 15f)
        lineTo(9f, 20f)
    }
}.build()

/** `lucide-delete`, the Backspace key of the floating keyboard panel. */
private val BackspaceIcon: ImageVector = ImageVector.Builder(
    name = "backspace",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 1.75f,
        strokeLineCap = StrokeCap.Round,
        strokeLineJoin = StrokeJoin.Round,
    ) {
        moveTo(20f, 5f)
        lineTo(9f, 5f)
        lineTo(2f, 12f)
        lineTo(9f, 19f)
        lineTo(20f, 19f)
        quadTo(22f, 19f, 22f, 17f)
        lineTo(22f, 7f)
        quadTo(22f, 5f, 20f, 5f)
        close()
        moveTo(18f, 9f)
        lineTo(12f, 15f)
        moveTo(12f, 9f)
        lineTo(18f, 15f)
    }
}.build()

/** Material `remove`: the bar of `add` without the upright stroke. */
private val MinusIcon: ImageVector = ImageVector.Builder(
    name = "remove",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = SolidColor(Color.Black)) {
        moveTo(5f, 11f)
        lineTo(19f, 11f)
        lineTo(19f, 13f)
        lineTo(5f, 13f)
        close()
    }
}.build()

/** Collapsed floating sidebar: rounded frame with a minimal inner bar. */
private val SidebarToggleIcon: ImageVector = ImageVector.Builder(
    name = "sidebar-toggle",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 1.75f,
    ) {
        moveTo(5f, 2f)
        lineTo(19f, 2f)
        quadTo(23f, 2f, 23f, 6f)
        lineTo(23f, 18f)
        quadTo(23f, 22f, 19f, 22f)
        lineTo(5f, 22f)
        quadTo(1f, 22f, 1f, 18f)
        lineTo(1f, 6f)
        quadTo(1f, 2f, 5f, 2f)
        close()
    }
    path(fill = SolidColor(Color.Black)) {
        moveTo(5f, 5f)
        curveTo(5.55f, 5f, 6f, 5.45f, 6f, 6f)
        lineTo(6f, 18f)
        curveTo(6f, 18.55f, 5.55f, 19f, 5f, 19f)
        curveTo(4.45f, 19f, 4f, 18.55f, 4f, 18f)
        lineTo(4f, 6f)
        curveTo(4f, 5.45f, 4.45f, 5f, 5f, 5f)
        close()
    }
}.build()

/** Collapsed pinned sidebar: just the rounded frame, no inner fill. */
private val SidebarEmptyIcon: ImageVector = ImageVector.Builder(
    name = "sidebar-empty",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 1.75f,
    ) {
        moveTo(5f, 2f)
        lineTo(19f, 2f)
        quadTo(23f, 2f, 23f, 6f)
        lineTo(23f, 18f)
        quadTo(23f, 22f, 19f, 22f)
        lineTo(5f, 22f)
        quadTo(1f, 22f, 1f, 18f)
        lineTo(1f, 6f)
        quadTo(1f, 2f, 5f, 2f)
        close()
    }
}.build()

/**
 * Unpinned open sidebar: the rounded square with the inner fill at half width.
 */
private val SidebarCloseIcon: ImageVector = ImageVector.Builder(
    name = "sidebar-close",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 1.75f,
    ) {
        moveTo(5f, 2f)
        lineTo(19f, 2f)
        quadTo(23f, 2f, 23f, 6f)
        lineTo(23f, 18f)
        quadTo(23f, 22f, 19f, 22f)
        lineTo(5f, 22f)
        quadTo(1f, 22f, 1f, 18f)
        lineTo(1f, 6f)
        quadTo(1f, 2f, 5f, 2f)
        close()
    }
    path(fill = SolidColor(Color.Black)) {
        moveTo(6f, 5f)
        lineTo(10.5f, 5f)
        quadTo(13f, 5f, 13f, 7f)
        lineTo(13f, 17f)
        quadTo(13f, 19f, 10.5f, 19f)
        lineTo(6f, 19f)
        quadTo(4f, 19f, 4f, 17f)
        lineTo(4f, 7f)
        quadTo(4f, 5f, 6f, 5f)
        close()
    }
}.build()

/** Pinned state: extend the sidebar fill inside the frame, leaving a dark inset. */
private val SidebarPinnedIcon: ImageVector = ImageVector.Builder(
    name = "sidebar-pinned",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(5f, 2f)
        lineTo(19f, 2f)
        quadTo(23f, 2f, 23f, 6f)
        lineTo(23f, 18f)
        quadTo(23f, 22f, 19f, 22f)
        lineTo(5f, 22f)
        quadTo(1f, 22f, 1f, 18f)
        lineTo(1f, 6f)
        quadTo(1f, 2f, 5f, 2f)
        close()
    }
    path(fill = SolidColor(Color.Black)) {
        moveTo(6f, 5f)
        lineTo(18f, 5f)
        quadTo(19.5f, 5f, 19.5f, 6.5f)
        lineTo(19.5f, 17.5f)
        quadTo(19.5f, 19f, 18f, 19f)
        lineTo(6f, 19f)
        quadTo(4.5f, 19f, 4.5f, 17.5f)
        lineTo(4.5f, 6.5f)
        quadTo(4.5f, 5f, 6f, 5f)
        close()
    }
}.build()

/** `lucide-sun`, shown in dark mode to switch to light. */
private val SunIcon: ImageVector = ImageVector.Builder(
    name = "sun",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(16f, 12f)
        arcTo(4f, 4f, 0f, true, true, 8f, 12f)
        arcTo(4f, 4f, 0f, true, true, 16f, 12f)
        moveTo(12f, 2f)
        lineTo(12f, 4f)
        moveTo(12f, 20f)
        lineTo(12f, 22f)
        moveTo(2f, 12f)
        lineTo(4f, 12f)
        moveTo(20f, 12f)
        lineTo(22f, 12f)
        moveTo(4.93f, 4.93f)
        lineTo(6.34f, 6.34f)
        moveTo(17.66f, 17.66f)
        lineTo(19.07f, 19.07f)
        moveTo(4.93f, 19.07f)
        lineTo(6.34f, 17.66f)
        moveTo(17.66f, 6.34f)
        lineTo(19.07f, 4.93f)
    }
}.build()

/** `lucide-moon`, shown in light mode to switch to dark. */
private val MoonIcon: ImageVector = ImageVector.Builder(
    name = "moon",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = SolidColor(Color.Black)) {
        moveTo(21f, 12.79f)
        arcTo(9f, 9f, 0f, true, true, 11.21f, 3f)
        arcTo(7f, 7f, 0f, false, false, 21f, 12.79f)
        close()
    }
}.build()

/** `lucide-book-open`, used for the reading-view action. */
private val BookOpenIcon: ImageVector = ImageVector.Builder(
    name = "book-open",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(12f, 7f)
        lineTo(12f, 21f)
    }
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(3f, 18f)
        curveTo(2.45f, 18f, 2f, 17.55f, 2f, 17f)
        lineTo(2f, 4f)
        curveTo(2f, 3.45f, 2.45f, 3f, 3f, 3f)
        lineTo(8f, 3f)
        curveTo(10.21f, 3f, 12f, 4.79f, 12f, 7f)
        curveTo(12f, 4.79f, 13.79f, 3f, 16f, 3f)
        lineTo(21f, 3f)
        curveTo(21.55f, 3f, 22f, 3.45f, 22f, 4f)
        lineTo(22f, 17f)
        curveTo(22f, 17.55f, 21.55f, 18f, 21f, 18f)
        lineTo(15f, 18f)
        curveTo(13.34f, 18f, 12f, 19.34f, 12f, 21f)
        curveTo(12f, 19.34f, 10.66f, 18f, 9f, 18f)
        close()
    }
}.build()

/** `lucide-edit-3`, used for the edit-view action. */
private val EditThreeIcon: ImageVector = ImageVector.Builder(
    name = "edit-3",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(13f, 21f)
        lineTo(21f, 21f)
    }
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(16.5f, 3.5f)
        curveTo(17.33f, 2.67f, 18.67f, 2.67f, 19.5f, 3.5f)
        curveTo(20.33f, 4.33f, 20.33f, 5.67f, 19.5f, 6.5f)
        lineTo(7f, 19f)
        lineTo(3f, 20f)
        lineTo(4f, 16f)
        close()
    }
}.build()

private val EditorFontSize = 15.sp
private val EditorLineHeight = 22.sp

@Composable
fun VibecodiumApp(controller: VibecodiumController) {
    val state = controller.state
    val density = LocalDensity.current
    val dark = when (state.settings.themeMode) {
        ThemeMode.Dark -> true
        ThemeMode.Light -> false
        ThemeMode.System -> isSystemInDarkTheme()
    }
    val palette = if (dark) state.themeDarkPalette else state.themeLightPalette
    val context = LocalContext.current
    val deviceLocale = LocalConfiguration.current.locales.get(0) ?: Locale.getDefault()
    val localization = state.settings.localization
    val appLocale = remember(localization.appLanguage, deviceLocale) {
        resolveAppLocale(localization.appLanguage, deviceLocale)
    }
    val appZoneId = remember(localization.timeZoneId) {
        resolveAppZoneId(localization.timeZoneId)
    }
    val appTimePattern = remember(localization.timeFormatMode, context) {
        resolveTimePattern(localization.timeFormatMode, context)
    }
    val appStrings = remember(appLocale) { appStringsFor(appLocale) }
    LaunchedEffect(dark, palette) {
        controller.applyNativePalette(dark)
    }
    VibecodiumTheme(palette) {
        CompositionLocalProvider(
            LocalDensity provides Density(
                density.density,
                density.fontScale * state.settings.textScale,
            ),
            LocalAppLocale provides appLocale,
            LocalAppZoneId provides appZoneId,
            LocalAppTimePattern provides appTimePattern,
            LocalAppStrings provides appStrings,
        ) {
            BackHandler(
                enabled = state.templatePickerOpen || state.vaultChooserOpen || state.settingsOpen ||
                    state.drawer != null || state.viewerPath != null || state.historyIndex > 0 ||
                    state.explorerMenuPath != null || state.movePath != null ||
                    state.explorerRenamePath != null || state.titleRenamePath != null,
            ) {
                controller.back()
            }
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
                when {
                    state.booting -> BootScreen()
                    state.vaultName == null -> StartScreen(state, controller)
                    else -> PhoneShell(state, controller)
                }
                Box(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .windowInsetsBottomHeight(WindowInsets.navigationBars)
                        // The system navigation bar is deliberately independent
                        // of the Obsidian theme.
                        .background(Color.Black),
                )
                state.message?.let { message ->
                    MessageBar(message) { controller.dismissMessage() }
                }
                state.deletePath?.let { path ->
                    DeleteDialog(path, state.folders.contains(path), controller)
                }
                state.renamePath?.let {
                    RenameDialog(state, controller)
                }
                if (state.movePath != null) {
                    MoveDialog(state, controller)
                }
                if (state.vaultChooserOpen) {
                    VaultChooserDialog(state, controller)
                }
                if (state.templatePickerOpen) {
                    TemplatePickerDialog(state, controller)
                }
                if (state.explorerMenuPath != null) {
                    ExplorerContextMenu(state, controller)
                }
            }
        }
    }
}

@Composable
private fun BootScreen() {
    Box(
        Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
        contentAlignment = Alignment.Center,
    ) {
        CircularProgressIndicator(
            modifier = Modifier.size(34.dp),
            strokeWidth = 3.dp,
        )
    }
}

@Composable
private fun StartScreen(state: UiState, controller: VibecodiumController) {
    val folderPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree(),
    ) { uri ->
        if (uri != null) controller.openSafVault(uri)
    }

    Column(
        Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .systemBarsPadding()
            .padding(24.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        Text("Vibecodium", fontSize = 30.sp, fontWeight = FontWeight.SemiBold)
        Text(
            LocalAppStrings.current.startTagline,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            fontSize = 13.sp,
        )
        Spacer(Modifier.height(28.dp))
        if (state.knownVaults.isNotEmpty()) {
            OutlinedButton(
                onClick = { controller.openVaultChooser() },
                enabled = !state.loading,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(LocalAppStrings.current.startChooseVault)
            }
            Spacer(Modifier.height(8.dp))
        }
        Button(
            onClick = { folderPicker.launch(null) },
            enabled = !state.loading,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(LocalAppStrings.current.startOpenFolder)
        }
        Spacer(Modifier.height(8.dp))
        OutlinedButton(
            onClick = { controller.createDemoVault() },
            enabled = !state.loading,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(LocalAppStrings.current.startCreateDemo)
        }
        if (state.loading) {
            Spacer(Modifier.height(16.dp))
            LinearProgressIndicator(Modifier.fillMaxWidth())
        }
        Spacer(Modifier.height(16.dp))
        Text(
            LocalAppStrings.current.startSafNote,
            fontSize = 12.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/**
 * The part of [UiState] the editor actually reads. Bundling it lets Compose
 * skip the editor when only an overlay (drawer, tabs, menu) changes.
 */
@Immutable
private data class EditorSlice(
    val tabs: List<Tab>,
    val activeTab: Int,
    val editorMode: EditorMode,
    val lines: List<MarkdownLine>,
    val markdownText: String,
    val bookmarks: Bookmarks,
    val stats: DocStats,
    val headings: HeadingsSettings,
    val highlightCurrentLine: Boolean,
    val highlightWrappedLineInGutter: Boolean,
    val find: FindUiState = FindUiState(),
    val settingsOpen: Boolean = false,
    val overlayOpen: Boolean = false,
    val titleRenamePath: String? = null,
    val focusRequestId: Long = 0L,
)

/**
 * New tabs are appended to [tabs], so the reversed indices show the most
 * recently opened or created note at the top. Switching between existing tabs
 * does not change their position.
 */
internal fun newestFirstTabOrder(tabs: List<Tab>): List<Int> = tabs.indices.reversed().toList()

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PhoneShell(state: UiState, controller: VibecodiumController) {
    android.util.Log.d("RecompDbg", "PhoneShell")
    val editor = remember(controller) {
        derivedStateOf {
            val current = controller.state
            EditorSlice(
                tabs = current.tabs,
                activeTab = current.activeTab,
                editorMode = current.editorMode,
                lines = current.lines,
                markdownText = current.markdownText,
                bookmarks = current.bookmarks,
                stats = current.stats,
                headings = current.settings.headings,
                highlightCurrentLine = current.settings.highlightCurrentLine,
                highlightWrappedLineInGutter = current.settings.highlightWrappedLineInGutter,
                find = current.find,
                settingsOpen = current.settingsOpen,
                overlayOpen = current.settingsOpen || current.renamePath != null ||
                    current.titleRenamePath != null || current.templatePickerOpen ||
                    current.deletePath != null || current.vaultChooserOpen,
                titleRenamePath = current.titleRenamePath,
                focusRequestId = current.focusRequestId,
            )
        }
    }
    // MIUI briefly reports no navigation bar while the screen wakes up. If the
    // layout follows that transient, both native surfaces resize twice (the
    // visible "squeeze"). Own the bottom inset here, with the last real height,
    // instead of letting systemBarsPadding apply an animated value.
    val density = LocalDensity.current
    val palette = LocalVibecodiumPalette.current
    val orientation = LocalConfiguration.current.orientation
    val shellContext = LocalContext.current
    val shellInsetsPrefs = remember(shellContext) {
        shellContext.getSharedPreferences("vibecodium", Context.MODE_PRIVATE)
    }
    // Persist the last real bar heights per orientation so cold start lays out
    // at its final height on frame 0 instead of shrinking when WindowInsets
    // arrive (which squishes TextureView and invalidates the cold-start snapshot).
    val layoutDirection = LocalLayoutDirection.current
    val navBarBottomPx = WindowInsets.navigationBars.getBottom(density)
    val navBarLeftPx = WindowInsets.navigationBars.getLeft(density, layoutDirection)
    val navBarRightPx = WindowInsets.navigationBars.getRight(density, layoutDirection)
    // On phones in landscape, the 3-button nav bar moves to the left/right
    // edge (horizontal > 0, bottom == 0). Never keep a stale portrait/transition
    // bottom bar inset when the buttons are on the side.
    val navBarOnSide = navBarLeftPx > 0 || navBarRightPx > 0
    val navBarPrefKey = "stable_nav_bar_bottom_px:$orientation"
    var stableNavBarBottomPx by rememberSaveable(orientation) {
        mutableStateOf(
            when {
                navBarBottomPx > 0 && !navBarOnSide -> navBarBottomPx
                navBarOnSide -> 0
                else -> shellInsetsPrefs.getInt(navBarPrefKey, 0)
            },
        )
    }
    LaunchedEffect(navBarBottomPx, navBarOnSide, orientation) {
        if (navBarBottomPx > 0 && !navBarOnSide) {
            if (navBarBottomPx != stableNavBarBottomPx) stableNavBarBottomPx = navBarBottomPx
            if (shellInsetsPrefs.getInt(navBarPrefKey, -1) != navBarBottomPx) {
                shellInsetsPrefs.edit().putInt(navBarPrefKey, navBarBottomPx).apply()
            }
        } else if (navBarOnSide && navBarBottomPx == 0) {
            if (stableNavBarBottomPx != 0) stableNavBarBottomPx = 0
            if (shellInsetsPrefs.getInt(navBarPrefKey, -1) != 0) {
                shellInsetsPrefs.edit().putInt(navBarPrefKey, 0).apply()
            }
        }
    }
    val topInsetRawPx = WindowInsets.safeDrawing.only(WindowInsetsSides.Top).getTop(density)
    val topInsetPrefKey = "stable_top_inset_px:$orientation"
    var stableTopInsetPx by rememberSaveable(orientation) {
        mutableStateOf(
            if (topInsetRawPx > 0) topInsetRawPx else shellInsetsPrefs.getInt(topInsetPrefKey, 0),
        )
    }
    LaunchedEffect(topInsetRawPx, orientation) {
        if (topInsetRawPx > 0) {
            if (topInsetRawPx != stableTopInsetPx) stableTopInsetPx = topInsetRawPx
            if (shellInsetsPrefs.getInt(topInsetPrefKey, -1) != topInsetRawPx) {
                shellInsetsPrefs.edit().putInt(topInsetPrefKey, topInsetRawPx).apply()
            }
        }
    }
    val stableNavBottom = with(density) { stableNavBarBottomPx.toDp() }
    val stableTopInset = with(density) { stableTopInsetPx.toDp() }
    val imeVisible = WindowInsets.isImeVisible
    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            // safeDrawing also covers display cutouts and caption bars that
            // tablets report instead of a plain status-bar inset.
            .padding(top = stableTopInset)
            .windowInsetsPadding(
                WindowInsets.navigationBars.only(WindowInsetsSides.Horizontal),
            )
            .padding(bottom = stableNavBottom),
    ) {
        val isTablet = maxWidth >= 600.dp
        val context = LocalContext.current
        val sidebarPrefs = remember(context) {
            context.getSharedPreferences("vibecodium", Context.MODE_PRIVATE)
        }
        val minTabletSidebarWidth = 220.dp
        val maxTabletSidebarWidth = minOf(520.dp, maxWidth * 0.6f)
            .coerceAtLeast(minTabletSidebarWidth)
        val defaultTabletSidebarWidth = (maxWidth * 0.30f)
            .coerceIn(260.dp, 360.dp)
            .coerceIn(minTabletSidebarWidth, maxTabletSidebarWidth)
        var sidebarPinned by rememberSaveable {
            mutableStateOf(sidebarPrefs.getBoolean("tablet_sidebar_pinned", false))
        }
        var sidebarPinnedVisible by rememberSaveable {
            mutableStateOf(sidebarPrefs.getBoolean("tablet_sidebar_pinned_visible", true))
        }
        var sidebarWidthDp by rememberSaveable {
            mutableStateOf(
                sidebarPrefs.getFloat(
                    "tablet_sidebar_width_dp",
                    defaultTabletSidebarWidth.value,
                )
            )
        }
        val effectiveSidebarWidth = sidebarWidthDp.dp
            .coerceIn(minTabletSidebarWidth, maxTabletSidebarWidth)
        var sidebarResizing by remember { mutableStateOf(false) }
        var sidebarPinning by remember { mutableStateOf(false) }
        val sidebarPinScope = rememberCoroutineScope()
        val showPinnedSidebar = isTablet && sidebarPinned && sidebarPinnedVisible
        val pinnedSidebarWidth = if (showPinnedSidebar) effectiveSidebarWidth else 0.dp
        val persistSidebarWidth = {
            sidebarPrefs.edit()
                .putFloat("tablet_sidebar_width_dp", sidebarWidthDp)
                .apply()
        }
        val setSidebarPinned: (Boolean) -> Unit = { pinned ->
            sidebarPinned = pinned
            sidebarPrefs.edit()
                .putBoolean("tablet_sidebar_pinned", pinned)
                .apply()
        }
        val setSidebarPinnedVisible: (Boolean) -> Unit = { visible ->
            sidebarPinnedVisible = visible
            sidebarPrefs.edit()
                .putBoolean("tablet_sidebar_pinned_visible", visible)
                .apply()
        }
        val unpinSidebar: () -> Unit = {
            setSidebarPinned(false)
            setSidebarPinnedVisible(true)
            if (controller.state.drawer != Drawer.Left) {
                controller.toggleDrawer(Drawer.Left)
            }
        }
        val drawerWidth = phoneDrawerWidth(maxWidth)
        val leftDrawerWidth = leftDrawerWidth(maxWidth)
        val navbarEnabled = state.settings.navbarEnabled
        val focusManager = LocalFocusManager.current
        var chromeHidden by remember { mutableStateOf(false) }
        val lastAnchor = remember { floatArrayOf(0f) }
        val lastScrollVal = remember { floatArrayOf(0f) }
        val chromeProgress = animateFloatAsState(
            targetValue = if (chromeHidden) 0f else 1f,
            animationSpec = tween(160),
            label = "chrome",
        )
        val navProgress = animateFloatAsState(
            targetValue = if (navbarEnabled && !imeVisible && !chromeHidden) {
                1f
            } else {
                0f
            },
            animationSpec = tween(160),
            label = "navbar",
        )
        LaunchedEffect(state.drawer) {
            if (state.drawer != null) focusManager.clearFocus()
        }
        LaunchedEffect(
            state.drawer,
            state.viewerPath,
            state.settingsOpen,
            editor.value.activeTab,
            editor.value.editorMode,
            editor.value.titleRenamePath,
        ) {
            chromeHidden = false
            lastAnchor[0] = 0f
            lastScrollVal[0] = 0f
        }
        LaunchedEffect(state.settings.autoHideChrome) {
            if (!state.settings.autoHideChrome) chromeHidden = false
        }
        val onEditorScroll: (Float, Float, Boolean) -> Unit = remember {
            { scroll, maxY, isUserGesture ->
                if (!controller.state.settings.autoHideChrome) {
                    if (chromeHidden) chromeHidden = false
                    lastAnchor[0] = 0f
                    lastScrollVal[0] = scroll
                } else if (!isUserGesture) {
                    if (maxY <= 0.5f || !chromeHidden) {
                        chromeHidden = false
                    }
                    lastAnchor[0] = scroll
                    lastScrollVal[0] = scroll
                } else {
                    val anchor = lastAnchor[0]
                    val prev = lastScrollVal[0]
                    lastScrollVal[0] = scroll
                    if (maxY <= 0.5f || scroll <= 2f) {
                        if (chromeHidden) chromeHidden = false
                        lastAnchor[0] = 0f
                    } else {
                        if (scroll > prev && prev < anchor) {
                            lastAnchor[0] = prev
                        } else if (scroll < prev && prev > anchor) {
                            lastAnchor[0] = prev
                        }
                        val currentAnchor = lastAnchor[0]
                        val delta = scroll - currentAnchor
                        if (delta > 24f) {
                            if (!chromeHidden) chromeHidden = true
                            lastAnchor[0] = scroll
                        } else if (delta < -24f) {
                            if (chromeHidden) chromeHidden = false
                            lastAnchor[0] = scroll
                        }
                    }
                }
            }
        }
        Box(Modifier.fillMaxSize()) {
            Box(Modifier.fillMaxSize().padding(start = pinnedSidebarWidth)) {
                EditorArea(
                    editor.value,
                    controller,
                    state.settings.editorFontDp,
                    state.settings.codeFontDp,
                    state.settings.textFontFace,
                    state.settings.codeFontFace,
                    state.settings.headings,
                    imeVisible,
                    navbarEnabled,
                    chromeProgress,
                    // Drawers are full-screen browsing surfaces; the keyboard
                    // must not cover them.
                    state.drawer != null && !showPinnedSidebar,
                    pinnedSidebarWidth,
                    sidebarResizing,
                    onEditorScroll,
                )
            }

            val pinSidebar: () -> Unit = {
                sidebarPinning = true
                sidebarPinScope.launch {
                    delay(220)
                    focusManager.clearFocus()
                    controller.closeOverlays()
                    setSidebarPinned(true)
                    setSidebarPinnedVisible(true)
                    sidebarPinning = false
                }
            }

            if (!showPinnedSidebar) {
                Box(
                    Modifier
                        .align(Alignment.TopStart)
                        .graphicsLayer {
                            alpha = chromeProgress.value
                            translationY = -(56.dp + ViewHeaderTopPadding).toPx() * (1f - chromeProgress.value)
                        }
                        .semantics {
                            if (chromeProgress.value < 0.05f) invisibleToUser()
                        },
                ) {
                    FloatingIconButton(
                        icon = if (isTablet && sidebarPinned) SidebarEmptyIcon else SidebarToggleIcon,
                        description = LocalAppStrings.current.noteOpenExplorer,
                        tint = if (state.drawer == Drawer.Left) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurface
                        },
                        modifier = Modifier
                            .padding(start = 6.dp, top = ViewHeaderTopPadding)
                            .size(44.dp),
                        fillOnLongPress = sidebarPinning,
                        onLongClick = if (isTablet) {
                            if (sidebarPinned) unpinSidebar else pinSidebar
                        } else {
                            null
                        },
                    ) {
                        if (isTablet && sidebarPinned) {
                            setSidebarPinnedVisible(true)
                        } else {
                            controller.toggleDrawer(Drawer.Left)
                        }
                    }
                }
            }

            if (controller.popupCover) {
                Box(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .height(2.dp)
                        .background(palette.overlay.compositeOver(palette.background)),
                )
            }

            Box(
                Modifier
                    .align(Alignment.BottomCenter)
                    .padding(start = pinnedSidebarWidth)
                    .graphicsLayer {
                        alpha = navProgress.value
                        translationY =
                            (NavbarHeight.toPx() + 24.dp.toPx()) * (1f - navProgress.value)
                    }
                    .semantics {
                        if (!navbarEnabled || imeVisible || navProgress.value < 0.05f) {
                            invisibleToUser()
                        }
                    },
            ) {
                MobileNavbar(
                    state,
                    controller,
                    Modifier
                        .padding(horizontal = 16.dp, vertical = 8.dp)
                        .fillMaxWidth()
                        .widthIn(max = 316.dp),
                )
            }

            if (state.drawer == Drawer.Left && !showPinnedSidebar) {
                // Opaque: the editor behind the explorer must not show through.
                DrawerBackdrop(alpha = 1f) {
                    focusManager.clearFocus()
                    controller.closeOverlays()
                }
            }
            // The drawer stays composed (just off-screen) once it has been
            // opened, so its native tree SurfaceView already has a rendered
            // surface when it opens again. Until then an opaque off-screen
            // panel takes its place: composing the whole drawer and tree on
            // the first frame was the largest cost of a cold start.
            var drawerWarm by remember { mutableStateOf(false) }
            val showDrawer = drawerWarm || state.drawer == Drawer.Left || showPinnedSidebar
            LaunchedEffect(state.drawer, showPinnedSidebar) {
                if (state.drawer == Drawer.Left || showPinnedSidebar) drawerWarm = true
            }
            if (showDrawer) {
                LeftDrawer(
                    state,
                    controller,
                    renameActive = state.explorerRenamePath != null,
                    pinned = showPinnedSidebar,
                    treeVisible = state.drawer == Drawer.Left || showPinnedSidebar,
                    onClose = {
                        if (showPinnedSidebar) {
                            setSidebarPinnedVisible(false)
                        }
                        focusManager.clearFocus()
                        controller.closeOverlays()
                    },
                    onPin = if (isTablet && !sidebarPinned) pinSidebar else null,
                    onUnpin = if (isTablet && sidebarPinned) unpinSidebar else null,
                    resizeFrozen = sidebarResizing,
                    modifier = Modifier
                        .align(Alignment.CenterStart)
                        .width(if (showPinnedSidebar) effectiveSidebarWidth else leftDrawerWidth)
                        .fillMaxHeight()
                        .offset(
                            x = if (state.drawer == Drawer.Left || showPinnedSidebar) {
                                0.dp
                            } else {
                                -leftDrawerWidth
                            },
                        )
                        .then(
                            if (state.drawer == Drawer.Left || showPinnedSidebar) {
                                Modifier
                            } else {
                                Modifier.semantics { invisibleToUser() }
                            },
                        ),
                )
            } else {
                Box(
                    Modifier
                        .align(Alignment.CenterStart)
                        .width(leftDrawerWidth)
                        .fillMaxHeight()
                        .offset(x = -leftDrawerWidth)
                        .background(palette.surfaceAlt),
                )
            }
            if (showPinnedSidebar) {
                Box(
                    Modifier
                        .align(Alignment.CenterStart)
                        .offset(x = pinnedSidebarWidth - 12.dp)
                        .width(24.dp)
                        .fillMaxHeight()
                        .pointerInput(maxTabletSidebarWidth) {
                            detectHorizontalDragGestures(
                                onDragStart = { sidebarResizing = true },
                                onDragEnd = {
                                    sidebarResizing = false
                                    persistSidebarWidth()
                                },
                                onDragCancel = {
                                    sidebarResizing = false
                                    persistSidebarWidth()
                                },
                            ) { change, dragAmount ->
                                change.consume()
                                val base = sidebarWidthDp.coerceIn(
                                    minTabletSidebarWidth.value,
                                    maxTabletSidebarWidth.value,
                                )
                                val next = base + dragAmount / density.density
                                sidebarWidthDp = next.coerceIn(
                                    minTabletSidebarWidth.value,
                                    maxTabletSidebarWidth.value,
                                )
                            }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        Modifier
                            .width(if (sidebarResizing) 2.dp else 1.dp)
                            .fillMaxHeight()
                            .background(
                                if (sidebarResizing) {
                                    palette.accent
                                } else {
                                    Color.Transparent
                                },
                            ),
                    )
                }
            }
            if (state.drawer == Drawer.Right) {
                DrawerBackdrop(alpha = 1f) {
                    focusManager.clearFocus()
                    controller.closeOverlays()
                }
                RightDrawer(
                    state,
                    controller,
                    Modifier
                        .align(Alignment.CenterEnd)
                        .width(drawerWidth)
                        .fillMaxHeight(),
                )
            }

            if (state.viewerPath != null) {
                AttachmentViewer(state, controller, Modifier.fillMaxSize())
            }

            if (state.settingsOpen) {
                SettingsScreen(state, controller, Modifier.fillMaxSize())
            }
        }
    }
}

/**
 * Keeps IME inset reads local so only the editor subtree recomposes while the
 * keyboard animates; the drawers and navbar stay stable.
 */
@Composable
private fun EditorArea(
    editor: EditorSlice,
    controller: VibecodiumController,
    editorFontDp: Int,
    codeFontDp: Int,
    textFontFace: EditorFontFace,
    codeFontFace: EditorFontFace,
    headings: HeadingsSettings,
    imeVisible: Boolean,
    navbarEnabled: Boolean,
    chromeProgress: State<Float>,
    keyboardHidden: Boolean,
    sidebarInset: Dp,
    resizeFrozen: Boolean,
    onEditorScroll: (Float, Float, Boolean) -> Unit,
) {
    val density = LocalDensity.current
    val imeBottomPx = WindowInsets.ime.getBottom(density)
    val navBottomPx = WindowInsets.navigationBars.getBottom(density)
    val idleBottomInsetPx = with(density) {
        if (navbarEnabled) (NavbarHeight + 12.dp).toPx() else 64.dp.toPx()
    }
    // With the keyboard up, do not fall back to the bottom-bar height: either
    // the window already shrank to the IME (inset 0) or the IME overlays it.
    // While dictation runs, reserve the floating mic capsule above the IME
    // only while it actually sits right above the keyboard. If the capsule was
    // moved elsewhere, the last line can use that strip again.
    val dictationNearKeyboard = remember { mutableStateOf(false) }
    val dictationCapsuleInsetPx = if (
        controller.dictation.active &&
        dictationNearKeyboard.value &&
        (imeVisible || imeBottomPx > 0)
    ) {
        with(density) { 64.dp.toPx() }
    } else {
        0f
    }
    val bottomInsetPx = if (imeVisible || imeBottomPx > 0) {
        (imeBottomPx - navBottomPx).coerceAtLeast(0).toFloat() + dictationCapsuleInsetPx
    } else {
        idleBottomInsetPx
    }
    val tab = editor.tabs.getOrNull(editor.activeTab)
        ?: editor.tabs.firstOrNull()?.also {
            LaunchedEffect(Unit) {
                controller.selectTab(0)
            }
        }
    val frozenLoadedTab = if (controller.tabsMenuOpen) {
        controller.menuVisualActiveTab?.let { editor.tabs.getOrNull(it) }?.takeIf { it.isLoaded }
    } else {
        null
    }
    val renderTab = if (tab != null && frozenLoadedTab != null && (controller.pendingMenuTabSwitch || !tab.isLoaded)) {
        frozenLoadedTab
    } else {
        tab
    }
    Box(Modifier.fillMaxSize()) {
        if (tab == null || renderTab == null) {
            Box(Modifier.fillMaxSize()) {
                EmptyEditor(controller)
                if (controller.dictation.active) {
                    DictationOverlay(
                        controller = controller,
                        visible = !editor.settingsOpen && !editor.overlayOpen && !controller.tabsMenuOpen,
                        imeVisible = imeVisible,
                        navbarLift = if (navbarEnabled) NavbarHeight else 0.dp,
                        chromeProgress = chromeProgress,
                        nearKeyboardState = dictationNearKeyboard,
                    )
                }
            }
        } else if (controller.tabsMenuOpen && (controller.pendingMenuTabSwitch || !renderTab.isLoaded)) {
            // Keep the top toolbar visible with the next tab's title while
            // holding off loading/switching the editor body until the user
            // picks a tab or dismisses the dropdown.
            val palette = LocalVibecodiumPalette.current
            Box(
                Modifier
                    .fillMaxSize()
                    .background(palette.overlay.compositeOver(palette.background)),
            ) {
                Box(
                    Modifier
                        .align(Alignment.TopCenter)
                        .fillMaxWidth()
                        .padding(top = ViewHeaderTopPadding),
                ) {
                    val headerTab = controller.menuVisualActiveTab?.let { editor.tabs.getOrNull(it) } ?: tab
                    ViewHeader(
                        editor,
                        headerTab,
                        controller,
                        sidebarInset,
                        onHideKeyboard = {},
                    )
                }
            }
        } else if (!renderTab.isLoaded) {
            Box(
                modifier = Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background),
                contentAlignment = Alignment.Center,
            ) {
                CircularProgressIndicator(color = MaterialTheme.colorScheme.primary)
            }
        } else {
            EditorScreen(
                editor,
                renderTab,
                controller,
                editorFontDp,
                codeFontDp,
                textFontFace,
                codeFontFace,
                headings,
                imeVisible,
                navbarEnabled,
                bottomInsetPx,
                dictationNearKeyboard,
                chromeProgress,
                keyboardHidden,
                sidebarInset,
                resizeFrozen,
                onEditorScroll,
                editor.highlightCurrentLine,
                editor.highlightWrappedLineInGutter,
            )
        }
        if (controller.tabsMenuOpen && editor.tabs.isNotEmpty()) {
            TabsDropdown(
                state = editor,
                controller = controller,
                anchorBottomPx = controller.tabsAnchorBottomPx,
                sidebarInset = sidebarInset,
                onDismiss = { controller.dismissTabsMenu(selectFallback = true) },
            )
        }
    }
}

/** `--mobile-sidebar-width: 84vw`, clamped to 300–450 px in the phone sheet. */
private fun phoneDrawerWidth(maxWidth: Dp): Dp {
    if (maxWidth <= 300.dp) return maxWidth
    return (maxWidth * 0.84f).coerceIn(300.dp, minOf(420.dp, maxWidth))
}

/** Gutter kept free to the right of the left drawer, outside its panel. */
private val CloseButtonSlot = 56.dp

/** Width of the vertical action rail on the left edge of the explorer drawer. */
private val DrawerRailWidth = 56.dp

/** Icon tile in the rail: the same 44 dp touch target as the header actions. */
private val DrawerRailTile = 44.dp

/** Height of the drawer's top section bar, matching the note header actions. */
private val DrawerTopBarHeight = 44.dp

/** Panel corners, curved like the note header pills: half the 44 dp header. */
private val PanelCornerRadius = ViewHeaderHeight / 2

/** Height of the dissolve scrim at the top and bottom of the file tree. */
private val TreeEdgeFade = 20.dp

/** Left drawer keeps a gutter on the right so the close button never covers it. */
private fun leftDrawerWidth(maxWidth: Dp): Dp {
    val gutter = CloseButtonSlot
    if (maxWidth <= gutter + 200.dp) return maxWidth
    return phoneDrawerWidth(maxWidth).coerceAtMost(maxWidth - gutter)
}

@Composable
private fun EditorScreen(
    state: EditorSlice,
    tab: Tab,
    controller: VibecodiumController,
    editorFontDp: Int,
    codeFontDp: Int,
    textFontFace: EditorFontFace,
    codeFontFace: EditorFontFace,
    headings: HeadingsSettings,
    imeVisible: Boolean,
    navbarEnabled: Boolean,
    bottomInsetPx: Float,
    dictationNearKeyboard: MutableState<Boolean>,
    chromeProgress: State<Float>,
    keyboardHidden: Boolean,
    sidebarInset: Dp,
    resizeFrozen: Boolean,
    onEditorScroll: (Float, Float, Boolean) -> Unit,
    highlightCurrentLine: Boolean,
    highlightWrappedLineInGutter: Boolean,
) {
    android.util.Log.d("RecompDbg", "EditorScreen")
    val bottomInset = if (imeVisible || !navbarEnabled) 0.dp else NavbarHeight + 12.dp
    val preview = state.editorMode == EditorMode.Preview
    val titleRenaming = state.titleRenamePath == tab.path
    val focusManager = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val topInsetPx = with(LocalDensity.current) { (ViewHeaderTopPadding + ViewHeaderHeight + 10.dp).toPx() }
    val findBarSpace = if (state.find.open) {
        (if (state.find.replaceOpen) 92.dp else 54.dp)
    } else {
        0.dp
    }
    val editorTopInsetPx = topInsetPx +
        with(LocalDensity.current) { findBarSpace.toPx() }
    var editorView by remember { mutableStateOf<NativeEditorView?>(null) }
    // Held as a MutableState object so selection updates recompose only the
    // overlay leaf, not the whole editor screen.
    val selectionToolbar = remember { mutableStateOf<SelectionToolbarState?>(null) }
    val editorScroll = remember { mutableStateOf(0f to 0f) }
    val context = LocalContext.current
    val shellPrefs = remember(context) {
        context.getSharedPreferences("vibecodium", Context.MODE_PRIVATE)
    }
    var keyboardPrompt by remember { mutableStateOf(!preview) }
    var keyboardExtrasOpen by remember {
        mutableStateOf(shellPrefs.getBoolean(KeyboardCapsuleExpandedKey, false))
    }
    var backspacePressed by remember { mutableStateOf(false) }
    val haptic = LocalHapticFeedback.current
    val onViewReady: (NativeEditorView) -> Unit = remember { { editorView = it } }
    val onCaretPlaced: () -> Unit = remember { { keyboardPrompt = true } }
    LaunchedEffect(tab.path, preview) {
        selectionToolbar.value = null
    }
    LaunchedEffect(editorView, tab.path, state.activeTab, preview, state.focusRequestId) {
        val view = editorView ?: return@LaunchedEffect
        view.recalculateScrollMetrics()
        if (preview) {
            keyboardPrompt = false
            view.clearFocus()
            view.hideKeyboard()
        } else {
            withFrameMillis { }
            if (state.focusRequestId > 0L) {
                keyboardPrompt = false
                view.showKeyboard()
                controller.consumeFocusRequest()
            } else {
                keyboardPrompt = true
                view.focusEditor()
            }
        }
    }
    LaunchedEffect(keyboardHidden) {
        if (keyboardHidden) {
            editorView?.hideKeyboard()
        } else if (!preview) {
            editorView?.focusEditor()
        }
    }
    var prevImeVisible by remember { mutableStateOf(false) }
    LaunchedEffect(imeVisible) {
        if (imeVisible && !prevImeVisible && !preview && !titleRenaming) {
            // A floating keyboard does not change the window insets, so the
            // native inset handler cannot reveal the caret for it.
            editorView?.onKeyboardShown()
        }
        if (prevImeVisible && !imeVisible && !preview) {
            keyboardPrompt = true
            editorView?.onKeyboardDismissed()
        }
        prevImeVisible = imeVisible
        editorView?.recalculateScrollMetrics()
    }
    var prevOverlayOpen by remember { mutableStateOf(false) }
    LaunchedEffect(state.overlayOpen) {
        if (prevOverlayOpen && !state.overlayOpen) {
            editorView?.onOverlayDismissed()
        }
        prevOverlayOpen = state.overlayOpen
    }
    val lifecycleOwner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_RESUME) {
                if (!preview) {
                    keyboardPrompt = true
                    editorView?.hideKeyboard()
                }
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
        }
    }
    val configuration = LocalConfiguration.current
    val editorDensity = LocalDensity.current
    val editorContext = LocalContext.current
    val isTabletEditor = configuration.smallestScreenWidthDp >= 600
    val isLandscapeEditor = configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
    val constrainPortraitWidth =
        isLandscapeEditor && controller.state.settings.landscapePortraitWidth
    val portraitWidthDp = remember(configuration, editorDensity, editorContext, isTabletEditor) {
        val (portraitPx, landscapePx) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val bounds = editorContext.getSystemService(WindowManager::class.java)
                ?.maximumWindowMetrics
                ?.bounds
            if (bounds != null) {
                minOf(bounds.width(), bounds.height()) to maxOf(bounds.width(), bounds.height())
            } else {
                0 to 0
            }
        } else {
            val dm = editorContext.resources.displayMetrics
            minOf(dm.widthPixels, dm.heightPixels) to maxOf(dm.widthPixels, dm.heightPixels)
        }
        // Keep exact 1:1 portrait width on tablets; on elongated phones use
        // max(min(W, H), 0.66 * W) so landscape doesn't leave overly wide bars.
        val targetPx = if (portraitPx > 0) {
            if (isTabletEditor) {
                portraitPx
            } else {
                maxOf(portraitPx, kotlin.math.round(landscapePx * 0.66f).toInt())
            }
        } else {
            0
        }
        if (targetPx > 0) {
            with(editorDensity) { targetPx.toDp() }
        } else {
            val fallbackMin = minOf(configuration.screenWidthDp, configuration.screenHeightDp)
            val fallbackMax = maxOf(configuration.screenWidthDp, configuration.screenHeightDp)
            if (isTabletEditor) {
                fallbackMin.dp
            } else {
                maxOf(fallbackMin.toFloat(), fallbackMax * 0.66f).dp
            }
        }
    }
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        Box(
            modifier = Modifier.fillMaxSize(),
            contentAlignment = Alignment.TopCenter,
        ) {
            Box(
                modifier = if (constrainPortraitWidth) {
                    Modifier.widthIn(max = portraitWidthDp).fillMaxSize()
                } else {
                    Modifier.fillMaxSize()
                },
            ) {
                // Keep the native editor alive while preview is open so switching
                // back does not recreate its SurfaceView or reload the note.
                SourceEditor(
                    state,
                    controller,
                    tab,
                    editorFontDp,
                    codeFontDp,
                    textFontFace,
                    codeFontFace,
                    headings,
                    editorTopInsetPx,
                    bottomInsetPx,
                    preview,
                    resizeFrozen,
                    { y, max, user ->
                        editorScroll.value = y to max
                        onEditorScroll(y, max, user)
                    },
                    onViewReady,
                    onCaretPlaced,
                    onSelectionToolbarChange = { state ->
                        selectionToolbar.value = state
                    },
                    highlightCurrentLine,
                    highlightWrappedLineInGutter,
                )
            }
        }
        // Fade regions span from the top screen edge (status bar) to the
        // bottom screen edge (system navigation bar). The opaque part sits
        // behind the app toolbars; the visible transition is the 40 dp just
        // below the top toolbar and just above the bottom toolbar.
        val edgePalette = LocalVibecodiumPalette.current
        val edgeDensity = LocalDensity.current
        val topFadePx = with(edgeDensity) { 25.dp.toPx() }
        val bottomFadePx = with(edgeDensity) { if (imeVisible) 15.dp.toPx() else 35.dp.toPx() }
        val imeBottomPx = (
            WindowInsets.ime.getBottom(edgeDensity) -
                WindowInsets.navigationBars.getBottom(edgeDensity)
            ).coerceAtLeast(0).toFloat()
        // While a toolbar is on screen the opaque part sits behind it; as the
        // toolbar slides away its part shrinks and the fade reaches the system
        // status bar / navigation bar.
        // With the toolbars visible, start the fade 16 dp higher so the first
        // lines under the header are already partially transparent.
        val topRaisePx = with(edgeDensity) { 18.dp.toPx() }
        val bottomToolbarFullPx = with(edgeDensity) { NavbarHeight.toPx() }
        // The toolbar show/hide animation must not recompose the whole editor
        // screen on every frame: chromeProgress is read in the draw phase only.
        Canvas(Modifier.fillMaxSize()) {
            val chrome = chromeProgress.value.coerceIn(0f, 1f)
            val topOpaquePx = (editorTopInsetPx - topRaisePx).coerceAtLeast(0f) * chrome
            val topBandPx = (topOpaquePx + topFadePx).coerceAtLeast(topFadePx)
            val topStop = (topOpaquePx / topBandPx).coerceIn(0f, 1f)
            drawRect(
                brush = Brush.verticalGradient(
                    colorStops = arrayOf(
                        0f to edgePalette.background,
                        topStop to edgePalette.background,
                        1f to Color.Transparent,
                    ),
                    startY = 0f,
                    endY = topBandPx,
                ),
                topLeft = Offset.Zero,
                size = Size(size.width, topBandPx),
            )
            val bottomToolbarPx = when {
                // 0 when adjustResize already shrank the window to the keyboard.
                imeVisible -> imeBottomPx
                navbarEnabled -> bottomToolbarFullPx * chrome
                else -> 0f
            }
            val bottomBandPx = (bottomToolbarPx + bottomFadePx).coerceAtLeast(bottomFadePx)
            val bottomStop = (bottomFadePx / bottomBandPx).coerceIn(0f, 1f)
            drawRect(
                brush = Brush.verticalGradient(
                    colorStops = arrayOf(
                        0f to Color.Transparent,
                        bottomStop to edgePalette.background,
                        1f to edgePalette.background,
                    ),
                    startY = size.height - bottomBandPx,
                    endY = size.height,
                ),
                topLeft = Offset(0f, size.height - bottomBandPx),
                size = Size(size.width, bottomBandPx),
            )
        }
        EditorScrollbar(editorScroll, imeBottomPx)
        if (state.find.open) {
            Box(
                Modifier
                    .align(Alignment.TopCenter)
                    .fillMaxWidth()
                    .graphicsLayer {
                        // Follow the floating header: when scrolling down hides
                        // the chrome, the find panel must not stay pinned below
                        // the empty header slot.
                        translationY = -(ViewHeaderHeight + ViewHeaderTopPadding)
                            .toPx() * (1f - chromeProgress.value)
                    }
                    .padding(
                        start = 8.dp,
                        end = 8.dp,
                        top = ViewHeaderTopPadding + ViewHeaderHeight + 4.dp,
                    ),
            ) {
                FindBar(state.find, sourceMode = !preview, controller)
            }
        }
        // Drawn before the header so the popup page cover, which the header
        // paints, also hides this button while a menu is open.
        if (!preview && keyboardPrompt && !imeVisible) {
            Surface(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = 16.dp, bottom = 16.dp)
                    .graphicsLayer {
                        if (navbarEnabled) {
                            translationY = -NavbarHeight.toPx() * chromeProgress.value.coerceIn(0f, 1f)
                        }
                    }
                    .uniformPillShadow(),
                shape = CircleShape,
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                tonalElevation = 3.dp,
                shadowElevation = uniformShadowFallbackElevation(),
            ) {
                Row(
                    modifier = Modifier
                        .height(48.dp)
                        .animateContentSize(
                            animationSpec = tween(160),
                            alignment = Alignment.CenterEnd,
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (keyboardExtrasOpen) {
                        val backspaceScale by animateFloatAsState(
                            targetValue = if (backspacePressed) 0.82f else 1f,
                            animationSpec = tween(90),
                            label = "backspaceScale",
                        )
                        Box(
                            modifier = Modifier
                                .size(48.dp)
                                .graphicsLayer {
                                    scaleX = backspaceScale
                                    scaleY = backspaceScale
                                }
                                .background(
                                    if (backspacePressed) {
                                        MaterialTheme.colorScheme.onSurface.copy(alpha = 0.14f)
                                    } else {
                                        Color.Transparent
                                    },
                                    CircleShape,
                                )
                                .pointerInput(editorView, haptic) {
                                    detectTapGestures(
                                        onPress = {
                                            backspacePressed = true
                                            coroutineScope {
                                                val repeat = launch {
                                                    delay(viewConfiguration.longPressTimeoutMillis)
                                                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                                    while (true) {
                                                        editorView?.backspace()
                                                        delay(55L)
                                                    }
                                                }
                                                try {
                                                    editorView?.backspace()
                                                    tryAwaitRelease()
                                                } finally {
                                                    repeat.cancel()
                                                    backspacePressed = false
                                                }
                                            }
                                        },
                                    )
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                BackspaceIcon,
                                contentDescription = LocalAppStrings.current.noteDeleteText,
                                modifier = Modifier.size(24.dp),
                                tint = MaterialTheme.colorScheme.onSurface,
                            )
                        }
                        IconButton(
                            onClick = { editorView?.insertNewline() },
                            modifier = Modifier.size(48.dp),
                        ) {
                            Icon(
                                EnterIcon,
                                contentDescription = LocalAppStrings.current.noteInsertNewLine,
                                modifier = Modifier.size(24.dp),
                                tint = MaterialTheme.colorScheme.onSurface,
                            )
                        }
                    }
                    Box(
                        modifier = Modifier
                            .size(48.dp)
                            .combinedClickable(
                                onClick = {
                                    editorView?.showKeyboard()
                                },
                                onLongClick = {
                                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                    val expanded = !keyboardExtrasOpen
                                    keyboardExtrasOpen = expanded
                                    shellPrefs.edit()
                                        .putBoolean(KeyboardCapsuleExpandedKey, expanded)
                                        .apply()
                                },
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            KeyboardIcon,
                            contentDescription = LocalAppStrings.current.noteShowKeyboard,
                            modifier = Modifier.size(24.dp),
                            tint = MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
            }
        }
        if (titleRenaming) {
            // Catch taps outside the inline title pill so they commit the rename
            // instead of moving the editor caret or toggling preview elements.
            Box(
                Modifier
                    .fillMaxSize()
                    .pointerInput(tab.path) {
                        detectTapGestures {
                            controller.confirmTitleRename()
                            if (controller.state.titleRenamePath == null) {
                                focusManager.clearFocus()
                                keyboard?.hide()
                            }
                        }
                    },
            )
        }
        Box(
            Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .padding(top = ViewHeaderTopPadding)
                .graphicsLayer {
                    alpha = chromeProgress.value
                    translationY = -(ViewHeaderHeight + ViewHeaderTopPadding).toPx() * (1f - chromeProgress.value)
                }
                .semantics {
                    if (chromeProgress.value < 0.05f) invisibleToUser()
                },
        ) {
            val headerTab = if (controller.tabsMenuOpen) {
                controller.menuVisualActiveTab?.let { state.tabs.getOrNull(it) } ?: tab
            } else {
                tab
            }
            ViewHeader(
                state,
                headerTab,
                controller,
                sidebarInset,
                onHideKeyboard = { editorView?.hideKeyboard() },
            )
        }
        EditorContextOverlay(
            state = selectionToolbar,
            topBoundaryPx = editorTopInsetPx,
            onDismiss = {
                editorView?.dismissSelectionToolbar()
            },
            onAction = { action ->
                editorView?.applyFormatting(action)
            },
            onCut = { editorView?.cutSelectionToClipboard() },
            onCopy = { editorView?.copySelectionToClipboard() },
            onPaste = { editorView?.pasteFromClipboard() },
            onSelectAll = { editorView?.selectAllText() },
        )
        DictationOverlay(
            controller = controller,
            visible = !state.settingsOpen && !state.overlayOpen && !controller.tabsMenuOpen && (!preview || controller.dictation.active),
            imeVisible = imeVisible,
            navbarLift = if (navbarEnabled) NavbarHeight else 0.dp,
            chromeProgress = chromeProgress,
            keyboardButtonVisible = !preview && keyboardPrompt && !imeVisible,
            keyboardCapsuleExpanded = keyboardExtrasOpen,
            nearKeyboardState = dictationNearKeyboard,
        )
    }
}

/** Places the full-width tab menu right below its anchor, flipping when needed. */
private class TabMenuPositionProvider(
    private val gap: Int,
    private val left: Int,
) : PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ): IntOffset {
        val below = windowSize.height - (anchorBounds.bottom + gap)
        val above = anchorBounds.top - gap
        return if (popupContentSize.height <= below || below >= above) {
            IntOffset(left, anchorBounds.bottom + gap)
        } else {
            IntOffset(
                left,
                (anchorBounds.top - gap - popupContentSize.height).coerceAtLeast(0),
            )
        }
    }
}

/** Positions the full-screen dim layer used by the tab menu. */
private object FullScreenPositionProvider : PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ): IntOffset = IntOffset.Zero
}

/**
 * Obsidian-style tab dropdown sized to the editor under the title pill, with
 * its own scrollbar (the stock DropdownMenu cannot host one).
 */
@Composable
private fun TabsDropdown(
    state: EditorSlice,
    controller: VibecodiumController,
    anchorBottomPx: Int,
    sidebarInset: Dp,
    onDismiss: () -> Unit,
) {
    val density = LocalDensity.current
    // The list starts where the file-name pill starts; the dimmed note stays
    // visible in the empty gutter on the left.
    val leftInset = if (sidebarInset > 0.dp) 8.dp else 60.dp
    val rightInset = 12.dp
    // Anchor is reported in window coordinates while EditorArea sits below the
    // status bar, so subtract the status-bar inset for the local offset.
    val statusBarTopPx = WindowInsets.statusBars.getTop(density)
    val gapPx = with(density) { 4.dp.roundToPx() }
    val menuTopScreenPx = anchorBottomPx + gapPx
    val menuOffsetY = with(density) {
        (menuTopScreenPx - statusBarTopPx).coerceAtLeast(0).toDp()
    }
    val footerHeight = 44.dp
    val footerGap = 6.dp
    val tabRowHeight = 54.dp
    val tabOrder = remember(state.tabs) { newestFirstTabOrder(state.tabs) }
    val visualActiveTab = controller.menuVisualActiveTab ?: state.activeTab
    val tabEntries = remember(state.tabs, visualActiveTab, state.bookmarks, tabOrder) {
        tabOrder.map { index ->
            val tab = state.tabs[index]
            TabListEntry(
                index = index,
                tab = tab,
                active = index == visualActiveTab,
                bookmarked = state.bookmarks.contains(tab.path),
            )
        }
    }
    val tabColors = TabListColors(
        activeBackground = MaterialTheme.colorScheme.primary.copy(alpha = 0.15f).toArgb(),
        text = MaterialTheme.colorScheme.onSurface.toArgb(),
        muted = MaterialTheme.colorScheme.onSurfaceVariant.toArgb(),
        accent = MaterialTheme.colorScheme.primary.toArgb(),
    )
    // Drawn in-window inside EditorArea instead of a separate Popup window so
    // the menu, the backdrop cover, the toolbar, and the newly rendered tab
    // frame all commit together on the same Choreographer vsync without a
    // single-frame black flash when the Popup closes.
    BackHandler(onBack = onDismiss)
    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onDismiss,
            ),
    ) {
        val menuWidth = (maxWidth - leftInset - rightInset).coerceAtLeast(200.dp)
        // The keyboard is hidden before the menu opens; EditorArea already
        // excludes system bars so maxHeight is the usable viewport height.
        val maxMenuHeight = (maxHeight - menuOffsetY - 8.dp).coerceAtLeast(140.dp)
        val listMaxHeight = (maxMenuHeight - footerHeight - footerGap).coerceAtLeast(72.dp)
        val listHeight = (tabRowHeight * tabEntries.size).coerceAtMost(listMaxHeight)
        // New note sits in the header gutter, left of the menu and under
        // the explorer toggle, so it only shows while this menu is open.
        if (sidebarInset <= 0.dp) {
            val dailyEnabled = controller.state.settings.dailyNotes.enabled
            FloatingIconButton(
                icon = NewNoteIcon,
                description = LocalAppStrings.current.noteNew,
                tint = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(start = 6.dp, top = NoteActionTop)
                    .size(44.dp),
            ) {
                controller.dismissTabsMenu(selectFallback = false)
                controller.newNote()
            }
            if (dailyEnabled) {
                FloatingIconButton(
                    icon = CalendarPlusIcon,
                    description = LocalAppStrings.current.noteDaily,
                    tint = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(start = 6.dp, top = NoteActionTop + NoteActionStep)
                        .size(44.dp),
                ) {
                    controller.dismissTabsMenu(selectFallback = false)
                    controller.openDailyNote()
                }
            }
            FloatingIconButton(
                icon = CopyIcon,
                description = LocalAppStrings.current.templatesInsertTitle,
                tint = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(
                        start = 6.dp,
                        top = if (dailyEnabled) {
                            NoteActionTop + NoteActionStep * 2
                        } else {
                            NoteActionTop + NoteActionStep
                        },
                    )
                    .size(44.dp),
            ) {
                controller.dismissTabsMenu(selectFallback = false)
                controller.openTemplatePicker()
            }
        }
        Column(
            Modifier
                .offset(x = leftInset, y = menuOffsetY)
                .width(menuWidth)
                .heightIn(max = maxMenuHeight),
        ) {
            Surface(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(listHeight),
                shape = RoundedCornerShape(PanelCornerRadius),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                tonalElevation = 3.dp,
                shadowElevation = 6.dp,
            ) {
                val closeTabLabel = LocalAppStrings.current.tabClose
                AndroidView(
                    factory = { context -> TabListView(context) },
                    modifier = Modifier.fillMaxWidth().fillMaxHeight(),
                    update = { view ->
                        view.setData(
                            entries = tabEntries,
                            colors = tabColors,
                            onSelect = { index ->
                                // Keep the menu open until the switched tab's
                                // first frame is on screen so the previous
                                // note never flashes between them.
                                if (index == state.activeTab && !controller.pendingMenuTabSwitch) {
                                    controller.dismissTabsMenu(selectFallback = false)
                                } else {
                                    controller.freezeMenuVisualTab()
                                    controller.selectTab(index) {
                                        controller.dismissTabsMenu(selectFallback = false)
                                    }
                                }
                            },
                            onClose = { index -> controller.closeTab(index) },
                            closeContentDescription = closeTabLabel,
                        )
                    },
                )
            }
            // Under the whole dropdown, on the page cover, so the action
            // reads as separate from the list of tabs it closes.
            Spacer(Modifier.height(footerGap))
            Row(
                Modifier
                    .fillMaxWidth()
                    .height(footerHeight),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.End,
            ) {
                Text(
                    "${LocalAppStrings.current.noteCloseAll} (${state.tabs.size})",
                    modifier = Modifier
                        .clip(RoundedCornerShape(8.dp))
                        .clickable(
                            enabled = state.tabs.isNotEmpty(),
                            onClick = {
                                controller.dismissTabsMenu(selectFallback = false)
                                controller.closeAllTabs()
                            },
                        )
                        .padding(horizontal = 8.dp, vertical = 8.dp),
                    fontSize = 12.sp,
                    color = if (state.tabs.isNotEmpty()) {
                        MaterialTheme.colorScheme.onSurface
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.4f)
                    },
                )
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TitleDropdownPill(
    tab: Tab,
    renaming: Boolean,
    controller: VibecodiumController,
    onOpenTabs: () -> Unit,
) {
    val haptic = LocalHapticFeedback.current
    val pillShape = RoundedCornerShape(percent = 50)
    if (!renaming) {
        Surface(
            modifier = Modifier.fillMaxSize().uniformPillShadow(),
            shape = pillShape,
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            tonalElevation = 3.dp,
            shadowElevation = uniformShadowFallbackElevation(),
        ) {
            Row(
                Modifier
                    .fillMaxSize()
                    .combinedClickable(
                        onClick = onOpenTabs,
                        onLongClick = {
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            controller.beginTitleRename()
                        },
                    )
                    .padding(start = 16.dp, end = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = tab.title + if (tab.dirty) " •" else "",
                    modifier = Modifier.weight(1f),
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Icon(
                    Icons.Default.KeyboardArrowDown,
                    contentDescription = LocalAppStrings.current.noteOpenTabs,
                    modifier = Modifier.size(18.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        return
    }

    val focusRequester = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val focusManager = LocalFocusManager.current
    val initialSelection = remember(tab.path) { TextRange(0, tab.title.length) }
    var fieldValue by remember(tab.path) {
        mutableStateOf(TextFieldValue(tab.title, initialSelection))
    }
    LaunchedEffect(tab.path) {
        focusRequester.requestFocus()
        // Some IMEs collapse the preselection when the input connection is
        // created, so apply it again once focus has settled.
        withFrameNanos { }
        fieldValue = fieldValue.copy(selection = initialSelection)
        keyboard?.show()
    }
    DisposableEffect(Unit) {
        onDispose { keyboard?.hide() }
    }
    fun commit() {
        controller.confirmTitleRename(fieldValue.text)
        if (controller.state.titleRenamePath == null) {
            focusManager.clearFocus()
            keyboard?.hide()
        }
    }
    Surface(
        modifier = Modifier.fillMaxSize().uniformPillShadow(),
        shape = pillShape,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        border = BorderStroke(1.5.dp, MaterialTheme.colorScheme.primary),
        tonalElevation = 3.dp,
        shadowElevation = uniformShadowFallbackElevation(),
    ) {
        Row(
            Modifier
                .fillMaxSize()
                .padding(start = 16.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicTextField(
                value = fieldValue,
                onValueChange = {
                    fieldValue = it
                    controller.updateTitleRenameValue(it.text)
                },
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .focusRequester(focusRequester),
                singleLine = true,
                textStyle = TextStyle(
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    color = MaterialTheme.colorScheme.onSurface,
                ),
                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { commit() }),
                decorationBox = { inner ->
                    Box(
                        Modifier.fillMaxSize(),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        if (fieldValue.text.isEmpty()) {
                            Text(
                                LocalAppStrings.current.noteNamePlaceholder,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.Medium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.55f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        inner()
                    }
                },
            )
            IconButton(
                onClick = ::commit,
                modifier = Modifier.size(32.dp),
            ) {
                Icon(
                    Icons.Default.Check,
                    contentDescription = LocalAppStrings.current.noteConfirmRename,
                    modifier = Modifier.size(18.dp),
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
        }
    }
}

@Composable
private fun ViewHeader(
    state: EditorSlice,
    tab: Tab,
    controller: VibecodiumController,
    sidebarInset: Dp,
    onHideKeyboard: () -> Unit,
) {
    android.util.Log.d("RecompDbg", "ViewHeader")
    val bookmarked = state.bookmarks.contains(tab.path)
    val preview = state.editorMode == EditorMode.Preview
    val titleRenaming = state.titleRenamePath == tab.path
    var menuOpen by remember { mutableStateOf(false) }
    val palette = LocalVibecodiumPalette.current
    val density = LocalDensity.current
    DisposableEffect(Unit) {
        onDispose {
            if (!controller.tabsMenuOpen) {
                controller.popupCover = false
            }
        }
    }
    // The popups are separate windows, so the page is covered here in the main
    // window: the toolbar strip and the rest of the page fill in the same
    // frame, and only the menu card itself arrives on the next one.
    val coverHeightPx = with(density) {
        LocalConfiguration.current.screenHeightDp.dp.toPx()
    }
    val popupBackdrop = if (menuOpen || controller.tabsMenuOpen) {
        val cover = palette.overlay.compositeOver(palette.background)
        Modifier.drawBehind {
            // Taller than the window; the excess is clipped.
            drawRect(color = cover, size = Size(size.width, coverHeightPx))
        }
    } else {
        Modifier
    }
    Row(
        Modifier
            .fillMaxWidth()
            .height(ViewHeaderHeight)
            .then(popupBackdrop)
            .padding(start = if (sidebarInset > 0.dp) 8.dp else 60.dp, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // The floating explorer button is rendered by PhoneShell at the
        // same top-left position for both empty and open states.
        Box(
            Modifier
                .weight(1f)
                .fillMaxHeight()
                .onGloballyPositioned {
                    controller.tabsAnchorBottomPx = it.boundsInWindow().bottom.roundToInt()
                },
        ) {
            TitleDropdownPill(
                tab = tab,
                renaming = titleRenaming,
                controller = controller,
                onOpenTabs = {
                    onHideKeyboard()
                    controller.openTabsMenu()
                },
            )
        }
        Spacer(Modifier.width(8.dp))
        Surface(
            modifier = Modifier.uniformPillShadow(),
            shape = RoundedCornerShape(percent = 50),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            tonalElevation = 3.dp,
            shadowElevation = uniformShadowFallbackElevation(),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                HeaderActionButton(
                    icon = if (preview) EditThreeIcon else BookOpenIcon,
                    description = if (preview) LocalAppStrings.current.noteEditView else LocalAppStrings.current.noteReadingView,
                ) {
                    controller.dismissTitleRename()
                    controller.setEditorMode(if (preview) EditorMode.Source else EditorMode.Preview)
                }
                Box {
                    HeaderActionButton(
                        icon = Icons.Default.MoreVert,
                        description = LocalAppStrings.current.noteMoreOptions,
                    ) {
                        controller.dismissTitleRename()
                        onHideKeyboard()
                        controller.popupCover = true
                        menuOpen = true
                    }
                    HeaderNoteMenu(
                        expanded = menuOpen,
                        onDismiss = {
                            menuOpen = false
                            controller.popupCover = false
                        },
                        tab = tab,
                        editorMode = state.editorMode,
                        bookmarked = bookmarked,
                        activeTab = state.activeTab,
                        controller = controller,
                        anchorBottomPx = controller.tabsAnchorBottomPx,
                    )                }
            }
        }
    }
}

/**
 * Soft, position-independent pill/circle shadow matching the top toolbar's
 * look everywhere on screen. Android's hardware spot light sits near the top
 * center, so equal `shadowElevation` casts a far longer, darker downward
 * shadow near the bottom of the screen.
 */
@Composable
internal fun Modifier.uniformPillShadow(
    blur: Dp = 5.dp,
    offsetY: Dp = 0.5.dp,
    lightAlpha: Float = 0.18f,
    darkAlpha: Float = 0.36f,
): Modifier {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return this
    val dark = LocalVibecodiumPalette.current.dark
    val alpha = if (dark) darkAlpha else lightAlpha
    val density = LocalDensity.current
    val blurPx = with(density) { blur.toPx() }
    val offsetYPx = with(density) { offsetY.toPx() }
    val paint = remember(blurPx, alpha) {
        Paint().apply {
            val framework = asFrameworkPaint()
            framework.isAntiAlias = true
            framework.color = android.graphics.Color.argb(
                (alpha.coerceIn(0f, 1f) * 255f).toInt(),
                0,
                0,
                0,
            )
            framework.maskFilter = BlurMaskFilter(blurPx, BlurMaskFilter.Blur.NORMAL)
        }
    }
    return this.drawBehind {
        drawIntoCanvas { canvas ->
            val radius = size.minDimension * 0.5f
            canvas.drawRoundRect(
                0f,
                offsetYPx,
                size.width,
                size.height + offsetYPx,
                radius,
                radius,
                paint,
            )
        }
    }
}

internal fun uniformShadowFallbackElevation(): Dp =
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) 4.dp else 0.dp

@Composable
private fun FloatingIconButton(
    icon: ImageVector,
    description: String,
    modifier: Modifier = Modifier
        .size(44.dp),
    tint: Color = MaterialTheme.colorScheme.onSurfaceVariant,
    fillOnLongPress: Boolean = false,
    onLongClick: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    val haptic = LocalHapticFeedback.current
    Surface(
        modifier = modifier.uniformPillShadow(),
        shape = CircleShape,
        color = if (fillOnLongPress) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHigh,
        tonalElevation = 3.dp,
        shadowElevation = uniformShadowFallbackElevation(),
    ) {
        if (onLongClick == null) {
            IconButton(onClick = onClick, modifier = Modifier.fillMaxSize()) {
                Icon(
                    icon,
                    contentDescription = description,
                    modifier = Modifier.size(24.dp),
                    tint = tint,
                )
            }
        } else {
            Box(
                Modifier
                    .fillMaxSize()
                    .combinedClickable(
                        onClick = onClick,
                        onLongClick = {
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            onLongClick()
                        },
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    icon,
                    contentDescription = description,
                    modifier = Modifier.size(24.dp),
                    tint = if (fillOnLongPress) MaterialTheme.colorScheme.onPrimary else tint,
                )
            }
        }
    }
}

@Composable
private fun HeaderActionButton(
    icon: ImageVector,
    description: String,
    onClick: () -> Unit,
) {
    IconButton(onClick = onClick, modifier = Modifier.size(44.dp)) {
        Icon(
            icon,
            contentDescription = description,
            modifier = Modifier.size(24.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/**
 * Toolbar "three dots" menu: dims the note, stays under the toolbar, and is
 * only as wide as its longest row.
 */
@Composable
private fun HeaderNoteMenu(
    expanded: Boolean,
    onDismiss: () -> Unit,
    tab: Tab,
    editorMode: EditorMode,
    bookmarked: Boolean,
    activeTab: Int,
    controller: VibecodiumController,
    anchorBottomPx: Int,
) {
    if (!expanded) return
    val density = LocalDensity.current
    val screenHeight = LocalConfiguration.current.screenHeightDp.dp
    val statusBarTopPx = WindowInsets.statusBars.getTop(density)
    val navBarBottomPx = WindowInsets.navigationBars.getBottom(density)
    val gapPx = with(density) { 4.dp.roundToPx() }
    val menuTopScreenPx = anchorBottomPx + gapPx
    val menuOffsetY = with(density) {
        (menuTopScreenPx - statusBarTopPx).coerceAtLeast(0).toDp()
    }
    val maxMenuHeight = with(density) {
        (screenHeight.toPx() - menuTopScreenPx - navBarBottomPx - 8.dp.toPx())
            .coerceAtLeast(160.dp.toPx())
            .toDp()
    }
    Popup(
        popupPositionProvider = FullScreenPositionProvider,
        onDismissRequest = onDismiss,
        properties = PopupProperties(
            focusable = true,
            dismissOnBackPress = true,
            dismissOnClickOutside = true,
        ),
    ) {
        Box(Modifier.fillMaxSize().clickable(onClick = onDismiss)) {
            // The page cover is painted by the header in the main window, so
            // this window holds only the menu card and is transparent around it.
            Surface(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(end = 12.dp, top = menuOffsetY)
                    .width(IntrinsicSize.Max)
                    .heightIn(max = maxMenuHeight),
                shape = RoundedCornerShape(22.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                tonalElevation = 3.dp,
                shadowElevation = 6.dp,
            ) {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    NoteActionItems(
                        tab = tab,
                        editorMode = editorMode,
                        bookmarked = bookmarked,
                        activeTab = activeTab,
                        controller = controller,
                        onDismiss = onDismiss,
                    )
                }
            }
        }
    }
}

@Composable
private fun NoteActionsMenu(
    expanded: Boolean,
    onDismiss: () -> Unit,
    tab: Tab,
    editorMode: EditorMode,
    bookmarked: Boolean,
    activeTab: Int,
    controller: VibecodiumController,
    anchorBottomPx: Int,
) {
    if (!expanded) return
    val density = LocalDensity.current
    val screenHeight = LocalConfiguration.current.screenHeightDp.dp
    val screenWidth = LocalConfiguration.current.screenWidthDp.dp
    // Match the tab menu: same gutters, rounding and position below the bar.
    val sideInset = 12.dp
    val menuWidth = (screenWidth - sideInset * 2).coerceAtLeast(200.dp)
    val leftInsetPx = with(density) { sideInset.roundToPx() }
    val anchorBottom = with(density) { anchorBottomPx.toDp() }
    val maxMenuHeight = (screenHeight - anchorBottom - 48.dp - 8.dp).coerceAtLeast(160.dp)
    Popup(
        popupPositionProvider = remember(density, leftInsetPx) {
            TabMenuPositionProvider(
                gap = with(density) { 4.dp.roundToPx() },
                left = leftInsetPx,
            )
        },
        onDismissRequest = onDismiss,
        properties = PopupProperties(
            focusable = true,
            dismissOnBackPress = true,
            dismissOnClickOutside = true,
        ),
    ) {
        Surface(
            modifier = Modifier.width(menuWidth).heightIn(max = maxMenuHeight),
            shape = RoundedCornerShape(16.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            tonalElevation = 3.dp,
            shadowElevation = 6.dp,
        ) {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                NoteActionItems(
                    tab = tab,
                    editorMode = editorMode,
                    bookmarked = bookmarked,
                    activeTab = activeTab,
                    controller = controller,
                    onDismiss = onDismiss,
                )
            }
        }
    }
}

private val MenuSearchIcon = lucideVector(
    "lucide-menu-search",
    "M21 21l-4.3-4.3 M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0",
)
private val MenuSaveIcon = lucideVector(
    "lucide-menu-save",
    "M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7 M7 3v4a1 1 0 0 0 1 1h7",
)
private val MenuShareIcon = lucideVector(
    "lucide-menu-share",
    "M18 8a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M6 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M18 22a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M8.59 13.51l6.83 3.98 M15.41 6.51l-6.82 3.98",
)
private val MenuPencilIcon = lucideVector(
    "lucide-menu-pencil",
    "M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z M15 5l4 4",
)
private val MenuStarIcon = lucideVector(
    "lucide-menu-star",
    "M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z",
)
private val MenuStarOffIcon = lucideVector(
    "lucide-menu-star-off",
    "M8.34 8.34 2 9.27l5 4.87L5.82 21 12 17.77 18.18 21l-.59-3.43 M18.42 12.76 22 9.27l-6.91-1L12 2l-1.44 2.91 M2 2l20 20",
)
private val MenuPanelBottomIcon = lucideVector(
    "lucide-menu-panel-bottom",
    "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M3 15h18",
)
private val MenuPortraitWidthIcon = lucideVector(
    "lucide-menu-portrait-width",
    "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M9 3v18 M15 3v18",
)
private val MenuPlusCircleIcon = lucideVector(
    "lucide-menu-plus-circle",
    "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z M8 12h8 M12 8v8",
)
private val MenuFileCodeIcon = lucideVector(
    "lucide-menu-file-code",
    "M10 12.5 8 15l2 2.5 M14 12.5l2 2.5-2 2.5 M14 2v4a2 2 0 0 0 2 2h4 M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z",
)
private val MenuTableIcon = lucideVector(
    "lucide-menu-table",
    "M9 3H5a2 2 0 0 0-2 2v4m6-6h10a2 2 0 0 1 2 2v4M9 3v18m0 0h10a2 2 0 0 0 2-2V9M9 21H5a2 2 0 0 1-2-2V9m0 0h18",
)
private val MenuCloseIcon = lucideVector(
    "lucide-menu-close",
    "M18 6 6 18 M6 6l12 12",
)
private val MenuEraserIcon = lucideVector(
    "lucide-menu-eraser",
    "m7 21-4.3-4.3c-1-1-1-2.5 0-3.4l9.6-9.6c1-1 2.5-1 3.4 0l5.6 5.6c1 1 1 2.5 0 3.4L13 21 M22 21H7 M5 11l9 9",
)
private val MenuInfoIcon = lucideVector(
    "lucide-menu-info",
    "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z M12 16v-4 M12 8h.01",
)

@Composable
private fun noteMenuIcon(
    icon: ImageVector,
    tint: Color = MaterialTheme.colorScheme.onSurfaceVariant,
): @Composable () -> Unit = {
    Icon(
        icon,
        contentDescription = null,
        modifier = Modifier.size(18.dp),
        tint = tint,
    )
}

@Composable
private fun NoteToggleMenuItem(
    label: String,
    icon: ImageVector,
    checked: Boolean,
    onClick: () -> Unit,
) {
    DropdownMenuItem(
        text = { Text(label) },
        leadingIcon = noteMenuIcon(icon),
        trailingIcon = if (checked) {
            {
                Icon(
                    Icons.Default.Check,
                    contentDescription = "Enabled",
                    modifier = Modifier.size(18.dp),
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
        } else {
            null
        },
        onClick = onClick,
    )
}

/** Menu rows shared by the toolbar menu and the bottom-nav menu. */
@Composable
private fun NoteActionItems(
    tab: Tab,
    editorMode: EditorMode,
    bookmarked: Boolean,
    activeTab: Int,
    controller: VibecodiumController,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val strings = LocalAppStrings.current
    DropdownMenuItem(
        text = { Text(if (editorMode == EditorMode.Source) strings.noteReadingView else strings.noteEditView) },
        leadingIcon = noteMenuIcon(if (editorMode == EditorMode.Source) BookOpenIcon else EditThreeIcon),
        onClick = {
            onDismiss()
            controller.setEditorMode(
                if (editorMode == EditorMode.Source) EditorMode.Preview else EditorMode.Source,
            )
        },
    )
    DropdownMenuItem(
        text = { Text(strings.noteFindReplace) },
        leadingIcon = noteMenuIcon(MenuSearchIcon),
        onClick = { onDismiss(); controller.openFindBar() },
    )
    DropdownMenuItem(
        text = { Text(strings.noteSave) },
        leadingIcon = noteMenuIcon(MenuSaveIcon),
        onClick = { onDismiss(); controller.saveActiveNow() },
    )
    DropdownMenuItem(
        text = { Text(strings.noteShare) },
        leadingIcon = noteMenuIcon(MenuShareIcon),
        onClick = {
            onDismiss()
            shareNote(context, tab)
        },
    )
    DropdownMenuItem(
        text = { Text(strings.noteRename) },
        leadingIcon = noteMenuIcon(MenuPencilIcon),
        onClick = { onDismiss(); controller.beginRename() },
    )
    DropdownMenuItem(
        text = { Text(if (bookmarked) strings.noteRemoveBookmark else strings.noteToggleBookmark) },
        leadingIcon = noteMenuIcon(
            icon = if (bookmarked) MenuStarOffIcon else MenuStarIcon,
            tint = if (bookmarked) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
        ),
        onClick = { onDismiss(); controller.toggleBookmarkActive() },
    )
    val showMicrophone = controller.state.settings.dictationShowButton
    val showNavbar = controller.state.settings.navbarEnabled
    NoteToggleMenuItem(
        label = strings.noteShowMic,
        icon = MicIcon,
        checked = showMicrophone,
    ) {
        onDismiss()
        controller.setDictationShowButton(!showMicrophone)
    }
    NoteToggleMenuItem(
        label = strings.noteShowNavbar,
        icon = MenuPanelBottomIcon,
        checked = showNavbar,
    ) {
        onDismiss()
        controller.setNavbarEnabled(!showNavbar)
    }
    val portraitWidthInLandscape = controller.state.settings.landscapePortraitWidth
    NoteToggleMenuItem(
        label = strings.noteLandscapePortraitWidth,
        icon = MenuPortraitWidthIcon,
        checked = portraitWidthInLandscape,
    ) {
        onDismiss()
        controller.setLandscapePortraitWidth(!portraitWidthInLandscape)
    }
    if (tab.language == null) {
        DropdownMenuItem(
            text = { Text(strings.noteAddProperty) },
            leadingIcon = noteMenuIcon(MenuPlusCircleIcon),
            onClick = { onDismiss(); controller.requestAddProperty() },
        )
        DropdownMenuItem(
            text = { Text(strings.notePropertiesSource) },
            leadingIcon = noteMenuIcon(MenuFileCodeIcon),
            onClick = { onDismiss(); controller.showPropertiesSource() },
        )
        DropdownMenuItem(
            text = { Text(strings.noteOutline) },
            leadingIcon = noteMenuIcon(TypeListIcon),
            onClick = { onDismiss(); controller.toggleDrawer(Drawer.Right) },
        )
        DropdownMenuItem(
            text = { Text(strings.noteTableSourceGrid) },
            leadingIcon = noteMenuIcon(MenuTableIcon),
            onClick = { onDismiss(); controller.toggleActiveTableSource() },
        )
    }
    DropdownMenuItem(
        text = { Text(strings.sectionSync) },
        leadingIcon = noteMenuIcon(SyncArrowsIcon),
        onClick = { onDismiss(); controller.openSettings("Sync") },
    )
    DropdownMenuItem(
        text = { Text(strings.noteCloseTab) },
        leadingIcon = noteMenuIcon(MenuCloseIcon),
        onClick = { onDismiss(); controller.closeTab(activeTab) },
    )
    DropdownMenuItem(
        text = { Text(strings.noteDelete) },
        leadingIcon = noteMenuIcon(LucideTrashIcon, tint = MaterialTheme.colorScheme.error),
        onClick = { onDismiss(); controller.confirmDeleteActive() },
    )
    HorizontalDivider()
    DropdownMenuItem(
        text = { Text(strings.noteOpenAnotherVault) },
        leadingIcon = noteMenuIcon(FolderIcon),
        onClick = { onDismiss(); controller.openVaultChooser() },
    )
    DropdownMenuItem(
        text = { Text(strings.sectionAbout) },
        leadingIcon = noteMenuIcon(MenuInfoIcon),
        onClick = {
            onDismiss()
            controller.showMessage("Vibecodium · Rust core 0.1.0")
        },
    )
}

private fun shareNote(context: Context, tab: Tab) {
    val dir = File(context.cacheDir, "shared").apply { mkdirs() }
    val rawName = tab.title.substringAfterLast('/').ifBlank { "note" }
    val base = rawName.replace(Regex("[\\/:*?\"<>|]"), "_").trim().ifBlank { "note" }
    val fileName = if (base.endsWith(".md", ignoreCase = true)) base else "$base.md"
    val file = File(dir, fileName)
    file.writeText(tab.text)
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
    val intent = Intent(Intent.ACTION_SEND).apply {
        type = "text/markdown"
        putExtra(Intent.EXTRA_STREAM, uri)
        putExtra(Intent.EXTRA_SUBJECT, tab.title)
        putExtra(Intent.EXTRA_TITLE, fileName)
        clipData = ClipData.newUri(context.contentResolver, fileName, uri)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    val chooser = Intent.createChooser(intent, "Share note")
    chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    if (context !is Activity) {
        chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    context.startActivity(chooser)
}

/** Compose scrollbar drawn above the edge fades, like a separate layer. */
@Composable
private fun EditorScrollbar(
    state: MutableState<Pair<Float, Float>>,
    imeBottomPx: Float,
) {
    android.util.Log.d("RecompDbg", "EditorScrollbar")
    Canvas(Modifier.fillMaxSize()) {
        val (scroll, max) = state.value
        if (max <= 0.5f) return@Canvas
        val barWidth = 3.dp.toPx()
        val right = size.width - 2.dp.toPx()
        val left = right - barWidth
        val trackTop = 6.dp.toPx()
        val trackBottom = imeBottomPx + 6.dp.toPx()
        val trackH = (size.height - trackTop - trackBottom).coerceAtLeast(1f)
        val visibleH = (size.height - imeBottomPx).coerceAtLeast(1f)
        val ratio = (visibleH / (max + visibleH)).coerceIn(0f, 1f)
        val minThumb = 28.dp.toPx()
        val thumbH = (trackH * ratio).coerceIn(minThumb, trackH)
        val progress = (scroll / max).coerceIn(0f, 1f)
        val thumbTop = trackTop + (trackH - thumbH) * progress
        drawRoundRect(
            color = Color.White.copy(alpha = 0.333f),
            topLeft = Offset(left, thumbTop),
            size = Size(barWidth, thumbH),
            cornerRadius = CornerRadius(barWidth / 2f),
        )
    }
}

// --------------------------------------------------------------------- source

/** One note a property value can link to, addressed by its vault path. */
private data class LinkTarget(
    /** Note name shown first in the suggester. */
    val name: String,
    /** Folder part of the vault path, empty for root notes. */
    val folder: String,
    /** Vault-relative path without the extension, written in the link. */
    val insert: String,
    /** Full note path used to open the link. */
    val path: String,
)

/** One autocomplete row: title, optional folder line and replacement text. */
private data class PropertySuggestion(
    val label: String,
    val text: String,
    val detail: String = "",
)

private fun noteLinkTargets(notes: List<NoteItem>): List<LinkTarget> =
    notes
        .mapNotNull { note ->
            val relative = note.path.removeSuffix(".${note.extension}")
            if (relative.isEmpty()) {
                null
            } else {
                LinkTarget(
                    name = note.basename,
                    folder = relative.substringBeforeLast('/', ""),
                    insert = relative,
                    path = note.path,
                )
            }
        }
        .distinctBy { it.insert.lowercase() }

/** Resolves a wikilink value to a note path, by path or unique basename. */
internal fun resolveNoteLink(raw: String, notes: List<NoteItem>): String? {
    val target = raw
        .removePrefix("[[")
        .removeSuffix("]]")
        .substringBefore('|')
        .substringBefore('#')
        .trim()
    if (target.isEmpty()) return null
    notes.firstOrNull {
        it.path.equals(target, ignoreCase = true) ||
            it.path.removeSuffix(".${it.extension}").equals(target, ignoreCase = true)
    }?.let { return it.path }
    val byName = notes.filter { it.basename.equals(target, ignoreCase = true) }
    return if (byName.size == 1) byName[0].path else null
}

private fun noteTags(text: String): List<String> =
    Regex("#([\\p{L}\\p{N}_/-]+)")
        .findAll(text)
        .map { it.groupValues[1] }
        .distinct()
        .toList()

/**
 * Key autocomplete from existing property names; value autocomplete for
 * links from note paths and for tags (`#...`) from note tags.
 */
private fun propertySuggestions(
    edit: PropertyInlineUi,
    keys: List<String>,
    tags: List<String>,
    links: List<LinkTarget>,
): List<PropertySuggestion> {
    val text = edit.text
    if (edit.field == "key") {
        val prefix = text.trim().lowercase()
        if (prefix.isEmpty()) return emptyList()
        return keys
            .filter {
                it.lowercase().startsWith(prefix) && it.lowercase() != prefix
            }
            .take(6)
            .map { PropertySuggestion(it, it) }
    }
    if (edit.type != "text") return emptyList()
    return completionSuggestions(text, links, tags)
}

/** Link and tag completions for a scalar or list-item input. */
private fun completionSuggestions(
    text: String,
    links: List<LinkTarget>,
    tags: List<String>,
): List<PropertySuggestion> {
    val linkStart = text.lastIndexOf("[[")
    if (linkStart >= 0 && text.indexOf("]]", linkStart) < 0) {
        val query = text.substring(linkStart + 2)
        if (query.contains('|') || query.contains(']')) return emptyList()
        return rankedLinks(query, links).map { target ->
            PropertySuggestion(
                target.name,
                text.substring(0, linkStart) + "[[" + target.insert + "]]",
                target.folder,
            )
        }
    }
    val tag = Regex("#([\\p{L}\\p{N}_/-]*)$").find(text)
    if (tag != null) {
        val query = tag.groupValues[1]
        return tags
            .filter {
                it.contains(query, ignoreCase = true) &&
                    !it.equals(query, ignoreCase = true)
            }
            .take(6)
            .map { name ->
                PropertySuggestion("#$name", text.substring(0, tag.range.first) + "#" + name)
            }
    }
    // Obsidian-style quick search: typing a plain word lists matching notes
    // and picking one inserts the wikilink, so "[[" never has to be typed.
    val query = text.trim()
    if (query.isEmpty() || query.contains('[') || query.contains(']')) return emptyList()
    return rankedLinks(query, links).map { target ->
        PropertySuggestion(target.name, "[[" + target.insert + "]]", target.folder)
    }
}

/**
 * Quick-search ordering: the exact path, then paths starting with the query,
 * then substring matches; shorter paths win inside a rank.
 */
private fun rankedLinks(query: String, links: List<LinkTarget>): List<LinkTarget> {
    val needle = query.trim().lowercase()
    if (needle.isEmpty()) return emptyList()
    return links
        .asSequence()
        .distinctBy { it.insert.lowercase() }
        .mapNotNull { target ->
            val name = target.name.lowercase()
            val path = target.insert.lowercase()
            val rank = when {
                name == needle -> 0
                name.startsWith(needle) -> 1
                name.contains(needle) -> 2
                path.startsWith(needle) -> 3
                path.contains(needle) -> 4
                else -> null
            }
            if (rank == null) null else Triple(rank, target.name.length, target)
        }
        .sortedWith(
            compareBy(
                { it.first },
                { it.second },
                { it.third.name.lowercase() },
                { it.third.insert.lowercase() },
            ),
        )
        .map { it.third }
        .take(6)
        .toList()
}

@Composable
private fun SourceEditor(
    state: EditorSlice,
    controller: VibecodiumController,
    tab: Tab,
    editorFontDp: Int,
    codeFontDp: Int,
    textFontFace: EditorFontFace,
    codeFontFace: EditorFontFace,
    headings: HeadingsSettings,
    topInsetPx: Float,
    bottomInsetPx: Float,
    preview: Boolean,
    resizeFrozen: Boolean,
    onScroll: (Float, Float, Boolean) -> Unit,
    onViewReady: (NativeEditorView) -> Unit,
    onCaretPlaced: () -> Unit,
    onSelectionToolbarChange: (SelectionToolbarState?) -> Unit,
    highlightCurrentLine: Boolean,
    highlightWrappedLineInGutter: Boolean,
) {
    android.util.Log.d("RecompDbg", "SourceEditor")
    // The strip an edge overscroll reveals must match the native editor paint.
    val palette = LocalVibecodiumPalette.current
    val clipboard = LocalClipboardManager.current
    val editorBackground = palette.background.toArgb()
    var inlineEdit by remember(tab.path) { mutableStateOf<PropertyInlineUi?>(null) }
    var listEdit by remember(tab.path) { mutableStateOf<PropertyInlineUi?>(null) }
    var dateEdit by remember(tab.path) { mutableStateOf<PropertyInlineUi?>(null) }
    var typeMenu by remember(tab.path) { mutableStateOf<PropertyTypeMenuUi?>(null) }
    var propertyMenu by remember(tab.path) { mutableStateOf<PropertyContextUi?>(null) }
    var pendingAdd by remember(tab.path) { mutableStateOf<PropertyInlineUi?>(null) }
    var listDraft by remember(tab.path) { mutableStateOf("") }
    val latestInline by rememberUpdatedState(inlineEdit)
    val latestList by rememberUpdatedState(listEdit)
    val latestTypeMenu by rememberUpdatedState(typeMenu)
    // Plain holder, not Compose state: writing it from the scroll callback
    // would re-run AndroidView.update on every scroll tick, which re-registers
    // setOnScrollChanged and fires a spurious non-user scroll event.
    val lastScrollY = remember(tab.path) { floatArrayOf(0f) }
    val currentPath by rememberUpdatedState(tab.path)
    var editorView by remember(tab.path) { mutableStateOf<NativeEditorView?>(null) }

    // Tell the core before the IME animates: its inset handler must not scroll
    // to the native caret while a property cell owns the input.
    val syncPropertyEditingFlag: () -> Unit = {
        editorView?.setPropertyEditingActive(
            inlineEdit != null || listEdit != null || dateEdit != null,
        )
    }

    // The field is the only text input; the native canvas keeps painting the
    // property block. On commit the core rewrites the YAML line through undo.
    // A fresh add opens its value field right away, like Obsidian's add row.
    val commitInline: (PropertyInlineUi, Boolean) -> Unit = commit@{ expected, resumeValue ->
        val edit = inlineEdit ?: return@commit
        // A late focus-loss callback from a field that was already replaced
        // must not commit the newly opened row.
        if (edit.index != expected.index ||
            edit.field != expected.field ||
            edit.isNew != expected.isNew
        ) {
            return@commit
        }
        val view = editorView ?: return@commit
        val key = (if (edit.field == "key") edit.text else edit.key).trim()
        if (key.isEmpty()) {
            if (edit.isNew) {
                // Abandoning an empty new property is not an error.
                inlineEdit = null
                return@commit
            }
            controller.showMessage("Property name cannot be empty")
            return@commit
        }
        if (edit.field == "value" &&
            edit.type == "number" &&
            edit.text.isNotBlank() &&
            edit.text.toDoubleOrNull() == null
        ) {
            controller.showMessage("Enter a valid number")
            return@commit
        }
        val exclude = if (edit.isNew) -1 else edit.index
        when (view.propertyKeyState(key, exclude)) {
            1 -> {
                controller.showMessage("Property name cannot be empty")
                return@commit
            }
            2 -> {
                controller.showMessage("A property with this name already exists")
                return@commit
            }
        }
        var written = -1
        if (edit.field == "key" && !edit.isNew) {
            // Rename in place: value spelling, lists and block items survive.
            if (!view.renameProperty(edit.index, key)) {
                controller.showMessage("Could not rename the property")
                return@commit
            }
            controller.movePropertyType(edit.key, key)
            written = edit.index
        } else {
            val value = when {
                edit.field == "key" -> if (edit.assigned) {
                    when (edit.type) {
                        "list" -> "[]"
                        "number" -> "0"
                        "checkbox" -> "false"
                        "date" -> LocalDate.now().toString()
                        else -> ""
                    }
                } else {
                    // Automatic: the empty value infers Text.
                    ""
                }
                edit.type == "list" -> listYaml(edit.items)
                edit.type == "text" -> if (edit.assigned) edit.text else quoteYaml(edit.text)
                else -> edit.text
            }
            written = view.applyProperty(edit.index, key, value)
            if (written < 0) {
                controller.showMessage("Could not update the property")
                return@commit
            }
            if (edit.isNew && edit.assigned) {
                controller.assignPropertyType(key, edit.type)
            }
        }
        inlineEdit = null
        if (resumeValue && edit.isNew && written >= 0) {
            view.propertyInline(written, "value")?.let { next ->
                when (next.type) {
                    "list" -> {
                        listDraft = ""
                        listEdit = next
                    }
                    "date" -> dateEdit = next
                    "checkbox" -> Unit
                    else -> inlineEdit = next
                }
            }
        }
        syncPropertyEditingFlag()
    }

    /** Writes a list item still sitting in the add field, then closes it. */
    val commitListDraft: () -> Unit = {
        val active = listEdit
        if (active != null) {
            val text = listDraft.trim()
            if (text.isNotEmpty()) {
                val item = if (active.tag) text.trimStart('#') else text
                val items = active.items + item
                editorView?.applyProperty(active.index, active.key, listYaml(items))
            }
            listEdit = null
        }
        listDraft = ""
        syncPropertyEditingFlag()
    }

    /** Confirms whatever property field is open; tapping the note uses this. */
    val commitPropertyEdit: () -> Unit = {
        inlineEdit?.let { commitInline(it, false) }
        commitListDraft()
        dateEdit = null
        typeMenu = null
        propertyMenu = null
        pendingAdd = null
        syncPropertyEditingFlag()
    }

    val closePanels: (Boolean) -> Unit = { commit ->
        if (commit) {
            commitPropertyEdit()
        } else {
            inlineEdit = null
            listEdit = null
            listDraft = ""
        }
        dateEdit = null
        typeMenu = null
        propertyMenu = null
        pendingAdd = null
        syncPropertyEditingFlag()
    }

    val openPayload: (PropertyInlineUi) -> Unit = { payload ->
        closePanels(true)
        when {
            payload.field == "value" && payload.type == "list" -> {
                listDraft = ""
                listEdit = payload
            }
            payload.field == "value" && payload.type == "date" -> dateEdit = payload
            else -> inlineEdit = payload
        }
        syncPropertyEditingFlag()
    }

    val openAddTypeMenu: (PropertyInlineUi) -> Unit = { payload ->
        closePanels(false)
        pendingAdd = payload
        typeMenu = PropertyTypeMenuUi(
            index = -1,
            type = "text",
            inferred = "text",
            reserved = false,
            assigned = false,
            warning = false,
            checked = false,
            value = "",
            key = "",
            x = payload.x,
            y = payload.y,
            height = payload.height,
            fontPx = payload.fontPx,
            cardRgb = payload.cardRgb,
        )
    }

    val openPropertyInline = rememberUpdatedState<(PropertyInlineUi) -> Unit> { payload ->
        if (payload.isNew) openAddTypeMenu(payload) else openPayload(payload)
    }
    val openPropertyTypeMenu = rememberUpdatedState<(PropertyTypeMenuUi) -> Unit> { menu ->
        closePanels(true)
        typeMenu = menu
    }
    val openPropertyContext = rememberUpdatedState<(PropertyContextUi) -> Unit> { menu ->
        closePanels(true)
        propertyMenu = menu
    }

    val keyPool = remember(
        inlineEdit?.field,
        inlineEdit?.index,
        inlineEdit?.isNew,
        editorView,
    ) {
        if (inlineEdit?.field == "key") {
            val current = editorView?.propertyKeys().orEmpty()
            (current + controller.propertyTypeKeys()).distinctBy { it.lowercase() }
        } else {
            emptyList()
        }
    }
    val knownTags = remember(tab.text, editorView) {
        (editorView?.propertyTags().orEmpty() + noteTags(tab.text)).distinct()
    }
    val linkTargets = remember(controller.state.notes) {
        noteLinkTargets(controller.state.notes)
    }
    val suggestions = remember(inlineEdit, keyPool, knownTags, linkTargets) {
        inlineEdit?.let {
            propertySuggestions(it, keyPool, knownTags, linkTargets)
        } ?: emptyList()
    }

    Box(Modifier.fillMaxSize().clipToBounds()) {
        AndroidView(
            factory = { context ->
                NativeEditorView(
                    context = context,
                    onTextChanged = { text, selection ->
                        controller.updateNativeEditor(text, selection)
                    },
                    idleBottomInsetPx = bottomInsetPx,
                    onPropertyInline = { payload ->
                        openPropertyInline.value(payload)
                    },
                    onPropertyTypeMenu = { menu ->
                        openPropertyTypeMenu.value(menu)
                    },
                    onPropertiesCollapsedChanged = { collapsed ->
                        controller.setPropertiesCollapsed(collapsed)
                    },
                    onPropertyContext = { context ->
                        openPropertyContext.value(context)
                    },
                    onOpenLink = { target ->
                        resolveNoteLink(target, controller.state.notes)?.let { path ->
                            controller.openNote(path)
                        }
                    },
                ).also { view ->
                    editorView = view
                    view.setEditorBackground(editorBackground)
                    controller.attachEditorView(view)
                    view.setOnTabFrameShown { shownPath -> controller.onTabFrameShown(shownPath) }
                    view.setOnHistoryChanged { canUndo, canRedo ->
                        controller.setEditorHistoryState(canUndo, canRedo)
                    }
                    view.setOnSelectionToolbarChange(onSelectionToolbarChange)
                    onViewReady(view)
                }
            },
            modifier = Modifier.fillMaxSize(),
            onRelease = { view ->
                view.setOnSelectionToolbarChange(null)
                controller.attachEditorView(null)
                if (editorView === view) editorView = null
                inlineEdit = null
                listEdit = null
                dateEdit = null
                typeMenu = null
                propertyMenu = null
                pendingAdd = null
            },
            update = { view ->
                editorView = view
                view.setEditorBackground(editorBackground)
                view.setOnSelectionToolbarChange(onSelectionToolbarChange)
                view.setTopInset(topInsetPx)
                view.setBottomInset(bottomInsetPx)
                view.setOnScrollChanged { y, max, user ->
                    onScroll(y, max, user)
                    // Overlays are positioned in editor coordinates. Applying
                    // the scroll delta keeps them glued to their rows while the
                    // user scrolls the note.
                    val delta = y - lastScrollY[0]
                    lastScrollY[0] = y
                    if (delta != 0f) {
                        inlineEdit?.let { inlineEdit = it.copy(y = it.y - delta) }
                        listEdit?.let { listEdit = it.copy(y = it.y - delta) }
                        typeMenu?.let { typeMenu = it.copy(y = it.y - delta) }
                    }
                }
                view.setOnCaretPlaced(onCaretPlaced)
                // A tap in the note confirms an open property cell before the
                // caret moves into the text.
                view.setOnEditorTap { commitPropertyEdit() }
                view.setResizeFrozen(resizeFrozen)
                view.setEditorPreview(preview)
                view.setEditorFont(editorFontDp, AppSettingsJson.editorLineDp(editorFontDp))
                view.setEditorCodeFont(codeFontDp)
                view.setEditorFonts(textFontFace, codeFontFace)
                view.setEditorHeadings(headings)
                view.setEditorCurrentLineHighlight(highlightCurrentLine)
                view.setEditorGutterWrappedLineHighlight(highlightWrappedLineInGutter)
                view.setEditor(
                    tab.text,
                    tab.selection,
                    tab.language,
                    tab.path,
                    controller.propertiesCollapsed(),
                )
            },
        )
        val addingProperty = inlineEdit?.let { it.index < 0 } == true
        LaunchedEffect(addingProperty, inlineEdit?.type, editorView) {
            editorView?.setPropertiesAddActive(addingProperty)
            if (addingProperty) {
                inlineEdit?.type?.let { editorView?.setAddPropertyType(it) }
            }
        }
        val propertyEditing = inlineEdit != null || listEdit != null ||
            dateEdit != null || typeMenu != null || propertyMenu != null
        LaunchedEffect(propertyEditing, editorView) {
            if (propertyEditing) {
                editorView?.suspendPropertyEditing()
            } else {
                editorView?.resumePropertyEditing()
            }
        }
        inlineEdit?.let { edit ->
            InlinePropertyField(
                edit = edit,
                numeric = edit.field == "value" && edit.type == "number",
                suggestions = suggestions,
                onSuggestion = { suggestion ->
                    inlineEdit = inlineEdit?.copy(
                        text = suggestion.text,
                        revision = (inlineEdit?.revision ?: 0) + 1,
                    )
                },
                // Opening the type menu on a new row must not commit the add.
                commitOnBlur = !(edit.isNew && typeMenu?.index == -1),
                onTypeClick = if (edit.isNew) {
                    {
                        typeMenu = PropertyTypeMenuUi(
                            index = -1,
                            type = edit.type,
                            inferred = if (edit.assigned) edit.type else "text",
                            reserved = false,
                            assigned = edit.assigned,
                            warning = false,
                            checked = false,
                            value = edit.value,
                            key = edit.text,
                            x = edit.x,
                            y = edit.y,
                            height = edit.height,
                            fontPx = edit.fontPx,
                            cardRgb = edit.cardRgb,
                        )
                    }
                } else {
                    null
                },
                onChange = { text ->
                    if (inlineEdit == edit) inlineEdit = edit.copy(text = text)
                },
                onCommit = { commitInline(edit, true) },
            )
        }
        listEdit?.let { edit ->
            ListPropertyEditor(
                edit = edit,
                links = linkTargets,
                tags = knownTags,
                onCommit = { items ->
                    editorView?.applyProperty(edit.index, edit.key, listYaml(items))
                    listEdit = listEdit?.copy(items = items)
                },
                onDraftChange = { listDraft = it },
                onOpenLink = { item ->
                    resolveNoteLink(item, controller.state.notes)?.let { path ->
                        controller.openNote(path)
                    }
                },
            )
        }
        dateEdit?.let { edit ->
            PropertyDateDialog(
                edit = edit,
                onPick = { value ->
                    editorView?.applyProperty(edit.index, edit.key, value)
                    dateEdit = null
                },
                onDismiss = { dateEdit = null },
            )
        }
        typeMenu?.let { menu ->
            PropertyTypeMenu(
                menu = menu,
                onSelect = { type ->
                    if (menu.index < 0) {
                        val pending = pendingAdd
                        if (pending != null) {
                            pendingAdd = null
                            inlineEdit = pending.copy(
                                type = type ?: "text",
                                assigned = type != null,
                            )
                        } else {
                            inlineEdit = inlineEdit?.copy(
                                type = type ?: "text",
                                assigned = type != null,
                            )
                        }
                        syncPropertyEditingFlag()
                    } else {
                        // Vault-wide assignment; the value is not rewritten.
                        controller.assignPropertyType(menu.key, type)
                    }
                    typeMenu = null
                },
                onEditKey = {
                    editorView?.propertyInline(menu.index, "key")?.let { openPayload(it) }
                },
                onEditValue = {
                    if (menu.type == "checkbox") {
                        editorView?.applyProperty(
                            menu.index,
                            menu.key,
                            (!menu.checked).toString(),
                        )
                    } else {
                        editorView?.propertyInline(menu.index, "value")?.let { openPayload(it) }
                    }
                    typeMenu = null
                },
                onCopyKey = {
                    clipboard.setText(AnnotatedString(menu.key))
                    typeMenu = null
                },
                onCopyValue = {
                    clipboard.setText(AnnotatedString(menu.value))
                    typeMenu = null
                },
                onMoveUp = {
                    editorView?.moveProperty(menu.index, -1)
                    typeMenu = null
                },
                onMoveDown = {
                    editorView?.moveProperty(menu.index, 1)
                    typeMenu = null
                },
                onRemove = {
                    if (menu.index < 0) {
                        inlineEdit = null
                        pendingAdd = null
                    } else {
                        editorView?.deleteProperty(menu.index)
                    }
                    typeMenu = null
                },
                onDismiss = { typeMenu = null },
            )
        }
        propertyMenu?.let { menu ->
            PropertyContextMenu(
                menu = menu,
                onEditKey = {
                    editorView?.propertyInline(menu.index, "key")?.let { openPayload(it) }
                },
                onEditValue = {
                    if (menu.type == "checkbox") {
                        editorView?.applyProperty(
                            menu.index,
                            menu.key,
                            (!menu.checked).toString(),
                        )
                        propertyMenu = null
                    } else {
                        editorView?.propertyInline(menu.index, "value")?.let { openPayload(it) }
                    }
                },
                onType = {
                    editorView?.propertyTypeMenu(menu.index)?.let { typeMenu = it }
                    propertyMenu = null
                },
                onCopyKey = {
                    clipboard.setText(AnnotatedString(menu.key))
                    propertyMenu = null
                },
                onCopyValue = {
                    clipboard.setText(AnnotatedString(menu.value))
                    propertyMenu = null
                },
                onMoveUp = {
                    editorView?.moveProperty(menu.index, -1)
                    propertyMenu = null
                },
                onMoveDown = {
                    editorView?.moveProperty(menu.index, 1)
                    propertyMenu = null
                },
                onRemove = {
                    editorView?.deleteProperty(menu.index)
                    propertyMenu = null
                },
                onDismiss = { propertyMenu = null },
            )
        }
    }

    val addRequest = controller.state.propertyAddRequest
    LaunchedEffect(addRequest) {
        if (addRequest == 0L) return@LaunchedEffect
        controller.consumePropertyAddRequest()
        val view = editorView ?: return@LaunchedEffect
        val payload = view.beginAddProperty() ?: return@LaunchedEffect
        openAddTypeMenu(payload)
    }

    // The IME shrinks the viewport after the field appears. Scroll just
    // enough to keep the field above the keyboard instead of following the
    // native caret into the note body.
    val keyboardMarginPx = with(LocalDensity.current) { 40.dp.toPx() }
    LaunchedEffect(
        inlineEdit?.y,
        inlineEdit?.height,
        listEdit?.y,
        listEdit?.height,
        bottomInsetPx,
        editorView,
        keyboardMarginPx,
    ) {
        val view = editorView ?: return@LaunchedEffect
        if (view.height <= 0) return@LaunchedEffect
        val edit = inlineEdit ?: listEdit ?: return@LaunchedEffect
        val overflow =
            edit.y + edit.height - (view.height - bottomInsetPx - keyboardMarginPx)
        if (overflow > 0f) view.scrollByPixels(overflow)
    }

    // The IME resizes the surface after the field appears; pull the rect once
    // more so the field stays glued to its row.
    LaunchedEffect(inlineEdit?.index, inlineEdit?.field, inlineEdit?.isNew) {
        val edit = inlineEdit ?: return@LaunchedEffect
        delay(320)
        val current = inlineEdit
        if (current != null && current.index == edit.index && current.field == edit.field) {
            editorView?.propertyInline(current.index, current.field)?.let { fresh ->
                if (inlineEdit == current) {
                    inlineEdit = fresh.copy(
                        type = current.type,
                        items = current.items,
                        tag = current.tag,
                        reserved = current.reserved,
                        assigned = current.assigned,
                        warning = current.warning,
                        text = current.text,
                    )
                }
            }
        }
    }
    LaunchedEffect(listEdit?.index) {
        val edit = listEdit ?: return@LaunchedEffect
        delay(320)
        editorView?.propertyInline(edit.index, "value")?.let { fresh ->
            if (listEdit?.index == edit.index) listEdit = fresh
        }
    }
    LaunchedEffect(
        inlineEdit?.index,
        inlineEdit?.field,
        inlineEdit?.isNew,
        listEdit?.index,
        listDraft,
    ) {
        controller.setBeforeTabSwitch(
            if (inlineEdit == null && listEdit == null) {
                null
            } else {
                { commitPropertyEdit() }
            },
        )
    }
    DisposableEffect(Unit) {
        onDispose { controller.setBeforeTabSwitch(null) }
    }
}

/** Exact lucide outlines for property type controls and menus. */
private fun lucideVector(name: String, pathData: String): ImageVector =
    ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).addPath(
        pathData = addPathNodes(pathData),
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 1.75f,
        strokeLineCap = StrokeCap.Round,
        strokeLineJoin = StrokeJoin.Round,
    ).build()

private val TypeTextIcon = lucideVector(
    "lucide-text",
    "M17 6.1H3 M21 12.1H3 M15.1 18H3",
)
private val TypeListIcon = lucideVector(
    "lucide-list",
    "M8 6h13 M8 12h13 M8 18h13 M3 6h.01 M3 12h.01 M3 18h.01",
)
private val TypeNumberIcon = lucideVector(
    "lucide-binary",
    "M6 4h4v6H6z M14 14h4v6h-4z M6 20h4 M14 10h4 M6 14h2v6 M14 4h2v6",
)
private val TypeCheckboxIcon = lucideVector(
    "lucide-square-check",
    "M9 11l3 3L22 4 M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11",
)
private val TypeDateIcon = lucideVector(
    "lucide-calendar",
    "M8 2v4 M16 2v4 M3 10h18 M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
)
private val LucideTrashIcon = lucideVector(
    "lucide-trash-2",
    "M3 6h18 M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6 M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2 M10 11v6 M14 11v6",
)
private val LucideWarningIcon = lucideVector(
    "lucide-triangle-alert",
    "M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z M12 9v4 M12 17h.01",
)

private fun typeIcon(type: String): ImageVector = when (type) {
    "list" -> TypeListIcon
    "number" -> TypeNumberIcon
    "checkbox" -> TypeCheckboxIcon
    "date" -> TypeDateIcon
    else -> TypeTextIcon
}

/** Lucide path data for one property type. */
private fun typeIconPath(type: String): String = when (type) {
    "list" -> "M8 6h13 M8 12h13 M8 18h13 M3 6h.01 M3 12h.01 M3 18h.01"
    "number" -> "M6 4h4v6H6z M14 14h4v6h-4z M6 20h4 M14 10h4 M6 14h2v6 M14 4h2v6"
    "checkbox" -> "M9 11l3 3L22 4 M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"
    "date" -> "M8 2v4 M16 2v4 M3 10h18 M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"
    else -> "M17 6.1H3 M21 12.1H3 M15.1 18H3"
}

/** Draws a stroked lucide path; used where Icon vectors do not render. */
@Composable
private fun LucideStrokeIcon(
    pathData: String,
    tint: Color,
    modifier: Modifier = Modifier,
) {
    val path = remember(pathData) {
        runCatching {
            PathParser().parsePathString(pathData).toPath()
        }.getOrNull()
    }
    Canvas(modifier) {
        val shape = path ?: return@Canvas
        // Draw a fixed 18dp glyph centered in the icon cell.
        val glyph = 18.dp.toPx()
        val offsetX = ((size.width - glyph) * 0.5f).coerceAtLeast(0f)
        val offsetY = ((size.height - glyph) * 0.5f).coerceAtLeast(0f)
        withTransform({
            translate(offsetX, offsetY)
            scale(glyph / 24f, glyph / 24f, pivot = androidx.compose.ui.geometry.Offset.Zero)
        }) {
            drawPath(
                path = shape,
                color = tint,
                style = Stroke(
                    width = 1.75f,
                    cap = StrokeCap.Round,
                    join = StrokeJoin.Round,
                ),
            )
        }
    }
}

/** Compact type glyph used inside the add-property field and its menu. */
@Composable
private fun PropertyTypeGlyph(type: String, palette: ThemePalette) {
    Icon(
        typeIcon(type),
        null,
        Modifier.size(15.dp),
        tint = palette.textMuted,
    )
}

/** Floating editor for one property key or value, painted over its row. */
@Composable
private fun InlinePropertyField(
    edit: PropertyInlineUi,
    numeric: Boolean,
    suggestions: List<PropertySuggestion> = emptyList(),
    onSuggestion: (PropertySuggestion) -> Unit = {},
    commitOnBlur: Boolean = true,
    onTypeClick: (() -> Unit)? = null,
    onChange: (String) -> Unit,
    onCommit: () -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val density = LocalDensity.current
    val keyboard = LocalSoftwareKeyboardController.current
    val focusRequester = remember(edit.index, edit.field, edit.isNew) { FocusRequester() }
    var hadFocus by remember(edit.index, edit.field, edit.isNew) { mutableStateOf(false) }
    var committed by remember(edit.index, edit.field, edit.isNew) { mutableStateOf(false) }
    var suggestionDown by remember(edit.index, edit.field, edit.isNew) {
        mutableStateOf(false)
    }
    val scope = rememberCoroutineScope()
    var blurJob by remember(edit.index, edit.field, edit.isNew) {
        mutableStateOf<Job?>(null)
    }
    val scheduleBlurCommit: () -> Unit = {
        blurJob?.cancel()
        blurJob = scope.launch {
            delay(250)
            if (!committed) {
                committed = true
                onCommit()
                committed = false
            }
        }
    }
    var fieldValue by remember(edit.index, edit.field, edit.isNew, edit.revision) {
        // Start with the caret at the end, ready to append or backspace.
        mutableStateOf(TextFieldValue(edit.text, TextRange(edit.text.length)))
    }
    val card = Color(0xFF000000.toInt() or (edit.cardRgb and 0xFFFFFF))
    val fontSize = with(density) { edit.fontPx.toSp() }
    Column(
        Modifier
            .offset { IntOffset(edit.x.roundToInt(), edit.y.roundToInt()) }
            .width(with(density) { edit.width.toDp() }),
    ) {
        Box(
            Modifier
                .fillMaxWidth()
                .height(with(density) { edit.height.toDp() })
                .clip(RoundedCornerShape(3.dp))
                .background(card)
                .border(
                    1.dp,
                    palette.accent.copy(alpha = 0.65f),
                    RoundedCornerShape(3.dp),
                ),
            contentAlignment = Alignment.CenterStart,
        ) {
        // The add row paints its own type icon on the canvas; the field only
        // covers the key column, like editing an existing property.
        BasicTextField(
            value = fieldValue,
            onValueChange = { next ->
                fieldValue = next
                onChange(next.text)
            },
            textStyle = TextStyle(color = palette.text, fontSize = fontSize),
            cursorBrush = SolidColor(palette.accent),
            singleLine = true,
            keyboardOptions = KeyboardOptions(
                keyboardType = if (numeric) KeyboardType.Number else KeyboardType.Text,
                imeAction = ImeAction.Done,
            ),
            keyboardActions = KeyboardActions(
                onDone = {
                    if (!committed) {
                        blurJob?.cancel()
                        committed = true
                        onCommit()
                        committed = false
                    }
                },
            ),
            modifier = Modifier
                .fillMaxWidth()
                // Keep the caret off the border, like a padded table cell.
                .padding(start = 8.dp, end = 6.dp)
                .focusRequester(focusRequester)
                .onPreviewKeyEvent { event ->
                    if (event.type == KeyEventType.KeyDown &&
                        (event.key == Key.Enter || event.key == Key.Tab)
                    ) {
                        if (!committed) {
                            blurJob?.cancel()
                            committed = true
                            onCommit()
                            committed = false
                        }
                        true
                    } else {
                        false
                    }
                }
                .onFocusChanged { state ->
                    if (state.isFocused) {
                        hadFocus = true
                    } else if (
                        hadFocus && commitOnBlur && !committed && !suggestionDown
                    ) {
                        if (suggestions.isNotEmpty()) {
                            scheduleBlurCommit()
                        } else {
                            committed = true
                            onCommit()
                            committed = false
                        }
                    }
                },
        )
        }
        if (suggestions.isNotEmpty()) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(6.dp))
                    .background(card)
                    .border(
                        1.dp,
                        palette.accent.copy(alpha = 0.4f),
                        RoundedCornerShape(6.dp),
                    ),
            ) {
                suggestions.forEach { suggestion ->
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .pointerInput(suggestion) {
                                detectTapGestures(
                                    onPress = {
                                        blurJob?.cancel()
                                        suggestionDown = true
                                        tryAwaitRelease()
                                        suggestionDown = false
                                    },
                                    onTap = {
                                        blurJob?.cancel()
                                        onSuggestion(suggestion)
                                    },
                                )
                            }
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                    ) {
                        Text(
                            suggestion.label,
                            color = palette.text,
                            fontSize = fontSize,
                            maxLines = 1,
                        )
                        if (suggestion.detail.isNotEmpty()) {
                            Text(
                                suggestion.detail,
                                color = palette.textMuted,
                                fontSize = (fontSize.value * 0.82f).sp,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }
        }
    }
    LaunchedEffect(focusRequester) {
        focusRequester.requestFocus()
        keyboard?.show()
    }
    LaunchedEffect(edit.type) {
        if (edit.isNew) {
            focusRequester.requestFocus()
            keyboard?.show()
        }
    }
    LaunchedEffect(edit.revision) {
        if (edit.revision > 0) {
            focusRequester.requestFocus()
            keyboard?.show()
        }
    }
    DisposableEffect(Unit) {
        onDispose { blurJob?.cancel() }
    }
}

/** Quotes a scalar so the core parser reports a Text property. */
private fun quoteYaml(value: String): String =
    "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"") + "\""

/** YAML flow list; quotes keep wikilinks and commas intact. */
private fun listYaml(items: List<String>): String =
    items.joinToString(separator = ", ", prefix = "[", postfix = "]") { item ->
        "\"" + item.replace("\\", "\\\\").replace("\"", "\\\"") + "\""
    }

/**
 * List property value widget: pills with an add field, matching Obsidian's
 * mobile list rows. Every add/remove/edit is written through the core undo
 * stack immediately.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ListPropertyEditor(
    edit: PropertyInlineUi,
    links: List<LinkTarget>,
    tags: List<String>,
    onCommit: (List<String>) -> Unit,
    onDraftChange: (String) -> Unit,
    onOpenLink: (String) -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val density = LocalDensity.current
    val keyboard = LocalSoftwareKeyboardController.current
    var items by remember(edit.index) { mutableStateOf(edit.items) }
    var draft by remember(edit.index) { mutableStateOf("") }
    var editValue by remember(edit.index) { mutableStateOf(TextFieldValue("", TextRange(0))) }
    var editing by remember(edit.index) { mutableStateOf(-1) }
    var addFocused by remember(edit.index) { mutableStateOf(false) }
    var editFocused by remember(edit.index, editing) { mutableStateOf(false) }
    var suggestionDown by remember(edit.index) { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    var blurJob by remember(edit.index) { mutableStateOf<Job?>(null) }
    val addFocus = remember(edit.index) { FocusRequester() }
    val editFocus = remember(edit.index) { FocusRequester() }
    val card = Color(0xFF000000.toInt() or (edit.cardRgb and 0xFFFFFF))
    val fontSize = with(density) { edit.fontPx.toSp() }
    val rowScroll = rememberScrollState()

    fun setDraft(value: String) {
        draft = value
        onDraftChange(value)
    }

    fun commit(next: List<String>) {
        items = next
        onCommit(next)
    }

    fun clean(item: String): String =
        if (edit.tag) item.trimStart('#') else item

    fun isLink(item: String): Boolean =
        item.startsWith("[[") && item.endsWith("]]")

    fun label(item: String): String = when {
        edit.tag && !item.startsWith('#') -> "#$item"
        isLink(item) -> {
            // Obsidian shows the alias or the note name, not the vault path.
            val inner = item.removePrefix("[[").removeSuffix("]]")
            val parts = inner.split('|', limit = 2)
            val target = parts[0].trim()
            val alias = parts.getOrNull(1)?.trim().orEmpty()
            alias.ifEmpty {
                target.substringAfterLast('/').removeSuffix(".md")
            }
        }
        else -> item
    }

    fun beginEdit(index: Int, text: String) {
        editing = index
        editValue = TextFieldValue(text, TextRange(text.length))
        setDraft("")
    }

    fun commitDraft() {
        val text = clean(draft.trim())
        if (text.isNotEmpty()) commit(items + text)
        setDraft("")
    }

    fun scheduleBlurCommit() {
        blurJob?.cancel()
        blurJob = scope.launch {
            delay(250)
            if (editing == -1 && draft.isNotBlank()) commitDraft()
        }
    }

    val suggestions = remember(draft, links, tags, edit.tag) {
        if (edit.tag) {
            val query = draft.trim()
            if (query.isEmpty()) {
                emptyList()
            } else {
                tags
                    .filter {
                        it.startsWith(query, ignoreCase = true) &&
                            !it.equals(query, ignoreCase = true)
                    }
                    .take(6)
                    .map { PropertySuggestion("#$it", it) }
            }
        } else {
            completionSuggestions(draft, links, tags)
        }
    }

    Column(
        Modifier
            .offset { IntOffset(edit.x.roundToInt(), edit.y.roundToInt()) }
            .width(with(density) { edit.width.toDp() }),
    ) {
        Box(
            Modifier
                .fillMaxWidth()
                .height(with(density) { edit.height.toDp() })
                .clip(RoundedCornerShape(3.dp))
                .background(card)
                .border(
                    1.dp,
                    palette.accent.copy(alpha = 0.65f),
                    RoundedCornerShape(3.dp),
                ),
            contentAlignment = Alignment.CenterStart,
        ) {
            Row(
                Modifier
                    .fillMaxSize()
                    .horizontalScroll(rowScroll)
                    .padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                items.forEachIndexed { index, item ->
                    Row(
                        Modifier
                            .clip(RoundedCornerShape(11.dp))
                            .background(palette.surfaceAlt)
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (editing == index) {
                            BasicTextField(
                                value = editValue,
                                onValueChange = { editValue = it },
                                textStyle = TextStyle(color = palette.text, fontSize = fontSize),
                                cursorBrush = SolidColor(palette.accent),
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                                keyboardActions = KeyboardActions(onDone = {
                                    val next = items.toMutableList()
                                    val text = clean(editValue.text.trim())
                                    if (text.isEmpty()) next.removeAt(index) else next[index] = text
                                    editing = -1
                                    commit(next)
                                    addFocus.requestFocus()
                                }),
                                modifier = Modifier
                                    .width(90.dp)
                                    .focusRequester(editFocus)
                                    .onFocusChanged { state ->
                                        if (state.isFocused) {
                                            editFocused = true
                                        } else if (editFocused && editing == index) {
                                            val next = items.toMutableList()
                                            val text = clean(editValue.text.trim())
                                            if (text.isEmpty()) next.removeAt(index) else next[index] = text
                                            editing = -1
                                            commit(next)
                                        }
                                    },
                            )
                        } else {
                            val linked = isLink(item)
                            Text(
                                label(item),
                                color = when {
                                    linked -> palette.link
                                    edit.tag -> palette.tag
                                    else -> palette.text
                                },
                                fontSize = fontSize,
                                textDecoration = if (linked) {
                                    TextDecoration.Underline
                                } else {
                                    null
                                },
                                modifier = Modifier
                                    .combinedClickable(
                                        onClick = {
                                            if (linked) {
                                                onOpenLink(item)
                                            } else {
                                                beginEdit(index, item)
                                            }
                                        },
                                        onLongClick = { beginEdit(index, item) },
                                    )
                                    .padding(horizontal = 2.dp),
                            )
                            Text(
                                "×",
                                color = palette.textFaint,
                                fontSize = fontSize,
                                modifier = Modifier
                                    .padding(start = 4.dp)
                                    .clickable {
                                        val next = items.toMutableList()
                                        next.removeAt(index)
                                        commit(next)
                                    },
                            )
                        }
                    }
                    Spacer(Modifier.width(4.dp))
                }
                BasicTextField(
                    value = if (editing == -1) draft else "",
                    onValueChange = { if (editing == -1) setDraft(it) },
                    textStyle = TextStyle(color = palette.text, fontSize = fontSize),
                    cursorBrush = SolidColor(palette.accent),
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = {
                        blurJob?.cancel()
                        commitDraft()
                        addFocus.requestFocus()
                    }),
                    modifier = Modifier
                        .width(110.dp)
                        .focusRequester(addFocus)
                        .onFocusChanged { state ->
                            if (state.isFocused) {
                                addFocused = true
                            } else if (
                                addFocused && editing == -1 && draft.isNotBlank() &&
                                !suggestionDown
                            ) {
                                if (suggestions.isNotEmpty()) {
                                    scheduleBlurCommit()
                                } else {
                                    commitDraft()
                                }
                            }
                        },
                )
            }
        }
        if (suggestions.isNotEmpty()) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(6.dp))
                    .background(card)
                    .border(
                        1.dp,
                        palette.accent.copy(alpha = 0.4f),
                        RoundedCornerShape(6.dp),
                    ),
            ) {
                suggestions.forEach { suggestion ->
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .pointerInput(suggestion) {
                                detectTapGestures(
                                    onPress = {
                                        blurJob?.cancel()
                                        suggestionDown = true
                                        tryAwaitRelease()
                                        suggestionDown = false
                                    },
                                    onTap = {
                                        blurJob?.cancel()
                                        if (editing >= 0) {
                                            val next = items.toMutableList()
                                            next[editing] = suggestion.text
                                            editing = -1
                                            commit(next)
                                        } else {
                                            commit(items + suggestion.text)
                                        }
                                        setDraft("")
                                        addFocus.requestFocus()
                                        keyboard?.show()
                                    },
                                )
                            }
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                    ) {
                        Text(
                            suggestion.label,
                            color = palette.text,
                            fontSize = fontSize,
                            maxLines = 1,
                        )
                        if (suggestion.detail.isNotEmpty()) {
                            Text(
                                suggestion.detail,
                                color = palette.textMuted,
                                fontSize = (fontSize.value * 0.82f).sp,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }
        }
    }
    LaunchedEffect(rowScroll.maxValue) {
        if (rowScroll.maxValue > 0) rowScroll.scrollTo(rowScroll.maxValue)
    }
    LaunchedEffect(addFocus) {
        addFocus.requestFocus()
        keyboard?.show()
    }
    LaunchedEffect(editing) {
        if (editing >= 0) {
            editFocus.requestFocus()
            keyboard?.show()
        }
    }
    DisposableEffect(Unit) {
        onDispose { blurJob?.cancel() }
    }
}

/** Date widget: Obsidian opens the platform date picker for date properties. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PropertyDateDialog(
    edit: PropertyInlineUi,
    onPick: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val initial = runCatching {
        LocalDate.parse(edit.text)
            .atStartOfDay()
            .toInstant(ZoneOffset.UTC)
            .toEpochMilli()
    }.getOrNull()
    val state = rememberDatePickerState(initialSelectedDateMillis = initial)
    DatePickerDialog(
        onDismissRequest = onDismiss,
        confirmButton = {
            TextButton(onClick = {
                val millis = state.selectedDateMillis
                if (millis == null) {
                    onDismiss()
                } else {
                    val date = Instant.ofEpochMilli(millis)
                        .atZone(ZoneOffset.UTC)
                        .toLocalDate()
                        .toString()
                    onPick(date)
                }
            }) { Text(LocalAppStrings.current.ok) }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(LocalAppStrings.current.cancel) }
        },
    ) {
        DatePicker(state = state)
    }
}

/** One menu line with a fixed icon cell so every label starts at the same x. */
@Composable
private fun PropertyMenuRow(
    label: String,
    onClick: () -> Unit,
    selected: Boolean = false,
    enabled: Boolean = true,
    danger: Boolean = false,
    icon: (@Composable () -> Unit)? = null,
) {
    val palette = LocalVibecodiumPalette.current
    val error = MaterialTheme.colorScheme.error
    val textColor = when {
        danger -> error
        enabled -> palette.text
        else -> palette.textMuted.copy(alpha = 0.45f)
    }
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 44.dp)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) {
            icon?.invoke()
        }
        Spacer(Modifier.width(10.dp))
        Text(
            label,
            modifier = Modifier.weight(1f),
            color = textColor,
            fontSize = 14.sp,
            maxLines = 1,
        )
        if (selected) {
            Icon(
                Icons.Filled.Check,
                null,
                Modifier.size(16.dp),
                tint = palette.accent,
            )
        }
    }
}

/**
 * Obsidian's property type menu, anchored at the row's left glyph. Reserved
 * keys (tags/aliases) keep List selected and disable the other types.
 */
@Composable
private fun PropertyTypeMenu(
    menu: PropertyTypeMenuUi,
    onSelect: (String?) -> Unit,
    onEditKey: () -> Unit,
    onEditValue: () -> Unit,
    onCopyKey: () -> Unit,
    onCopyValue: () -> Unit,
    onMoveUp: () -> Unit,
    onMoveDown: () -> Unit,
    onRemove: () -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val error = MaterialTheme.colorScheme.error
    Box(
        Modifier
            .offset { IntOffset(menu.x.roundToInt(), menu.y.roundToInt()) }
            .size(1.dp),
    ) {
        val menuShape = RoundedCornerShape(12.dp)
        DropdownMenu(
            expanded = true,
            onDismissRequest = onDismiss,
            shape = menuShape,
            border = BorderStroke(1.dp, palette.outline.copy(alpha = 0.9f)),
        ) {
            Column(
                Modifier
                    .width(264.dp)
                    .heightIn(max = 440.dp)
                    .verticalScroll(rememberScrollState()),
            ) {
                if (menu.warning) {
                    Text(
                        LocalAppStrings.current.propValueMismatch,
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 4.dp),
                        color = error,
                        fontSize = 11.sp,
                    )
                }
                if (menu.index >= 0) {
                    PropertyMenuRow(
                        label = LocalAppStrings.current.propEditKey,
                        onClick = onEditKey,
                        icon = {
                            LucideStrokeIcon(
                                "M12 20h9 M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4Z",
                                palette.textMuted,
                                Modifier.size(28.dp),
                            )
                        },
                    )
                    PropertyMenuRow(
                        label = if (menu.type == "checkbox") LocalAppStrings.current.propToggleValue else LocalAppStrings.current.propEditValue,
                        onClick = onEditValue,
                        icon = {
                            LucideStrokeIcon(
                                if (menu.type == "checkbox") {
                                    "M20 6 9 17l-5-5"
                                } else {
                                    "M12 20h9 M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4Z"
                                },
                                palette.textMuted,
                                Modifier.size(28.dp),
                            )
                        },
                    )
                    PropertyMenuRow(
                        label = LocalAppStrings.current.propCopyKey,
                        onClick = onCopyKey,
                        icon = {
                            LucideStrokeIcon(
                                "M8 8h12v12H8z M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2",
                                palette.textMuted,
                                Modifier.size(28.dp),
                            )
                        },
                    )
                    PropertyMenuRow(
                        label = LocalAppStrings.current.propCopyValue,
                        onClick = onCopyValue,
                        icon = {
                            LucideStrokeIcon(
                                "M8 8h12v12H8z M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2",
                                palette.textMuted,
                                Modifier.size(28.dp),
                            )
                        },
                    )
                    PropertyMenuRow(
                        label = LocalAppStrings.current.propMoveUp,
                        onClick = onMoveUp,
                        icon = {
                            LucideStrokeIcon(
                                "M12 19V5 M5 12l7-7 7 7",
                                palette.textMuted,
                                Modifier.size(28.dp),
                            )
                        },
                    )
                    PropertyMenuRow(
                        label = LocalAppStrings.current.propMoveDown,
                        onClick = onMoveDown,
                        icon = {
                            LucideStrokeIcon(
                                "M12 5v14 M19 12l-7 7-7-7",
                                palette.textMuted,
                                Modifier.size(28.dp),
                            )
                        },
                    )
                    HorizontalDivider(Modifier.padding(vertical = 4.dp))
                }
                PropertyMenuRow(
                    label = "${LocalAppStrings.current.propAutomatic} (${propertyTypeLabel(menu.inferred, LocalAppStrings.current)})",
                    selected = !menu.reserved && !menu.assigned,
                    enabled = !menu.reserved,
                    onClick = { onSelect(null) },
                    icon = {
                        LucideStrokeIcon(
                            "M12 16v-4 M12 8h.01 M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0",
                            palette.textMuted,
                            Modifier.size(28.dp),
                        )
                    },
                )
                val strings = LocalAppStrings.current
                val types = listOf(
                    "text" to strings.propText,
                    "list" to strings.propList,
                    "number" to strings.propNumber,
                    "checkbox" to strings.propCheckbox,
                    "date" to strings.propDate,
                )
                types.forEach { (id, label) ->
                    val selected = if (menu.reserved) {
                        id == "list"
                    } else {
                        menu.assigned && menu.type == id
                    }
                    PropertyMenuRow(
                        label = label,
                        selected = selected,
                        enabled = !menu.reserved || id == "list",
                        onClick = { onSelect(id) },
                        icon = {
                            LucideStrokeIcon(
                                typeIconPath(id),
                                palette.textMuted,
                                Modifier.size(28.dp),
                            )
                        },
                    )
                }
                HorizontalDivider(Modifier.padding(vertical = 4.dp))
                PropertyMenuRow(
                    label = strings.remove,
                    danger = true,
                    onClick = onRemove,
                    icon = {
                        LucideStrokeIcon(
                            "M3 6h18 M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6 M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2 M10 11v6 M14 11v6",
                            MaterialTheme.colorScheme.error,
                            Modifier.size(28.dp),
                        )
                    },
                )
            }
        }
    }
}

private fun propertyTypeLabel(type: String, strings: AppStrings): String = when (type) {
    "number" -> strings.propNumber
    "checkbox" -> strings.propCheckbox
    "date" -> strings.propDate
    "list" -> strings.propList
    else -> strings.propText
}

/** Long-press menu for a property row: edit, copy, reorder and remove. */
@Composable
private fun PropertyContextMenu(
    menu: PropertyContextUi,
    onEditKey: () -> Unit,
    onEditValue: () -> Unit,
    onType: () -> Unit,
    onCopyKey: () -> Unit,
    onCopyValue: () -> Unit,
    onMoveUp: () -> Unit,
    onMoveDown: () -> Unit,
    onRemove: () -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val error = MaterialTheme.colorScheme.error
    Box(
        Modifier
            .offset { IntOffset(menu.x.roundToInt(), menu.y.roundToInt()) }
            .size(1.dp),
    ) {
        DropdownMenu(expanded = true, onDismissRequest = onDismiss) {
            Text(
                menu.key,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                color = palette.textMuted,
                fontSize = 11.sp,
                maxLines = 1,
            )
            DropdownMenuItem(
                text = { Text(LocalAppStrings.current.propEditKey) },
                onClick = onEditKey,
            )
            DropdownMenuItem(
                text = { Text(if (menu.type == "checkbox") LocalAppStrings.current.propToggleValue else LocalAppStrings.current.propEditValue) },
                onClick = onEditValue,
            )
            DropdownMenuItem(
                text = { Text(LocalAppStrings.current.propType) },
                onClick = onType,
            )
            HorizontalDivider()
            DropdownMenuItem(
                text = { Text(LocalAppStrings.current.propCopyKey) },
                onClick = onCopyKey,
            )
            DropdownMenuItem(
                text = { Text(LocalAppStrings.current.propCopyValue) },
                onClick = onCopyValue,
            )
            DropdownMenuItem(
                text = { Text(LocalAppStrings.current.propMoveUp) },
                onClick = onMoveUp,
            )
            DropdownMenuItem(
                text = { Text(LocalAppStrings.current.propMoveDown) },
                onClick = onMoveDown,
            )
            HorizontalDivider()
            DropdownMenuItem(
                text = { Text(LocalAppStrings.current.remove, color = error) },
                onClick = onRemove,
            )
        }
    }
}

// -------------------------------------------------------------------- preview

private sealed interface PreviewBlock {
    data class Line(val line: MarkdownLine) : PreviewBlock
    data class Code(val code: String, val language: String) : PreviewBlock
    data class Table(val rows: List<List<String>>) : PreviewBlock
}

private val TABLE_KINDS = setOf("table", "table_row", "table_separator")

private fun buildPreviewBlocks(lines: List<MarkdownLine>): List<PreviewBlock> {
    val blocks = mutableListOf<PreviewBlock>()
    var index = 0
    while (index < lines.size) {
        val line = lines[index]
        when (line.kind) {
            "code" -> {
                val language = line.language.orEmpty()
                val code = StringBuilder()
                while (index < lines.size && lines[index].kind == "code") {
                    if (code.isNotEmpty()) code.append('\n')
                    code.append(lines[index].content)
                    index += 1
                }
                blocks.add(PreviewBlock.Code(code.toString(), language))
            }

            "table" -> {
                val rows = mutableListOf<List<String>>()
                while (index < lines.size && lines[index].kind in TABLE_KINDS) {
                    if (lines[index].kind != "table_separator") {
                        rows.add(lines[index].cells)
                    }
                    index += 1
                }
                blocks.add(PreviewBlock.Table(rows))
            }

            "code_fence" -> index += 1

            else -> {
                blocks.add(PreviewBlock.Line(line))
                index += 1
            }
        }
    }
    return blocks
}

@Composable
private fun MarkdownPreview(
    state: EditorSlice,
    controller: VibecodiumController,
    tab: Tab,
    topInset: Dp,
    bottomInset: Dp,
    onScroll: (Float, Float) -> Unit,
) {
    val blocks = remember(state.lines) { buildPreviewBlocks(state.lines) }
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val listState = rememberLazyListState()
    LaunchedEffect(listState) {
        snapshotFlow {
            listState.firstVisibleItemIndex * 100_000L + listState.firstVisibleItemScrollOffset
        }.collect { value -> onScroll(value.toFloat(), 1f) }
    }
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = 16.dp,
            top = 10.dp + topInset,
            end = 16.dp,
            bottom = 10.dp + bottomInset,
        ),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (blocks.isEmpty()) {
            val preparing = state.lines.isEmpty() && tab.text.isNotBlank()
            item {
                Text(
                    if (preparing) "Preparing preview…" else "Nothing to preview yet.",
                    fontSize = 13.sp,
                    color = muted,
                )
            }
        }
        items(blocks) { block ->
            when (block) {
                is PreviewBlock.Code -> CodeBlock(block.code, block.language)
                is PreviewBlock.Table -> MarkdownTable(block.rows)
                is PreviewBlock.Line -> MarkdownLineView(block.line, controller, tab.path)
            }
        }
    }
}

@Composable
private fun MarkdownLineView(
    line: MarkdownLine,
    controller: VibecodiumController,
    notePath: String,
) {
    val accent = MaterialTheme.colorScheme.primary
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val palette = LocalVibecodiumPalette.current
    val annotated = annotatedFromSpans(line.content, line.spans, accent, palette)
    when (line.kind) {
        "heading" -> Text(
            annotated,
            fontSize = when (line.level) {
                1 -> 24.sp
                2 -> 21.sp
                3 -> 19.sp
                4 -> 17.sp
                5 -> 16.sp
                else -> 15.sp
            },
            fontWeight = FontWeight.SemiBold,
        )

        "paragraph" -> Text(annotated, fontSize = 15.sp, lineHeight = 22.sp)

        "quote" -> Row(Modifier.fillMaxWidth()) {
            Box(
                Modifier
                    .width(3.dp)
                    .heightIn(min = 20.dp)
                    .background(accent, RoundedCornerShape(2.dp)),
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                line.callout?.let {
                    Text(it, fontSize = 11.sp, color = accent, fontWeight = FontWeight.SemiBold)
                }
                Text(
                    annotated,
                    fontSize = 14.sp,
                    lineHeight = 21.sp,
                    color = muted,
                )
            }
        }

        "task" -> Row(
            Modifier.fillMaxWidth().padding(start = (line.indent * 8).dp),
            verticalAlignment = Alignment.Top,
        ) {
            Text(if (line.checked == true) "☑" else "☐", color = accent, fontSize = 15.sp)
            Spacer(Modifier.width(6.dp))
            Text(annotated, fontSize = 15.sp, lineHeight = 22.sp)
        }

        "bullet" -> Row(
            Modifier.fillMaxWidth().padding(start = (line.indent * 8).dp),
            verticalAlignment = Alignment.Top,
        ) {
            Text("•", color = accent, fontSize = 15.sp)
            Spacer(Modifier.width(6.dp))
            Text(annotated, fontSize = 15.sp, lineHeight = 22.sp)
        }

        "numbered" -> Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
            Text("${line.num.orEmpty()}. ", color = accent, fontSize = 15.sp)
            Text(annotated, fontSize = 15.sp, lineHeight = 22.sp)
        }

        "image" -> MarkdownImage(
            controller = controller,
            target = line.target.orEmpty(),
            alt = line.alt.orEmpty(),
            notePath = notePath,
        )

        "rule" -> HorizontalDivider(color = MaterialTheme.colorScheme.outline)

        "code_fence", "table", "table_row", "table_separator" -> Unit

        else -> Text(line.content, fontSize = 14.sp)
    }
}

private fun annotatedFromSpans(
    content: String,
    spans: List<MarkdownSpan>,
    accent: Color,
    palette: ThemePalette,
): AnnotatedString {
    if (spans.isEmpty()) return AnnotatedString(content)
    // Rust span offsets count Unicode scalars, Kotlin strings index UTF-16
    // units. `offsetByCodePoints` keeps emoji and other astral chars aligned.
    val codePoints = content.codePointCount(0, content.length)
    fun utf16(offset: Int): Int =
        content.offsetByCodePoints(0, offset.coerceIn(0, codePoints))
    return buildAnnotatedString {
        var offset = 0
        for (span in spans) {
            val start = utf16(span.start)
            val end = utf16(span.end).coerceAtLeast(start)
            val text = content.substring(start, end)
            // The desktop chip keeps the backtick delimiter cells as padding;
            // they paint no ink but carry the chip background. Every other
            // marker collapses.
            val codeDelim = span.kind == "marker" && text.isNotEmpty() && text.all { it == '`' }
            if (span.kind == "marker" && !codeDelim) continue
            val styleStart = offset
            append(text)
            offset += text.length
            val style = when (span.kind) {
                "bold" -> SpanStyle(fontWeight = FontWeight.Bold)
                "italic" -> SpanStyle(fontStyle = FontStyle.Italic)
                "bold_italic" -> SpanStyle(fontWeight = FontWeight.Bold, fontStyle = FontStyle.Italic)
                "inline_code" -> SpanStyle(
                    background = palette.inlineCodeChip,
                    color = palette.text,
                )
                "marker" -> SpanStyle(
                    background = palette.inlineCodeChip,
                    color = Color.Transparent,
                )
                "strikethrough" -> SpanStyle(textDecoration = TextDecoration.LineThrough)
                "link" -> SpanStyle(color = accent, textDecoration = TextDecoration.Underline)
                "underline" -> SpanStyle(textDecoration = TextDecoration.Underline)
                "highlight" -> SpanStyle(background = accent.copy(alpha = 0.20f))
                "tag" -> SpanStyle(color = accent)
                "grammar" -> SpanStyle(fontStyle = FontStyle.Italic)
                else -> null
            }
            if (style != null) addStyle(style, styleStart, offset)
        }
    }
}

@Composable
private fun MarkdownImage(
    controller: VibecodiumController,
    target: String,
    alt: String,
    notePath: String,
) {
    val bytes by produceState<ByteArray?>(initialValue = null, key1 = target, key2 = notePath) {
        value = controller.loadAttachment(target, notePath)
    }
    when {
        target.isBlank() ->
            Text(LocalAppStrings.current.previewEmptyImageTarget, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)

        target.startsWith("http://") || target.startsWith("https://") ->
            Text("${LocalAppStrings.current.previewExternalImagePrefix} $target", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)

        bytes == null ->
            Text("${LocalAppStrings.current.previewImageNotFoundPrefix} $target", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)

        else -> {
            val data = bytes
            val bitmap = remember(data) {
                if (data == null) null else BitmapFactory.decodeByteArray(data, 0, data.size)
            }
            if (bitmap == null) {
                Text("${LocalAppStrings.current.previewUnsupportedImagePrefix} $target", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            } else {
                Image(
                    bitmap = bitmap.asImageBitmap(),
                    contentDescription = alt.ifBlank { target },
                    modifier = Modifier.fillMaxWidth().heightIn(max = 320.dp),
                    contentScale = ContentScale.FillWidth,
                )
            }
        }
    }
}

@Composable
private fun CodeBlock(code: String, language: String) {
    val colors = LocalCodeColors.current
    val clipboard = LocalClipboardManager.current
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(colors.background)
            .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(8.dp)),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(start = 12.dp, end = 4.dp, top = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                language.ifBlank { LocalAppStrings.current.plainText },
                modifier = Modifier.weight(1f),
                fontSize = 10.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            TextButton(onClick = { clipboard.setText(AnnotatedString(code)) }) {
                Text(LocalAppStrings.current.copy, fontSize = 11.sp)
            }
        }
        SelectionContainer {
            Row(
                Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(start = 12.dp, end = 12.dp, bottom = 12.dp),
            ) {
                Text(
                    text = annotateCode(code, language, colors),
                    fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp,
                    lineHeight = 19.sp,
                    softWrap = false,
                )
            }
        }
    }
}

@Composable
private fun MarkdownTable(rows: List<List<String>>) {
    if (rows.isEmpty()) return
    Column(
        Modifier
            .fillMaxWidth()
            .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(6.dp)),
    ) {
        rows.forEachIndexed { rowIndex, row ->
            Row(Modifier.fillMaxWidth()) {
                row.forEach { cell ->
                    Text(
                        cell,
                        modifier = Modifier.weight(1f).padding(6.dp),
                        fontSize = 13.sp,
                        fontWeight = if (rowIndex == 0) FontWeight.SemiBold else FontWeight.Normal,
                    )
                }
            }
            if (rowIndex != rows.lastIndex) {
                HorizontalDivider(color = MaterialTheme.colorScheme.outline, thickness = 0.5.dp)
            }
        }
    }
}

@Composable
private fun CodeViewer(
    tab: Tab,
    modifier: Modifier,
    topInset: Dp,
    bottomInset: Dp,
    onScroll: (Float, Float) -> Unit,
) {
    val language = tab.language ?: return
    val colors = LocalCodeColors.current
    val clipboard = LocalClipboardManager.current
    val vertical = rememberScrollState()
    val horizontal = rememberScrollState()
    val lineCount = tab.text.count { it == '\n' } + 1
    LaunchedEffect(vertical) {
        snapshotFlow { vertical.value to vertical.maxValue }
            .collect { (value, max) -> onScroll(value.toFloat(), max.toFloat()) }
    }
    Column(
        modifier
            .background(colors.background)
            .verticalScroll(vertical),
    ) {
        Spacer(Modifier.height(topInset))
        Row(
            Modifier.fillMaxWidth().padding(start = 12.dp, end = 4.dp, top = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                language,
                modifier = Modifier.weight(1f),
                fontSize = 10.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            TextButton(onClick = { clipboard.setText(AnnotatedString(tab.text)) }) {
                Text(LocalAppStrings.current.copy, fontSize = 11.sp)
            }
        }
        Row(Modifier.fillMaxWidth()) {
            Column(
                Modifier.padding(start = 8.dp, end = 10.dp, bottom = 12.dp + bottomInset),
                horizontalAlignment = Alignment.End,
            ) {
                for (line in 1..lineCount) {
                    Text(
                        line.toString(),
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        lineHeight = 22.sp,
                        color = colors.comment,
                        textAlign = TextAlign.End,
                    )
                }
            }
            Box(
                Modifier
                    .weight(1f)
                    .horizontalScroll(horizontal)
                    .padding(end = 12.dp, bottom = 12.dp + bottomInset),
            ) {
                SelectionContainer {
                    Text(
                        annotateCode(tab.text, language, colors),
                        fontFamily = FontFamily.Monospace,
                        fontSize = 14.sp,
                        lineHeight = 22.sp,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

// --------------------------------------------------------------------- navbar

@Composable
private fun MobileNavbar(
    state: UiState,
    controller: VibecodiumController,
    modifier: Modifier = Modifier,
) {
    var menuOpen by remember { mutableStateOf(false) }
    val tab = state.tabs.getOrNull(state.activeTab) ?: Tab(path = "", title = "", text = "")
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(percent = 50),
        color = MaterialTheme.colorScheme.surface,
        tonalElevation = 6.dp,
        shadowElevation = 10.dp,
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(NavbarHeight)
                .padding(horizontal = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            NavButton(
                icon = UndoIcon,
                label = LocalAppStrings.current.noteUndo,
                enabled = state.editorCanUndo,
            ) { controller.undoEditor() }
            NavButton(
                icon = RedoIcon,
                label = LocalAppStrings.current.noteRedo,
                enabled = state.editorCanRedo,
            ) { controller.redoEditor() }
            NavButton(
                icon = Icons.Default.Search,
                label = LocalAppStrings.current.noteFindInNote,
            ) { controller.openFindBar() }
            NavButton(
                icon = Icons.Default.Add,
                label = LocalAppStrings.current.noteNew,
            ) { controller.newNote() }

            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clickable { menuOpen = true },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.Default.Menu,
                    contentDescription = LocalAppStrings.current.noteMenu,
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onBackground,
                )
                NoteActionsMenu(
                    expanded = menuOpen,
                    onDismiss = { menuOpen = false },
                    tab = tab,
                    editorMode = state.editorMode,
                    bookmarked = tab.path.isNotEmpty() && state.bookmarks.contains(tab.path),
                    activeTab = state.activeTab,
                    controller = controller,
                    anchorBottomPx = 0,
                )
            }
        }
    }
}

@Composable
private fun RowScope.NavButton(
    icon: ImageVector,
    label: String,
    enabled: Boolean = true,
    active: Boolean = false,
    badge: Int? = null,
    onClick: () -> Unit,
) {
    val tint = when {
        !enabled -> MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.35f)
        active -> MaterialTheme.colorScheme.primary
        else -> MaterialTheme.colorScheme.onBackground
    }
    Box(
        Modifier
            .weight(1f)
            .fillMaxHeight()
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, contentDescription = label, tint = tint, modifier = Modifier.size(22.dp))
            if (badge != null && badge > 0) {
                Spacer(Modifier.width(2.dp))
                Text(
                    badge.toString(),
                    fontSize = 10.sp,
                    color = tint,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }
    }
}

@Composable
private fun RowScope.ModeTab(
    label: String,
    icon: ImageVector,
    active: Boolean,
    onClick: () -> Unit,
) {
    val color = if (active) {
        MaterialTheme.colorScheme.primary
    } else {
        MaterialTheme.colorScheme.onSurfaceVariant
    }
    Column(
        Modifier.weight(1f).fillMaxHeight().clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(icon, contentDescription = label, tint = color, modifier = Modifier.size(18.dp))
        Text(label, fontSize = 10.sp, color = color)
    }
}

@Composable
private fun BoxScope.DrawerBackdrop(alpha: Float = 0.5f, onDismiss: () -> Unit) {
    val palette = LocalVibecodiumPalette.current
    // Keep the theme's cover colour but flatten its own alpha over the theme
    // background. The left drawer then paints an opaque, theme-tinted sheet
    // that hides text/buttons behind it instead of becoming pure black.
    val cover = palette.overlay.compositeOver(palette.background)
    Box(
        Modifier
            .fillMaxSize()
            .background(cover.copy(alpha = alpha.coerceIn(0f, 1f)))
            .clickable(onClick = onDismiss),
    )
}

private fun Color.compositeOver(background: Color): Color {
    val a = alpha
    if (a >= 0.999f) return this
    return Color(
        red = red * a + background.red * (1f - a),
        green = green * a + background.green * (1f - a),
        blue = blue * a + background.blue * (1f - a),
        alpha = 1f,
    )
}

@Composable
private fun VaultChooserDialog(state: UiState, controller: VibecodiumController) {
    val picker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree(),
    ) { uri ->
        if (uri != null) {
            controller.openSafVault(uri)
            controller.closeVaultChooser()
        }
    }
    Dialog(
        onDismissRequest = { controller.closeVaultChooser() },
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = { controller.closeVaultChooser() },
                ),
            contentAlignment = Alignment.Center,
        ) {
            Surface(
                modifier = Modifier
                    .padding(24.dp)
                    .widthIn(max = 440.dp)
                    .fillMaxWidth()
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = {},
                    ),
                shape = RoundedCornerShape(20.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                tonalElevation = 6.dp,
                shadowElevation = 8.dp,
            ) {
            Column(Modifier.padding(16.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        LocalAppStrings.current.vaultsTitle,
                        modifier = Modifier.weight(1f),
                        fontSize = 16.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    IconButton(onClick = { controller.closeVaultChooser() }) {
                        Icon(
                            Icons.Default.Close,
                            contentDescription = LocalAppStrings.current.close,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }
                if (state.knownVaults.isEmpty()) {
                    Text(
                        LocalAppStrings.current.vaultsEmpty,
                        modifier = Modifier.padding(vertical = 16.dp),
                        fontSize = 13.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    LazyColumn(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 320.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        items(state.knownVaults, key = { it.locator.value }) { vault ->
                            VaultChooserRow(
                                vault = vault,
                                current = vault.locator.value == state.vaultRoot,
                                onOpen = { controller.openKnownVault(vault) },
                                onForget = { controller.forgetKnownVault(vault) },
                            )
                        }
                    }
                }
                Spacer(Modifier.height(16.dp))
                Button(
                    onClick = { picker.launch(null) },
                    enabled = !state.loading,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Default.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(LocalAppStrings.current.startOpenFolder)
                }
                Spacer(Modifier.height(8.dp))
                OutlinedButton(
                    onClick = {
                        controller.createDemoVault()
                        controller.closeVaultChooser()
                    },
                    enabled = !state.loading,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(LocalAppStrings.current.startCreateDemo)
                }
            }
        }
        }
    }
}

@Composable
private fun VaultChooserRow(
    vault: KnownVault,
    current: Boolean,
    onOpen: () -> Unit,
    onForget: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(
                if (current) {
                    MaterialTheme.colorScheme.primary.copy(alpha = 0.14f)
                } else {
                    MaterialTheme.colorScheme.surfaceContainerLowest
                },
            )
            .clickable(onClick = onOpen)
            .padding(start = 12.dp, end = 4.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            if (vault.locator is VaultLocator.Scoped) Icons.Default.List else Icons.Default.Home,
            contentDescription = null,
            modifier = Modifier.size(20.dp),
            tint = if (current) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.onSurfaceVariant
            },
        )
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(
                vault.name,
                fontSize = 14.sp,
                fontWeight = if (current) FontWeight.SemiBold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                if (vault.locator is VaultLocator.Scoped) LocalAppStrings.current.filesSafFolder else vault.locator.value,
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (current) {
            Icon(
                Icons.Default.Check,
                contentDescription = LocalAppStrings.current.vaultCurrent,
                modifier = Modifier.size(18.dp),
                tint = MaterialTheme.colorScheme.primary,
            )
        } else {
            IconButton(
                onClick = onForget,
                modifier = Modifier.size(36.dp),
            ) {
                Icon(
                    Icons.Default.Close,
                    contentDescription = LocalAppStrings.current.vaultRemoveFromList,
                    modifier = Modifier.size(16.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/**
 * Keyboard height the drawer reserves while the inline rename field is open,
 * measured above the navigation bar the shell already keeps clear.
 *
 * The IME inset is animated over many frames. Padding the drawer with the
 * animated value resized (and re-rendered) the native tree surface on every
 * one of them, which read as the list squeezing and stretching while the
 * keyboard slid in or out. Only the settled height is published, once the
 * show animation stops moving; it is dropped as soon as the keyboard starts
 * to hide. Both changes then land underneath the keyboard, where they cannot
 * be seen, and the tree resizes once instead of once per animation frame.
 */
@Composable
private fun renameImeBottomPx(active: Boolean): Int {
    val density = LocalDensity.current
    val navigationBottomPx = WindowInsets.navigationBars.getBottom(density)
    // The IME insets object lives in the composition; sampling its animated
    // value from the loop below keeps the drawer from recomposing per frame.
    val ime = WindowInsets.ime
    var settled by remember { mutableStateOf(0) }
    LaunchedEffect(active, navigationBottomPx) {
        if (!active) {
            settled = 0
            return@LaunchedEffect
        }
        var previous = 0
        var stableFrames = 0
        while (true) {
            val bottom = ime.getBottom(density)
            stableFrames = if (bottom == previous) stableFrames + 1 else 0
            when {
                // Gone or already sliding away: release the space now, while
                // the keyboard still covers the bottom of the tree.
                bottom == 0 || bottom < previous -> if (settled != 0) settled = 0
                // Shrink only after the show animation settles.
                stableFrames >= 2 -> if (settled != bottom) settled = bottom
            }
            previous = bottom
            withFrameNanos { }
        }
    }
    return (settled - navigationBottomPx).coerceAtLeast(0)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LeftDrawer(
    state: UiState,
    controller: VibecodiumController,
    renameActive: Boolean,
    pinned: Boolean,
    treeVisible: Boolean,
    onClose: () -> Unit,
    onPin: (() -> Unit)? = null,
    onUnpin: (() -> Unit)? = null,
    resizeFrozen: Boolean = false,
    modifier: Modifier,
) {
    val focusManager = LocalFocusManager.current
    val density = LocalDensity.current
    val palette = LocalVibecodiumPalette.current
    // While the inline rename field is open its row is lifted above the
    // keyboard by shrinking the tree area. The shell already keeps the drawer
    // above the navigation bar, so only the space above it is reserved.
    val imeBottomPx = renameImeBottomPx(renameActive)
    val contentBottom = with(density) { imeBottomPx.toDp() }
    Surface(
        modifier = modifier,
        shape = if (pinned) {
            RoundedCornerShape(PanelCornerRadius)
        } else {
            RoundedCornerShape(topEnd = PanelCornerRadius, bottomEnd = PanelCornerRadius)
        },
        color = palette.surfaceAlt,
        tonalElevation = 0.dp,
    ) {
        Box(Modifier.fillMaxSize().padding(bottom = contentBottom)) {
            Row(Modifier.fillMaxSize()) {
                // Vertical action rail: note creation stays in reach in every
                // section and is independent of the selected panel.
                Column(
                    Modifier
                        .fillMaxHeight()
                        .width(DrawerRailWidth)
                        .padding(bottom = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    // Same spot as the editor's explorer toggle: opening the
                    // drawer swaps that button for this one.
                    CompactToolbarButton(
                        if (pinned) SidebarPinnedIcon else SidebarCloseIcon,
                        LocalAppStrings.current.drawerCloseExplorer,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(DrawerRailTile),
                        onLongClick = if (pinned) onUnpin else onPin,
                    ) {
                        onClose()
                    }
                    CompactToolbarButton(
                        NewNoteIcon,
                        LocalAppStrings.current.noteNew,
                        modifier = Modifier.size(DrawerRailTile),
                    ) { controller.newNote() }
                    if (state.settings.dailyNotes.enabled) {
                        CompactToolbarButton(
                            CalendarPlusIcon,
                            LocalAppStrings.current.noteDaily,
                            modifier = Modifier.size(DrawerRailTile),
                        ) { controller.openDailyNote() }
                    }
                    CompactToolbarButton(
                        CopyIcon,
                        LocalAppStrings.current.templatesInsertTitle,
                        modifier = Modifier.size(DrawerRailTile),
                    ) {
                        focusManager.clearFocus()
                        controller.openTemplatePicker()
                    }
                    Spacer(Modifier.weight(1f))
                    CompactToolbarButton(
                        if (palette.dark) SunIcon else MoonIcon,
                        if (palette.dark) {
                            LocalAppStrings.current.drawerSwitchToLight
                        } else {
                            LocalAppStrings.current.drawerSwitchToDark
                        },
                        modifier = Modifier.size(DrawerRailTile),
                    ) { controller.toggleThemeMode() }
                    CompactToolbarButton(
                        Icons.Default.Settings,
                        LocalAppStrings.current.settingsTitle,
                        modifier = Modifier.size(DrawerRailTile),
                    ) {
                        focusManager.clearFocus()
                        controller.openSettings()
                    }
                }
                VerticalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
                Column(Modifier.weight(1f).fillMaxHeight()) {
                    // Sections: the drawer's browsing surfaces across the top.
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .height(DrawerTopBarHeight)
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                    val modes = remember(state.settings.calendar.enabled) {
                        DrawerMode.entries.filter {
                            it != DrawerMode.Calendar || state.settings.calendar.enabled
                        }
                    }
                    for (mode in modes) {
                        val active = state.drawerMode == mode
                        Box(
                            Modifier
                                .weight(1f)
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(10.dp))
                                .background(
                                    if (active) {
                                        MaterialTheme.colorScheme.primary.copy(alpha = 0.14f)
                                    } else {
                                        Color.Transparent
                                    },
                                )
                                .clickable {
                                    focusManager.clearFocus()
                                    controller.setDrawerMode(mode)
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                drawerModeIcon(mode),
                                contentDescription = drawerModeLabel(mode, LocalAppStrings.current),
                                modifier = Modifier.size(26.dp),
                                tint = if (active) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                            )
                        }
                    }
                }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                // Keep the native tree composed while another section is open.
                // Recreating its SurfaceView on every tab switch tore the
                // surface down and flashed the editor through the drawer.
                val overlayMode = state.drawerMode != DrawerMode.Files
                Box(
                    Modifier
                        .fillMaxSize()
                        .then(
                            if (overlayMode) {
                                Modifier.semantics { invisibleToUser() }
                            } else {
                                Modifier
                            },
                        ),
                ) {
                    TreeList(state, controller, treeVisible, resizeFrozen)
                }
                if (overlayMode) {
                    Surface(
                        modifier = Modifier.fillMaxSize(),
                        color = palette.surfaceAlt,
                        tonalElevation = 0.dp,
                    ) {
                        when (state.drawerMode) {
                            DrawerMode.Search -> SearchPanel(state, controller)
                            DrawerMode.Bookmarks -> BookmarkedList(state, controller)
                            DrawerMode.Recent -> key(state.recentFiles, state.notes) {
                                RecentList(state, controller)
                            }
                            DrawerMode.Calendar -> CalendarPanel(state, controller)
                            DrawerMode.Files -> Unit
                        }
                    }
                }
            }
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 58.dp)
                        .padding(start = 16.dp, end = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.weight(1f)) {
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .clickable { controller.openVaultChooser(keepDrawer = true) }
                                .padding(vertical = 6.dp),
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    state.vaultName ?: LocalAppStrings.current.drawerVaultFallback,
                                    fontSize = 15.sp,
                                    lineHeight = 20.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Icon(
                                    Icons.Default.KeyboardArrowDown,
                                    contentDescription = LocalAppStrings.current.drawerChooseVault,
                                    modifier = Modifier.size(20.dp),
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            Text(
                                syncSubtitle(
                                    state = state,
                                    strings = LocalAppStrings.current,
                                    timePattern = LocalAppTimePattern.current,
                                    locale = LocalAppLocale.current,
                                    zoneId = LocalAppZoneId.current,
                                ),
                                fontSize = 11.sp,
                                lineHeight = 14.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    DrawerSyncButton(state, controller)
                }
            }
            }
            // The divider under the top bar spans the whole sidebar, rail
            // included.
            HorizontalDivider(
                Modifier
                    .fillMaxWidth()
                    .align(Alignment.TopStart)
                    .offset(y = DrawerTopBarHeight),
                color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
            )
        }
    }
}

private fun drawerModeLabel(mode: DrawerMode, strings: AppStrings): String = when (mode) {
    DrawerMode.Files -> strings.drawerFiles
    DrawerMode.Search -> strings.drawerSearch
    DrawerMode.Bookmarks -> strings.drawerBookmarks
    DrawerMode.Recent -> strings.drawerRecent
    DrawerMode.Calendar -> strings.drawerCalendar
}

private fun drawerModeIcon(mode: DrawerMode): ImageVector = when (mode) {
    DrawerMode.Files -> Icons.Default.Home
    DrawerMode.Search -> Icons.Default.Search
    DrawerMode.Bookmarks -> Icons.Default.Star
    DrawerMode.Recent -> HistoryIcon
    DrawerMode.Calendar -> CalendarIcon
}

@Composable
private fun RightDrawer(state: UiState, controller: VibecodiumController, modifier: Modifier) {
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(topStart = PanelCornerRadius, bottomStart = PanelCornerRadius),
        color = MaterialTheme.colorScheme.surface,
        tonalElevation = 8.dp,
    ) {
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .height(52.dp)
                    .padding(start = 14.dp, end = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    LocalAppStrings.current.noteOutline,
                    modifier = Modifier.weight(1f),
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                IconButton(onClick = { controller.closeOverlays() }) {
                    Icon(Icons.Default.Close, contentDescription = LocalAppStrings.current.close, modifier = Modifier.size(20.dp))
                }
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
            if (state.headings.isEmpty()) {
                Placeholder(LocalAppStrings.current.drawerNoHeadings)
            } else {
                LazyColumn(
                    Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .padding(vertical = 6.dp),
                ) {
                    items(state.headings) { heading ->
                        Text(
                            heading.text,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(6.dp))
                                .clickable { controller.revealHeading(heading) }
                                .padding(
                                    start = ((heading.level - 1) * 12).dp + 12.dp,
                                    end = 12.dp,
                                    top = 4.dp,
                                    bottom = 4.dp,
                                ),
                            fontSize = if (heading.level <= 2) 14.sp else 13.sp,
                            fontWeight = if (heading.level == 1) FontWeight.SemiBold else FontWeight.Normal,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
            Text(
                "${state.stats.words} words · ${state.stats.chars} chars · ${state.stats.lines} lines",
                modifier = Modifier.fillMaxWidth().padding(12.dp),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun TreeList(
    state: UiState,
    controller: VibecodiumController,
    drawerVisible: Boolean,
    sidebarResizing: Boolean = false,
) {
    var filterFocused by remember { mutableStateOf(false) }
    val focusRequester = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    val palette = LocalVibecodiumPalette.current
    // Explorer preview card: shown below the tree when the feature is on and
    // the eye is active; its top edge is draggable.
    val showFilePreview = state.settings.filePreview && state.filePreview.enabled
    var previewFraction by remember { mutableStateOf(0.45f) }
    var splitHeight by remember { mutableStateOf(0) }
    // The card's top edge grows into an accent bar while it is held, so the
    // drag affordance is visible before the finger moves.
    var previewResizing by remember { mutableStateOf(false) }
    val contentResizeFrozen = previewResizing || sidebarResizing
    LaunchedEffect(state.filePreview.path, state.tabs) {
        controller.syncFilePreviewText()
    }
    Column(Modifier.fillMaxSize()) {
        Box(
            Modifier.pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        if (event.changes.any { it.changedToDown() }) {
                            focusManager.clearFocus()
                        }
                    }
                }
            },
        ) {
            ExplorerToolbar(state, controller)
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
        Box(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 5.dp),
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .height(36.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(
                        if (filterFocused) palette.backgroundAlt else palette.surface,
                    )
                    .border(
                        width = if (filterFocused) 1.5.dp else 1.dp,
                        color = if (filterFocused) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            palette.outline
                        },
                        shape = RoundedCornerShape(8.dp),
                    )
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) {
                        focusRequester.requestFocus()
                    }
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    Icons.Default.Search,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                    tint = if (filterFocused) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
                BasicTextField(
                    value = state.fileQuery,
                    onValueChange = controller::setFileQuery,
                    modifier = Modifier
                        .weight(1f)
                        .padding(horizontal = 8.dp)
                        .focusRequester(focusRequester)
                        .onFocusChanged { filterFocused = it.isFocused },
                    singleLine = true,
                    textStyle = androidx.compose.ui.text.TextStyle(
                        fontSize = 14.sp,
                        color = MaterialTheme.colorScheme.onSurface,
                    ),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    decorationBox = { innerTextField ->
                        Box(Modifier.fillMaxWidth()) {
                            if (!filterFocused && state.fileQuery.isEmpty()) {
                                Text(
                                    LocalAppStrings.current.drawerQuickFilter,
                                    fontSize = 14.sp,
                                    color = palette.textFaint,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            innerTextField()
                        }
                    },
                )
                if (state.fileQuery.isNotEmpty()) {
                    IconButton(
                        onClick = { controller.setFileQuery("") },
                        modifier = Modifier.size(28.dp),
                    ) {
                        Icon(
                            Icons.Default.Close,
                            contentDescription = LocalAppStrings.current.drawerClearFilter,
                            modifier = Modifier.size(16.dp),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
        if (state.entries.isEmpty() && state.folders.isEmpty()) {
            Placeholder(LocalAppStrings.current.drawerVaultEmpty)
            return@Column
        }
        val filtered = remember(state.explorerTree, state.fileQuery) {
            filterExplorerTree(state.explorerTree, state.fileQuery)
        }
        val filterActive = state.fileQuery.isNotBlank()
        // Folders on the way to a matching file open automatically; the user
        // can still collapse them for this filter pass.
        val matchAncestors = remember(state.explorerTree, state.fileQuery) {
            filteredAncestorsForQuery(state.explorerTree, state.fileQuery)
        }
        var filterOverrides by remember(state.fileQuery) {
            mutableStateOf<Map<String, Boolean>>(emptyMap())
        }
        val collapsed = remember(state.collapsedFolders, matchAncestors, filterOverrides, filterActive) {
            if (!filterActive) {
                state.collapsedFolders
            } else {
                val result = (state.collapsedFolders - matchAncestors).toMutableSet()
                for ((path, expanded) in filterOverrides) {
                    if (expanded) result.remove(path) else result.add(path)
                }
                result
            }
        }
        val rows = remember(filtered, collapsed) {
            flattenExplorerTree(filtered, collapsed)
        }
        val toggle: (String) -> Unit = { path ->
            if (!filterActive) {
                controller.toggleFolder(path)
            } else {
                // false = collapsed, true = expanded for this filter pass.
                val currentlyCollapsed = path in collapsed
                filterOverrides = filterOverrides + (path to currentlyCollapsed)
            }
        }
        val toggleState = rememberUpdatedState(toggle)
        val noMatches = rows.isEmpty()
        val editorPath = state.tabs.getOrNull(state.activeTab)?.path
        // With the preview card open the card's note or image is the row the
        // user picked, so it owns the tree highlight; without a pick the
        // editor's note stays highlighted.
        val activePath = if (showFilePreview) {
            state.filePreview.path ?: editorPath
        } else {
            editorPath
        }
        val treeJson = remember(rows, activePath, collapsed, state.fileQuery) {
            val query = state.fileQuery.trim()
            val array = JSONArray()
            for (row in rows) {
                val displayName = explorerDisplayName(row.node)
                val matchIndex = if (query.isEmpty()) {
                    -1
                } else {
                    displayName.indexOf(query, ignoreCase = true)
                }
                array.put(
                    JSONObject()
                        .put("name", displayName)
                        .put("path", row.node.path)
                        .put("folder", row.node.isFolder)
                        .put("depth", row.depth)
                        .put("expanded", row.node.path !in collapsed)
                        .put("has_children", row.node.children.isNotEmpty())
                        .put("note", row.node.entry?.isNote == true)
                        .put("extension", row.node.entry?.extension.orEmpty())
                        .put("match_start", if (matchIndex >= 0) displayName.codePointCount(0, matchIndex) else 0)
                        .put("match_len", if (matchIndex >= 0) query.codePointCount(0, query.length) else 0),
                )
            }
            JSONObject()
                .put("rows", array)
                .put("active", activePath ?: JSONObject.NULL)
                .toString()
        }
        var treeView by remember { mutableStateOf<NativeTreeView?>(null) }
        var treeHeight by remember { mutableStateOf(0) }
        // Long-press highlights the row immediately; the menu opens on release.
        val pressedPath = remember { mutableStateOf<String?>(null) }
        val renamePath = state.explorerRenamePath
        // A path can disappear while its editor is open (external delete,
        // refresh). Never freeze the tree for an editor that cannot render.
        val renameRow = renamePath?.takeIf { path -> rows.any { it.node.path == path } }
        // Touching the tree while renaming scrolls it; clearing focus here
        // would dismiss the keyboard and break that flow.
        val renamingNow by rememberUpdatedState(renameRow != null)
        LaunchedEffect(renamePath, rows) {
            if (renamePath != null && renameRow == null) controller.dismissExplorerRename()
        }
        Column(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .onSizeChanged { splitHeight = it.height },
        ) {
        Box(
            Modifier
                .weight(
                    if (showFilePreview) {
                        (1f - previewFraction).coerceAtLeast(0.15f)
                    } else {
                        1f
                    },
                )
                .fillMaxWidth()
                .clipToBounds()
                .onSizeChanged { treeHeight = it.height },
        ) {
            AndroidView(
                factory = { context ->
                    NativeTreeView(
                        context,
                        onAction = { action ->
                            handleTreeAction(action, controller) { path -> toggleState.value(path) }
                        },
                        onTouchStart = { if (!renamingNow) focusManager.clearFocus() },
                        onPress = { path -> pressedPath.value = path },
                    ).also {
                        it.setScrollbarColors(palette.textFaint.toArgb(), palette.surfaceAlt.toArgb())
                        treeView = it
                    }
                },
                modifier = Modifier.fillMaxSize(),
                update = {
                    it.setScrollbarColors(palette.textFaint.toArgb(), palette.surfaceAlt.toArgb())
                    it.setRows(treeJson)
                    it.setDrawerVisible(drawerVisible)
                    it.setInteractive(state.drawerMode == DrawerMode.Files)
                    it.setRenaming(renameRow != null)
                    it.setPreviewMode(showFilePreview)
                    it.setResizeFrozen(contentResizeFrozen)
                },
            )
            if (noMatches) {
                Placeholder(LocalAppStrings.current.drawerNoMatchingFiles)
            }
            // Rows dissolve into the drawer surface at the bottom edge, where
            // the tree meets the vault footer without a divider.
            Box(
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .height(TreeEdgeFade)
                    .background(
                        Brush.verticalGradient(
                            0f to palette.surfaceAlt.copy(alpha = 0f),
                            1f to palette.surfaceAlt,
                        ),
                    ),
            )
            val pressed = pressedPath.value
            val pressedIndex = pressed?.let { path -> rows.indexOfFirst { it.node.path == path } } ?: -1
            if (pressedIndex >= 0) {
                val density = LocalDensity.current
                val rowHeightPx = with(density) { 36.dp.roundToPx() }.toFloat()
                val scroll = treeView?.let { CoreBridge.nativeTreeScroll(it.surfaceId) } ?: 0f
                Box(
                    Modifier
                        .offset(y = with(density) { (pressedIndex * rowHeightPx - scroll).toDp() })
                        .fillMaxWidth()
                        .height(36.dp)
                        .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.24f)),
                )
            }
            if (renameRow != null) {
                TreeInlineRename(
                    rows = rows,
                    path = renameRow,
                    initialValue = state.explorerRenameValue,
                    isFolder = state.explorerRenameFolder,
                    view = treeView,
                    viewportHeight = treeHeight,
                    onValueChange = controller::updateExplorerRenameValue,
                    onCommit = { controller.confirmExplorerRename(it) },
                )
            }
        }
        if (showFilePreview) {
            // Grabbing the card's top edge rebalances the tree and the card.
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(12.dp)
                    .pointerInput(Unit) {
                        // Observe only: mark the edge held on touch-down and
                        // release it on up, without stealing the drag gesture.
                        awaitPointerEventScope {
                            while (true) {
                                val event = awaitPointerEvent(PointerEventPass.Initial)
                                val pressed = event.changes.any { it.pressed }
                                if (previewResizing != pressed) previewResizing = pressed
                            }
                        }
                    }
                    .pointerInput(splitHeight) {
                        detectVerticalDragGestures(
                            onDragStart = { previewResizing = true },
                            onDragEnd = { previewResizing = false },
                            onDragCancel = { previewResizing = false },
                        ) { _, dragAmount ->
                            if (splitHeight > 0) {
                                previewFraction = (previewFraction - dragAmount / splitHeight)
                                    .coerceIn(0.2f, 0.8f)
                            }
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 10.dp)
                        .height(if (previewResizing) 3.dp else 1.dp)
                        .background(
                            if (previewResizing) {
                                palette.accent
                            } else {
                                palette.outline.copy(alpha = 0.6f)
                            },
                        ),
                )
            }
            FilePreviewCard(
                preview = state.filePreview,
                settings = state.settings,
                controller = controller,
                empty = noMatches,
                resizeFrozen = contentResizeFrozen,
                modifier = Modifier
                    .weight(previewFraction)
                    .fillMaxWidth()
                    .padding(start = 10.dp, end = 10.dp, bottom = 6.dp),
            )
        }
        }
    }
}

/**
 * Inline name editor for one explorer row. Kotlin knows the row order, the
 * native tree owns the scroll, so the field is positioned from both. The tree
 * keeps scrolling while the keyboard is open; a short tap commits the name.
 */
@Composable
private fun BoxScope.TreeInlineRename(
    rows: List<ExplorerRow>,
    path: String,
    initialValue: String,
    isFolder: Boolean,
    view: NativeTreeView?,
    viewportHeight: Int,
    onValueChange: (String) -> Unit,
    onCommit: (String) -> Unit,
) {
    val rowIndex = rows.indexOfFirst { it.node.path == path }
    if (rowIndex < 0) return
    val depth = rows[rowIndex].depth
    val density = LocalDensity.current
    val palette = LocalVibecodiumPalette.current
    val keyboard = LocalSoftwareKeyboardController.current
    val focusRequester = remember { FocusRequester() }
    val initialSelection = remember(path) {
        val end = if (isFolder) {
            initialValue.length
        } else {
            initialValue.lastIndexOf('.').takeIf { it > 0 } ?: initialValue.length
        }
        TextRange(0, end)
    }
    var scroll by remember(path) { mutableStateOf(0f) }
    var value by remember(path) {
        mutableStateOf(TextFieldValue(initialValue, initialSelection))
    }
    LaunchedEffect(path, view, viewportHeight) {
        val target = view ?: return@LaunchedEffect
        // Runs again when the keyboard resizes the tree, so the row never
        // ends up hidden behind the IME.
        target.revealRow(rowIndex)
        scroll = CoreBridge.nativeTreeScroll(target.surfaceId)
    }
    // The tree scrolls natively, so follow its scroll while the editor sits
    // on a row: finger drags with the keyboard open keep the field aligned.
    LaunchedEffect(path, view) {
        val target = view ?: return@LaunchedEffect
        var last = Float.NaN
        while (true) {
            val current = CoreBridge.nativeTreeScroll(target.surfaceId)
            if (current != last) {
                last = current
                scroll = current
            }
            withFrameNanos { }
        }
    }
    LaunchedEffect(path) {
        focusRequester.requestFocus()
        // Some IMEs collapse the preselection when the input connection is
        // created, so apply it again once focus has settled.
        withFrameNanos { }
        value = value.copy(selection = initialSelection)
        keyboard?.show()
    }
    DisposableEffect(Unit) {
        onDispose { keyboard?.hide() }
    }
    fun commit() {
        keyboard?.hide()
        onCommit(value.text)
    }
    val shape = RoundedCornerShape(4.dp)
    val rowHeight = 36.dp
    // Match the native row height exactly: Rust rounds 36dp to whole pixels.
    val rowHeightPx = with(density) { rowHeight.roundToPx() }.toFloat()
    val top = with(density) { (rowIndex * rowHeightPx - scroll).toDp() }
    Row(
        Modifier
            .offset(y = top)
            .padding(start = 10.dp + 16.dp * depth + 35.dp, end = 8.dp)
            .fillMaxWidth()
            .height(rowHeight)
            .clip(shape)
            .background(palette.backgroundAlt)
            .border(1.5.dp, MaterialTheme.colorScheme.primary, shape)
            .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BasicTextField(
            value = value,
            onValueChange = {
                value = it
                onValueChange(it.text)
            },
            modifier = Modifier
                .weight(1f)
                .focusRequester(focusRequester),
            singleLine = true,
            textStyle = TextStyle(
                fontSize = with(density) { 17.dp.toSp() },
                color = palette.text,
            ),
            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { commit() }),
        )
    }
}

private fun handleTreeAction(
    action: String,
    controller: VibecodiumController,
    onToggle: (String) -> Unit = { controller.toggleFolder(it) },
) {
    val value = runCatching { JSONObject(action) }.getOrNull() ?: return
    val kind = value.optString("kind")
    if (kind == "commit_rename") {
        controller.confirmExplorerRename()
        return
    }
    val path = value.optString("path")
    if (path.isEmpty()) return
    when (kind) {
        "toggle" -> onToggle(path)
        // Preview mode: a tap shows the note in the card; opening it in the
        // editor is the card header's button.
        "preview_note" -> controller.previewFile(path)
        // Preview mode shows image files in the card as well.
        "preview_file" -> controller.previewFile(path)
        "open_note" -> {
            // The drawer closes from openNote() once the note is loaded.
            controller.openNote(path)
        }
        "open_file" -> controller.openAttachment(path)
        "rename" -> controller.beginExplorerRename(path, controller.state.folders.contains(path))
        "menu" -> controller.openExplorerMenu(path)
    }
}

/** Explorer nav header, ordered like Obsidian's `nav-buttons-container`. */
@Composable
private fun ExplorerToolbar(state: UiState, controller: VibecodiumController) {
    val allCollapsed = state.folders.isNotEmpty() &&
        state.folders.all { it in state.collapsedFolders }
    Row(
        Modifier
            .fillMaxWidth()
            .height(48.dp)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CompactToolbarButton(
            NewFolderIcon,
            LocalAppStrings.current.drawerNewFolder,
            modifier = Modifier.width(44.dp).fillMaxHeight(),
        ) { controller.beginNewFolder() }
        CompactToolbarButton(
            CollapseAllIcon,
            if (allCollapsed) LocalAppStrings.current.drawerExpandAllFolders else LocalAppStrings.current.drawerCollapseAllFolders,
            enabled = state.folders.isNotEmpty(),
            modifier = Modifier.width(44.dp).fillMaxHeight(),
        ) { controller.toggleAllFolders() }
        if (state.settings.filePreview) {
            val previewOn = state.filePreview.enabled
            CompactToolbarButton(
                EyeIcon,
                if (previewOn) LocalAppStrings.current.drawerHidePreview else LocalAppStrings.current.drawerShowPreview,
                tint = if (previewOn) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
                modifier = Modifier.width(44.dp).fillMaxHeight(),
            ) { controller.toggleFilePreview() }
        }
    }
}

/**
 * Drawer footer sync action: syncs while connected, spins while running and
 * falls back to a plain refresh. Sized like the settings button beside it.
 */
@Composable
private fun DrawerSyncButton(state: UiState, controller: VibecodiumController) {
    val label = when {
        state.sync.busy -> LocalAppStrings.current.syncStopTitle
        state.sync.connected && !state.vaultSync.paused -> LocalAppStrings.current.sectionSync
        else -> LocalAppStrings.current.filesRefreshTitle
    }
    val angle = if (state.sync.busy) {
        val transition = rememberInfiniteTransition(label = "sync-rotation")
        val spinning by transition.animateFloat(
            initialValue = 0f,
            // `SyncArrowsIcon` arrows point counter-clockwise (Material `sync`).
            targetValue = -360f,
            animationSpec = infiniteRepeatable(
                animation = tween(900, easing = LinearEasing),
                repeatMode = RepeatMode.Restart,
            ),
            label = "sync-angle",
        )
        spinning
    } else {
        0f
    }
    IconButton(
        onClick = { controller.refreshOrSync() },
        modifier = Modifier.size(44.dp),
    ) {
        Icon(
            SyncArrowsIcon,
            contentDescription = label,
            modifier = Modifier
                .size(24.dp)
                .graphicsLayer { rotationZ = angle },
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
@OptIn(ExperimentalFoundationApi::class)
private fun CompactToolbarButton(
    icon: ImageVector,
    description: String,
    enabled: Boolean = true,
    tint: Color = MaterialTheme.colorScheme.onSurfaceVariant,
    modifier: Modifier = Modifier,
    onLongClick: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    if (onLongClick == null) {
        IconButton(onClick = onClick, modifier = modifier, enabled = enabled) {
            Icon(
                icon,
                contentDescription = description,
                modifier = Modifier.size(26.dp),
                tint = if (enabled) tint else tint.copy(alpha = 0.35f),
            )
        }
        return
    }
    val haptic = LocalHapticFeedback.current
    Box(
        modifier.combinedClickable(
            enabled = enabled,
            onClick = onClick,
            onLongClick = {
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                onLongClick()
            },
        ),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            icon,
            contentDescription = description,
            modifier = Modifier.size(26.dp),
            tint = if (enabled) tint else tint.copy(alpha = 0.35f),
        )
    }
}

@Composable
private fun BookmarkedList(state: UiState, controller: VibecodiumController) {
    val bookmarks = state.bookmarks
    val notesByPath = remember(state.notes) { state.notes.associateBy { it.path } }
    val entriesByPath = remember(state.entries) { state.entries.associateBy { it.path } }
    val activePath = state.tabs.getOrNull(state.activeTab)?.path
    fun labelOf(path: String): String =
        notesByPath[path]?.basename
            ?: entriesByPath[path]?.name
            ?: path.substringAfterLast('/').ifBlank { path }
    fun open(path: String) {
        if (notesByPath.containsKey(path)) controller.openNote(path)
        else controller.openAttachment(path)
    }

    var renameIndex by remember { mutableStateOf<Int?>(null) }
    var renameValue by remember { mutableStateOf("") }
    var menuIndex by remember { mutableStateOf<Int?>(null) }
    var itemMenuPath by remember { mutableStateOf<String?>(null) }
    var movePath by remember { mutableStateOf<String?>(null) }
    val listState = rememberLazyListState()
    val empty = bookmarks.root.isEmpty() && bookmarks.groups.all { it.paths.isEmpty() }

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(40.dp)
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                LocalAppStrings.current.drawerBookmarks,
                modifier = Modifier.weight(1f),
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Box(
                Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .clickable {
                        controller.createBookmarkGroup()
                        // Like the desktop, name the new folder right away.
                        val index = controller.state.bookmarks.groups.lastIndex
                        renameValue = controller.state.bookmarks.groups
                            .getOrNull(index)?.title.orEmpty()
                        renameIndex = index
                    },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    NewFolderIcon,
                    contentDescription = LocalAppStrings.current.drawerNewBookmarkFolder,
                    modifier = Modifier.size(17.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))
        if (empty) {
            Placeholder(LocalAppStrings.current.drawerNoBookmarks)
        } else {
            Box(Modifier.fillMaxWidth().weight(1f)) {
                LazyColumn(
                    state = listState,
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 18.dp),
                ) {
                    bookmarks.groups.forEachIndexed { index, group ->
                        item(key = "group-$index") {
                            BookmarkGroupHeader(
                                title = group.title,
                                expanded = group.title in state.expandedBookmarkGroups,
                                count = group.paths.size,
                                onToggle = { controller.toggleBookmarkGroup(group.title) },
                                onMenu = { menuIndex = index },
                            )
                        }
                        if (group.title in state.expandedBookmarkGroups) {
                            items(group.paths, key = { "group-$index-$it" }) { path ->
                                BookmarkRow(
                                    title = labelOf(path),
                                    detail = path,
                                    active = path == activePath,
                                    indented = true,
                                    onClick = { open(path) },
                                    onMenu = { itemMenuPath = path },
                                )
                            }
                        }
                    }
                    items(bookmarks.root, key = { "root-$it" }) { path ->
                        BookmarkRow(
                            title = labelOf(path),
                            detail = path,
                            active = path == activePath,
                            indented = false,
                            onClick = { open(path) },
                            onMenu = { itemMenuPath = path },
                        )
                    }
                }
                ThinScrollbar(
                    listState,
                    Modifier.align(Alignment.TopEnd).fillMaxHeight().width(4.dp),
                )
            }
        }
    }

    val groupMenu = menuIndex?.let { index -> bookmarks.groups.getOrNull(index)?.let { index to it } }
    if (groupMenu != null) {
        val (index, group) = groupMenu
        AlertDialog(
            onDismissRequest = { menuIndex = null },
            title = { Text(group.title) },
            text = {
                Column {
                    TextButton(
                        onClick = {
                            renameValue = group.title
                            renameIndex = index
                            menuIndex = null
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(LocalAppStrings.current.drawerRenameFolder, modifier = Modifier.fillMaxWidth()) }
                    TextButton(
                        onClick = {
                            controller.deleteBookmarkGroup(index)
                            menuIndex = null
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            LocalAppStrings.current.drawerDeleteFolder,
                            modifier = Modifier.fillMaxWidth(),
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { menuIndex = null }) { Text(LocalAppStrings.current.close) }
            },
        )
    }

    renameIndex?.let { index ->
        AlertDialog(
            onDismissRequest = { renameIndex = null },
            title = { Text(LocalAppStrings.current.drawerRenameFolder) },
            text = {
                OutlinedTextField(
                    value = renameValue,
                    onValueChange = { renameValue = it },
                    label = { Text(LocalAppStrings.current.drawerFolderName) },
                    singleLine = true,
                )
            },
            confirmButton = {
                TextButton(
                    enabled = renameValue.isNotBlank(),
                    onClick = {
                        controller.renameBookmarkGroup(index, renameValue)
                        renameIndex = null
                    },
                ) { Text(LocalAppStrings.current.rename) }
            },
            dismissButton = {
                TextButton(onClick = { renameIndex = null }) { Text(LocalAppStrings.current.cancel) }
            },
        )
    }

    itemMenuPath?.let { path ->
        AlertDialog(
            onDismissRequest = { itemMenuPath = null },
            title = { Text(labelOf(path)) },
            text = {
                Column {
                    TextButton(
                        onClick = {
                            movePath = path
                            itemMenuPath = null
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("${LocalAppStrings.current.drawerMoveToFolder}…", modifier = Modifier.fillMaxWidth()) }
                    TextButton(
                        onClick = {
                            controller.toggleBookmark(path)
                            itemMenuPath = null
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            LocalAppStrings.current.noteRemoveBookmark,
                            modifier = Modifier.fillMaxWidth(),
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { itemMenuPath = null }) { Text(LocalAppStrings.current.close) }
            },
        )
    }

    movePath?.let { path ->
        AlertDialog(
            onDismissRequest = { movePath = null },
            title = { Text(LocalAppStrings.current.drawerMoveToFolder) },
            text = {
                LazyColumn(Modifier.fillMaxWidth().heightIn(max = 360.dp)) {
                    item(key = "move-root") {
                        TextButton(
                            onClick = {
                                controller.moveBookmarkToGroup(path, null)
                                movePath = null
                            },
                            modifier = Modifier.fillMaxWidth(),
                        ) { Text(LocalAppStrings.current.drawerBookmarksRoot, modifier = Modifier.fillMaxWidth()) }
                    }
                    bookmarks.groups.forEachIndexed { index, group ->
                        item(key = "move-$index") {
                            TextButton(
                                onClick = {
                                    controller.moveBookmarkToGroup(path, index)
                                    movePath = null
                                },
                                modifier = Modifier.fillMaxWidth(),
                            ) { Text(group.title, modifier = Modifier.fillMaxWidth()) }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { movePath = null }) { Text(LocalAppStrings.current.cancel) }
            },
        )
    }
}

@Composable
private fun BookmarkGroupHeader(
    title: String,
    expanded: Boolean,
    count: Int,
    onToggle: () -> Unit,
    onMenu: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .height(44.dp)
            .combinedClickable(onClick = onToggle, onLongClick = onMenu)
            .padding(start = 10.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            if (expanded) Icons.Default.KeyboardArrowDown else Icons.Default.KeyboardArrowRight,
            contentDescription = null,
            modifier = Modifier.size(16.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Icon(
            FolderIcon,
            contentDescription = null,
            modifier = Modifier.padding(start = 4.dp).size(16.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.width(8.dp))
        Text(
            title,
            modifier = Modifier.weight(1f),
            fontSize = 13.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            count.toString(),
            fontSize = 10.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Box(
            Modifier
                .size(32.dp)
                .clip(RoundedCornerShape(6.dp))
                .clickable(onClick = onMenu),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                Icons.Default.MoreVert,
                contentDescription = LocalAppStrings.current.drawerFolderActions,
                modifier = Modifier.size(17.dp),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.18f))
}

@Composable
private fun BookmarkRow(
    title: String,
    detail: String,
    active: Boolean,
    indented: Boolean,
    onClick: () -> Unit,
    onMenu: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .height(58.dp)
            .background(
                if (active) {
                    MaterialTheme.colorScheme.primary.copy(alpha = 0.15f)
                } else {
                    Color.Transparent
                },
            )
            .combinedClickable(onClick = onClick, onLongClick = onMenu)
            .padding(start = if (indented) 38.dp else 14.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(bottom = 4.dp)) {
            Text(
                title,
                fontSize = 13.sp,
                lineHeight = 15.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                detail,
                fontSize = 10.sp,
                lineHeight = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Box(
            Modifier
                .size(32.dp)
                .clip(RoundedCornerShape(6.dp))
                .clickable(onClick = onMenu),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                Icons.Default.MoreVert,
                contentDescription = LocalAppStrings.current.drawerBookmarkActions,
                modifier = Modifier.size(17.dp),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
    HorizontalDivider(
        modifier = Modifier.padding(start = if (indented) 38.dp else 0.dp),
        color = MaterialTheme.colorScheme.outline.copy(alpha = 0.18f),
    )
}

@Composable
private fun RecentList(state: UiState, controller: VibecodiumController) {
    val byPath = state.notes.associateBy { it.path }
    val editedOnly = state.recentEditedOnly
    val source = if (editedOnly) state.recentEditedFiles else state.recentFiles
    val recent = source
        .mapNotNull { entry ->
            // The edited list falls back to the opened time for entries that
            // were recorded before this list existed.
            val timestamp = if (editedOnly) {
                entry.editedAt.takeIf { it > 0 } ?: entry.openedAt
            } else {
                entry.openedAt
            }
            byPath[entry.path]?.let { it to timestamp }
        }
        .take(30)
    val appLocale = LocalAppLocale.current
    val appZoneId = LocalAppZoneId.current
    val appTimePattern = LocalAppTimePattern.current
    val entries = remember(recent, state.bookmarks, appLocale, appZoneId, appTimePattern, state.settings.dailyNotes.dateFormat) {
        recent.map { (note, timestamp) ->
            NoteListEntry(
                path = note.path,
                title = note.basename,
                detail = if (timestamp > 0) {
                    formatLocalizedDateTime(
                        millis = timestamp,
                        dateFormat = state.settings.dailyNotes.dateFormat,
                        timePattern = appTimePattern,
                        locale = appLocale,
                        zoneId = appZoneId,
                    )
                } else {
                    "—"
                },
                active = false,
                bookmarked = state.bookmarks.contains(note.path),
                closable = true,
            )
        }
    }
    val colors = NoteListColors(
        activeBackground = MaterialTheme.colorScheme.primary.copy(alpha = 0.15f).toArgb(),
        text = MaterialTheme.colorScheme.onSurface.toArgb(),
        muted = MaterialTheme.colorScheme.onSurfaceVariant.toArgb(),
        accent = MaterialTheme.colorScheme.primary.toArgb(),
        divider = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f).toArgb(),
    )
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(40.dp)
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                if (editedOnly) LocalAppStrings.current.drawerRecentlyEdited else LocalAppStrings.current.drawerRecentFiles,
                modifier = Modifier.weight(1f),
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            // Desktop's Recent Files pencil toggle: switched to the edited
            // list, the icon turns into the accent colour.
            Box(
                Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(
                        if (editedOnly) {
                            MaterialTheme.colorScheme.primary.copy(alpha = 0.14f)
                        } else {
                            Color.Transparent
                        },
                    )
                    .clickable { controller.toggleRecentEditedOnly() },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    EditThreeIcon,
                    contentDescription = if (editedOnly) {
                        LocalAppStrings.current.drawerShowRecentOpened
                    } else {
                        LocalAppStrings.current.drawerShowRecentEdited
                    },
                    modifier = Modifier.size(16.dp),
                    tint = if (editedOnly) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
            }
            Spacer(Modifier.width(4.dp))
            Box(
                Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .clickable(enabled = recent.isNotEmpty()) {
                        if (editedOnly) controller.clearRecentEdited() else controller.clearRecent()
                    },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    MenuEraserIcon,
                    contentDescription = LocalAppStrings.current.drawerClearAll,
                    modifier = Modifier.size(16.dp),
                    tint = if (recent.isNotEmpty()) {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.35f)
                    },
                )
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))
        if (recent.isEmpty()) {
            Placeholder(
                if (editedOnly) {
                    LocalAppStrings.current.drawerEmptyEdited
                } else {
                    LocalAppStrings.current.drawerEmptyOpened
                },
            )
        } else {
            AndroidView(
                factory = { context -> NoteListView(context) },
                modifier = Modifier.fillMaxWidth().weight(1f),
                update = { view ->
                    view.setData(
                        entries,
                        colors,
                        onOpen = { path -> controller.openNote(path) },
                        onClose = { path ->
                            if (editedOnly) controller.removeRecentEdited(path)
                            else controller.removeRecent(path)
                        },
                    )
                },
            )
        }
    }
}

@Composable
private fun ThinScrollbar(state: LazyListState, modifier: Modifier = Modifier) {
    val layout = state.layoutInfo
    val total = layout.totalItemsCount
    val visible = layout.visibleItemsInfo
    if (total <= 0 || visible.isEmpty() || total <= visible.size) return
    // Rows are not uniform (file headers are taller than match lines), so a
    // median height makes the thumb jump whenever a header enters or leaves.
    // Average over the visible rows changes gradually; animating the result
    // keeps the track from stepping while the list is scrolling.
    val averageSize = visible.map { it.size }.average().toFloat().coerceAtLeast(1f)
    val firstSize = visible.first().size.coerceAtLeast(1).toFloat()
    val viewport = (layout.viewportEndOffset - layout.viewportStartOffset).toFloat()
    val targetProgress = (
        (state.firstVisibleItemIndex + (state.firstVisibleItemScrollOffset / firstSize).coerceIn(0f, 1f)) /
            (total - 1).coerceAtLeast(1).toFloat()
        ).coerceIn(0f, 1f)
    val targetFraction = (viewport / (averageSize * total)).coerceIn(0.08f, 1f)
    val progress by animateFloatAsState(
        targetValue = targetProgress,
        animationSpec = tween(90),
        label = "scrollbar-progress",
    )
    val fraction by animateFloatAsState(
        targetValue = targetFraction,
        animationSpec = tween(120),
        label = "scrollbar-fraction",
    )
    BoxWithConstraints(modifier) {
        val thumbHeight = (maxHeight * fraction).coerceAtLeast(24.dp)
        val top = (maxHeight - thumbHeight) * progress
        Box(
            Modifier
                .offset(y = top)
                .fillMaxWidth()
                .height(thumbHeight)
                .background(
                    MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.35f),
                    RoundedCornerShape(1.5.dp),
                ),
        )
    }
}

@Composable
private fun NoteRow(
    note: NoteItem,
    active: Boolean,
    bookmarked: Boolean,
    detail: String? = null,
    onClick: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(
                if (active) MaterialTheme.colorScheme.primary.copy(alpha = 0.15f)
                else Color.Transparent,
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            Icons.Default.List,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(16.dp),
        )
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(
                note.basename,
                fontSize = 14.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val subtitle = detail ?: note.path.substringBeforeLast('/', "")
            if (subtitle.isNotEmpty()) {
                Text(
                    subtitle,
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (bookmarked) {
            Icon(
                Icons.Default.Star,
                contentDescription = LocalAppStrings.current.drawerBookmarked,
                modifier = Modifier.size(14.dp),
                tint = MaterialTheme.colorScheme.primary,
            )
        }
    }
}

@Composable
private fun SearchPanel(state: UiState, controller: VibecodiumController) {
    var queryFocused by remember { mutableStateOf(false) }
    val focusRequester = remember { FocusRequester() }
    val palette = LocalVibecodiumPalette.current
    val results = state.searchResults
    val collapsed = state.searchCollapsedPaths
    val collapsible = results.filter { it.matches.isNotEmpty() }
    val allCollapsed = collapsible.isNotEmpty() && collapsible.all { it.path in collapsed }
    val totalMatches = results.sumOf { it.matchCount }
    Column(Modifier.fillMaxSize()) {
        // Same field as the explorer's quick filter (`TreeList`): 36 dp tall,
        // 8 dp corners, #222222 on #383838, primary accent while focused.
        Box(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 5.dp),
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .height(36.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(
                        if (queryFocused) palette.backgroundAlt else palette.surface,
                    )
                    .border(
                        width = if (queryFocused) 1.5.dp else 1.dp,
                        color = if (queryFocused) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            palette.outline
                        },
                        shape = RoundedCornerShape(8.dp),
                    )
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) {
                        focusRequester.requestFocus()
                    }
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    Icons.Default.Search,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                    tint = if (queryFocused) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
                BasicTextField(
                    value = state.searchQuery,
                    onValueChange = controller::search,
                    modifier = Modifier
                        .weight(1f)
                        .padding(horizontal = 8.dp)
                        .focusRequester(focusRequester)
                        .onFocusChanged { queryFocused = it.isFocused },
                    singleLine = true,
                    textStyle = androidx.compose.ui.text.TextStyle(
                        fontSize = 14.sp,
                        color = MaterialTheme.colorScheme.onSurface,
                    ),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    decorationBox = { innerTextField ->
                        Box(Modifier.fillMaxWidth()) {
                            if (!queryFocused && state.searchQuery.isEmpty()) {
                                Text(
                                    LocalAppStrings.current.drawerSearchNotes,
                                    fontSize = 14.sp,
                                    color = palette.textFaint,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            innerTextField()
                        }
                    },
                )
                if (state.searchQuery.isNotEmpty()) {
                    IconButton(
                        onClick = { controller.search("") },
                        modifier = Modifier.size(28.dp),
                    ) {
                        Icon(
                            Icons.Default.Close,
                            contentDescription = LocalAppStrings.current.drawerClearSearch,
                            modifier = Modifier.size(16.dp),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        if (results.isNotEmpty()) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "${results.size} ${LocalAppStrings.current.drawerSearchFilesLabel} · $totalMatches ${LocalAppStrings.current.drawerSearchMatchesLabel}",
                    modifier = Modifier.weight(1f),
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                CompactToolbarButton(
                    CollapseAllIcon,
                    if (allCollapsed) LocalAppStrings.current.drawerExpandAll else LocalAppStrings.current.drawerCollapseAll,
                    enabled = collapsible.isNotEmpty(),
                    modifier = Modifier.size(32.dp),
                ) { controller.setAllSearchCollapsed(!allCollapsed) }
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
        val resultColors = SearchResultColors(
            headerBackground = palette.surfaceAlt.copy(alpha = 0.55f).toArgb(),
            text = MaterialTheme.colorScheme.onSurface.toArgb(),
            muted = MaterialTheme.colorScheme.onSurfaceVariant.toArgb(),
            error = MaterialTheme.colorScheme.error.toArgb(),
            accent = MaterialTheme.colorScheme.primary.toArgb(),
            outline = MaterialTheme.colorScheme.outline.toArgb(),
            surface = palette.surface.toArgb(),
            divider = MaterialTheme.colorScheme.outline.copy(alpha = 0.8f).toArgb(),
            highlight = MaterialTheme.colorScheme.primary.copy(alpha = 0.20f).toArgb(),
            matchedText = MaterialTheme.colorScheme.onSurface.toArgb(),
        )
        when {
            state.searchQuery.isBlank() -> Text(
                LocalAppStrings.current.drawerSearchHint,
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
            )

            results.isEmpty() -> Text(
                LocalAppStrings.current.drawerSearchNoMatches,
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
            )

            else -> AndroidView(
                factory = { context -> SearchResultsView(context) },
                modifier = Modifier.fillMaxWidth().weight(1f),
                update = { view ->
                    view.setData(
                        results = results,
                        collapsed = collapsed,
                        colors = resultColors,
                        onToggle = controller::toggleSearchCollapsed,
                        onOpenFile = { file ->
                            controller.openSearchResult(file, file.matches.firstOrNull())
                        },
                        onOpenMatch = { file, match ->
                            controller.openSearchResult(file, match)
                        },
                    )
                },
            )
        }
    }
}

@Composable
private fun FindBar(
    find: FindUiState,
    sourceMode: Boolean,
    controller: VibecodiumController,
) {
    val focusRequester = remember { FocusRequester() }
    val palette = LocalVibecodiumPalette.current
    val textColor = MaterialTheme.colorScheme.onSurface
    val muted = palette.textMuted
    val count = when {
        find.query.isEmpty() -> ""
        find.matches.isEmpty() -> "0/0"
        else -> {
            val current = (find.active.coerceAtLeast(0) + 1).coerceAtMost(find.matches.size)
            "${current}/${find.matches.size}${if (find.truncated) "+" else ""}"
        }
    }
    LaunchedEffect(Unit) { focusRequester.requestFocus() }
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(24.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        tonalElevation = 3.dp,
        shadowElevation = 5.dp,
    ) {
        Column(Modifier.padding(horizontal = 8.dp, vertical = 5.dp)) {
            Row(
                Modifier.fillMaxWidth().height(36.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    Modifier
                        .weight(1f)
                        .height(34.dp)
                        .clip(RoundedCornerShape(percent = 50))
                        .background(palette.surface)
                        .border(
                            1.dp,
                            palette.outline,
                            RoundedCornerShape(percent = 50),
                        )
                        .padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        Modifier
                            .size(20.dp)
                            .clip(CircleShape)
                            .clickable(
                                enabled = find.query.isNotEmpty(),
                                onClick = { controller.updateFindQuery("") },
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            if (find.query.isEmpty()) Icons.Default.Search else Icons.Default.Close,
                            contentDescription = if (find.query.isEmpty()) null else "Clear find query",
                            // Material's close glyph is drawn tighter than the
                            // magnifier; matching the visible extent keeps the
                            // icon from shrinking once a query is typed.
                            modifier = Modifier.size(if (find.query.isEmpty()) 16.dp else 20.dp),
                            tint = muted,
                        )
                    }
                    BasicTextField(
                        value = find.query,
                        onValueChange = controller::updateFindQuery,
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .padding(horizontal = 6.dp)
                            .focusRequester(focusRequester),
                        singleLine = true,
                        textStyle = TextStyle(fontSize = 14.sp, lineHeight = 18.sp, color = textColor),
                        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                        decorationBox = { inner ->
                            Box(
                                Modifier.fillMaxSize(),
                                contentAlignment = Alignment.CenterStart,
                            ) {
                                if (find.query.isEmpty()) {
                                    Text(
                                        LocalAppStrings.current.findPlaceholder,
                                        fontSize = 13.sp,
                                        lineHeight = 18.sp,
                                        color = palette.textFaint,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                inner()
                            }
                        },
                    )
                    if (count.isNotEmpty()) {
                        Text(
                            count,
                            fontSize = 10.sp,
                            color = muted,
                            modifier = Modifier.padding(start = 4.dp),
                        )
                    }
                }
                FindToggle("Aa", find.caseSensitive) { controller.toggleFindCase() }
                FindToggle("ab", find.wholeWord, underline = true) {
                    controller.toggleFindWholeWord()
                }
                IconButton(
                    onClick = controller::findPrevious,
                    modifier = Modifier.size(30.dp),
                ) {
                    Icon(
                        Icons.Default.KeyboardArrowUp,
                        contentDescription = LocalAppStrings.current.findPrevMatch,
                        modifier = Modifier.size(18.dp),
                        tint = muted,
                    )
                }
                IconButton(
                    onClick = controller::findNext,
                    modifier = Modifier.size(30.dp),
                ) {
                    Icon(
                        Icons.Default.KeyboardArrowDown,
                        contentDescription = LocalAppStrings.current.findNextMatch,
                        modifier = Modifier.size(18.dp),
                        tint = muted,
                    )
                }
                if (sourceMode) {
                    IconButton(
                        onClick = controller::toggleFindReplace,
                        modifier = Modifier.size(30.dp),
                    ) {
                        Icon(
                            Icons.Default.Edit,
                            contentDescription = LocalAppStrings.current.findReplace,
                            modifier = Modifier.size(16.dp),
                            tint = if (find.replaceOpen) MaterialTheme.colorScheme.primary else muted,
                        )
                    }
                }
                IconButton(
                    onClick = controller::closeFindBar,
                    modifier = Modifier.size(30.dp),
                ) {
                    Icon(
                        Icons.Default.Close,
                        contentDescription = LocalAppStrings.current.findClose,
                        modifier = Modifier.size(18.dp),
                        tint = muted,
                    )
                }
            }
            if (sourceMode && find.replaceOpen) {
                Row(
                    Modifier.fillMaxWidth().height(36.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        Modifier
                            .weight(1f)
                            .height(34.dp)
                            .clip(RoundedCornerShape(percent = 50))
                            .background(palette.surface)
                            .border(
                                1.dp,
                                palette.outline,
                                RoundedCornerShape(percent = 50),
                            )
                            .padding(horizontal = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            Modifier
                                .size(20.dp)
                                .clip(CircleShape)
                                .clickable(
                                    enabled = find.replace.isNotEmpty(),
                                    onClick = { controller.updateFindReplace("") },
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                if (find.replace.isEmpty()) Icons.Default.Edit else Icons.Default.Close,
                                contentDescription = if (find.replace.isEmpty()) null else LocalAppStrings.current.findClearReplacement,
                                // Match the close glyph's visible extent to the
                                // pencil so the icon does not shrink after typing.
                                modifier = Modifier.size(if (find.replace.isEmpty()) 16.dp else 20.dp),
                                tint = muted,
                            )
                        }
                        BasicTextField(
                            value = find.replace,
                            onValueChange = controller::updateFindReplace,
                            modifier = Modifier
                                .weight(1f)
                                .fillMaxHeight()
                                .padding(horizontal = 6.dp),
                            singleLine = true,
                            textStyle = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = textColor),
                            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                            decorationBox = { inner ->
                                Box(
                                    Modifier.fillMaxSize(),
                                    contentAlignment = Alignment.CenterStart,
                                ) {
                                    if (find.replace.isEmpty()) {
                                        Text(
                                            LocalAppStrings.current.findReplacePlaceholder,
                                            fontSize = 13.sp,
                                            lineHeight = 18.sp,
                                            color = palette.textFaint,
                                            maxLines = 1,
                                            softWrap = false,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                    inner()
                                }
                            },
                        )
                    }
                    TextButton(onClick = controller::replaceCurrentFind) {
                        Text(LocalAppStrings.current.findReplace, fontSize = 11.sp)
                    }
                    TextButton(onClick = controller::replaceAllFind) {
                        Text(LocalAppStrings.current.findAll, fontSize = 11.sp)
                    }
                }
            }
        }
    }
}

@Composable
private fun FindToggle(
    label: String,
    active: Boolean,
    underline: Boolean = false,
    onClick: () -> Unit,
) {
    val color = if (active) MaterialTheme.colorScheme.primary else LocalVibecodiumPalette.current.textMuted
    Box(
        Modifier
            .size(26.dp)
            .clip(RoundedCornerShape(5.dp))
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            fontSize = 11.sp,
            color = color,
            textDecoration = if (underline) TextDecoration.Underline else null,
        )
    }
}

@Composable
private fun EmptyEditor(controller: VibecodiumController) {
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(LocalAppStrings.current.noteEmptyNoTabs, fontSize = 16.sp, fontWeight = FontWeight.Medium)
        Spacer(Modifier.height(12.dp))
        Button(onClick = { controller.newNote() }) {
            Text(LocalAppStrings.current.noteNew)
        }
        Spacer(Modifier.height(8.dp))
        OutlinedButton(onClick = { controller.toggleDrawer(Drawer.Left) }) {
            Text(LocalAppStrings.current.noteOpenANote)
        }
    }
}

@Composable
private fun Placeholder(text: String) {
    Box(Modifier.fillMaxSize().padding(20.dp), contentAlignment = Alignment.Center) {
        Text(
            text,
            fontSize = 12.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun BoxScope.MessageBar(message: String, onDismiss: () -> Unit) {
    Surface(
        modifier = Modifier
            .align(Alignment.TopCenter)
            .statusBarsPadding()
            .padding(16.dp)
            .fillMaxWidth(),
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = RoundedCornerShape(10.dp),
        tonalElevation = 6.dp,
    ) {
        Row(
            Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(message, modifier = Modifier.weight(1f), fontSize = 13.sp)
            TextButton(onClick = onDismiss) {
                Text(LocalAppStrings.current.ok)
            }
        }
    }
}

/**
 * Obsidian's file explorer action menu: folder rows get "New note" and
 * "New folder", every row gets rename/move/copy/delete actions.
 */
@Composable
private fun ExplorerContextMenu(state: UiState, controller: VibecodiumController) {
    val path = state.explorerMenuPath ?: return
    val isFolder = state.folders.contains(path)
    val name = path.substringAfterLast('/')
    val files = if (isFolder) state.entries.count { it.path.startsWith("$path/") } else 0
    val folders = if (isFolder) state.folders.count { it.startsWith("$path/") } else 0
    val subtitle = if (isFolder) {
        "$files ${if (files == 1) "file" else "files"} · " +
            "$folders ${if (folders == 1) "folder" else "folders"}"
    } else {
        val extension = state.entries.firstOrNull { it.path == path }?.extension.orEmpty()
        when {
            extension.isBlank() -> "File"
            extension.equals("md", ignoreCase = true) -> "Note"
            else -> extension.uppercase(Locale.US) + " file"
        }
    }
    BackHandler { controller.dismissExplorerMenu() }
    Box(
        Modifier
            .fillMaxSize()
            .background(Color.Black.copy(alpha = 0.45f))
            .pointerInput(path) {
                detectTapGestures(onTap = { controller.dismissExplorerMenu() })
            },
    ) {
        Column(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .navigationBarsPadding()
                .clip(RoundedCornerShape(topStart = 18.dp, topEnd = 18.dp))
                .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) {}
                .padding(vertical = 8.dp),
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 18.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    if (isFolder) NewFolderIcon else Icons.Default.List,
                    contentDescription = null,
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        name,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        subtitle,
                        fontSize = 11.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
            if (isFolder) {
                ActionMenuRow(NewNoteIcon, "New note") { controller.menuNewNote(path) }
                ActionMenuRow(NewFolderIcon, "New folder") { controller.menuNewFolder(path) }
                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f))
            }
            ActionMenuRow(Icons.Default.Edit, "Rename") { controller.menuRename(path) }
            ActionMenuRow(MoveIcon, "Move to…") { controller.menuMove(path) }
            ActionMenuRow(CopyIcon, "Make a copy") { controller.menuDuplicate(path) }
            ActionMenuRow(ClipboardIcon, "Copy path") { controller.menuCopyPath(path) }
            HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f))
            ActionMenuRow(TrashIcon, "Delete", danger = true) { controller.menuDelete(path) }
        }
    }
}

@Composable
private fun ActionMenuRow(
    icon: ImageVector,
    label: String,
    danger: Boolean = false,
    onClick: () -> Unit,
) {
    val color = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .heightIn(min = 52.dp)
            .padding(horizontal = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            icon,
            contentDescription = null,
            modifier = Modifier.size(20.dp),
            tint = color,
        )
        Spacer(Modifier.width(14.dp))
        Text(label, fontSize = 14.sp, color = color)
    }
}

@Composable
private fun MoveDialog(state: UiState, controller: VibecodiumController) {
    val path = state.movePath ?: return
    val isFolder = state.folders.contains(path)
    val current = path.substringBeforeLast('/', "")
    val destinations = buildList {
        add("" to "Vault root")
        for (folder in state.folders) {
            if (isFolder && (folder == path || folder.startsWith("$path/"))) continue
            add(folder to folder)
        }
    }
    AlertDialog(
        onDismissRequest = { controller.dismissMove() },
        title = { Text("${LocalAppStrings.current.moveTitlePrefix} “${path.substringAfterLast('/')}”") },
        text = {
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 360.dp)) {
                items(destinations, key = { it.first }) { (folder, label) ->
                    val here = folder == current
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clickable(enabled = !here) { controller.moveTo(folder) }
                            .padding(horizontal = 8.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            label,
                            modifier = Modifier.weight(1f),
                            fontSize = 14.sp,
                            color = if (here) {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (here) {
                            Text(
                                LocalAppStrings.current.current,
                                fontSize = 11.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { controller.dismissMove() }) {
                Text(LocalAppStrings.current.cancel)
            }
        },
    )
}

@Composable
private fun DeleteDialog(path: String, isFolder: Boolean, controller: VibecodiumController) {
    AlertDialog(
        onDismissRequest = { controller.dismissDelete() },
        title = { Text(if (isFolder) LocalAppStrings.current.deleteFolderTitle else LocalAppStrings.current.deleteFileTitle) },
        text = {
            Text(if (isFolder) "$path\n\n${LocalAppStrings.current.deleteFolderNote}" else path)
        },
        confirmButton = {
            TextButton(onClick = { controller.deleteConfirmed() }) {
                Text(LocalAppStrings.current.delete)
            }
        },
        dismissButton = {
            TextButton(onClick = { controller.dismissDelete() }) {
                Text(LocalAppStrings.current.cancel)
            }
        },
    )
}

@Composable
private fun RenameDialog(state: UiState, controller: VibecodiumController) {
    AlertDialog(
        onDismissRequest = { controller.dismissRename() },
        title = { Text(LocalAppStrings.current.renameNoteTitle) },
        text = {
            OutlinedTextField(
                value = state.renameValue,
                onValueChange = controller::updateRenameValue,
                singleLine = true,
                label = { Text(LocalAppStrings.current.renameNameLabel) },
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(onClick = { controller.confirmRename() }) {
                Text(LocalAppStrings.current.rename)
            }
        },
        dismissButton = {
            TextButton(onClick = { controller.dismissRename() }) {
                Text(LocalAppStrings.current.cancel)
            }
        },
    )
}

private val GlobeIcon: ImageVector = ImageVector.Builder(
    name = "globe",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 2f,
        strokeLineCap = StrokeCap.Round,
        strokeLineJoin = StrokeJoin.Round,
    ) {
        moveTo(12f, 2f)
        curveTo(17.523f, 2f, 22f, 6.477f, 22f, 12f)
        curveTo(22f, 17.523f, 17.523f, 22f, 12f, 22f)
        curveTo(6.477f, 22f, 2f, 17.523f, 2f, 12f)
        curveTo(2f, 6.477f, 6.477f, 2f, 12f, 2f)
        close()
    }
    path(
        fill = null,
        stroke = SolidColor(Color.Black),
        strokeLineWidth = 2f,
        strokeLineCap = StrokeCap.Round,
        strokeLineJoin = StrokeJoin.Round,
    ) {
        moveTo(2f, 12f)
        lineTo(22f, 12f)
        moveTo(12f, 2f)
        curveTo(14.501f, 4.738f, 15.923f, 8.292f, 16f, 12f)
        curveTo(15.923f, 15.708f, 14.501f, 19.262f, 12f, 22f)
        curveTo(9.499f, 19.262f, 8.077f, 15.708f, 8f, 12f)
        curveTo(8.077f, 8.292f, 9.499f, 4.738f, 12f, 2f)
        close()
    }
}.build()

private enum class SettingsSection(val icon: ImageVector) {
    Appearance(Icons.Default.Settings),
    Localization(GlobeIcon),
    Editor(Icons.Default.Edit),
    Dictation(MicIcon),
    Files(Icons.Default.List),
    DailyNotes(Icons.Default.DateRange),
    Sync(Icons.Default.Refresh),
    Advanced(Icons.Default.Build),
    About(Icons.Default.Info);

    fun title(strings: AppStrings): String = when (this) {
        Appearance -> strings.sectionAppearance
        Localization -> strings.sectionLocalization
        Editor -> strings.sectionEditor
        Dictation -> strings.sectionDictation
        Files -> strings.sectionFiles
        DailyNotes -> strings.sectionDailyNotes
        Sync -> strings.sectionSync
        Advanced -> strings.sectionAdvanced
        About -> strings.sectionAbout
    }
}

/** Size range per heading level, matching the desktop settings. */
private val HEADING_LEVELS = listOf(
    1 to (14..40),
    2 to (13..36),
    3 to (12..32),
    4 to (11..28),
    5 to (10..26),
    6 to (9..24),
)

@Composable
private fun SettingsScreen(state: UiState, controller: VibecodiumController, modifier: Modifier) {
    // Section navigation is local: changing a settings section must not
    // replace the app-wide UiState and recompose the drawer/editor behind it.
    var sectionName by rememberSaveable { mutableStateOf(state.settingsSection ?: "") }
    LaunchedEffect(state.settingsSection) {
        sectionName = state.settingsSection ?: ""
    }
    val strings = LocalAppStrings.current
    val section = SettingsSection.entries.firstOrNull { it.name == sectionName }
    BackHandler(enabled = section != null) { sectionName = "" }
    Surface(modifier = modifier, color = MaterialTheme.colorScheme.background) {
        Column(Modifier.fillMaxSize()) {
            SettingsHeader(
                title = section?.title(strings) ?: strings.settingsTitle,
                showBack = section != null,
                onBack = { sectionName = "" },
                onClose = { controller.closeSettings() },
            )
            AnimatedContent(
                targetState = section,
                transitionSpec = {
                    if (targetState != null) {
                        (slideInHorizontally(tween(140)) { it } + fadeIn(tween(90))) togetherWith
                            (slideOutHorizontally(tween(140)) { -it / 4 } + fadeOut(tween(90)))
                    } else {
                        (slideInHorizontally(tween(140)) { -it / 4 } + fadeIn(tween(90))) togetherWith
                            (slideOutHorizontally(tween(140)) { it } + fadeOut(tween(90)))
                    }
                },
                label = "settings-section",
                modifier = Modifier.fillMaxSize(),
            ) { current ->
                if (current == null) {
                    SettingsRoot(onOpen = { sectionName = it.name })
                } else {
                    SettingsSectionContent(current, state, controller)
                }
            }
        }
    }
}

@Composable
private fun SettingsHeader(
    title: String,
    showBack: Boolean,
    onBack: () -> Unit,
    onClose: () -> Unit,
) {
    val strings = LocalAppStrings.current
    Row(
        Modifier
            .fillMaxWidth()
            .height(52.dp)
            .padding(start = 4.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (showBack) {
            IconButton(onClick = onBack, modifier = Modifier.size(44.dp)) {
                Icon(
                    Icons.Default.ArrowBack,
                    contentDescription = strings.back,
                    modifier = Modifier.size(20.dp),
                )
            }
        } else {
            Spacer(Modifier.width(12.dp))
        }
        Text(
            title,
            modifier = Modifier
                .weight(1f)
                .padding(start = 4.dp),
            fontSize = 15.sp,
            fontWeight = FontWeight.SemiBold,
        )
        IconButton(onClick = onClose, modifier = Modifier.size(44.dp)) {
            Icon(
                Icons.Default.Close,
                contentDescription = strings.closeSettings,
                modifier = Modifier.size(20.dp),
            )
        }
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
}

@Composable
private fun SettingsRoot(onOpen: (SettingsSection) -> Unit) {
    val strings = LocalAppStrings.current
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        SettingsGroup(strings.settingsOptions) {
            SettingsSection.entries.forEachIndexed { index, section ->
                SettingsNavRow(
                    icon = section.icon,
                    title = section.title(strings),
                    showDivider = index != SettingsSection.entries.lastIndex,
                ) { onOpen(section) }
            }
        }
    }
}

@Composable
private fun ThemeAppearanceGroup(state: UiState, controller: VibecodiumController) {
    val settings = state.settings
    val strings = LocalAppStrings.current
    var themeDialogSlot by remember { mutableStateOf<ThemeSlot?>(null) }
    val installedNames = state.installedThemes.map { it.name }
    fun themeOptions(current: String): List<Pair<String, String>> = buildList {
        add(strings.appDefaultBuiltin to "")
        for (name in installedNames) add(name to name)
        if (current.isNotEmpty() && current !in installedNames) add("$current (${strings.appMissingSuffix})" to current)
    }
    val currentSlot = when (settings.themeMode) {
        ThemeMode.Dark -> ThemeSlot.Dark
        ThemeMode.Light -> ThemeSlot.Light
        ThemeMode.System -> if (isSystemInDarkTheme()) ThemeSlot.Dark else ThemeSlot.Light
    }
    val updateCount = state.themeUpdates.size
    SettingsGroup(strings.appGroupTheme) {
        SettingsChoiceRow(
            title = strings.appBaseSchemeTitle,
            description = strings.appBaseSchemeDesc,
            value = settings.themeMode,
            options = listOf(
                strings.appDark to ThemeMode.Dark,
                strings.appLight to ThemeMode.Light,
                strings.appAdaptSystem to ThemeMode.System,
            ),
            onSelect = controller::setThemeMode,
        )
        SettingsChoiceRow(
            title = strings.appLightThemeTitle,
            description = strings.appLightThemeDesc,
            value = settings.lightThemeName,
            options = themeOptions(settings.lightThemeName),
            onSelect = { controller.setThemeName(ThemeSlot.Light, it) },
        )
        SettingsChoiceRow(
            title = strings.appDarkThemeTitle,
            description = strings.appDarkThemeDesc,
            value = settings.darkThemeName,
            options = themeOptions(settings.darkThemeName),
            onSelect = { controller.setThemeName(ThemeSlot.Dark, it) },
        )
        SettingsActionRow(
            title = strings.appManageThemesTitle,
            description = if (state.themeCatalogLoading) {
                strings.appLoadingCatalog
            } else {
                strings.appManageThemesDesc
            },
            onClick = {
                controller.loadThemeCatalog()
                themeDialogSlot = currentSlot
            },
            showDivider = true,
            enabled = !state.themeCatalogLoading,
        )
        SettingsActionRow(
            title = strings.appCheckUpdatesTitle,
            description = when {
                state.themeCheckingUpdates -> strings.appCheckingThemes
                updateCount > 0 -> "$updateCount"
                else -> strings.appCompareGithub
            },
            onClick = controller::checkThemeUpdates,
            showDivider = false,
            enabled = state.installedThemes.isNotEmpty() && !state.themeCheckingUpdates,
        )
    }
    SettingsGroup(strings.appGroupAccent) {
        SettingsAccentRow(
            selected = settings.accentColor,
            onSelect = controller::setAccentColor,
        )
    }
    if (state.themeWarnings.isNotEmpty()) {
        SettingsGroup(strings.appGroupCompatibility) {
            SettingsInfoRow(
                title = strings.appThemeNotes,
                value = state.themeWarnings.joinToString("\n"),
                multiline = true,
            )
        }
    }
    themeDialogSlot?.let { slot ->
        ThemeManagerDialog(
            state = state,
            controller = controller,
            slot = slot,
            onClose = { themeDialogSlot = null },
        )
    }
}

@Composable
private fun SettingsAccentRow(selected: Int?, onSelect: (Int?) -> Unit) {
    val palette = LocalVibecodiumPalette.current
    val strings = LocalAppStrings.current
    val presets = listOf(
        strings.appAccentTheme to null,
        strings.appAccentViolet to 0xFF8A5CF5.toInt(),
        strings.appAccentRed to 0xFFE93147.toInt(),
        strings.appAccentGreen to 0xFF08B94E.toInt(),
        strings.appAccentBlue to 0xFF086DDD.toInt(),
        strings.appAccentOrange to 0xFFEC7500.toInt(),
        strings.appAccentPink to 0xFFD53984.toInt(),
    )
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text(strings.appAccentTitle, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        Text(
            strings.appAccentDesc,
            modifier = Modifier.padding(top = 2.dp),
            fontSize = 11.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(
            Modifier
                .fillMaxWidth()
                .padding(top = 10.dp)
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            presets.forEach { (label, argb) ->
                val color = if (argb == null) palette.accent else Color(argb)
                val active = selected == argb
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(
                        Modifier
                            .size(34.dp)
                            .clip(CircleShape)
                            .background(color)
                            .border(
                                width = if (active) 3.dp else 1.dp,
                                color = if (active) MaterialTheme.colorScheme.onSurface else palette.outline,
                                shape = CircleShape,
                            )
                            .clickable { onSelect(argb) },
                    )
                    Text(
                        label,
                        modifier = Modifier.padding(top = 4.dp),
                        fontSize = 10.sp,
                        color = if (active) {
                            MaterialTheme.colorScheme.onSurface
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun ThemeManagerDialog(
    state: UiState,
    controller: VibecodiumController,
    slot: ThemeSlot,
    onClose: () -> Unit,
) {
    var query by remember { mutableStateOf("") }
    var installedOnly by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { controller.loadThemeCatalog() }

    val installed = state.installedThemes
    val installedByName = installed.associateBy { it.name }
    val merged = LinkedHashMap<String, ThemeEntry>()
    for (theme in installed) {
        merged[theme.name] = theme.entry?.copy(
            installedVersion = theme.version,
            updateVersion = state.themeUpdates[theme.name],
        ) ?: ThemeEntry(
            name = theme.name,
            author = theme.author,
            installedVersion = theme.version,
            updateVersion = state.themeUpdates[theme.name],
        )
    }
    for (entry in state.themeCatalog) {
        val current = merged[entry.name]
        merged[entry.name] = if (current == null) {
            entry.copy(
                installedVersion = installedByName[entry.name]?.version,
                updateVersion = state.themeUpdates[entry.name],
            )
        } else {
            entry.copy(
                installedVersion = current.installedVersion,
                updateVersion = state.themeUpdates[entry.name],
            )
        }
    }
    val needle = query.trim().lowercase()
    val visible = merged.values
        .filter { entry ->
            (needle.isEmpty() || entry.name.lowercase().contains(needle) ||
                entry.author.lowercase().contains(needle)) &&
                (!installedOnly || entry.installed)
        }
        .sortedWith(
            compareByDescending<ThemeEntry> { it.installed }
                .thenByDescending { it.downloads }
                .thenBy { it.name.lowercase() },
        )

    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(
            modifier = Modifier.fillMaxSize(),
            shape = RoundedCornerShape(0.dp),
            color = MaterialTheme.colorScheme.surface,
        ) {
            Column(
                Modifier
                    .fillMaxSize()
                    .windowInsetsPadding(WindowInsets.safeDrawing),
            ) {
                Row(
                    Modifier.fillMaxWidth().height(52.dp).padding(start = 12.dp, end = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        if (slot == ThemeSlot.Light) LocalAppStrings.current.appLightThemeTitle else LocalAppStrings.current.appDarkThemeTitle,
                        modifier = Modifier.weight(1f),
                        fontSize = 16.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    TextButton(onClick = { installedOnly = !installedOnly }) {
                        Text(if (installedOnly) LocalAppStrings.current.themeShowAll else LocalAppStrings.current.themeInstalledOnly)
                    }
                    IconButton(onClick = onClose, modifier = Modifier.size(44.dp)) {
                        Icon(Icons.Default.Close, contentDescription = LocalAppStrings.current.close, modifier = Modifier.size(20.dp))
                    }
                }
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp),
                    singleLine = true,
                    textStyle = androidx.compose.ui.text.TextStyle(fontSize = 14.sp),
                    placeholder = { Text(LocalAppStrings.current.themeSearchPlaceholder, fontSize = 14.sp) },
                )
                if (state.themeCatalogLoading || state.themeCheckingUpdates) {
                    LinearProgressIndicator(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
                    )
                }
                state.themeError?.let { error ->
                    Row(
                        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            error,
                            modifier = Modifier.weight(1f),
                            fontSize = 12.sp,
                            color = MaterialTheme.colorScheme.error,
                        )
                        TextButton(onClick = { controller.clearThemeError() }) { Text(LocalAppStrings.current.dismiss) }
                    }
                }
                if (visible.isEmpty() && !state.themeCatalogLoading) {
                    Text(
                        if (installedOnly) LocalAppStrings.current.themeNoInstalled else LocalAppStrings.current.themeNoMatch,
                        modifier = Modifier.padding(16.dp),
                        fontSize = 13.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                LazyColumn(Modifier.fillMaxWidth().weight(1f)) {
                    items(visible, key = { it.name }) { entry ->
                        ThemeCatalogRow(entry, slot, state, controller)
                        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.4f))
                    }
                }
            }
        }
    }
}

@Composable
private fun ThemeCatalogRow(
    entry: ThemeEntry,
    slot: ThemeSlot,
    state: UiState,
    controller: VibecodiumController,
) {
    val lightActive = state.settings.lightThemeName == entry.name
    val darkActive = state.settings.darkThemeName == entry.name
    val active = if (slot == ThemeSlot.Light) lightActive else darkActive
    val busy = state.themeBusy == entry.name
    val strings = LocalAppStrings.current
    val badge = when {
        active -> strings.themeBadgeActive to true
        lightActive && darkActive -> strings.themeBadgeLightDark to false
        lightActive -> strings.themeBadgeLight to false
        darkActive -> strings.themeBadgeDark to false
        entry.installed -> strings.themeBadgeInstalled to false
        else -> null
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(
                modifier = Modifier.padding(end = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                ThemeThumbnail(
                    entry = entry,
                    modifier = Modifier
                        .width(76.dp)
                        .height(57.dp),
                )
                badge?.let { (label, isActive) ->
                    ThemeBadge(label = label, active = isActive)
                }
            }
            Column(Modifier.weight(1f)) {
                Text(entry.name, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                val meta = buildString {
                    if (entry.author.isNotBlank()) append(entry.author)
                    if (entry.modesLabel.isNotBlank()) {
                        if (isNotEmpty()) append(" · ")
                        append(entry.modesLabel)
                    }
                    if (entry.downloads > 0) {
                        if (isNotEmpty()) append(" · ")
                        append(formatDownloads(entry.downloads))
                    }
                }
                if (meta.isNotBlank()) {
                    Text(
                        meta,
                        modifier = Modifier.padding(top = 2.dp),
                        fontSize = 11.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Column(
                modifier = Modifier.padding(start = 8.dp),
                horizontalAlignment = Alignment.End,
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (busy) {
                    CircularProgressIndicator(modifier = Modifier.size(20.dp), strokeWidth = 2.dp)
                } else if (!entry.installed) {
                    ThemeActionButton(strings.themeInstall, primary = true) {
                        controller.installTheme(entry.name, slot)
                    }
                } else {
                    if (!active) {
                        ThemeActionButton(strings.themeUse, primary = true) {
                            controller.setThemeName(slot, entry.name)
                        }
                    }
                    if (entry.updateVersion != null) {
                        ThemeActionButton(strings.themeUpdate) { controller.updateTheme(entry.name) }
                    }
                    ThemeActionButton(strings.remove) { controller.uninstallTheme(entry.name) }
                }
            }
        }
    }
}

@Composable
private fun ThemeBadge(label: String, active: Boolean) {
    val primary = MaterialTheme.colorScheme.primary
    val background = if (active) {
        primary.copy(alpha = 0.14f)
    } else {
        MaterialTheme.colorScheme.surfaceContainerHigh
    }
    val border = if (active) primary.copy(alpha = 0.55f) else MaterialTheme.colorScheme.outline
    Box(
        Modifier
            .padding(top = 4.dp)
            .clip(CircleShape)
            .background(background)
            .border(1.dp, border, CircleShape)
            .padding(horizontal = 9.dp, vertical = 2.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            fontSize = 9.sp,
            lineHeight = 11.sp,
            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
            color = if (active) primary else MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ThemeActionButton(
    text: String,
    primary: Boolean = false,
    onClick: () -> Unit,
) {
    if (primary) {
        Button(
            onClick = onClick,
            modifier = Modifier.height(34.dp),
            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
        ) {
            Text(text, fontSize = 12.sp, maxLines = 1)
        }
    } else {
        OutlinedButton(
            onClick = onClick,
            modifier = Modifier.height(34.dp),
            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
        ) {
            Text(text, fontSize = 12.sp, maxLines = 1)
        }
    }
}

private fun formatDownloads(count: Int): String = when {
    count >= 1_000_000 -> "${count / 1_000_000}.${(count % 1_000_000) / 100_000}M"
    count >= 1_000 -> "${count / 1_000}.${(count % 1_000) / 100}K"
    else -> count.toString()
}

@Composable
private fun LocalizationSettingsContent(state: UiState, controller: VibecodiumController) {
    val settings = state.settings
    val loc = settings.localization
    val daily = settings.dailyNotes
    val calendar = settings.calendar
    val strings = LocalAppStrings.current
    val locale = LocalAppLocale.current
    val zoneId = LocalAppZoneId.current
    val timePattern = LocalAppTimePattern.current

    var nowInstant by remember { mutableStateOf(Instant.now()) }
    LaunchedEffect(zoneId) {
        while (true) {
            nowInstant = Instant.now()
            delay(15_000L)
        }
    }
    val sampleNow = remember(nowInstant, zoneId) {
        LocalDateTime.ofInstant(nowInstant, zoneId)
    }

    val previewDate = remember(daily.format, sampleNow, locale) {
        expandDailyNoteFormat(daily.format.trim().ifEmpty { "{{YYYY}}-{{MM}}-{{DD}}" }, sampleNow, locale)
    }
    val previewTime = remember(daily.timeFormat, timePattern, sampleNow, locale) {
        formatDailyTimeText(daily.timeFormat.trim().ifEmpty { timePattern }, sampleNow, locale)
    }
    val previewCalendar = remember(sampleNow, locale) {
        localizedDateHeading(sampleNow.toLocalDate(), locale)
    }

    val zoneOptions = remember(loc.timeZoneId, strings.optionSystem, nowInstant) {
        timeZoneOptions(loc.timeZoneId, strings.optionSystem, nowInstant)
    }

    SettingsGroup(strings.locGroupLanguage) {
        SettingsChoiceRow(
            title = strings.locAppLanguageTitle,
            description = strings.locAppLanguageDesc,
            value = loc.appLanguage,
            options = listOf(
                strings.optionSystem to AppLanguage.System,
                strings.optionEnglish to AppLanguage.English,
                strings.optionRussian to AppLanguage.Russian,
            ),
            onSelect = controller::setAppLanguage,
            showDivider = true,
        )
        SettingsChoiceRow(
            title = strings.locDictationLanguageTitle,
            description = strings.locDictationLanguageDesc,
            value = settings.dictationLanguage,
            options = listOf(
                strings.optionAutomatic to "auto",
                strings.optionEnglish to "en",
                strings.optionRussian to "ru",
            ),
            onSelect = controller::setDictationLanguage,
            showDivider = false,
        )
    }

    SettingsGroup(strings.locGroupDateTime) {
        SettingsChoiceRow(
            title = strings.locTimeFormatTitle,
            description = strings.locTimeFormatDesc,
            value = loc.timeFormatMode,
            options = listOf(
                strings.optionSystem to TimeFormatMode.System,
                strings.optionTime24h to TimeFormatMode.Hour24,
                strings.optionTime12h to TimeFormatMode.Hour12,
            ),
            onSelect = controller::setTimeFormatMode,
            showDivider = true,
        )
        SettingsChoiceRow(
            title = strings.locDateFormatTitle,
            description = strings.locDateFormatDesc,
            value = daily.format,
            options = dailyFormatOptions(daily.format, locale, strings),
            onSelect = controller::setDailyNoteFormat,
            showDivider = true,
        )
        SettingsChoiceRow(
            title = strings.locFirstDayTitle,
            description = strings.locFirstDayDesc,
            value = calendar.firstDayOfWeek,
            options = listOf(
                strings.optionMonday to FirstDayOfWeek.Monday,
                strings.optionSunday to FirstDayOfWeek.Sunday,
            ),
            onSelect = controller::setCalendarFirstDayOfWeek,
            showDivider = true,
        )
        SettingsChoiceRow(
            title = strings.locTimeZoneTitle,
            description = strings.locTimeZoneDesc,
            value = loc.timeZoneId,
            options = zoneOptions,
            onSelect = controller::setTimeZoneId,
            showDivider = false,
        )
    }

    SettingsGroup(strings.locGroupPreview) {
        SettingsInfoRow(
            title = strings.locPreviewDateTitle,
            value = previewDate,
            showDivider = true,
        )
        SettingsInfoRow(
            title = strings.locPreviewTimeTitle,
            value = previewTime,
            showDivider = true,
        )
        SettingsInfoRow(
            title = strings.locPreviewCalendarTitle,
            value = previewCalendar,
            detail = "${timeZoneSummary(loc.timeZoneId, strings.optionSystem, nowInstant)} · ${strings.locPreviewHint}",
            showDivider = false,
            multiline = true,
        )
    }
}

@Composable
private fun SettingsSectionContent(
    section: SettingsSection,
    state: UiState,
    controller: VibecodiumController,
) {
    val settings = state.settings
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        when (section) {
            SettingsSection.Appearance -> {
                val strings = LocalAppStrings.current
                val fontOptions = remember(strings) { editorFontFaceOptions(strings) }
                ThemeAppearanceGroup(state, controller)
                SettingsGroup(strings.appGroupText) {
                    SettingsSliderRow(
                        title = strings.appTextScaleTitle,
                        description = strings.appTextScaleDesc,
                        value = settings.textScale,
                        range = AppSettingsJson.MIN_TEXT_SCALE..AppSettingsJson.MAX_TEXT_SCALE,
                        format = { "${(it * 100).roundToInt()}%" },
                        onCommit = controller::setTextScale,
                        showDivider = true,
                    )
                    SettingsStepperRow(
                        title = strings.appEditorFontSizeTitle,
                        description = strings.appEditorFontSizeDesc,
                        value = settings.editorFontDp,
                        range = AppSettingsJson.MIN_EDITOR_FONT_DP..AppSettingsJson.MAX_EDITOR_FONT_DP,
                        format = { "$it dp" },
                        onChange = controller::setEditorFontSize,
                        showDivider = true,
                    )
                    SettingsStepperRow(
                        title = strings.appCodeFontSizeTitle,
                        description = strings.appCodeFontSizeDesc,
                        value = settings.codeFontDp,
                        range = AppSettingsJson.MIN_CODE_FONT_DP..AppSettingsJson.MAX_CODE_FONT_DP,
                        format = { "$it dp" },
                        onChange = controller::setCodeFontSize,
                        showDivider = true,
                    )
                    SettingsChoiceRow(
                        title = strings.appTextFontTitle,
                        description = strings.appTextFontDesc,
                        value = settings.textFontFace,
                        options = fontOptions,
                        onSelect = controller::setTextFontFace,
                    )
                    EditorFontSample(settings.textFontFace, showDivider = true)
                    SettingsChoiceRow(
                        title = strings.appCodeFontTitle,
                        description = strings.appCodeFontDesc,
                        value = settings.codeFontFace,
                        options = fontOptions,
                        onSelect = controller::setCodeFontFace,
                    )
                    EditorFontSample(settings.codeFontFace)
                }
                SettingsGroup(strings.appGroupInterface) {
                    SettingsSwitchRow(
                        title = strings.appAutoHideHeaderTitle,
                        description = strings.appAutoHideHeaderDesc,
                        checked = settings.autoHideChrome,
                        onChange = controller::setAutoHideChrome,
                        showDivider = true,
                    )
                    SettingsSwitchRow(
                        title = strings.appBottomNavbarTitle,
                        description = strings.appBottomNavbarDesc,
                        checked = settings.navbarEnabled,
                        onChange = controller::setNavbarEnabled,
                        showDivider = false,
                    )
                }
            }

            SettingsSection.Localization -> LocalizationSettingsContent(state, controller)

            SettingsSection.Editor -> {
                val strings = LocalAppStrings.current
                var colorHeading by remember { mutableStateOf<Int?>(null) }
                SettingsGroup(strings.edGroupView) {
                    SettingsChoiceRow(
                        title = strings.edDefaultViewTitle,
                        description = strings.edDefaultViewDesc,
                        value = settings.defaultEditorMode,
                        options = listOf(
                            strings.edEditing to EditorMode.Source,
                            strings.edReading to EditorMode.Preview,
                        ),
                        onSelect = controller::setDefaultEditorMode,
                        showDivider = true,
                    )
                    SettingsSwitchRow(
                        title = strings.edHighlightLineTitle,
                        description = strings.edHighlightLineDesc,
                        checked = settings.highlightCurrentLine,
                        onChange = controller::setHighlightCurrentLine,
                        showDivider = true,
                    )
                    SettingsSwitchRow(
                        title = strings.edHighlightGutterTitle,
                        description = strings.edHighlightGutterDesc,
                        checked = settings.highlightWrappedLineInGutter,
                        onChange = controller::setHighlightWrappedLineInGutter,
                        showDivider = false,
                    )
                }
                SettingsGroup(strings.edGroupSaving) {
                    SettingsChoiceRow(
                        title = strings.edAutosaveTitle,
                        description = strings.edAutosaveDesc,
                        value = settings.autoSaveDelayMs,
                        options = listOf(
                            "300 ms" to 300,
                            "600 ms" to 600,
                            "1.2 s" to 1200,
                        ),
                        onSelect = controller::setAutoSaveDelay,
                    )
                }
                SettingsGroup(strings.edGroupHeadings) {
                    HEADING_LEVELS.forEachIndexed { index, (level, range) ->
                        HeadingStyleRow(
                            level = level,
                            style = settings.headings.style(level),
                            range = range,
                            onSizeChange = { controller.setHeadingFontSize(level, it) },
                            onColorClick = { colorHeading = level },
                            onToggleBold = { controller.toggleHeadingBold(level) },
                            onToggleItalic = { controller.toggleHeadingItalic(level) },
                            showDivider = index != HEADING_LEVELS.lastIndex,
                        )
                    }
                }
                colorHeading?.let { level ->
                    HeadingColorDialog(
                        title = "H$level",
                        current = settings.headings.style(level).colorName,
                        onDismiss = { colorHeading = null },
                        onSelect = { name ->
                            controller.setHeadingColor(level, name)
                            colorHeading = null
                        },
                    )
                }
            }

            SettingsSection.Dictation -> DictationSettingsGroup(state, controller)

            SettingsSection.Files -> {
                val strings = LocalAppStrings.current
                SettingsGroup(strings.filesGroupExplorer) {
                    SettingsSwitchRow(
                        title = strings.filesPreviewTitle,
                        description = strings.filesPreviewDesc,
                        checked = settings.filePreview,
                        onChange = controller::setFilePreviewEnabled,
                        showDivider = false,
                    )
                }
                SettingsGroup(strings.filesGroupVault) {
                    SettingsInfoRow(strings.filesName, state.vaultName ?: "—")
                    SettingsInfoRow(
                        strings.filesStorage,
                        if (state.vaultKind == "saf") strings.filesSafFolder else strings.filesLocalFolder,
                        showDivider = state.vaultRoot != null,
                    )
                    state.vaultRoot?.let {
                        SettingsInfoRow(strings.filesLocation, strings.filesVaultFolder, detail = it, showDivider = false)
                    }
                }
                SettingsGroup(strings.filesGroupActions) {
                    SettingsActionRow(
                        title = strings.filesRefreshTitle,
                        description = strings.filesRefreshDesc,
                        onClick = { controller.refreshNotes() },
                        showDivider = true,
                    )
                    SettingsActionRow(
                        title = strings.filesResetFoldersTitle,
                        description = strings.filesResetFoldersDesc,
                        onClick = { controller.resetCollapsedFolders() },
                        showDivider = false,
                    )
                }
            }

            SettingsSection.DailyNotes -> {
                val daily = settings.dailyNotes
                val calendar = settings.calendar
                val strings = LocalAppStrings.current
                val locale = LocalAppLocale.current
                SettingsGroup(strings.sectionDailyNotes) {
                    SettingsSwitchRow(
                        title = strings.dailyEnableTitle,
                        description = strings.dailyEnableDesc,
                        checked = daily.enabled,
                        onChange = controller::setDailyNotesEnabled,
                        showDivider = true,
                    )
                    SettingsSwitchRow(
                        title = strings.dailyCalendarPanelTitle,
                        description = strings.dailyCalendarPanelDesc,
                        checked = calendar.enabled,
                        onChange = controller::setCalendarEnabled,
                        showDivider = true,
                    )
                    SettingsChoiceRow(
                        title = strings.locFirstDayTitle,
                        description = strings.locFirstDayDesc,
                        value = calendar.firstDayOfWeek,
                        options = listOf(
                            strings.optionMonday to FirstDayOfWeek.Monday,
                            strings.optionSunday to FirstDayOfWeek.Sunday,
                        ),
                        onSelect = controller::setCalendarFirstDayOfWeek,
                        showDivider = false,
                    )
                }
                SettingsGroup(strings.dailyGroupNote) {
                    SettingsChoiceRow(
                        title = strings.locDateFormatTitle,
                        description = strings.dailyDateFormatDesc,
                        value = daily.format,
                        options = dailyFormatOptions(daily.format, locale, strings),
                        onSelect = controller::setDailyNoteFormat,
                        showDivider = true,
                    )
                    SettingsTextFieldRow(
                        title = strings.dailyFileNameFormatTitle,
                        description = strings.dailyFileNameFormatDesc,
                        value = daily.format,
                        placeholder = "{{YYYY}}-{{MM}}-{{DD}}",
                        onValueChange = controller::setDailyNoteFormat,
                        showDivider = true,
                    )
                    SettingsTextFieldRow(
                        title = strings.dailyTimeEntryFormatTitle,
                        description = strings.dailyTimeEntryFormatDesc,
                        value = daily.timeFormat,
                        placeholder = "HH:mm",
                        onValueChange = controller::setDailyTimeFormat,
                        showDivider = true,
                    )
                    SettingsChoiceRow(
                        title = strings.dailyFolderTitle,
                        description = strings.dailyFolderDesc,
                        value = daily.folder,
                        options = dailyFolderOptions(state, daily.folder, strings),
                        onSelect = controller::setDailyNoteFolder,
                        showDivider = true,
                    )
                    SettingsChoiceRow(
                        title = strings.dailyTemplateTitle,
                        description = strings.dailyTemplateDesc,
                        value = daily.template,
                        options = dailyTemplateOptions(state, daily.template, strings),
                        onSelect = controller::setDailyNoteTemplate,
                    )
                }
                SettingsGroup(strings.templatesGroup) {
                    SettingsChoiceRow(
                        title = strings.templatesFolderTitle,
                        description = strings.templatesFolderDesc,
                        value = settings.templates.folder,
                        options = dailyFolderOptions(state, settings.templates.folder, strings),
                        onSelect = controller::setTemplatesFolder,
                        showDivider = false,
                    )
                }
            }

            SettingsSection.Sync -> SyncSettingsContent(state, controller)

            SettingsSection.Advanced -> {
                val strings = LocalAppStrings.current
                SettingsGroup(strings.advGroupPreferences) {
                    SettingsActionRow(
                        title = strings.advResetTitle,
                        description = strings.advResetDesc,
                        onClick = { controller.resetSettings() },
                        showDivider = true,
                    )
                    SettingsActionRow(
                        title = strings.advReindexTitle,
                        description = strings.advReindexDesc,
                        onClick = { controller.rebuildSearchIndex() },
                        showDivider = false,
                    )
                }
            }

            SettingsSection.About -> {
                val strings = LocalAppStrings.current
                val coreVersion = remember {
                    runCatching { CoreJson.data(CoreBridge.nativeVersion()).optString("version") }
                        .getOrDefault("0.1.0")
                }
                SettingsGroup(strings.aboutGroupApp) {
                    SettingsInfoRow(
                        "Vibecodium",
                        BuildConfig.VERSION_NAME,
                        detail = "Rust core · Compose shell",
                    )
                    SettingsInfoRow(strings.aboutRustCore, coreVersion)
                    SettingsInfoRow(strings.aboutPlatform, "Android · Compose", showDivider = false)
                }
                SettingsGroup(strings.filesGroupVault) {
                    SettingsInfoRow(
                        strings.filesName,
                        state.vaultName ?: strings.aboutNoVault,
                        showDivider = state.vaultRoot != null,
                    )
                    state.vaultRoot?.let {
                        SettingsInfoRow(strings.filesLocation, strings.filesVaultFolder, detail = it, showDivider = false)
                    }
                }
            }
        }
    }
}

@Composable
internal fun SettingsGroup(title: String, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxWidth()) {
        Text(
            title,
            modifier = Modifier.padding(start = 16.dp, bottom = 8.dp),
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Column(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(MaterialTheme.colorScheme.surface),
            content = content,
        )
    }
}

@Composable
private fun SettingsNavRow(
    icon: ImageVector,
    title: String,
    showDivider: Boolean,
    onClick: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .heightIn(min = 52.dp)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            icon,
            contentDescription = null,
            modifier = Modifier.size(22.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.width(14.dp))
        Text(
            title,
            modifier = Modifier.weight(1f),
            fontSize = 14.sp,
            fontWeight = FontWeight.Medium,
        )
        Icon(
            Icons.Default.ArrowForward,
            contentDescription = null,
            modifier = Modifier.size(18.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 52.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
internal fun SettingsSwitchRow(
    title: String,
    description: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    showDivider: Boolean,
    enabled: Boolean = true,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .alpha(if (enabled) 1f else 0.5f)
            .heightIn(min = 60.dp)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            if (description.isNotBlank()) {
                Text(
                    description,
                    modifier = Modifier.padding(top = 2.dp),
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.width(12.dp))
        Switch(checked = checked, onCheckedChange = onChange, enabled = enabled)
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
private fun SettingsSliderRow(
    title: String,
    description: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    format: (Float) -> String,
    onCommit: (Float) -> Unit,
    showDivider: Boolean = false,
) {
    var draft by remember(value) { mutableStateOf(value) }
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(title, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                if (description.isNotBlank()) {
                    Text(
                        description,
                        modifier = Modifier.padding(top = 2.dp),
                        fontSize = 11.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Text(
                format(draft),
                fontSize = 13.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Slider(
            value = draft,
            onValueChange = { draft = it },
            onValueChangeFinished = { onCommit(draft) },
            valueRange = range,
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 2.dp),
        )
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
private fun SettingsStepperRow(
    title: String,
    description: String,
    value: Int,
    range: IntRange,
    format: (Int) -> String,
    onChange: (Int) -> Unit,
    showDivider: Boolean = false,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp)
            .padding(start = 16.dp, end = 6.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            if (description.isNotBlank()) {
                Text(
                    description,
                    modifier = Modifier.padding(top = 2.dp),
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        IconButton(
            onClick = { onChange(value - 1) },
            enabled = value > range.first,
            modifier = Modifier.size(40.dp),
        ) {
            Icon(
                MinusIcon,
                contentDescription = "Decrease $title",
                modifier = Modifier.size(18.dp),
            )
        }
        Text(
            format(value),
            modifier = Modifier.widthIn(min = 44.dp),
            textAlign = TextAlign.Center,
            fontSize = 13.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        IconButton(
            onClick = { onChange(value + 1) },
            enabled = value < range.last,
            modifier = Modifier.size(40.dp),
        ) {
            Icon(
                Icons.Default.Add,
                contentDescription = "Increase $title",
                modifier = Modifier.size(18.dp),
            )
        }
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
private fun HeadingStyleRow(
    level: Int,
    style: HeadingStyle,
    range: IntRange,
    onSizeChange: (Int) -> Unit,
    onColorClick: () -> Unit,
    onToggleBold: () -> Unit,
    onToggleItalic: () -> Unit,
    showDivider: Boolean,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(start = 16.dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("H$level", fontSize = 14.sp, fontWeight = FontWeight.Medium)
            Text(
                HeadingColors.hex(style.colorName),
                modifier = Modifier.padding(top = 2.dp),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        IconButton(
            onClick = { onSizeChange(style.fontSize - 1) },
            enabled = style.fontSize > range.first,
            modifier = Modifier.size(32.dp),
        ) {
            Icon(MinusIcon, contentDescription = "Decrease H$level size", modifier = Modifier.size(16.dp))
        }
        Text(
            "${style.fontSize}",
            modifier = Modifier.widthIn(min = 28.dp),
            textAlign = TextAlign.Center,
            fontSize = 12.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        IconButton(
            onClick = { onSizeChange(style.fontSize + 1) },
            enabled = style.fontSize < range.last,
            modifier = Modifier.size(32.dp),
        ) {
            Icon(Icons.Default.Add, contentDescription = "Increase H$level size", modifier = Modifier.size(16.dp))
        }
        Box(
            Modifier
                .padding(start = 4.dp)
                .size(26.dp)
                .clip(CircleShape)
                .background(headingColor(HeadingColors.rgb(style.colorName)))
                .border(1.dp, MaterialTheme.colorScheme.outline, CircleShape)
                .clickable(onClick = onColorClick),
        )
        HeadingFormatToggle(
            label = "B",
            active = style.bold,
            italic = false,
            onClick = onToggleBold,
        )
        HeadingFormatToggle(
            label = "I",
            active = style.italic,
            italic = true,
            onClick = onToggleItalic,
        )
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
private fun HeadingFormatToggle(
    label: String,
    active: Boolean,
    italic: Boolean,
    onClick: () -> Unit,
) {
    val accent = MaterialTheme.colorScheme.primary
    val shape = RoundedCornerShape(6.dp)
    Box(
        Modifier
            .padding(start = 4.dp)
            .size(30.dp)
            .clip(shape)
            .background(if (active) accent.copy(alpha = 0.18f) else Color.Transparent)
            .border(1.dp, if (active) accent else MaterialTheme.colorScheme.outline, shape)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            fontSize = 12.sp,
            fontWeight = FontWeight.Bold,
            fontStyle = if (italic) FontStyle.Italic else FontStyle.Normal,
            color = if (active) accent else MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** Palette and custom hex picker for one heading level, following the desktop popup. */
@Composable
private fun HeadingColorDialog(
    title: String,
    current: String,
    onDismiss: () -> Unit,
    onSelect: (String) -> Unit,
) {
    val strings = LocalAppStrings.current
    var hex by remember(current) { mutableStateOf(HeadingColors.hex(current)) }
    val parsed = HeadingColors.parseHex(hex)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("$title ${strings.edColorSuffix}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                HeadingColors.presets.chunked(4).forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        row.forEach { preset ->
                            val selected = preset.rgb == HeadingColors.rgb(current)
                            Box(
                                Modifier
                                    .size(30.dp)
                                    .clip(CircleShape)
                                    .background(headingColor(preset.rgb))
                                    .border(
                                        width = if (selected) 2.dp else 1.dp,
                                        color = if (selected) {
                                            MaterialTheme.colorScheme.primary
                                        } else {
                                            MaterialTheme.colorScheme.outline
                                        },
                                        shape = CircleShape,
                                    )
                                    .clickable { onSelect(preset.id) },
                            )
                        }
                    }
                }
                OutlinedTextField(
                    value = hex,
                    onValueChange = { hex = it },
                    label = { Text("Hex") },
                    singleLine = true,
                    isError = parsed == null,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { parsed?.let { onSelect("#%06X".format(it)) } },
                enabled = parsed != null,
            ) {
                Text(strings.apply)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(strings.cancel) }
        },
    )
}

private fun headingColor(rgb: Int): Color = Color(0xFF000000.toInt() or rgb)

private fun editorFontFaceOptions(strings: AppStrings): List<Pair<String, EditorFontFace>> = listOf(
    strings.appFontSystem to EditorFontFace.System,
    "Source Sans 3" to EditorFontFace.SourceSans3,
    "Roboto" to EditorFontFace.Roboto,
    strings.appFontMono to EditorFontFace.Mono,
    strings.appFontSerif to EditorFontFace.Serif,
)

private fun EditorFontFace.previewFamily(): FontFamily = when (this) {
    EditorFontFace.System -> FontFamily.Default
    EditorFontFace.SourceSans3 -> FontFamily(Font(R.font.source_sans_3_regular))
    EditorFontFace.Roboto -> FontFamily(Font(R.font.roboto_regular))
    EditorFontFace.Mono -> FontFamily(Font(R.font.roboto_mono_regular))
    EditorFontFace.Serif -> FontFamily.Serif
}

/** Sample text under a font choice so the difference is visible before switching. */
@Composable
private fun EditorFontSample(face: EditorFontFace, showDivider: Boolean = false) {
    val family = face.previewFamily()
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, top = 2.dp, bottom = 10.dp),
    ) {
        Text(
            "Aa Бб 123 — съешь ещё этих мягких французских булок",
            fontSize = 14.sp,
            fontFamily = family,
            color = MaterialTheme.colorScheme.onSurface,
        )
        Text(
            "if (x == 42) { return \"OK\"; }",
            modifier = Modifier.padding(top = 2.dp),
            fontSize = 13.sp,
            fontFamily = family,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
internal fun <T> SettingsChoiceRow(
    title: String,
    description: String,
    value: T,
    options: List<Pair<String, T>>,
    onSelect: (T) -> Unit,
    showDivider: Boolean = false,
) {
    var open by remember { mutableStateOf(false) }
    val label = options.firstOrNull { it.second == value }?.first ?: ""
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Text(title, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        if (description.isNotBlank()) {
            Text(
                description,
                modifier = Modifier.padding(top = 2.dp),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        // The value button sits under the description and spans the whole row:
        // a grey field reads as an input, unlike a value tucked to the right.
        val buttonShape = RoundedCornerShape(14.dp)
        Row(
            Modifier
                .fillMaxWidth()
                .padding(top = 8.dp)
                .clip(buttonShape)
                .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                .border(1.dp, MaterialTheme.colorScheme.outline, buttonShape)
                .clickable { open = true }
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                label,
                modifier = Modifier.weight(1f),
                fontSize = 13.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.width(8.dp))
            Icon(
                Icons.Default.KeyboardArrowDown,
                contentDescription = null,
                modifier = Modifier.size(18.dp),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
    if (open) {
        SettingsChoiceDialog(
            title = title,
            value = value,
            options = options,
            onSelect = { optionValue ->
                open = false
                onSelect(optionValue)
            },
            onDismiss = { open = false },
        )
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

/**
 * Modal option picker. A long choice list (daily-note folders, templates)
 * scrolls inside the dialog with the same thin scrollbar as the tab menu.
 */
@Composable
private fun <T> SettingsChoiceDialog(
    title: String,
    value: T,
    options: List<Pair<String, T>>,
    onSelect: (T) -> Unit,
    onDismiss: () -> Unit,
) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        BoxWithConstraints(
            Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.55f))
                .pointerInput(Unit) { detectTapGestures(onTap = { onDismiss() }) },
            contentAlignment = Alignment.Center,
        ) {
            // Cap the list against the dialog window itself: a LazyColumn here
            // would stretch the card to the window height.
            val listMaxHeight = (maxHeight * 0.6f).coerceAtLeast(200.dp)
            Surface(
                modifier = Modifier
                    .widthIn(max = 560.dp)
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp)
                    // Swallow taps inside the card so they do not reach the
                    // dismiss-on-tap scrim behind it.
                    .pointerInput(Unit) { detectTapGestures { } },
                shape = RoundedCornerShape(20.dp),
                color = MaterialTheme.colorScheme.surface,
                tonalElevation = 6.dp,
                shadowElevation = 10.dp,
            ) {
                Column {
                    Text(
                        title,
                        modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 12.dp),
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
                    Box(Modifier.fillMaxWidth()) {
                        val scrollState = rememberScrollState()
                        var viewportPx by remember { mutableStateOf(0) }
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .heightIn(max = listMaxHeight)
                                // Measure the clipped viewport, not the content:
                                // the scroll node must stay outside the observer.
                                .onSizeChanged { viewportPx = it.height }
                                .verticalScroll(scrollState)
                                .padding(vertical = 6.dp),
                        ) {
                            options.forEach { option ->
                                val (optionLabel, optionValue) = option
                                val selected = optionValue == value
                                Row(
                                    Modifier
                                        .fillMaxWidth()
                                        .clickable { onSelect(optionValue) }
                                        .padding(horizontal = 20.dp, vertical = 9.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        optionLabel,
                                        modifier = Modifier.weight(1f),
                                        fontSize = 14.sp,
                                        color = if (selected) {
                                            MaterialTheme.colorScheme.primary
                                        } else {
                                            MaterialTheme.colorScheme.onSurface
                                        },
                                    )
                                    if (selected) {
                                        Spacer(Modifier.width(10.dp))
                                        Icon(
                                            Icons.Default.Check,
                                            contentDescription = null,
                                            modifier = Modifier.size(18.dp),
                                            tint = MaterialTheme.colorScheme.primary,
                                        )
                                    }
                                }
                            }
                        }
                        val density = LocalDensity.current
                        val contentPx = viewportPx + scrollState.maxValue
                        if (scrollState.maxValue > 0 && viewportPx > 0 && contentPx > 0) {
                            val track = with(density) { viewportPx.toDp() }
                            val thumb = (track * (viewportPx.toFloat() / contentPx))
                                .coerceAtLeast(24.dp)
                                .coerceAtMost(track)
                            val maxOffset = (track - thumb).coerceAtLeast(0.dp)
                            val offset = maxOffset * (scrollState.value.toFloat() / scrollState.maxValue)
                            Box(
                                Modifier
                                    .align(Alignment.TopEnd)
                                    .padding(end = 3.dp)
                                    .offset(y = offset)
                                    .width(6.dp)
                                    .height(thumb)
                                    .clip(CircleShape)
                                    .background(Color(0xFF9E9E9E))
                                    .border(1.dp, Color(0xFF4A4A4A), CircleShape),
                            )
                        }
                    }
                }
            }
        }
    }
}

/**
 * Modal template picker mirroring desktop `template_picker.rs`: lists Markdown
 * templates from `settings.templates.folder`, filters as the user types, and
 * inserts the chosen template into the active note.
 */
@Composable
private fun TemplatePickerDialog(
    state: UiState,
    controller: VibecodiumController,
) {
    val strings = LocalAppStrings.current
    val palette = LocalVibecodiumPalette.current
    val templatesFolder = state.settings.templates.folder
    val allTemplates = remember(state.notes, templatesFolder) {
        collectTemplates(state.notes, templatesFolder)
    }
    var query by remember { mutableStateOf("") }
    var queryFocused by remember { mutableStateOf(false) }
    val focusRequester = remember { FocusRequester() }
    val filtered = remember(allTemplates, query) {
        filterTemplates(allTemplates, query)
    }

    Dialog(
        onDismissRequest = controller::closeTemplatePicker,
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        BoxWithConstraints(
            Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.55f))
                .statusBarsPadding()
                .imePadding()
                .pointerInput(Unit) { detectTapGestures(onTap = { controller.closeTemplatePicker() }) },
            contentAlignment = Alignment.TopCenter,
        ) {
            val listMaxHeight = (maxHeight - 136.dp)
                .coerceAtLeast(120.dp)
                .coerceAtMost(maxHeight * 0.6f)
            Surface(
                modifier = Modifier
                    .widthIn(max = 560.dp)
                    .fillMaxWidth()
                    .padding(start = 24.dp, end = 24.dp, top = 20.dp, bottom = 16.dp)
                    .pointerInput(Unit) { detectTapGestures { } },
                shape = RoundedCornerShape(20.dp),
                color = MaterialTheme.colorScheme.surface,
                tonalElevation = 6.dp,
                shadowElevation = 10.dp,
            ) {
                Column {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .padding(start = 20.dp, end = 8.dp, top = 12.dp, bottom = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            strings.templatesInsertTitle,
                            modifier = Modifier.weight(1f),
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        IconButton(
                            onClick = {
                                controller.closeTemplatePicker()
                                controller.openSettings(SettingsSection.DailyNotes.name)
                            },
                            modifier = Modifier.size(36.dp),
                        ) {
                            Icon(
                                Icons.Default.Settings,
                                contentDescription = strings.templatesFolderTitle,
                                modifier = Modifier.size(18.dp),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .padding(start = 16.dp, end = 16.dp, bottom = 10.dp)
                            .height(36.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(
                                if (queryFocused) palette.backgroundAlt else palette.surface,
                            )
                            .border(
                                width = if (queryFocused) 1.5.dp else 1.dp,
                                color = if (queryFocused) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    palette.outline
                                },
                                shape = RoundedCornerShape(8.dp),
                            )
                            .clickable(
                                interactionSource = remember { MutableInteractionSource() },
                                indication = null,
                            ) {
                                focusRequester.requestFocus()
                            }
                            .padding(horizontal = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(
                            Icons.Default.Search,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                            tint = if (queryFocused) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                        )
                        Spacer(Modifier.width(6.dp))
                        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                            if (query.isEmpty()) {
                                Text(
                                    strings.templatesSearchPlaceholder,
                                    fontSize = 14.sp,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            BasicTextField(
                                value = query,
                                onValueChange = { query = it },
                                singleLine = true,
                                textStyle = TextStyle(
                                    color = MaterialTheme.colorScheme.onSurface,
                                    fontSize = 14.sp,
                                ),
                                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                                keyboardActions = KeyboardActions(
                                    onDone = {
                                        filtered.firstOrNull()?.let { controller.insertTemplate(it.path) }
                                    },
                                ),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .focusRequester(focusRequester)
                                    .onFocusChanged { queryFocused = it.isFocused },
                            )
                        }
                        if (query.isNotEmpty()) {
                            Icon(
                                Icons.Default.Close,
                                contentDescription = strings.cancel,
                                modifier = Modifier
                                    .size(18.dp)
                                    .clickable { query = "" },
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f))
                    if (filtered.isEmpty()) {
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 20.dp, vertical = 28.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(
                                strings.templatesEmpty,
                                fontSize = 14.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            val folderLabel = templatesFolder.ifBlank { strings.dailyVaultRoot }
                            Text(
                                folderLabel,
                                fontSize = 12.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.8f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (allTemplates.isEmpty()) {
                                TextButton(
                                    onClick = {
                                        controller.closeTemplatePicker()
                                        controller.openSettings(SettingsSection.DailyNotes.name)
                                    },
                                ) {
                                    Text(strings.templatesChooseFolder)
                                }
                            }
                        }
                    } else {
                        Box(Modifier.fillMaxWidth()) {
                            val scrollState = rememberScrollState()
                            var viewportPx by remember { mutableStateOf(0) }
                            Column(
                                Modifier
                                    .fillMaxWidth()
                                    .heightIn(max = listMaxHeight)
                                    .onSizeChanged { viewportPx = it.height }
                                    .verticalScroll(scrollState)
                                    .padding(vertical = 6.dp),
                            ) {
                                filtered.forEach { item: TemplateItem ->
                                    Column(
                                        Modifier
                                            .fillMaxWidth()
                                            .clickable { controller.insertTemplate(item.path) }
                                            .padding(horizontal = 20.dp, vertical = 9.dp),
                                    ) {
                                        Text(
                                            item.title,
                                            fontSize = 14.sp,
                                            color = MaterialTheme.colorScheme.onSurface,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        item.subtitle?.let { sub ->
                                            Text(
                                                sub,
                                                fontSize = 12.sp,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                    }
                                }
                            }
                            val density = LocalDensity.current
                            val contentPx = viewportPx + scrollState.maxValue
                            if (scrollState.maxValue > 0 && viewportPx > 0 && contentPx > 0) {
                                val track = with(density) { viewportPx.toDp() }
                                val thumb = (track * (viewportPx.toFloat() / contentPx))
                                    .coerceAtLeast(24.dp)
                                    .coerceAtMost(track)
                                val maxOffset = (track - thumb).coerceAtLeast(0.dp)
                                val offset = maxOffset * (scrollState.value.toFloat() / scrollState.maxValue)
                                Box(
                                    Modifier
                                        .align(Alignment.TopEnd)
                                        .padding(end = 3.dp)
                                        .offset(y = offset)
                                        .width(6.dp)
                                        .height(thumb)
                                        .clip(CircleShape)
                                        .background(Color(0xFF9E9E9E))
                                        .border(1.dp, Color(0xFF4A4A4A), CircleShape),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

private data class DailyFormatPreset(val title: String?, val format: String)

private val DAILY_FORMAT_PRESETS = listOf(
    DailyFormatPreset("Y-M-D", "{{YYYY}}-{{MM}}-{{DD}}"),
    DailyFormatPreset("D-M-Y", "{{DD}}-{{MM}}-{{YYYY}}"),
    DailyFormatPreset("D.M.Y", "{{DD}}.{{MM}}.{{YYYY}}"),
    DailyFormatPreset("D/M/Y", "{{DD}}/{{MM}}/{{YYYY}}"),
    DailyFormatPreset("Y.M.D", "{{YYYY}}.{{MM}}.{{DD}}"),
    DailyFormatPreset("Y M D", "{{YYYY}} {{MM}} {{DD}}"),
    DailyFormatPreset(null, "{{D}} {{MMMM}} {{YYYY}}"),
    DailyFormatPreset(null, "{{D}} {{MMM}} {{YYYY}}"),
    DailyFormatPreset(null, "{{MMMM}} {{D}}, {{YYYY}}"),
    DailyFormatPreset(null, "{{MMM}} {{D}}, {{YYYY}}"),
)

private fun dailyFormatOptions(
    current: String,
    locale: Locale = Locale.ENGLISH,
    strings: AppStrings = EnglishStringsFallback,
): List<Pair<String, String>> {
    val sample = LocalDateTime.of(2026, 11, 12, 0, 0)
    val options = DAILY_FORMAT_PRESETS.map { preset ->
        val example = expandDailyNoteFormat(preset.format, sample, locale)
        val label = if (preset.title == null) example else "$example · ${preset.title}"
        label to preset.format
    }
    if (options.none { it.second == current }) {
        val label = if (current.isEmpty()) {
            "${strings.optionIsoFallback} · ${strings.optionCustom}"
        } else {
            "${expandDailyNoteFormat(current, sample, locale)} · ${strings.optionCustom}"
        }
        return listOf(label to current) + options
    }
    return options
}

private val EnglishStringsFallback: AppStrings
    get() = appStringsFor(Locale.ENGLISH)

private fun dailyFolderOptions(
    state: UiState,
    current: String,
    strings: AppStrings = EnglishStringsFallback,
): List<Pair<String, String>> =
    buildList {
        add(strings.dailyVaultRoot to "")
        for (folder in state.folders) {
            add(folder to folder)
        }
        if (current.isNotEmpty() && current !in state.folders) {
            add(current to current)
        }
    }

private fun dailyTemplateOptions(
    state: UiState,
    current: String,
    strings: AppStrings = EnglishStringsFallback,
): List<Pair<String, String>> {
    val notes = state.notes
        .map { it.path }
        .filter { it.endsWith(".md", ignoreCase = true) }
        .sortedBy { it.lowercase(Locale.ROOT) }
    return buildList {
        add(strings.dailyNoTemplate to "")
        for (path in notes) {
            add(path to path)
        }
        if (current.isNotEmpty() && notes.none { it == current }) {
            add(current to current)
        }
    }
}

@Composable
private fun SettingsActionRow(
    title: String,
    description: String,
    onClick: () -> Unit,
    showDivider: Boolean,
    enabled: Boolean = true,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .alpha(if (enabled) 1f else 0.5f)
            .clickable(enabled = enabled, onClick = onClick)
            .heightIn(min = 56.dp)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                title,
                fontSize = 14.sp,
                fontWeight = FontWeight.Medium,
                color = MaterialTheme.colorScheme.primary,
            )
            if (description.isNotBlank()) {
                Text(
                    description,
                    modifier = Modifier.padding(top = 2.dp),
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
internal fun SettingsInfoRow(
    title: String,
    value: String,
    detail: String = "",
    showDivider: Boolean = true,
    /** Long values (error messages) need the full row and wrap instead of squeezing the title. */
    multiline: Boolean = false,
) {
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 14.dp),
    ) {
        if (multiline) {
            Text(
                title,
                fontSize = 14.sp,
                fontWeight = FontWeight.Medium,
            )
            Text(
                value,
                modifier = Modifier.padding(top = 4.dp),
                fontSize = 13.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    title,
                    modifier = Modifier.weight(1f),
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                )
                Text(
                    value,
                    fontSize = 13.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (detail.isNotBlank()) {
            Text(
                detail,
                modifier = Modifier.padding(top = 2.dp),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
private fun ColumnScope.SyncSettingsContent(state: UiState, controller: VibecodiumController) {
    val sync = state.sync
    val vaultSync = state.vaultSync
    val strings = LocalAppStrings.current
    val appLocale = LocalAppLocale.current
    val appZoneId = LocalAppZoneId.current
    val appTimePattern = LocalAppTimePattern.current

    SettingsGroup(strings.sectionSync) {
        SyncRunCard(
            busy = sync.busy,
            connected = sync.connected,
            paused = vaultSync.paused,
            progress = sync.progress,
            onSync = { controller.syncNow() },
            onStop = { controller.cancelSync() },
        )
    }

    SettingsGroup(strings.syncGroupConnection) {
        SettingsInfoRow(
            strings.syncStatus,
            when {
                sync.busy -> when {
                    sync.progressTotal > 0 -> "${sync.progressDone}/${sync.progressTotal}"
                    sync.localFiles > 0 -> "${sync.localFiles}"
                    else -> strings.syncingLabel
                }
                vaultSync.paused -> strings.syncPaused
                sync.connected -> strings.syncConnected
                else -> strings.syncNotConnected
            },
            detail = if (sync.busy) strings.syncingLabel else sync.accountName,
        )
        SettingsInfoRow(
            strings.syncRemoteFolder,
            controller.syncRemoteFolder(),
            detail = strings.syncRemoteFolderDetail,
        )
        SettingsInfoRow(
            strings.syncFiles,
            if (sync.localFiles == 0 && sync.remoteFiles == 0) {
                "—"
            } else {
                "${sync.localFiles} ${strings.syncLocalLabel} · ${sync.remoteFiles} ${strings.syncRemoteLabel}"
            },
        )
        SettingsInfoRow(
            strings.syncToSync,
            if (sync.planned == 0) "—" else sync.planned.toString(),
        )
        SettingsInfoRow(
            strings.syncLastSync,
            if (sync.lastSync > 0) {
                formatLocalizedDateTime(
                    millis = sync.lastSync,
                    dateFormat = state.settings.dailyNotes.dateFormat,
                    timePattern = appTimePattern,
                    locale = appLocale,
                    zoneId = appZoneId,
                )
            } else {
                strings.never
            },
            showDivider = sync.message.isNotBlank(),
        )
        if (sync.message.isNotBlank()) {
            SettingsInfoRow(strings.syncLastResult, sync.message, showDivider = false, multiline = true)
        }
    }

    SettingsGroup(strings.syncGroupAccount) {
        if (sync.connected) {
            SettingsActionRow(
                title = strings.syncDisconnectTitle,
                description = strings.syncDisconnectDesc,
                enabled = !sync.busy,
                onClick = { controller.disconnectDropbox() },
                showDivider = false,
            )
        } else {
            SettingsActionRow(
                title = strings.syncConnectTitle,
                description = strings.syncConnectDesc,
                enabled = !sync.busy,
                onClick = { controller.connectDropbox() },
                showDivider = false,
            )
        }
    }

    if (!sync.connected) {
        SettingsGroup(strings.syncGroupSetup) {
            SettingsTextFieldRow(
                title = strings.syncAppKeyTitle,
                description = strings.syncAppKeyDesc,
                value = sync.clientId,
                placeholder = strings.syncAppKeyTitle,
                onValueChange = controller::updateSyncClientId,
                showDivider = false,
            )
        }
    }

    SettingsGroup(strings.syncGroupAutomatic) {
        SettingsSwitchRow(
            title = strings.syncOnOpenTitle,
            description = strings.syncOnOpenDesc,
            checked = sync.autoSync,
            onChange = controller::setAutoSync,
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.syncPauseTitle,
            description = strings.syncPauseDesc,
            checked = vaultSync.paused,
            onChange = controller::setSyncPaused,
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.syncPreventSleepTitle,
            description = strings.syncPreventSleepDesc,
            checked = vaultSync.preventSleep,
            onChange = controller::setPreventSleep,
            showDivider = false,
        )
    }

    SettingsGroup(strings.syncGroupSelective) {
        SettingsSwitchRow(
            title = strings.syncNotesTitle,
            description = strings.syncNotesDesc,
            checked = true,
            onChange = {},
            enabled = false,
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.syncImagesTitle,
            description = "PNG, JPEG, GIF, WebP, SVG",
            checked = vaultSync.allowImages,
            onChange = { controller.setSyncCategory(SyncFileCategory.Images, it) },
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.syncAudioTitle,
            description = "MP3, WAV, FLAC, OGG, M4A",
            checked = vaultSync.allowAudio,
            onChange = { controller.setSyncCategory(SyncFileCategory.Audio, it) },
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.syncVideoTitle,
            description = "MP4, MOV, WebM, MKV",
            checked = vaultSync.allowVideo,
            onChange = { controller.setSyncCategory(SyncFileCategory.Video, it) },
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.syncPdfsTitle,
            description = strings.syncPdfsDesc,
            checked = vaultSync.allowPdf,
            onChange = { controller.setSyncCategory(SyncFileCategory.Pdf, it) },
            showDivider = true,
        )
        SettingsSwitchRow(
            title = strings.syncOtherTitle,
            description = strings.syncOtherDesc,
            checked = vaultSync.allowOther,
            onChange = { controller.setSyncCategory(SyncFileCategory.Other, it) },
            showDivider = false,
        )
    }

    SettingsGroup(strings.syncGroupExcluded) {
        SettingsFolderEditor(
            folders = vaultSync.excludedFolders,
            onAdd = controller::addSyncExcludedFolder,
            onRemove = controller::removeSyncExcludedFolder,
        )
    }

    SettingsGroup(strings.syncGroupAdvanced) {
        SettingsTextFieldRow(
            title = strings.syncDeviceNameTitle,
            description = strings.syncDeviceNameDesc,
            value = vaultSync.deviceName,
            placeholder = strings.syncDevicePlaceholder,
            onValueChange = controller::setSyncDeviceName,
            showDivider = true,
        )
        SettingsInfoRow(
            strings.syncConflictTitle,
            strings.syncConflictValue,
            detail = strings.syncConflictDetail,
        )
        SettingsInfoRow(
            strings.syncHistoryTitle,
            "Dropbox",
            detail = strings.syncHistoryDetail,
        )
        SettingsInfoRow(
            strings.syncDeletedTitle,
            "Dropbox",
            detail = strings.syncDeletedDetail,
        )
        SettingsInfoRow(
            strings.syncSizeTitle,
            "Dropbox",
            detail = strings.syncSizeDetail,
            showDivider = false,
        )
    }

    SettingsGroup(strings.syncGroupVaultConfig) {
        SettingsInfoRow(
            strings.syncAppSettingsTitle,
            strings.syncLocalOnly,
            detail = strings.syncAppSettingsDetail,
            showDivider = false,
        )
    }
}

/**
 * The manual sync control and its progress share one fixed-height card. The
 * progress slot exists in both states, so starting or stopping a pass never
 * moves the rest of the settings page.
 */
@Composable
private fun SyncRunCard(
    busy: Boolean,
    connected: Boolean,
    paused: Boolean,
    progress: String,
    onSync: () -> Unit,
    onStop: () -> Unit,
) {
    val strings = LocalAppStrings.current
    val enabled = busy || (connected && !paused)
    val title = if (busy) strings.syncStopTitle else strings.syncNowTitle
    val description = when {
        busy -> progress.ifBlank { strings.syncWorking }
        paused -> strings.syncPausedDesc
        !connected -> strings.syncConnectFirst
        else -> strings.syncRunNowDesc
    }
    val accent = when {
        busy -> MaterialTheme.colorScheme.error
        enabled -> MaterialTheme.colorScheme.primary
        else -> MaterialTheme.colorScheme.onSurfaceVariant
    }
    Column(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 76.dp)
            .alpha(if (enabled) 1f else 0.5f)
            .clickable(enabled = enabled) { if (busy) onStop() else onSync() }
            .padding(horizontal = 16.dp, vertical = 14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(
                    title,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    color = accent,
                )
                Text(
                    description,
                    modifier = Modifier.padding(top = 2.dp),
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.width(12.dp))
            Icon(
                if (busy) Icons.Default.Close else Icons.Default.Refresh,
                contentDescription = if (busy) "Stop sync" else "Sync now",
                modifier = Modifier.size(22.dp),
                tint = accent,
            )
        }
        Spacer(Modifier.height(10.dp))
        Box(
            Modifier
                .fillMaxWidth()
                .height(4.dp),
        ) {
            if (busy) {
                LinearProgressIndicator(Modifier.fillMaxSize())
            }
        }
    }
}

@Composable
private fun SettingsTextFieldRow(
    title: String,
    description: String,
    value: String,
    placeholder: String,
    onValueChange: (String) -> Unit,
    showDivider: Boolean,
) {
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Text(title, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        if (description.isNotBlank()) {
            Text(
                description,
                modifier = Modifier.padding(top = 2.dp),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        OutlinedTextField(
            value = value,
            onValueChange = onValueChange,
            placeholder = { Text(placeholder, fontSize = 13.sp) },
            singleLine = true,
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 8.dp),
        )
    }
    if (showDivider) {
        HorizontalDivider(
            modifier = Modifier.padding(start = 16.dp),
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
        )
    }
}

@Composable
private fun SettingsFolderEditor(
    folders: List<String>,
    onAdd: (String) -> Unit,
    onRemove: (String) -> Unit,
) {
    var draft by remember { mutableStateOf("") }
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                placeholder = { Text("folder/path", fontSize = 13.sp) },
                singleLine = true,
                modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(8.dp))
            IconButton(
                onClick = {
                    if (draft.isNotBlank()) {
                        onAdd(draft)
                        draft = ""
                    }
                },
                enabled = draft.isNotBlank(),
                modifier = Modifier.size(44.dp),
            ) {
                Icon(
                    Icons.Default.Add,
                    contentDescription = LocalAppStrings.current.excludedAdd,
                    modifier = Modifier.size(20.dp),
                )
            }
        }
        if (folders.isNotEmpty()) {
            HorizontalDivider(
                modifier = Modifier.padding(start = 16.dp),
                color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
            )
        }
        if (folders.isEmpty()) {
            Text(
                LocalAppStrings.current.excludedEmpty,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else {
            folders.forEachIndexed { index, folder ->
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 44.dp)
                        .padding(start = 16.dp, end = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(folder, modifier = Modifier.weight(1f), fontSize = 13.sp)
                    IconButton(
                        onClick = { onRemove(folder) },
                        modifier = Modifier.size(40.dp),
                    ) {
                        Icon(
                            Icons.Default.Close,
                            contentDescription = "${LocalAppStrings.current.excludedRemovePrefix} $folder",
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
                if (index != folders.lastIndex) {
                    HorizontalDivider(
                        modifier = Modifier.padding(start = 16.dp),
                        color = MaterialTheme.colorScheme.outline.copy(alpha = 0.5f),
                    )
                }
            }
        }
    }
}

private fun syncSubtitle(
    state: UiState,
    strings: AppStrings,
    timePattern: String,
    locale: Locale,
    zoneId: java.time.ZoneId,
): String {
    val sync = state.sync
    return when {
        sync.busy -> when {
            sync.progressKind == SyncProgressKind.ReadingLocal && sync.progressTotal > 0 ->
                "${strings.readingLocalFiles} ${sync.progressDone}/${sync.progressTotal}"
            sync.progressKind == SyncProgressKind.Transferring && sync.progressTotal > 0 ->
                "${strings.syncingCloudFiles} ${sync.progressDone}/${sync.progressTotal}"
            else -> strings.syncingLabel
        }
        sync.connected && sync.lastSync > 0 ->
            "${strings.syncedPrefix} ${
                formatLocalizedSyncStamp(
                    millis = sync.lastSync,
                    dateFormat = state.settings.dailyNotes.format,
                    timePattern = timePattern,
                    locale = locale,
                    zoneId = zoneId,
                    yesterdayLabel = strings.yesterdayLabel,
                )
            }"
        sync.connected -> strings.dropboxConnected
        state.vaultKind == "saf" -> strings.safVault
        else -> "Vibecodium"
    }
}

@Composable
private fun AttachmentViewer(state: UiState, controller: VibecodiumController, modifier: Modifier) {
    val path = state.viewerPath ?: return
    val bytes by produceState<ByteArray?>(initialValue = null, key1 = path) {
        value = controller.loadFile(path)
    }
    Surface(modifier = modifier, color = Color.Black) {
        Box(Modifier.fillMaxSize()) {
            val data = bytes
            if (data == null) {
                Text(
                    "Cannot load ${path.substringAfterLast('/')}",
                    color = Color.White,
                    modifier = Modifier.align(Alignment.Center),
                )
            } else {
                val bitmap = remember(data) {
                    BitmapFactory.decodeByteArray(data, 0, data.size)
                }
                if (bitmap == null) {
                    Text(
                        "Unsupported image: ${path.substringAfterLast('/')}",
                        color = Color.White,
                        modifier = Modifier.align(Alignment.Center),
                    )
                } else {
                    Image(
                        bitmap = bitmap.asImageBitmap(),
                        contentDescription = path,
                        modifier = Modifier.fillMaxSize().padding(8.dp),
                        contentScale = ContentScale.Fit,
                    )
                }
            }
            IconButton(
                onClick = { controller.closeAttachment() },
                modifier = Modifier.align(Alignment.TopEnd).padding(8.dp),
            ) {
                Icon(
                    Icons.Default.Close,
                    contentDescription = LocalAppStrings.current.close,
                    tint = Color.White,
                    modifier = Modifier.size(24.dp),
                )
            }
        }
    }
}

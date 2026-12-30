package md.vibecodium.mobile.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import md.vibecodium.mobile.AppSettings
import md.vibecodium.mobile.AppSettingsJson
import md.vibecodium.mobile.FilePreviewUiState
import md.vibecodium.mobile.HeadingsSettings
import md.vibecodium.mobile.LocalAppStrings
import md.vibecodium.mobile.NativeEditorView
import md.vibecodium.mobile.SelectionToolbarState
import md.vibecodium.mobile.VibecodiumController
import kotlin.math.roundToInt

/** `lucide-external-link`, the card's "open in the editor" action. */
private val PreviewOpenIcon: ImageVector = ImageVector.Builder(
    name = "preview-open",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(15f, 3f)
        lineTo(21f, 3f)
        lineTo(21f, 9f)
        moveTo(10f, 14f)
        lineTo(21f, 3f)
        moveTo(18f, 13f)
        lineTo(18f, 19f)
        curveTo(18f, 20.1f, 17.1f, 21f, 16f, 21f)
        lineTo(5f, 21f)
        curveTo(3.9f, 21f, 3f, 20.1f, 3f, 19f)
        lineTo(3f, 8f)
        curveTo(3f, 6.9f, 3.9f, 6f, 5f, 6f)
        lineTo(11f, 6f)
    }
}.build()

/** Same compact scale the calendar card uses for its preview. */
private const val FILE_PREVIEW_FONT_SCALE = 0.78f

/**
 * Preview cards shrink headings a bit more than the body: at the compact
 * scale they still read as titles but no longer tower over the text.
 */
private const val PREVIEW_HEADING_SCALE = 0.9f

/**
 * Read-only card shown below the explorer tree. It mirrors the calendar preview
 * card: a slim header with the note name and an "open in the editor" action,
 * and the same native read-only markdown renderer as its body.
 */
@Composable
internal fun FilePreviewCard(
    preview: FilePreviewUiState,
    settings: AppSettings,
    controller: VibecodiumController,
    empty: Boolean = false,
    resizeFrozen: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val palette = LocalVibecodiumPalette.current
    val strings = LocalAppStrings.current
    val path = preview.path
    val isImage = preview.image
    val title = path?.let { file ->
        val name = file.substringAfterLast('/')
        if (isImage) name else name.substringBeforeLast('.').ifBlank { name }
    } ?: strings.previewNoNoteSelected
    val open: (String) -> Unit = { file ->
        if (isImage) controller.openAttachment(file) else controller.openNote(file)
    }
    val fontDp = (settings.editorFontDp * FILE_PREVIEW_FONT_SCALE).coerceIn(8f, 24f)
    val lineDp = AppSettingsJson.editorLineDp(fontDp)
    val codeDp = (settings.codeFontDp * FILE_PREVIEW_FONT_SCALE).coerceIn(7f, 24f)

    Column(
        modifier
            .clip(RoundedCornerShape(10.dp))
            .background(palette.background)
            .border(1.dp, palette.outline.copy(alpha = 0.5f), RoundedCornerShape(10.dp)),
    ) {
      Column(
          Modifier
              .fillMaxSize()
              .alpha(if (empty) 0f else 1f),
      ) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(38.dp)
                .background(palette.backgroundAlt)
                .padding(start = 10.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(6.dp))
                    .then(
                        if (path != null) {
                            Modifier.clickable { open(path) }
                        } else {
                            Modifier
                        },
                    )
                    .padding(vertical = 4.dp, horizontal = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    FileTextIcon,
                    contentDescription = null,
                    modifier = Modifier.size(14.dp),
                    tint = palette.textMuted,
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    title,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = palette.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (path != null) {
                IconButton(
                    onClick = { open(path) },
                    modifier = Modifier.size(28.dp),
                ) {
                    Icon(
                        PreviewOpenIcon,
                        contentDescription = strings.previewOpenNote,
                        modifier = Modifier.size(14.dp),
                        tint = palette.textMuted,
                    )
                }
            }
        }
        HorizontalDivider(color = palette.outline.copy(alpha = 0.35f))

        if (isImage && path != null) {
            ImagePreviewBody(
                path = path,
                controller = controller,
                modifier = Modifier.weight(1f).fillMaxWidth(),
            )
        } else {
            NotePreviewBody(
                text = preview.text,
                path = path.orEmpty(),
                loading = preview.loading,
                fontDp = fontDp,
                lineDp = lineDp,
                codeDp = codeDp,
                settings = settings,
                controller = controller,
                resizeFrozen = resizeFrozen,
                modifier = Modifier.weight(1f).fillMaxWidth(),
            )
        }
      }
    }
}

/**
 * Image body of the preview card: the same vault bytes the full-screen viewer
 * decodes, fitted into the card.
 */
@Composable
private fun ImagePreviewBody(
    path: String,
    controller: VibecodiumController,
    modifier: Modifier = Modifier,
) {
    val palette = LocalVibecodiumPalette.current
    val strings = LocalAppStrings.current
    var loaded by remember(path) { mutableStateOf(false) }
    val bytes by produceState<ByteArray?>(initialValue = null, key1 = path) {
        value = controller.loadFile(path)
        loaded = true
    }
    Box(modifier.clipToBounds(), contentAlignment = Alignment.Center) {
        val data = bytes
        when {
            !loaded -> CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
            data == null -> Text(
                "${strings.previewCannotLoadPrefix} ${path.substringAfterLast('/')}",
                fontSize = 12.sp,
                color = palette.textMuted,
            )
            else -> {
                val bitmap = remember(data) {
                    BitmapFactory.decodeByteArray(data, 0, data.size)
                }
                if (bitmap == null) {
                    Text(
                        "${strings.previewUnsupportedImagePrefix} ${path.substringAfterLast('/')}",
                        fontSize = 12.sp,
                        color = palette.textMuted,
                    )
                } else {
                    Image(
                        bitmap = bitmap.asImageBitmap(),
                        contentDescription = path,
                        modifier = Modifier.fillMaxSize().padding(6.dp),
                        contentScale = ContentScale.Fit,
                    )
                }
            }
        }
    }
}

/** Heading styles scaled down for the compact preview cards. */
private fun previewHeadings(settings: AppSettings): HeadingsSettings {
    var headings = settings.headings
    for (level in 1..6) {
        val style = settings.headings.style(level)
        headings = headings.with(
            level,
            style.copy(
                fontSize = (style.fontSize * PREVIEW_HEADING_SCALE).roundToInt().coerceAtLeast(1),
            ),
        )
    }
    return headings
}

/**
 * Read-only markdown body shared by the calendar and explorer preview cards.
 * The note text is laid out by the native editor in preview mode, so a card
 * never carries a second renderer.
 */
@Composable
internal fun NotePreviewBody(
    text: String,
    path: String,
    loading: Boolean,
    fontDp: Float,
    lineDp: Float,
    codeDp: Float,
    settings: AppSettings,
    controller: VibecodiumController,
    resizeFrozen: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val palette = LocalVibecodiumPalette.current
    val density = LocalDensity.current
    val topInsetPx = with(density) { 4.dp.toPx() }
    val bottomInsetPx = with(density) { 6.dp.toPx() }
    val headings = remember(settings.headings) { previewHeadings(settings) }
    val currentPath by rememberUpdatedState(path)
    var previewView by remember { mutableStateOf<NativeEditorView?>(null) }
    val selectionToolbar = remember { mutableStateOf<SelectionToolbarState?>(null) }

    Box(modifier.clipToBounds()) {
        if (text.isBlank()) {
            Box(
                Modifier.fillMaxSize().padding(12.dp),
                contentAlignment = Alignment.TopStart,
            ) {
                if (!loading) {
                    Text(
                        LocalAppStrings.current.previewEmptyNote,
                        fontSize = 12.sp,
                        color = palette.textMuted,
                    )
                }
            }
        } else {
            AndroidView(
                factory = { context ->
                    NativeEditorView(
                        context = context,
                        onTextChanged = { text, _ ->
                            controller.applyPreviewText(currentPath, text)
                        },
                        idleBottomInsetPx = bottomInsetPx,
                        readOnly = true,
                        onPropertiesCollapsedChanged = { collapsed ->
                            controller.setPropertiesCollapsed(collapsed)
                        },
                        onOpenLink = { target ->
                            resolveNoteLink(target, controller.state.notes)?.let { path ->
                                controller.previewFile(path)
                            }
                        },
                    ).apply {
                        setEditorBackground(palette.background.toArgb())
                        setShowGutter(false)
                        setEditorPreview(true)
                        setEditorCurrentLineHighlight(false)
                        setEditorGutterWrappedLineHighlight(false)
                        setTopInset(topInsetPx)
                        setBottomInset(bottomInsetPx)
                    }.also { view ->
                        previewView = view
                        view.setOnSelectionToolbarChange { selectionToolbar.value = it }
                    }
                },
                modifier = Modifier.fillMaxSize(),
                onRelease = { view ->
                    view.setOnSelectionToolbarChange(null)
                    if (previewView === view) previewView = null
                    selectionToolbar.value = null
                },
                update = { view ->
                    previewView = view
                    view.setOnSelectionToolbarChange { selectionToolbar.value = it }
                    view.setResizeFrozen(resizeFrozen)
                    view.setEditorBackground(palette.background.toArgb())
                    view.setShowGutter(false)
                    view.setEditorPreview(true)
                    view.setEditorCurrentLineHighlight(false)
                    view.setEditorGutterWrappedLineHighlight(false)
                    view.setTopInset(topInsetPx)
                    view.setBottomInset(bottomInsetPx)
                    view.setEditorFont(fontDp, lineDp)
                    view.setEditorCodeFont(codeDp)
                    view.setEditorFonts(settings.textFontFace, settings.codeFontFace)
                    view.setEditorHeadings(headings)
                    if (!loading) {
                        view.setEditor(
                            text,
                            0,
                            null,
                            path,
                            controller.propertiesCollapsed(),
                        )
                    }
                },
            )
        }
        EditorContextOverlay(
            state = selectionToolbar,
            topBoundaryPx = 0f,
            onDismiss = { previewView?.dismissSelectionToolbar() },
            onAction = { previewView?.applyFormatting(it) },
            onCut = { previewView?.cutSelectionToClipboard() },
            onCopy = { previewView?.copySelectionToClipboard() },
            onPaste = { previewView?.pasteFromClipboard() },
            onSelectAll = { previewView?.selectAllText() },
        )
    }
}

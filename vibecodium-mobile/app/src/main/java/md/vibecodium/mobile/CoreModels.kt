package md.vibecodium.mobile

import org.json.JSONArray
import org.json.JSONObject

data class NoteItem(
    val path: String,
    val name: String,
    val basename: String,
    val extension: String,
)

/** One highlighted span inside a search snippet (UTF-16 offsets, end exclusive). */
data class MatchRange(val start: Int, val end: Int)

/** One matching line in one file, with context and highlight spans. */
data class SearchMatch(
    val line: Int,
    /** Absolute UTF-16 offset in the note, used to reveal the match. */
    val offset: Int,
    /** Length of the first match in UTF-16 units. */
    val length: Int,
    val snippet: String,
    val ranges: List<MatchRange>,
)

/** All search matches for one file; the UI renders these as a collapsible group. */
data class SearchFileResult(
    val path: String,
    val name: String,
    val score: Float = 0f,
    val nameMatch: Boolean = false,
    val matches: List<SearchMatch> = emptyList(),
) {
    /** Badge count: merged content ranges, excluding a filename-only hit. */
    val matchCount: Int get() = matches.sumOf { it.ranges.size }
}

/** One in-page find match, in UTF-16 offsets of the open note. */
data class FindMatch(val start: Int, val end: Int, val line: Int)

/** State of the in-page find/replace bar. */
data class FindUiState(
    val open: Boolean = false,
    val query: String = "",
    val replace: String = "",
    val replaceOpen: Boolean = false,
    val caseSensitive: Boolean = false,
    val wholeWord: Boolean = false,
    val matches: List<FindMatch> = emptyList(),
    /** -1 when the query has no matches. */
    val active: Int = -1,
    val truncated: Boolean = false,
    val scanning: Boolean = false,
)

/** One ranked path from the search index, before its body is verified. */
data class SearchCandidate(
    val path: String,
    val name: String,
    val score: Float,
    val count: Int,
)

/** Raw located match from Rust; offsets are char-based until SearchIndex maps them. */
data class LocatedMatch(
    val line: Int,
    val column: Int,
    val length: Int,
    val snippet: String,
    val ranges: List<MatchRange>,
)

data class Heading(val level: Int, val text: String, val line: Int)

data class MarkdownSpan(
    val kind: String,
    /** Char offsets relative to [MarkdownLine.content]. */
    val start: Int,
    val end: Int,
    /** School-parsing line: solid, double, wavy, dotted, dashdot or none. */
    val lineStyle: String? = null,
    /** Explicit `{line/text}` colours of a grammar member, 0xRRGGBB. */
    val lineColor: Int? = null,
    val textColor: Int? = null,
)

/** One source line classified by the shared Rust markdown engine. */
data class MarkdownLine(
    val raw: String,
    val kind: String,
    val level: Int = 0,
    val indent: Int = 0,
    val marker: String = "",
    val content: String = "",
    val checked: Boolean? = null,
    val num: String? = null,
    val language: String? = null,
    val isOpening: Boolean? = null,
    val blockId: Int? = null,
    val callout: String? = null,
    val prefixChars: Int = 0,
    val spans: List<MarkdownSpan> = emptyList(),
    val cells: List<String> = emptyList(),
    val target: String? = null,
    val alt: String? = null,
)

data class DocStats(val lines: Int, val words: Int, val chars: Int)

/**
 * Above this size the source view opens without live markdown spans; the
 * preview builds them only when the user explicitly asks for it.
 */
const val LIVE_MODEL_CHAR_LIMIT = 120_000
const val LIVE_MODEL_LINE_LIMIT = 4_000

/** One-shot result of opening a note: stats, outline and the shared line model. */
data class MarkdownAnalysis(
    val stats: DocStats,
    val headings: List<Heading>,
    val lines: List<MarkdownLine>,
)

data class ExplorerEntry(
    val path: String,
    val name: String,
    val isNote: Boolean,
    val extension: String,
    val isCode: Boolean = false,
)

data class OpenVaultInfo(val name: String, val root: String, val notes: Int)

data class Tab(
    val path: String,
    val title: String,
    val text: String,
    val dirty: Boolean = false,
    val selection: Int = 0,
    /** Null for markdown notes; a language id for code files. */
    val language: String? = null,
    /** Source/Reading is remembered per tab, like Obsidian leaves. */
    val mode: EditorMode = EditorMode.Source,
    /** SAF document URI, persisted so a tab reopens without walking the tree. */
    val uri: String? = null,
    val isLoaded: Boolean = true,
)

enum class Drawer { Left, Right }

enum class DrawerMode { Files, Search, Bookmarks, Recent, Calendar }

/** A folder of favourite notes inside the Bookmarks panel. */
data class BookmarkGroup(val title: String, val paths: List<String> = emptyList())

/**
 * Bookmarks are a root list plus named groups, like the desktop client's
 * bookmark groups. A path lives in exactly one place.
 */
data class Bookmarks(
    val root: List<String> = emptyList(),
    val groups: List<BookmarkGroup> = emptyList(),
) {
    val allPaths: Set<String>
        get() = buildSet {
            addAll(root)
            for (group in groups) addAll(group.paths)
        }

    fun contains(path: String): Boolean =
        path in root || groups.any { path in it.paths }

    fun groupIndexOf(path: String): Int? =
        groups.indexOfFirst { path in it.paths }.takeIf { it >= 0 }

    /** Removes [path] from the root list and from every group. */
    fun without(path: String): Bookmarks = copy(
        root = root.filterNot { it == path },
        groups = groups.map { group ->
            if (path in group.paths) {
                group.copy(paths = group.paths.filterNot { it == path })
            } else {
                group
            }
        },
    )

    /** Moves [path] into [groupIndex], or back to the root when it is null. */
    fun addingTo(path: String, groupIndex: Int?): Bookmarks {
        val cleared = without(path)
        if (groupIndex == null || groupIndex !in cleared.groups.indices) {
            return cleared.copy(root = cleared.root + path)
        }
        return cleared.copy(
            groups = cleared.groups.mapIndexed { index, group ->
                if (index == groupIndex) group.copy(paths = group.paths + path) else group
            },
        )
    }

    fun renaming(oldPath: String, newPath: String): Bookmarks = copy(
        root = root.map { if (it == oldPath) newPath else it }.distinct(),
        groups = groups.map { group ->
            group.copy(
                paths = group.paths.map { if (it == oldPath) newPath else it }.distinct(),
            )
        },
    )

    fun renamingTree(oldPath: String, newPath: String): Bookmarks = copy(
        root = root.map { renamePathUnder(it, oldPath, newPath) }.distinct(),
        groups = groups.map { group ->
            group.copy(
                paths = group.paths.map { renamePathUnder(it, oldPath, newPath) }.distinct(),
            )
        },
    )

    fun removingTree(path: String): Bookmarks = copy(
        root = root.filterNot { it == path || it.startsWith("$path/") },
        groups = groups.map { group ->
            group.copy(
                paths = group.paths.filterNot { it == path || it.startsWith("$path/") },
            )
        },
    )

    /** Drops everything that is no longer present after a sync refresh. */
    fun keepingPaths(keep: Set<String>): Bookmarks = copy(
        root = root.filter { it in keep },
        groups = groups.map { group -> group.copy(paths = group.paths.filter { it in keep }) },
    )
}

enum class CalendarViewMode { Day, Month, Year }

data class CalendarUiState(
    val view: CalendarViewMode = CalendarViewMode.Day,
    val currentYear: Int = java.time.LocalDate.now().year,
    val currentMonth: Int = java.time.LocalDate.now().monthValue,
    val selectedDate: java.time.LocalDate? = java.time.LocalDate.now(),
    val previewNoteIndex: Int = 0,
    val yearPages: List<List<Int>> = buildYearPages(java.time.LocalDate.now().year),
    val yearPage: Int = findYearPage(
        buildYearPages(java.time.LocalDate.now().year),
        java.time.LocalDate.now().year,
    ),
    val previewPath: String? = null,
    val previewText: String = "",
    val previewLoading: Boolean = false,
) {
    val hasPrevYearPage: Boolean get() = yearPage > 0
    val hasNextYearPage: Boolean get() = yearPage + 1 < yearPages.size
    fun yearsOnPage(): List<Int> = yearPages.getOrElse(yearPage) { emptyList() }
}

/**
 * Explorer preview card: the note shown below the file tree and its text.
 * [enabled] is the eye-button mode; the feature switch itself lives in
 * [AppSettings.filePreview].
 */
data class FilePreviewUiState(
    val enabled: Boolean = false,
    val path: String? = null,
    val text: String = "",
    val loading: Boolean = false,
    /** The card shows an image file instead of markdown text. */
    val image: Boolean = false,
)

/**
 * One inline property field: the rect the canvas painted and the text it
 * showed. Compose places a text field over exactly this spot while editing.
 * [index] is -1 for a not-yet-inserted property.
 */
data class PropertyInlineUi(
    val index: Int,
    val isNew: Boolean,
    val field: String,
    val type: String,
    val items: List<String>,
    val tag: Boolean,
    val reserved: Boolean,
    val assigned: Boolean,
    val warning: Boolean,
    val key: String,
    val value: String,
    val text: String,
    val x: Float,
    val y: Float,
    val width: Float,
    val height: Float,
    val fontPx: Float,
    val cardRgb: Int,
    /** Bumped when a suggestion replaces the text. */
    val revision: Int = 0,
)

/** Long-pressed property row: its text and the anchored context menu rect. */
data class PropertyContextUi(
    val index: Int,
    val key: String,
    val value: String,
    val type: String,
    val assigned: Boolean,
    val warning: Boolean,
    val checked: Boolean,
    val reserved: Boolean,
    val x: Float,
    val y: Float,
    val width: Float,
    val height: Float,
    val fontPx: Float,
    val cardRgb: Int,
)

/** Anchor and current type for the Obsidian-style property type menu. */
data class PropertyTypeMenuUi(
    val index: Int,
    val type: String,
    val inferred: String,
    val reserved: Boolean,
    val assigned: Boolean,
    val warning: Boolean,
    val checked: Boolean,
    val value: String,
    val key: String,
    val x: Float,
    val y: Float,
    val height: Float,
    val fontPx: Float,
    val cardRgb: Int,
)

enum class EditorMode { Source, Preview }

/** Editor font family. [nativeValue] matches the Rust core's `Face` enum. */
enum class EditorFontFace(val nativeValue: Int) {
    System(0),
    Mono(1),
    Serif(2),
    SourceSans3(3),
    Roboto(4),
}

/** Which progress counter the UI should show while a sync is running. */
enum class SyncProgressKind { Preparing, ReadingLocal, Transferring }

data class SyncUiState(
    val connected: Boolean = false,
    val accountName: String = "",
    val clientId: String = "",
    val busy: Boolean = false,
    val progress: String = "",
    val progressKind: SyncProgressKind = SyncProgressKind.Preparing,
    val progressDone: Int = 0,
    val progressTotal: Int = 0,
    val message: String = "",
    val lastSync: Long = 0L,
    val autoSync: Boolean = false,
    val localFiles: Int = 0,
    val remoteFiles: Int = 0,
    val planned: Int = 0,
)

data class UiState(
    val vaultName: String? = null,
    val vaultRoot: String? = null,
    val vaultKind: String? = null,
    val knownVaults: List<KnownVault> = emptyList(),
    val vaultChooserOpen: Boolean = false,
    val templatePickerOpen: Boolean = false,
    val notes: List<NoteItem> = emptyList(),
    val entries: List<ExplorerEntry> = emptyList(),
    /** Prebuilt tree, so opening the Files drawer never rebuilds it. */
    val explorerTree: List<ExplorerNode> = emptyList(),
    val folders: List<String> = emptyList(),
    val collapsedFolders: Set<String> = emptySet(),
    /** Instant file-name filter in the Files drawer. */
    val fileQuery: String = "",
    val tabs: List<Tab> = emptyList(),
    val activeTab: Int = -1,
    val bookmarks: Bookmarks = Bookmarks(),
    /** Bookmark group titles that are currently expanded. */
    val expandedBookmarkGroups: Set<String> = emptySet(),
    val editorMode: EditorMode = EditorMode.Source,
    /** Whether the native editor has undo/redo steps available. */
    val editorCanUndo: Boolean = false,
    val editorCanRedo: Boolean = false,
    val lines: List<MarkdownLine> = emptyList(),
    val markdownText: String = "",
    val drawer: Drawer? = null,
    val drawerMode: DrawerMode = DrawerMode.Files,
    /** Explorer preview card state (below the file tree). */
    val filePreview: FilePreviewUiState = FilePreviewUiState(),
    /** Incremented when the note menu asks for a new property row. */
    val propertyAddRequest: Long = 0L,
    val settingsOpen: Boolean = false,
    /** Section name inside the settings sheet, or null for the root list. */
    val settingsSection: String? = null,
    val settings: AppSettings = AppSettings(),
    /** Resolved Obsidian theme tokens for the current theme selection. */
    val themeDarkPalette: ThemePalette = ThemePalette.defaultDark(),
    val themeLightPalette: ThemePalette = ThemePalette.defaultLight(),
    val themeWarnings: List<String> = emptyList(),
    val installedThemes: List<InstalledTheme> = emptyList(),
    val themeCatalog: List<ThemeEntry> = emptyList(),
    val themeUpdates: Map<String, String> = emptyMap(),
    val themeCatalogLoading: Boolean = false,
    val themeCheckingUpdates: Boolean = false,
    /** Theme name currently being installed/removed. */
    val themeBusy: String? = null,
    val themeError: String? = null,
    val vaultSync: VaultSyncSettings = VaultSyncSettings(),
    val sync: SyncUiState = SyncUiState(),
    val searchQuery: String = "",
    val searchResults: List<SearchFileResult> = emptyList(),
    /** Search files the user folded; paths survive result refreshes. */
    val searchCollapsedPaths: Set<String> = emptySet(),
    val find: FindUiState = FindUiState(),
    val headings: List<Heading> = emptyList(),
    val stats: DocStats = DocStats(0, 0, 0),
    /** Recently opened notes, most recent first, persisted per vault. */
    val recentFiles: List<RecentEntry> = emptyList(),
    /** Recently edited notes, most recent first, persisted per vault. */
    val recentEditedFiles: List<RecentEntry> = emptyList(),
    /** True when the Recent panel shows edited notes instead of opened ones. */
    val recentEditedOnly: Boolean = false,
    val history: List<String> = emptyList(),
    val historyIndex: Int = -1,
    val deletePath: String? = null,
    val viewerPath: String? = null,
    val renamePath: String? = null,
    val renameValue: String = "",
    /** Active tab path being renamed inline inside the header title pill. */
    val titleRenamePath: String? = null,
    val titleRenameValue: String = "",
    /** Explorer row being renamed inline, and its current name. */
    val explorerRenamePath: String? = null,
    val explorerRenameValue: String = "",
    val explorerRenameFolder: Boolean = false,
    /** Note to open once its inline rename commits; created from the row menu. */
    val openAfterRenamePath: String? = null,
    /** Explorer row whose action menu is open. */
    val explorerMenuPath: String? = null,
    /** Explorer row waiting for a destination folder for the move action. */
    val movePath: String? = null,
    val loading: Boolean = false,
    /** True from process start until the vault and saved tabs are ready. */
    val booting: Boolean = false,
    val focusRequestId: Long = 0L,
    val calendar: CalendarUiState = CalendarUiState(),
    val message: String? = null,
)

/** Parses the JSON envelopes produced by `vibecodium-core`. */
object CoreJson {
    private fun envelope(raw: String): JSONObject {
        val objectValue = JSONObject(raw)
        if (!objectValue.optBoolean("ok")) {
            throw IllegalStateException(objectValue.optString("error", "core error"))
        }
        return objectValue
    }

    fun data(raw: String): JSONObject = envelope(raw).getJSONObject("data")

    fun openInfo(raw: String): OpenVaultInfo {
        val value = data(raw)
        return OpenVaultInfo(
            name = value.optString("name", "Vault"),
            root = value.optString("root"),
            notes = value.optInt("notes"),
        )
    }

    fun notes(raw: String): List<NoteItem> {
        val array = data(raw).optJSONArray("notes") ?: JSONArray()
        return List(array.length()) { index ->
            val value = array.getJSONObject(index)
            NoteItem(
                path = value.optString("path"),
                name = value.optString("name"),
                basename = value.optString("basename"),
                extension = value.optString("extension"),
            )
        }
    }

    fun noteText(raw: String): String = data(raw).optString("text")

    /** Ranked paths from the search index (BM25F order). */
    fun searchCandidates(raw: String): List<SearchCandidate> {
        val array = data(raw).optJSONArray("matches") ?: JSONArray()
        return List(array.length()) { index ->
            val value = array.getJSONObject(index)
            SearchCandidate(
                path = value.optString("path"),
                name = value.optString("name"),
                score = value.optDouble("score", 0.0).toFloat(),
                count = value.optInt("count", 0),
            )
        }
    }

    /** All matching lines resolved against one candidate body. */
    fun searchLocatedAll(raw: String): List<LocatedMatch> {
        val array = data(raw).optJSONArray("matches") ?: JSONArray()
        return List(array.length()) { index ->
            val value = array.getJSONObject(index)
            val rawRanges = value.optJSONArray("ranges") ?: JSONArray()
            val ranges = List(rawRanges.length()) { rangeIndex ->
                val range = rawRanges.getJSONArray(rangeIndex)
                MatchRange(
                    start = range.optInt(0),
                    end = range.optInt(1),
                )
            }
            LocatedMatch(
                line = value.optInt("line", 0),
                column = value.optInt("column", 0),
                length = value.optInt("length", 0),
                snippet = value.optString("snippet"),
                ranges = ranges,
            )
        }
    }

    /**
     * Stamps restored from an index snapshot: `path -> (mtime, size)`.
     * Null when no snapshot could be loaded (missing or stale format).
     */
    fun indexFingerprints(raw: String): Map<String, LongArray>? {
        val value = data(raw)
        if (!value.optBoolean("restored")) return null
        val array = value.optJSONArray("fingerprints") ?: JSONArray()
        val stamps = HashMap<String, LongArray>(array.length())
        for (index in 0 until array.length()) {
            val item = array.getJSONObject(index)
            stamps[item.optString("path")] =
                longArrayOf(item.optLong("mtime"), item.optLong("len"))
        }
        return stamps
    }

    fun headings(raw: String): List<Heading> = headings(data(raw))

    fun stats(raw: String): DocStats = stats(data(raw))

    fun markdown(raw: String): List<MarkdownLine> = markdownLines(data(raw))

    fun analyze(raw: String): MarkdownAnalysis {
        val value = data(raw)
        return MarkdownAnalysis(
            stats = stats(value.getJSONObject("stats")),
            headings = headings(value),
            lines = markdownLines(value),
        )
    }

    private fun headings(value: JSONObject): List<Heading> {
        val array = value.optJSONArray("headings") ?: JSONArray()
        return List(array.length()) { index ->
            val heading = array.getJSONObject(index)
            Heading(
                level = heading.optInt("level", 1),
                text = heading.optString("text"),
                line = heading.optInt("line"),
            )
        }
    }

    private fun stats(value: JSONObject): DocStats = DocStats(
        lines = value.optInt("lines"),
        words = value.optInt("words"),
        chars = value.optInt("chars"),
    )

    private fun markdownLines(value: JSONObject): List<MarkdownLine> {
        val array = value.optJSONArray("lines") ?: JSONArray()
        return List(array.length()) { index ->
            val line = array.getJSONObject(index)
            val spansRaw = line.optString("spans")
            val spans = if (spansRaw.isEmpty()) {
                emptyList()
            } else {
                spansRaw.split(';').mapNotNull { token ->
                    val parts = token.split(':')
                    if (parts.size != 3 && parts.size != 6) {
                        null
                    } else {
                        MarkdownSpan(
                            kind = parts[0],
                            start = parts[1].toIntOrNull() ?: 0,
                            end = parts[2].toIntOrNull() ?: 0,
                            lineStyle = parts.getOrNull(3)?.takeUnless { it == "none" },
                            lineColor = parts.getOrNull(4)?.toRgb(),
                            textColor = parts.getOrNull(5)?.toRgb(),
                        )
                    }
                }
            }
            val cellsArray = line.optJSONArray("cells") ?: JSONArray()
            val cells = List(cellsArray.length()) { cellIndex ->
                cellsArray.optString(cellIndex)
            }
            MarkdownLine(
                raw = line.optString("raw"),
                kind = line.optString("kind"),
                level = line.optInt("level"),
                indent = line.optInt("indent"),
                marker = line.optString("marker"),
                content = line.optString("content"),
                checked = if (line.isNull("checked")) null else line.optBoolean("checked"),
                num = nullableString(line, "num"),
                language = nullableString(line, "language"),
                isOpening = if (line.isNull("is_opening")) null else line.optBoolean("is_opening"),
                blockId = if (line.isNull("block_id")) null else line.optInt("block_id"),
                callout = nullableString(line, "callout"),
                prefixChars = line.optInt("prefix_chars"),
                spans = spans,
                cells = cells,
                target = nullableString(line, "target"),
                alt = nullableString(line, "alt"),
            )
        }
    }
}

private fun nullableString(value: JSONObject, key: String): String? =
    if (value.isNull(key)) null else value.optString(key).takeIf { it.isNotBlank() }

/** `ff0000` or `-` (unset) from the compact span token. */
private fun String.toRgb(): Int? =
    takeUnless { this == "-" }?.toIntOrNull(16)

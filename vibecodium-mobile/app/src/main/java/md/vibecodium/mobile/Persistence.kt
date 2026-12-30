package md.vibecodium.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.File
import java.io.FileOutputStream
import org.json.JSONArray
import org.json.JSONObject

data class SavedTab(
    val path: String,
    val selection: Int,
    val uri: String? = null,
    val mode: EditorMode = EditorMode.Source,
)

data class SavedTabs(val tabs: List<SavedTab>, val active: Int)

object TabStore {
    fun save(context: Context, key: String, tabs: List<Tab>, active: Int) {
        val array = JSONArray()
        for (tab in tabs) {
            val value = JSONObject()
                .put("path", tab.path)
                .put("selection", tab.selection)
                .put("mode", tab.mode.name)
            tab.uri?.let { value.put("uri", it) }
            array.put(value)
        }
        val root = JSONObject().put("active", active).put("tabs", array)
        prefs(context).edit().putString("tabs:$key", root.toString()).apply()
    }

    fun load(context: Context, key: String): SavedTabs? {
        val raw = prefs(context).getString("tabs:$key", null) ?: return null
        return runCatching {
            val root = JSONObject(raw)
            val array = root.optJSONArray("tabs") ?: JSONArray()
            val tabs = List(array.length()) { index ->
                val value = array.getJSONObject(index)
                SavedTab(
                    path = value.getString("path"),
                    selection = value.optInt("selection", 0),
                    uri = value.optString("uri").takeIf { it.isNotBlank() },
                    mode = runCatching {
                        EditorMode.valueOf(value.optString("mode", EditorMode.Source.name))
                    }.getOrDefault(EditorMode.Source),
                )
            }
            SavedTabs(tabs, root.optInt("active", 0))
        }.getOrNull()
    }

    fun clear(context: Context, key: String) {
        prefs(context).edit().remove("tabs:$key").apply()
    }
}

/**
 * Single-file cache of the last active note body in `cacheDir` so cold start
 * can show the editor immediately without waiting for Android SAF IPC.
 * The real file is always re-verified asynchronously after the first frame.
 */
object ActiveNoteCache {
    private const val FILE_NAME = "active_note_cache.bin"
    private const val MAX_BYTES = 512 * 1024
    private const val SEP = '\u0000'
    private val lock = Any()

    fun save(context: Context, key: String, path: String, text: String) {
        if (key.isEmpty() || path.isEmpty()) return
        val bytes = text.toByteArray(Charsets.UTF_8)
        if (bytes.size > MAX_BYTES) {
            clear(context)
            return
        }
        synchronized(lock) {
            runCatching {
                val target = File(context.cacheDir, FILE_NAME)
                val tmp = File(context.cacheDir, "$FILE_NAME.tmp")
                tmp.writeText("$key$SEP$path$SEP$text", Charsets.UTF_8)
                if (!tmp.renameTo(target)) {
                    target.writeBytes(tmp.readBytes())
                    tmp.delete()
                }
            }
        }
    }

    fun load(context: Context, key: String, path: String): String? {
        if (key.isEmpty() || path.isEmpty()) return null
        synchronized(lock) {
            return runCatching {
                val file = File(context.cacheDir, FILE_NAME)
                if (!file.isFile || file.length() > MAX_BYTES + 4096L) return@runCatching null
                val raw = file.readText(Charsets.UTF_8)
                val first = raw.indexOf(SEP)
                if (first <= 0) return@runCatching null
                val second = raw.indexOf(SEP, first + 1)
                if (second <= first) return@runCatching null
                val cachedKey = raw.substring(0, first)
                val cachedPath = raw.substring(first + 1, second)
                if (cachedKey != key || cachedPath != path) return@runCatching null
                raw.substring(second + 1)
            }.getOrNull()
        }
    }

    fun clear(context: Context) {
        synchronized(lock) {
            runCatching {
                File(context.cacheDir, FILE_NAME).delete()
                File(context.cacheDir, "$FILE_NAME.tmp").delete()
            }
        }
    }
}

/**
 * Single-viewport PNG snapshot of the active editor saved in `cacheDir` during
 * `onStop` so cold start paints the last note immediately on the first shell
 * frame while `TextureView` renders the live surface behind it.
 */
object ColdStartEditorSnapshot {
    private const val IMG_FILE = "active_editor_snapshot.png"
    private const val META_FILE = "active_editor_snapshot.json"
    private const val MAX_IMG_BYTES = 4 * 1024 * 1024
    private val lock = Any()

    data class Meta(
        val vaultKey: String,
        val path: String,
        val textLen: Int,
        val textHash: Int,
        val language: String,
        val preview: Boolean,
        val scrollY: Int,
        val width: Int,
        val height: Int,
        val bgColor: Int,
        val fontDp: Float,
        val codeFontDp: Float,
        val textFace: String,
        val codeFace: String,
        val highlightCurrentLine: Boolean,
        val gutterWrappedLineHighlight: Boolean,
        val propertiesCollapsed: String,
        val headingsHash: Int,
    )

    data class Loaded(val meta: Meta, val bitmap: Bitmap)

    fun saveAsync(context: Context, bitmap: Bitmap, meta: Meta) {
        val appContext = context.applicationContext
        Thread({
            try {
                if (bitmap.isRecycled) return@Thread
                synchronized(lock) {
                    runCatching {
                        val imgTarget = File(appContext.cacheDir, IMG_FILE)
                        val imgTmp = File(appContext.cacheDir, "$IMG_FILE.tmp")
                        FileOutputStream(imgTmp).use { out ->
                            if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) {
                                imgTmp.delete()
                                return@runCatching
                            }
                        }
                        if (imgTmp.length() > MAX_IMG_BYTES) {
                            imgTmp.delete()
                            clearLocked(appContext)
                            return@runCatching
                        }
                        if (!imgTmp.renameTo(imgTarget)) {
                            imgTarget.writeBytes(imgTmp.readBytes())
                            imgTmp.delete()
                        }
                        val json = JSONObject()
                            .put("vaultKey", meta.vaultKey)
                            .put("path", meta.path)
                            .put("textLen", meta.textLen)
                            .put("textHash", meta.textHash)
                            .put("language", meta.language)
                            .put("preview", meta.preview)
                            .put("scrollY", meta.scrollY)
                            .put("width", meta.width)
                            .put("height", meta.height)
                            .put("bgColor", meta.bgColor)
                            .put("fontDp", meta.fontDp.toDouble())
                            .put("codeFontDp", meta.codeFontDp.toDouble())
                            .put("textFace", meta.textFace)
                            .put("codeFace", meta.codeFace)
                            .put("highlightCurrentLine", meta.highlightCurrentLine)
                            .put("gutterWrappedLineHighlight", meta.gutterWrappedLineHighlight)
                            .put("propertiesCollapsed", meta.propertiesCollapsed)
                            .put("headingsHash", meta.headingsHash)
                            .toString()
                        val metaTarget = File(appContext.cacheDir, META_FILE)
                        val metaTmp = File(appContext.cacheDir, "$META_FILE.tmp")
                        metaTmp.writeText(json, Charsets.UTF_8)
                        if (!metaTmp.renameTo(metaTarget)) {
                            metaTarget.writeBytes(metaTmp.readBytes())
                            metaTmp.delete()
                        }
                    }
                }
            } finally {
                if (!bitmap.isRecycled) bitmap.recycle()
            }
        }, "vibecodium-snapshot-save").apply { isDaemon = true }.start()
    }

    fun load(context: Context, expectedVaultKey: String): Loaded? {
        if (expectedVaultKey.isEmpty()) return null
        synchronized(lock) {
            return runCatching {
                val metaFile = File(context.cacheDir, META_FILE)
                val imgFile = File(context.cacheDir, IMG_FILE)
                if (!metaFile.isFile || !imgFile.isFile) return@runCatching null
                if (imgFile.length() <= 0L || imgFile.length() > MAX_IMG_BYTES) return@runCatching null
                val json = JSONObject(metaFile.readText(Charsets.UTF_8))
                val vaultKey = json.optString("vaultKey")
                if (vaultKey != expectedVaultKey) return@runCatching null
                val meta = Meta(
                    vaultKey = vaultKey,
                    path = json.optString("path"),
                    textLen = json.optInt("textLen", -1),
                    textHash = json.optInt("textHash", 0),
                    language = json.optString("language"),
                    preview = json.optBoolean("preview", false),
                    scrollY = json.optInt("scrollY", 0),
                    width = json.optInt("width", 0),
                    height = json.optInt("height", 0),
                    bgColor = json.optInt("bgColor", 0),
                    fontDp = json.optDouble("fontDp", 0.0).toFloat(),
                    codeFontDp = json.optDouble("codeFontDp", 0.0).toFloat(),
                    textFace = json.optString("textFace"),
                    codeFace = json.optString("codeFace"),
                    highlightCurrentLine = json.optBoolean("highlightCurrentLine", false),
                    gutterWrappedLineHighlight = json.optBoolean("gutterWrappedLineHighlight", false),
                    propertiesCollapsed = json.optString("propertiesCollapsed", "null"),
                    headingsHash = json.optInt("headingsHash", 0),
                )
                if (meta.path.isEmpty() || meta.width <= 0 || meta.height <= 0) return@runCatching null
                val bitmap = BitmapFactory.decodeFile(imgFile.absolutePath) ?: return@runCatching null
                if (bitmap.width != meta.width || bitmap.height != meta.height) {
                    bitmap.recycle()
                    return@runCatching null
                }
                Loaded(meta, bitmap)
            }.getOrNull()
        }
    }

    fun clear(context: Context) {
        synchronized(lock) {
            clearLocked(context)
        }
    }

    private fun clearLocked(context: Context) {
        runCatching {
            File(context.cacheDir, IMG_FILE).delete()
            File(context.cacheDir, "$IMG_FILE.tmp").delete()
            File(context.cacheDir, META_FILE).delete()
            File(context.cacheDir, "$META_FILE.tmp").delete()
        }
    }
}

/**
 * Cached vault file/folder listing in `cacheDir` so the pinned tablet sidebar
 * and file explorer show the tree immediately on cold start instead of flashing
 * "No files yet" until the background SAF walk finishes.
 */
object ExplorerListCache {
    private const val FILE_NAME = "explorer_list_cache.json"
    private const val MAX_BYTES = 4 * 1024 * 1024
    private val lock = Any()

    data class Cached(
        val entries: List<ExplorerEntry>,
        val folders: List<String>,
    )

    fun save(context: Context, vaultKey: String, entries: List<ExplorerEntry>, folders: List<String>) {
        if (vaultKey.isEmpty()) return
        synchronized(lock) {
            runCatching {
                val entriesJson = JSONArray()
                for (e in entries) {
                    entriesJson.put(JSONArray().put(e.path).put(e.isNote).put(e.isCode))
                }
                val foldersJson = JSONArray()
                for (f in folders) {
                    foldersJson.put(f)
                }
                val payload = JSONObject()
                    .put("vaultKey", vaultKey)
                    .put("entries", entriesJson)
                    .put("folders", foldersJson)
                    .toString()
                if (payload.toByteArray(Charsets.UTF_8).size > MAX_BYTES) {
                    clearLocked(context)
                    return@runCatching
                }
                val target = File(context.cacheDir, FILE_NAME)
                val tmp = File(context.cacheDir, "$FILE_NAME.tmp")
                tmp.writeText(payload, Charsets.UTF_8)
                if (!tmp.renameTo(target)) {
                    target.writeBytes(tmp.readBytes())
                    tmp.delete()
                }
            }
        }
    }

    fun load(context: Context, expectedVaultKey: String): Cached? {
        if (expectedVaultKey.isEmpty()) return null
        synchronized(lock) {
            return runCatching {
                val file = File(context.cacheDir, FILE_NAME)
                if (!file.isFile || file.length() <= 0L || file.length() > MAX_BYTES) return@runCatching null
                val json = JSONObject(file.readText(Charsets.UTF_8))
                if (json.optString("vaultKey") != expectedVaultKey) return@runCatching null
                val entriesJson = json.optJSONArray("entries") ?: return@runCatching null
                val entries = ArrayList<ExplorerEntry>(entriesJson.length())
                for (i in 0 until entriesJson.length()) {
                    val row = entriesJson.optJSONArray(i) ?: continue
                    val path = row.optString(0)
                    if (path.isEmpty()) continue
                    entries.add(
                        ExplorerEntry(
                            path = path,
                            name = path.substringAfterLast('/'),
                            isNote = row.optBoolean(1, false),
                            extension = path.substringAfterLast('.', "").lowercase(),
                            isCode = row.optBoolean(2, false),
                        ),
                    )
                }
                val foldersJson = json.optJSONArray("folders") ?: JSONArray()
                val folders = ArrayList<String>(foldersJson.length())
                for (i in 0 until foldersJson.length()) {
                    val folder = foldersJson.optString(i)
                    if (folder.isNotEmpty()) folders.add(folder)
                }
                Cached(entries = entries, folders = folders)
            }.getOrNull()
        }
    }

    fun clear(context: Context) {
        synchronized(lock) {
            clearLocked(context)
        }
    }

    private fun clearLocked(context: Context) {
        runCatching {
            File(context.cacheDir, FILE_NAME).delete()
            File(context.cacheDir, "$FILE_NAME.tmp").delete()
        }
    }
}

object BookmarkStore {
    private const val PREFIX = "bookmarks:"
    private const val EXPANDED_PREFIX = "bookmark-groups:"

    fun load(context: Context, key: String): Bookmarks {
        val raw = prefs(context).getString(PREFIX + key, null) ?: return Bookmarks()
        return runCatching {
            val trimmed = raw.trim()
            if (trimmed.startsWith("[")) {
                // Legacy flat list: everything becomes a root bookmark.
                Bookmarks(root = readPaths(JSONArray(trimmed)).distinct())
            } else {
                val json = JSONObject(trimmed)
                val groupsArray = json.optJSONArray("groups") ?: JSONArray()
                Bookmarks(
                    root = readPaths(json.optJSONArray("root")).distinct(),
                    groups = List(groupsArray.length()) { index ->
                        val group = groupsArray.getJSONObject(index)
                        BookmarkGroup(
                            title = group.optString("title").ifBlank { "Folder" },
                            paths = readPaths(group.optJSONArray("paths")).distinct(),
                        )
                    },
                )
            }
        }.getOrDefault(Bookmarks())
    }

    fun save(context: Context, key: String, bookmarks: Bookmarks) {
        val groups = JSONArray()
        for (group in bookmarks.groups) {
            groups.put(
                JSONObject()
                    .put("title", group.title)
                    .put("paths", JSONArray(group.paths)),
            )
        }
        val json = JSONObject()
            .put("root", JSONArray(bookmarks.root))
            .put("groups", groups)
        prefs(context).edit().putString(PREFIX + key, json.toString()).apply()
    }

    /** Bookmark group titles that stay expanded between launches. */
    fun loadExpanded(context: Context, key: String): Set<String> {
        val raw = prefs(context).getString(EXPANDED_PREFIX + key, null) ?: return emptySet()
        return runCatching {
            readPaths(JSONArray(raw)).filter { it.isNotBlank() }.toSet()
        }.getOrDefault(emptySet())
    }

    fun saveExpanded(context: Context, key: String, titles: Set<String>) {
        prefs(context).edit()
            .putString(EXPANDED_PREFIX + key, JSONArray(titles.toList()).toString())
            .apply()
    }

    private fun readPaths(array: JSONArray?): List<String> {
        if (array == null) return emptyList()
        return buildList {
            for (index in 0 until array.length()) {
                val path = array.optString(index)
                if (path.isNotBlank()) add(path)
            }
        }
    }
}

/** Collapsed folders, so the tree keeps its shape between launches. */
object FolderStore {
    fun load(context: Context, key: String): Set<String> {
        val raw = prefs(context).getString("folders:$key", null) ?: return emptySet()
        return runCatching {
            val array = JSONArray(raw)
            buildSet {
                for (index in 0 until array.length()) {
                    add(array.getString(index))
                }
            }
        }.getOrDefault(emptySet())
    }

    fun save(context: Context, key: String, collapsed: Set<String>) {
        val array = JSONArray()
        for (path in collapsed) {
            array.put(path)
        }
        prefs(context).edit().putString("folders:$key", array.toString()).apply()
    }
}

/** One recent note and when it was last opened or edited. */
data class RecentEntry(val path: String, val openedAt: Long = 0L, val editedAt: Long = 0L)

/**
 * Recently opened and recently edited notes, most recent first, persisted per
 * vault. The two lists are independent, matching the desktop client's Recent
 * Files panel and its pencil toggle.
 */
object RecentStore {
    private const val OPENED_PREFIX = "recent:"
    private const val EDITED_PREFIX = "edited:"
    private const val EDITED_ONLY_KEY = "recentEditedOnly"
    private const val LIMIT = 50

    fun load(context: Context, key: String): List<RecentEntry> =
        loadFrom(context, OPENED_PREFIX + key)

    /** Recently edited notes, most recent first, persisted per vault. */
    fun loadEdited(context: Context, key: String): List<RecentEntry> =
        loadFrom(context, EDITED_PREFIX + key)

    fun remember(context: Context, key: String, path: String): List<RecentEntry> =
        rememberIn(context, OPENED_PREFIX + key, path, edited = false)

    /** Records an edited or saved note in the recently edited list. */
    fun rememberEdited(context: Context, key: String, path: String): List<RecentEntry> =
        rememberIn(context, EDITED_PREFIX + key, path, edited = true)

    fun rename(context: Context, key: String, oldPath: String, newPath: String): List<RecentEntry> =
        mutate(context, OPENED_PREFIX + key) { entries ->
            entries.map { if (it.path == oldPath) it.copy(path = newPath) else it }
        }

    fun renameEdited(context: Context, key: String, oldPath: String, newPath: String): List<RecentEntry> =
        mutate(context, EDITED_PREFIX + key) { entries ->
            entries.map { if (it.path == oldPath) it.copy(path = newPath) else it }
        }

    /** Rewrites recent entries for a folder rename, including its descendants. */
    fun renameTree(context: Context, key: String, oldPath: String, newPath: String): List<RecentEntry> =
        mutate(context, OPENED_PREFIX + key) { entries ->
            entries.map { it.copy(path = renamePathUnder(it.path, oldPath, newPath)) }
        }

    fun renameTreeEdited(context: Context, key: String, oldPath: String, newPath: String): List<RecentEntry> =
        mutate(context, EDITED_PREFIX + key) { entries ->
            entries.map { it.copy(path = renamePathUnder(it.path, oldPath, newPath)) }
        }

    /** Drops one exact recent entry while keeping the rest. */
    fun forget(context: Context, key: String, path: String): List<RecentEntry> =
        mutate(context, OPENED_PREFIX + key) { entries -> entries.filterNot { it.path == path } }

    fun forgetEdited(context: Context, key: String, path: String): List<RecentEntry> =
        mutate(context, EDITED_PREFIX + key) { entries -> entries.filterNot { it.path == path } }

    /** Drops recent entries for a deleted file or folder subtree. */
    fun removeTree(context: Context, key: String, path: String): List<RecentEntry> =
        mutate(context, OPENED_PREFIX + key) { entries ->
            entries.filterNot { it.path == path || it.path.startsWith("$path/") }
        }

    fun removeTreeEdited(context: Context, key: String, path: String): List<RecentEntry> =
        mutate(context, EDITED_PREFIX + key) { entries ->
            entries.filterNot { it.path == path || it.path.startsWith("$path/") }
        }

    fun clear(context: Context, key: String) {
        prefs(context).edit().remove(OPENED_PREFIX + key).apply()
    }

    fun clearEdited(context: Context, key: String) {
        prefs(context).edit().remove(EDITED_PREFIX + key).apply()
    }

    /** Whether the Recent panel shows edited notes instead of opened ones. */
    fun isEditedOnly(context: Context): Boolean =
        prefs(context).getBoolean(EDITED_ONLY_KEY, false)

    fun saveEditedOnly(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(EDITED_ONLY_KEY, value).apply()
    }

    private fun rememberIn(
        context: Context,
        storeKey: String,
        path: String,
        edited: Boolean,
    ): List<RecentEntry> {
        if (path.isBlank()) return loadFrom(context, storeKey)
        val now = System.currentTimeMillis()
        val entry = if (edited) {
            RecentEntry(path, editedAt = now)
        } else {
            RecentEntry(path, openedAt = now)
        }
        val updated = (listOf(entry) + loadFrom(context, storeKey).filterNot { it.path == path })
            .take(LIMIT)
        saveTo(context, storeKey, updated)
        return updated
    }

    private fun mutate(
        context: Context,
        storeKey: String,
        block: (List<RecentEntry>) -> List<RecentEntry>,
    ): List<RecentEntry> {
        val updated = block(loadFrom(context, storeKey)).distinctBy { it.path }.take(LIMIT)
        saveTo(context, storeKey, updated)
        return updated
    }

    private fun loadFrom(context: Context, storeKey: String): List<RecentEntry> {
        val raw = prefs(context).getString(storeKey, null) ?: return emptyList()
        return runCatching {
            val array = JSONArray(raw)
            buildList<RecentEntry> {
                for (index in 0 until array.length()) {
                    val item = array.opt(index)
                    val entry = when (item) {
                        is JSONObject -> {
                            val path = item.optString("path")
                            if (path.isNotBlank()) {
                                RecentEntry(
                                    path = path,
                                    openedAt = item.optLong("openedAt"),
                                    editedAt = item.optLong("editedAt"),
                                )
                            } else {
                                null
                            }
                        }

                        is String -> item.takeIf { it.isNotBlank() }?.let { RecentEntry(it) }
                        else -> null
                    } ?: continue
                    if (this.none { it.path == entry.path }) add(entry)
                }
            }.take(LIMIT)
        }.getOrDefault(emptyList())
    }

    private fun saveTo(context: Context, storeKey: String, entries: List<RecentEntry>) {
        val array = JSONArray()
        for (entry in entries) {
            array.put(
                JSONObject()
                    .put("path", entry.path)
                    .put("openedAt", entry.openedAt)
                    .put("editedAt", entry.editedAt),
            )
        }
        prefs(context).edit().putString(storeKey, array.toString()).apply()
    }
}

/** App-wide preferences, stored as one JSON blob under a stable key. */
object SettingsStore {
    private const val KEY = "settings:global"

    fun load(context: Context): AppSettings =
        AppSettingsJson.decode(prefs(context).getString(KEY, null))

    fun save(context: Context, settings: AppSettings) {
        prefs(context).edit().putString(KEY, AppSettingsJson.encode(settings)).apply()
    }
}

/** Per-vault sync filter and device preferences. */
object VaultSyncStore {
    private const val PREFIX = "sync-settings:"

    fun load(context: Context, key: String): VaultSyncSettings =
        VaultSyncJson.decode(prefs(context).getString(PREFIX + key, null))

    fun save(context: Context, key: String, settings: VaultSyncSettings) {
        prefs(context).edit().putString(PREFIX + key, VaultSyncJson.encode(settings)).apply()
    }
}

internal fun prefs(context: Context) =
    context.getSharedPreferences("vibecodium", Context.MODE_PRIVATE)

package md.vibecodium.mobile

import android.content.Context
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

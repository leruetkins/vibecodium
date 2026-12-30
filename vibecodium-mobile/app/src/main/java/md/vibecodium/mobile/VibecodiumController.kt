package md.vibecodium.mobile

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.content.ContextCompat
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.yield
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.util.Locale

/** Hard cap on in-page matches, matching the desktop find bar. */
private const val MAX_FIND_MATCHES = 19_999

/** Whether the explorer preview card is shown; separate from the feature flag. */
private const val FILE_PREVIEW_PANEL_KEY = "file_preview_panel_enabled"

/** Saved tabs plus the active note text read ahead on IO during startup. */
private data class PreloadedTabs(
    val saved: SavedTabs,
    val activeIndex: Int,
    val activeText: String,
    val fromCache: Boolean = false,
)

/** Actions exposed through Android launcher icon shortcuts. */
enum class QuickAction {
    NewNote,
    DailyNote,
}

/**
 * Holds the phone shell state, owns the active [VaultRepository] and every JNI
 * parse call. File work runs on Dispatchers.IO; state writes come back to the
 * main dispatcher.
 */
class VibecodiumController(context: Context) {
    private val appContext = context.applicationContext
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private var repository: VaultRepository? = null
    private var locator: VaultLocator? = null

    private val prefs = appContext.getSharedPreferences("vibecodium", Context.MODE_PRIVATE)
    /** Vault-wide property type assignments, keyed by lower-cased name. */
    private var propertyTypes: MutableMap<String, String> = mutableMapOf()

    /** Commits an unfinished inline property edit before changing tabs. */
    var beforeTabSwitch: (() -> Unit)? = null
        private set

    fun setBeforeTabSwitch(commit: (() -> Unit)?) {
        beforeTabSwitch = commit
    }

    private fun flushPendingPropertyEdit() {
        val commit = beforeTabSwitch ?: return
        beforeTabSwitch = null
        commit()
    }
    private val themeManager by lazy { ThemeManager(appContext) }
    private val syncRecords by lazy { SyncDatabase(appContext) }
    private val dropboxTokens by lazy { DropboxTokenStore(appContext) }
    private var syncJob: Job? = null
    private var syncServer: LoopbackServer? = null

    var state by mutableStateOf(UiState())
        private set

    /**
     * True while a toolbar popup is open. Read by the shell so the bottom
     * seam strip appears in the same frame as the page cover, instead of
     * waiting for the popup window's first draw.
     */
    var popupCover by mutableStateOf(false)
    var tabsMenuOpen by mutableStateOf(false)
    var tabsAnchorBottomPx by mutableStateOf(0)
    /** Set when the active tab is closed from the open tab dropdown so the
     *  editor body is not switched/loaded behind the menu until dismissal or
     *  manual tab selection. */
    var pendingMenuTabSwitch by mutableStateOf(false)
        private set
    /** Freezes the visible active tab in the dropdown and header while a
     *  menu-initiated switch waits for the target note's first rendered frame. */
    var menuVisualActiveTab by mutableStateOf<Int?>(null)
        private set

    fun freezeMenuVisualTab() {
        if (menuVisualActiveTab == null) {
            menuVisualActiveTab = state.activeTab
        }
    }

    fun openTabsMenu() {
        // Capture the outgoing note before the dropdown cover is raised so
        // switching back to it later closes the menu in a single frame.
        activeEditorView?.captureCurrentTabSnapshot()
        pendingMenuTabSwitch = false
        menuVisualActiveTab = null
        popupCover = true
        tabsMenuOpen = true
        preloadOpenTabs()
    }

    private val preloadingTabPaths = mutableSetOf<String>()

    /** Preloads bodies of unloaded open tabs (newest/active first, capped at 12)
     *  so switching tabs from the dropdown never stalls on SAF disk reads. */
    private fun preloadOpenTabs() {
        val repository = repository ?: return
        val candidates = state.tabs
            .asReversed()
            .filter { !it.isLoaded && it.path !in preloadingTabPaths }
            .take(12)
        if (candidates.isEmpty()) return
        for (tab in candidates) {
            preloadingTabPaths.add(tab.path)
        }
        scope.launch {
            for (target in candidates) {
                try {
                    val text = repository.readNotePreferPath(target.path, target.uri)
                    val uri = repository.uriFor(target.path) ?: target.uri
                    val tabs = state.tabs.toMutableList()
                    val idx = tabs.indexOfFirst { it.path == target.path && !it.isLoaded }
                    if (idx >= 0) {
                        val cur = tabs[idx]
                        tabs[idx] = cur.copy(
                            text = text,
                            selection = cur.selection.coerceIn(0, text.length),
                            uri = uri,
                            isLoaded = true,
                        )
                        state = state.copy(tabs = tabs)
                    }
                } catch (error: Throwable) {
                    error.rethrowIfCancelled()
                } finally {
                    preloadingTabPaths.remove(target.path)
                }
            }
        }
    }

    fun dismissTabsMenu(selectFallback: Boolean = true) {
        val needsSwitch = pendingMenuTabSwitch
        if (selectFallback && needsSwitch && state.activeTab in state.tabs.indices) {
            selectTab(state.activeTab) {
                pendingMenuTabSwitch = false
                menuVisualActiveTab = null
                tabsMenuOpen = false
                popupCover = false
            }
            return
        }
        pendingMenuTabSwitch = false
        menuVisualActiveTab = null
        tabsMenuOpen = false
        popupCover = false
    }

    /** Live dictation session; observed only by the microphone overlay. */
    var dictation by mutableStateOf(DictationUiState())
        private set

    /** Model download / install state for the Dictation settings section. */
    var dictationStatus by mutableStateOf(DictationStatus())
        private set

    /** Increments when the launcher shortcut asks to begin dictation once permission is checked. */
    var dictationShortcutRequest by mutableStateOf(0)
        private set

    private var dictationJob: Job? = null
    private var dictationStatusJob: Job? = null
    private var dictationPath: String? = null
    private var dictationDraftSource: String? = null
    private var pendingQuickAction: QuickAction? = null
    private val dictationWake = Channel<Unit>(Channel.CONFLATED)

    var playbackRequester: (() -> Unit)? = null
    var notificationPermissionRequester: (() -> Unit)? = null

    private var saveJob: Job? = null
    private var derivedJob: Job? = null
    private var searchJob: Job? = null
    private var findJob: Job? = null
    private var tabPersistJob: Job? = null
    private var themeJob: Job? = null
    private var calendarPreviewJob: Job? = null
    private var filePreviewJob: Job? = null
    private var nativePaletteKey: Pair<Boolean, ThemePalette>? = null
    private var syncWakeLock: PowerManager.WakeLock? = null
    private var syncProgressAt = 0L

    /**
     * Tab path whose first rendered frame closes the open drawer or tab list.
     * Until it arrives the editor surface still holds the previous note's
     * pixels, so closing earlier would flash that note for a couple of frames.
     */
    private var pendingFramePath: String? = null
    private var pendingFrameReady: (() -> Unit)? = null

    /**
     * Cancellation is not a failure. A superseded search or a vault switch
     * cancels the running job; that must unwind through the coroutine
     * machinery instead of being reported as an error, otherwise the UI shows
     * "StandaloneCoroutine was canceled".
     */
    private fun Throwable.rethrowIfCancelled() {
        if (this is kotlinx.coroutines.CancellationException) throw this
    }

    init {
        val settings = SettingsStore.load(appContext)
        val tablet = appContext.resources.configuration.smallestScreenWidthDp >= 600
        val lightConfig = if (settings.lightThemeName.isNotBlank()) {
            themeManager.readConfig(settings.lightThemeName, dark = false)
        } else {
            null
        }
        val darkConfig = if (settings.darkThemeName.isNotBlank()) {
            themeManager.readConfig(settings.darkThemeName, dark = true)
        } else {
            null
        }
        state = state.copy(
            settings = settings,
            // The feature flag controls availability; the eye toggle's state
            // is remembered separately so a restart keeps the preview closed.
            filePreview = FilePreviewUiState(enabled = savedFilePreviewEnabled(settings)),
            knownVaults = VaultListStore.load(appContext),
            themeLightPalette = (
                lightConfig?.palette(dark = false, isTablet = tablet)
                    ?: ThemePalette.defaultLight()
                ).withAccent(settings.accentColor),
            themeDarkPalette = (
                darkConfig?.palette(dark = true, isTablet = tablet)
                    ?: ThemePalette.defaultDark()
                ).withAccent(settings.accentColor),
            themeWarnings = ThemeManager.collapseWarnings(
                lightConfig?.warnings.orEmpty() + darkConfig?.warnings.orEmpty(),
            ),
        )
        // Publish the parsed palette before the first Compose frame and before
        // the native surfaces attach. Only cold/missing configs need a parse.
        applyNativePalette()
        // Parsing the bundled/system font sets is expensive (~0.4 s on the
        // first surface). Start it now, in parallel with vault/tab loading.
        Thread({
            runCatching { CoreBridge.nativePrewarmFonts() }
        }, "vibecodium-font-prewarm").apply { isDaemon = true }.start()
        // Warm start: the configs already contain both palettes. Only rebuild
        // when a selected theme has no valid artifact yet; the installed list
        // is loaded lazily when Settings/Appearance opens.
        val needsThemeRebuild =
            (settings.lightThemeName.isNotBlank() && lightConfig == null) ||
                (settings.darkThemeName.isNotBlank() && darkConfig == null)
        if (needsThemeRebuild) refreshThemeState()
        VaultLocatorStore.load(appContext)?.let { locator ->
            // Preload the saved viewport bitmap in parallel so cold start paints
            // the last note on the very first shell frame while TextureView boots.
            preloadColdStartSnapshot(locator.value)
            // Keep the launch spinner up until the repository and the saved
            // tabs are ready, instead of flashing the start and empty screens.
            state = state.copy(booting = true, loading = true)
            openLocator(locator)
        }
        registerDictationHost()
        // Dictation init is not needed for the editor first frame; keep it off
        // the main thread, then publish the model status on main.
        scope.launch(Dispatchers.IO) {
            runCatching { CoreBridge.nativeDictationInit(appContext.filesDir.absolutePath) }
            withContext(Dispatchers.Main) { refreshDictationStatus() }
        }
    }

    // ---------------------------------------------------------------- opening

    fun openSafVault(uri: Uri) {
        VaultRepositories.takePermission(appContext, uri)
        openLocator(VaultLocator.Scoped(uri.toString()))
    }

    fun openVault(path: String) {
        val trimmed = path.trim()
        if (trimmed.isEmpty()) {
            state = state.copy(message = "Enter a vault folder")
            return
        }
        openLocator(VaultLocator.Local(File(trimmed).absolutePath))
    }

    fun openVaultChooser(keepDrawer: Boolean = false) {
        closeExplorerActions()
        state = state.copy(
            vaultChooserOpen = true,
            drawer = if (keepDrawer) state.drawer else null,
            settingsOpen = false,
            settingsSection = null,
        )
    }

    fun closeVaultChooser() {
        state = state.copy(vaultChooserOpen = false)
    }

    fun openKnownVault(vault: KnownVault) {
        val current = state.vaultRoot
        closeVaultChooser()
        if (current != null && vault.locator.value == current) return
        openLocator(vault.locator)
    }

    fun forgetKnownVault(vault: KnownVault) {
        state = state.copy(knownVaults = VaultListStore.forget(appContext, vault.locator))
    }

    fun removeRecent(path: String) {
        val key = locatorKey()
        if (key.isEmpty()) return
        val recent = RecentStore.forget(appContext, key, path)
        state = state.copy(recentFiles = recent)
    }

    fun removeRecentEdited(path: String) {
        val key = locatorKey()
        if (key.isEmpty()) return
        val recent = RecentStore.forgetEdited(appContext, key, path)
        state = state.copy(recentEditedFiles = recent)
    }

    fun clearRecent() {
        val key = locatorKey()
        if (key.isNotEmpty()) RecentStore.clear(appContext, key)
        state = state.copy(recentFiles = emptyList())
    }

    fun clearRecentEdited() {
        val key = locatorKey()
        if (key.isNotEmpty()) RecentStore.clearEdited(appContext, key)
        state = state.copy(recentEditedFiles = emptyList())
    }

    /** Mirrors the desktop Recent Files panel's pencil toggle. */
    fun toggleRecentEditedOnly() {
        val next = !state.recentEditedOnly
        RecentStore.saveEditedOnly(appContext, next)
        state = state.copy(recentEditedOnly = next)
    }

    /** Records a successful save in the recently edited list. */
    private fun rememberRecentEdit(path: String) {
        val key = locatorKey()
        if (key.isEmpty() || path.isBlank()) return
        state = state.copy(
            recentEditedFiles = RecentStore.rememberEdited(appContext, key, path),
        )
    }

    fun createDemoVault() {
        scope.launch {
            state = state.copy(loading = true, booting = true, message = null)
            closeRepository()
            try {
                val (repository, locator) = withContext(Dispatchers.IO) {
                    VaultRepositories.createDemo(appContext)
                }
                applyRepository(repository, locator)
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = UiState(
                    settings = state.settings,
                    knownVaults = state.knownVaults,
                    loading = false,
                    message = error.message ?: "Could not create the vault",
                )
            }
        }
    }

    private fun openLocator(locator: VaultLocator) {
        scope.launch {
            state = state.copy(loading = true, booting = true, message = null)
            closeRepository()
            try {
                val (repository, preloaded, cachedLists) = withContext(Dispatchers.IO) {
                    val repo = VaultRepositories.open(appContext, locator)
                    // Read the saved tabs and active note here, while the main
                    // thread is still composing the first frame.
                    val tabs = runCatching { preloadTabs(repo, locator.value) }.getOrNull()
                    val lists = runCatching {
                        ExplorerListCache.load(appContext, locator.value)?.let { cached ->
                            FileLists(
                                notes = cached.entries
                                    .filter { it.isNote }
                                    .map { noteItem(it.path, it.name) },
                                entries = cached.entries,
                                folders = cached.folders,
                                tree = buildExplorerTree(cached.entries, cached.folders),
                            )
                        }
                    }.getOrNull()
                    Triple(repo, tabs, lists)
                }
                applyRepository(repository, locator, preloaded, cachedLists)
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = UiState(
                    settings = state.settings,
                    knownVaults = state.knownVaults,
                    loading = false,
                    message = error.message ?: "Could not open the vault",
                )
                VaultLocatorStore.clear(appContext)
            }
        }
    }

    private suspend fun applyRepository(
        repository: VaultRepository,
        locator: VaultLocator,
        preloaded: PreloadedTabs? = null,
        cachedLists: FileLists? = null,
    ) {
        this.repository = repository
        this.locator = locator
        VaultLocatorStore.save(appContext, locator)
        loadPropertyTypes(locator.value)
        // A SAF repository derives its name from the tree URI lazily; reuse the
        // remembered name instead of asking the provider again on every launch.
        val cachedVaultName = state.knownVaults
            .firstOrNull { it.locator.value == locator.value }
            ?.name
            ?.takeIf { it.isNotBlank() }
        val vaultName = cachedVaultName ?: repository.name
        val knownVaults = VaultListStore.remember(appContext, locator, vaultName)

        val collapsedFolders = FolderStore.load(appContext, locator.value)
        val bookmarks = BookmarkStore.load(appContext, locator.value)
        val expandedBookmarkGroups = BookmarkStore.loadExpanded(appContext, locator.value)
        val vaultSync = VaultSyncStore.load(appContext, locator.value)
        val recentFiles = RecentStore.load(appContext, locator.value)
        val recentEditedFiles = RecentStore.loadEdited(appContext, locator.value)
        val recentEditedOnly = RecentStore.isEditedOnly(appContext)
        // Publish the shell before touching the tree. The full snapshot is
        // filled in by [refreshLists] on IO; a large vault must not hold the
        // first frame behind a recursive walk.
        state = state.copy(
            vaultName = vaultName,
            vaultRoot = locator.value,
            vaultKind = if (repository.isScoped) "saf" else "file",
            knownVaults = knownVaults,
            notes = cachedLists?.notes ?: emptyList(),
            entries = cachedLists?.entries ?: emptyList(),
            explorerTree = cachedLists?.tree ?: emptyList(),
            folders = cachedLists?.folders ?: emptyList(),
            collapsedFolders = collapsedFolders,
            vaultSync = vaultSync,
            recentFiles = recentFiles,
            recentEditedFiles = recentEditedFiles,
            recentEditedOnly = recentEditedOnly,
            fileQuery = "",
            bookmarks = bookmarks,
            expandedBookmarkGroups = expandedBookmarkGroups,
            tabs = emptyList(),
            activeTab = -1,
            loading = false,
            drawer = null,
            editorMode = state.settings.defaultEditorMode,
            lines = emptyList(),
            markdownText = "",
            headings = emptyList(),
            stats = DocStats(0, 0, 0),
            history = emptyList(),
            historyIndex = -1,
            searchQuery = "",
            searchResults = emptyList(),
            searchCollapsedPaths = emptySet(),
            find = FindUiState(),
            deletePath = null,
            viewerPath = null,
            renamePath = null,
            renameValue = "",
            titleRenamePath = null,
            titleRenameValue = "",
            explorerRenamePath = null,
            explorerRenameValue = "",
            explorerRenameFolder = false,
            openAfterRenamePath = null,
            calendar = run {
                val today = LocalDate.now(appZoneId())
                val pages = buildYearPages(today.year)
                CalendarUiState(
                    currentYear = today.year,
                    currentMonth = today.monthValue,
                    selectedDate = today,
                    yearPages = pages,
                    yearPage = findYearPage(pages, today.year),
                )
            },
        )
        calendarPreviewJob?.cancel()
        if (restoreTabs(repository, preloaded)) persistTabs()
        // Saved tabs are now in memory. Only at this point may the shell show
        // the empty "new note" state when nothing was restored.
        state = state.copy(booting = false)
        pendingQuickAction?.let { action ->
            pendingQuickAction = null
            runQuickAction(action)
        }
        refreshSyncState()
        // Let the restored editor reach its first frame before the SAF tree
        // walk and search-index build compete for IO/CPU.
        scope.launch {
            delay(900)
            preloadOpenTabs()
            refreshLists(repository)
        }
        // Warm the full-text index in the background; [search] answers from
        // the linear scan until it is ready.
        scope.launch {
            try {
                delay(1800)
                repository.warmSearchIndex()
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
            }
        }
    }

    /** Returns true when at least one saved tab was reopened. Only the active document is loaded into memory. */
    private suspend fun restoreTabs(
        repository: VaultRepository,
        preloaded: PreloadedTabs? = null,
    ): Boolean {
        val preload = preloaded ?: preloadTabs(repository, locatorKey()) ?: return false
        val saved = preload.saved
        if (saved.tabs.isEmpty()) return false
        val activeIndex = preload.activeIndex
        val activeText = preload.activeText

        val tabs = saved.tabs.mapIndexed { index, savedTab ->
            val isActive = (index == activeIndex)
            val text = if (isActive) activeText else ""
            Tab(
                path = savedTab.path,
                title = titleOf(savedTab.path),
                text = text,
                selection = if (isActive) savedTab.selection.coerceIn(0, text.length) else savedTab.selection,
                language = codeLanguageFor(savedTab.path),
                mode = savedTab.mode,
                uri = repository.uriFor(savedTab.path) ?: savedTab.uri,
                isLoaded = isActive,
            )
        }

        state = state.copy(
            tabs = tabs,
            activeTab = activeIndex,
            editorMode = tabs[activeIndex].mode,
            recentFiles = RecentStore.remember(appContext, locatorKey(), tabs[activeIndex].path),
            history = listOf(tabs[activeIndex].path),
            historyIndex = 0,
        )
        // Derived data (stats/outline/preview lines) is not needed for the
        // first editor frame. Run it behind the restored tab instead of
        // holding the launch spinner or recomposing during the first frames.
        awaitTabFrame(
            tabs[activeIndex].path,
            {
                scope.launch {
                    refreshDerived(
                        tabs[activeIndex].text,
                        force = tabs[activeIndex].mode == EditorMode.Preview,
                    )
                    if (preload.fromCache) {
                        verifyCachedActiveTab(repository, tabs[activeIndex].path, activeText)
                    }
                }
            },
            1500L,
        )
        return true
    }

    /** Re-reads the active note through SAF after a cached cold start and
     *  silently updates it if it changed externally while the user hasn't edited. */
    private suspend fun verifyCachedActiveTab(
        repository: VaultRepository,
        path: String,
        cachedText: String,
    ) {
        val currentUri = state.tabs.firstOrNull { it.path == path }?.uri
        val fresh = runCatching {
            repository.readNotePreferPath(path, currentUri)
        }.getOrNull() ?: return
        if (fresh == cachedText) return
        val key = locatorKey()
        if (key.isNotEmpty()) {
            withContext(Dispatchers.IO) {
                ActiveNoteCache.save(appContext, key, path, fresh)
            }
        }
        val idx = state.tabs.indexOfFirst { it.path == path }
        if (idx < 0) return
        val cur = state.tabs[idx]
        if (cur.dirty || cur.text != cachedText) return
        val tabs = state.tabs.toMutableList()
        tabs[idx] = cur.copy(
            text = fresh,
            selection = cur.selection.coerceIn(0, fresh.length),
        )
        state = state.copy(tabs = tabs)
        if (idx == state.activeTab) {
            refreshDerived(fresh, force = cur.mode == EditorMode.Preview)
        }
    }

    /**
     * Loads the saved tabs and reads the active note on IO. Prefers the local
     * [ActiveNoteCache] so cold start avoids the ~200 ms SAF IPC round-trip and
     * verifies against disk in the background after the first frame.
     */
    private suspend fun preloadTabs(repository: VaultRepository, key: String): PreloadedTabs? {
        val saved = TabStore.load(appContext, key) ?: return null
        if (saved.tabs.isEmpty()) return null
        var activeIndex = saved.active.coerceIn(0, saved.tabs.lastIndex)
        val cachedText = ActiveNoteCache.load(appContext, key, saved.tabs[activeIndex].path)
        if (cachedText != null) {
            return PreloadedTabs(saved, activeIndex, cachedText, fromCache = true)
        }
        var activeText = runCatching {
            repository.readNotePreferPath(
                saved.tabs[activeIndex].path,
                saved.tabs[activeIndex].uri,
            )
        }.getOrNull()
        if (activeText == null) {
            for ((idx, candidate) in saved.tabs.withIndex()) {
                if (idx == activeIndex) continue
                val text = runCatching {
                    repository.readNotePreferPath(candidate.path, candidate.uri)
                }.getOrNull()
                if (text != null) {
                    activeIndex = idx
                    activeText = text
                    break
                }
            }
        }
        val text = activeText ?: return null
        ActiveNoteCache.save(appContext, key, saved.tabs[activeIndex].path, text)
        return PreloadedTabs(saved, activeIndex, text, fromCache = false)
    }

    /** Completes the tree after the shell is already visible. */
    private suspend fun refreshLists(repository: VaultRepository) {
        try {
            val lists = loadFileLists(repository)
            if (this.repository !== repository) return
            val tabs = tabsWithUris(state.tabs)
            val changed = lists.notes != state.notes ||
                lists.entries != state.entries ||
                lists.folders != state.folders ||
                tabs != state.tabs
            if (changed) {
                state = state.copy(
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                    tabs = tabs,
                )
            }
            if (state.tabs.isNotEmpty()) persistTabs()
            if (state.sync.autoSync && state.sync.connected && !state.vaultSync.paused) {
                delay(700)
                syncNow()
            }
        } catch (error: Throwable) {
            error.rethrowIfCancelled()
            if (this.repository === repository) {
                state = state.copy(message = error.message ?: "Could not read the file list")
            }
        }
    }

    private fun tabsWithUris(tabs: List<Tab>): List<Tab> {
        val repository = repository ?: return tabs
        return tabs.map { tab ->
            if (tab.uri != null) tab
            else repository.uriFor(tab.path)?.let { tab.copy(uri = it) } ?: tab
        }
    }

    private fun closeRepository() {
        repository?.close()
        runCatching { CoreBridge.nativeCloseVault() }
        propertyTypes.clear()
        CoreBridge.nativeSetPropertyTypes("{}")
        NativeSurfaceView.refreshAll()
        repository = null
    }

    // ------------------------------------------------------------------ notes

    fun openNote(
        path: String,
        pushHistory: Boolean = true,
        modeOverride: EditorMode? = null,
        focusEditor: Boolean = false,
        /** Char offset to select after the tab's first frame, for search hits. */
        revealOffset: Int? = null,
        revealLength: Int = 0,
    ) {
        flushPendingPropertyEdit()
        if (state.find.open) closeFindBar()
        val existing = state.tabs.indexOfFirst { it.path == path }
        if (existing >= 0) {
            val targetOffset = revealOffset
            selectTab(
                index = existing,
                modeOverride = modeOverride ?: if (targetOffset != null) EditorMode.Source else null,
                focusEditor = focusEditor,
                pushHistory = pushHistory,
                onReady = if (targetOffset != null) {
                    { activeEditorView?.revealOffset(targetOffset, revealLength) }
                } else {
                    null
                },
            )
            return
        }
        val repository = repository ?: return
        scope.launch {
            try {
                val text = repository.readNote(path)
                val mode = modeOverride
                    ?: if (revealOffset != null) EditorMode.Source
                    else state.settings.defaultEditorMode
                val tab = Tab(
                    path = path,
                    title = titleOf(path),
                    text = text,
                    language = codeLanguageFor(path),
                    mode = mode,
                    uri = repository.uriFor(path),
                )
                val tabs = state.tabs + tab
                state = state.copy(
                    tabs = tabs,
                    activeTab = tabs.lastIndex,
                    // The drawer closes once the editor has drawn this note.
                    viewerPath = null,
                    editorMode = mode,
                    recentFiles = RecentStore.remember(appContext, locatorKey(), path),
                    focusRequestId = if (focusEditor) state.focusRequestId + 1 else state.focusRequestId,
                )
                awaitTabFrame(path) {
                    revealOffset?.let { activeEditorView?.revealOffset(it, revealLength) }
                }
                if (pushHistory) pushHistory(path)
                refreshDerived(text, force = mode == EditorMode.Preview)
                persistTabs()
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not read the note")
            }
        }
    }

    /**
     * Opens today's note: creates it when missing with a time heading on the
     * first body line (after optional template expansion), or opens the existing
     * file and appends a new time section at the bottom.
     */
    fun openDailyNote() {
        val daily = state.settings.dailyNotes
        if (!daily.enabled) return
        openOrCreateDailyNoteAt(LocalDateTime.now(appZoneId()), isToday = true)
    }

    /**
     * Opens or creates the daily note for a specific calendar [date].
     * When [date] is today, behaves like [openDailyNote]; other dates open
     * (or create from template) without appending a timestamp entry.
     */
    fun openOrCreateDailyNoteForDate(date: LocalDate) {
        val now = LocalDateTime.now(appZoneId())
        val isToday = date == now.toLocalDate()
        val targetDt = LocalDateTime.of(date, now.toLocalTime())
        if (!isToday) {
            val daily = state.settings.dailyNotes
            val index = buildDailyNotesIndex(state.notes, daily.folder, daily.format)
            val existing = index[date]?.firstOrNull()
            if (existing != null) {
                openNote(existing.path, modeOverride = EditorMode.Source, focusEditor = false)
                return
            }
        }
        openOrCreateDailyNoteAt(targetDt, isToday = isToday)
    }

    /**
     * Opens an existing daily note for today and appends a new timestamp entry
     * (`## HH:mm`) at the bottom, positioning the caret on the following line.
     */
    fun openExistingDailyNoteWithEntry(path: String) {
        val repository = repository ?: return
        val now = LocalDateTime.now(appZoneId())
        val heading = formatDailyTimeHeading(state.settings.dailyNotes.timeFormat, now, appLocale())
        scope.launch {
            try {
                appendEntryAndOpen(repository, path, heading)
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not update the daily note")
            }
        }
    }

    private fun openOrCreateDailyNoteAt(targetDt: LocalDateTime, isToday: Boolean) {
        val repository = repository ?: return
        val daily = state.settings.dailyNotes
        val locale = appLocale()
        val path = dailyNotePath(daily, targetDt, locale)
        val stem = dailyNoteFileStem(daily.format, targetDt, locale)
        val folder = normalizeDailyNoteFolder(daily.folder)
        scope.launch {
            try {
                val existingText = readNoteOrNull(repository, path)
                if (existingText != null) {
                    if (isToday) {
                        val heading = formatDailyTimeHeading(daily.timeFormat, targetDt, locale)
                        appendEntryAndOpen(repository, path, heading)
                    } else {
                        openNote(path, modeOverride = EditorMode.Source, focusEditor = false)
                    }
                    return@launch
                }

                val template = daily.template.trim()
                val rawTemplate = if (template.isEmpty() || template == path) {
                    ""
                } else {
                    readNoteOrNull(repository, template) ?: ""
                }
                var text = if (rawTemplate.isEmpty()) {
                    ""
                } else {
                    expandTemplateContent(
                        raw = rawTemplate,
                        title = stem,
                        folder = folder,
                        now = targetDt,
                        dateFormat = daily.dateFormat,
                        timeFormat = daily.timeFormat,
                        locale = locale,
                    )
                }
                if (isToday) {
                    if (text.isBlank()) {
                        val heading = formatDailyTimeHeading(daily.timeFormat, targetDt, locale)
                        text = "$heading\n"
                    } else if (!text.endsWith('\n')) {
                        text += "\n"
                    }
                }
                val note = repository.createNote(path, text)
                val lists = loadFileLists(repository)
                state = state.copy(
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                )
                if (isToday) {
                    openNote(
                        note.path,
                        modeOverride = EditorMode.Source,
                        focusEditor = true,
                        revealOffset = text.length,
                    )
                } else {
                    openNote(note.path, modeOverride = EditorMode.Source, focusEditor = false)
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not open the daily note")
            }
        }
    }

    private suspend fun appendEntryAndOpen(
        repository: VaultRepository,
        path: String,
        heading: String,
    ) {
        val openIdx = state.tabs.indexOfFirst { it.path == path }
        val openTab = state.tabs.getOrNull(openIdx)
        val baseText = if (openTab != null && openTab.isLoaded) {
            openTab.text
        } else {
            repository.readNote(path)
        }
        val edit = computeDailyEntryEdit(baseText, heading)
        if (openTab != null && openTab.isLoaded) {
            if (edit.changed) {
                val tabs = state.tabs.toMutableList()
                tabs[openIdx] = openTab.copy(
                    text = edit.text,
                    selection = edit.cursor,
                    dirty = true,
                    mode = EditorMode.Source,
                )
                state = state.copy(tabs = tabs)
                repository.writeNote(path, edit.text)
                rememberRecentEdit(path)
                val refreshed = state.tabs.toMutableList()
                val afterWrite = refreshed.getOrNull(openIdx)
                if (afterWrite != null && afterWrite.path == path && afterWrite.text == edit.text) {
                    refreshed[openIdx] = afterWrite.copy(dirty = false)
                    state = state.copy(tabs = refreshed)
                }
            }
            selectTab(
                index = openIdx,
                modeOverride = EditorMode.Source,
                focusEditor = true,
                onReady = { activeEditorView?.revealOffset(edit.cursor, 0, focusEditor = true) },
            )
            if (openIdx == state.activeTab) {
                refreshDerived(edit.text, force = false)
                activeEditorView?.revealOffset(edit.cursor, 0, focusEditor = true)
            }
        } else {
            if (edit.changed) {
                repository.writeNote(path, edit.text)
                rememberRecentEdit(path)
            }
            openNote(
                path,
                modeOverride = EditorMode.Source,
                focusEditor = true,
                revealOffset = edit.cursor,
            )
        }
    }

    private suspend fun readNoteOrNull(repository: VaultRepository, path: String): String? =
        try {
            repository.readNote(path)
        } catch (error: Throwable) {
            error.rethrowIfCancelled()
            null
        }

    fun newNote() = createNoteUnder("", open = true)

    fun openTemplatePicker() {
        closeExplorerActions()
        state = state.copy(templatePickerOpen = true)
    }

    fun closeTemplatePicker() {
        if (state.templatePickerOpen) {
            state = state.copy(templatePickerOpen = false)
        }
    }

    /**
     * Reads, expands, and inserts the chosen template into the active note
     * (merging YAML frontmatter cleanly), or creates a new note when none is open.
     * Mirrors `aquilum-gpui/src/views/template_picker.rs::insert_template_from_path`.
     */
    fun insertTemplate(templatePath: String) {
        val repository = repository ?: return
        state = state.copy(templatePickerOpen = false, drawer = null)
        val tplSettings = state.settings.templates
        val now = LocalDateTime.now(appZoneId())
        val locale = appLocale()
        val targetIndex = state.activeTab.takeIf { it in state.tabs.indices }

        scope.launch {
            try {
                val raw = withContext(Dispatchers.IO) { readNoteOrNull(repository, templatePath) }
                    ?: return@launch

                if (targetIndex == null) {
                    val (name, path) = createUniqueNote(repository, "", ".md")
                    val stem = name.substringBeforeLast('.', name)
                    val expanded = expandTemplateContent(
                        raw = raw,
                        title = stem,
                        folder = "",
                        now = now,
                        dateFormat = tplSettings.dateFormat,
                        timeFormat = tplSettings.timeFormat,
                        locale = locale,
                    )
                    repository.writeNote(path, expanded)
                    rememberRecentEdit(path)
                    val lists = loadFileLists(repository)
                    state = state.copy(
                        notes = lists.notes,
                        entries = lists.entries,
                        folders = lists.folders,
                        explorerTree = lists.tree,
                    )
                    openNote(
                        path,
                        modeOverride = EditorMode.Source,
                        focusEditor = true,
                        revealOffset = expanded.length,
                    )
                    return@launch
                }

                val currentTab = state.tabs.getOrNull(targetIndex) ?: return@launch
                val baseText = if (currentTab.isLoaded) {
                    currentTab.text
                } else {
                    withContext(Dispatchers.IO) { repository.readNote(currentTab.path) }
                }
                val noteTitle = titleOf(currentTab.path)
                val noteFolder = currentTab.path.substringBeforeLast('/', "")
                val expanded = expandTemplateContent(
                    raw = raw,
                    title = noteTitle,
                    folder = noteFolder,
                    now = now,
                    dateFormat = tplSettings.dateFormat,
                    timeFormat = tplSettings.timeFormat,
                    locale = locale,
                )
                if (expanded.isEmpty()) return@launch

                val editor = activeEditorView
                val useNativeEditor =
                    state.activeTab == targetIndex &&
                        state.editorMode == EditorMode.Source &&
                        currentTab.isLoaded &&
                        editor != null

                if (useNativeEditor) {
                    val (selStart, selEnd) = editor.selectionRange()
                    val plan = computeTemplateInsertEdits(baseText, selStart, selEnd, expanded)
                    val fmEdit = plan.frontmatterEdit
                    val bodyEdit = plan.bodyEdit
                    if (fmEdit != null) {
                        editor.replaceRange(fmEdit.start, fmEdit.end, fmEdit.replacement)
                        if (bodyEdit != null) {
                            editor.replaceRange(bodyEdit.start, bodyEdit.end, bodyEdit.replacement)
                        }
                    } else if (bodyEdit != null) {
                        if (bodyEdit.start == selStart && bodyEdit.end == selEnd) {
                            editor.insertText(bodyEdit.replacement)
                        } else {
                            editor.replaceRange(bodyEdit.start, bodyEdit.end, bodyEdit.replacement)
                        }
                    }
                    editor.focusEditor()
                    return@launch
                }

                val caret = currentTab.selection.coerceIn(0, baseText.length)
                val plan = computeTemplateInsertEdits(baseText, caret, caret, expanded)
                val (updatedText, newCursor) = applyTemplateInsertPlan(baseText, caret, caret, plan)
                val tabs = state.tabs.toMutableList()
                val liveTab = tabs.getOrNull(targetIndex)
                if (liveTab != null && liveTab.path == currentTab.path) {
                    tabs[targetIndex] = liveTab.copy(
                        text = updatedText,
                        selection = newCursor,
                        isLoaded = true,
                        dirty = true,
                    )
                    state = state.copy(tabs = tabs)
                    if (targetIndex == state.activeTab) {
                        refreshDerived(updatedText, force = state.editorMode == EditorMode.Preview)
                    }
                    persistTab(targetIndex)
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not insert the template")
            }
        }
    }

    fun consumeFocusRequest() {
        if (state.focusRequestId != 0L) {
            state = state.copy(focusRequestId = 0L)
        }
    }

    fun updateEditor(value: TextFieldValue) {
        val index = state.activeTab
        if (index !in state.tabs.indices) return
        val currentTab = state.tabs[index]
        if (!currentTab.isLoaded) return
        val adjusted = autoIndent(currentTab.text, value)
        val tabs = state.tabs.toMutableList()
        tabs[index] = tabs[index].copy(
            text = adjusted.text,
            selection = adjusted.selection.start.coerceIn(0, adjusted.text.length),
            dirty = true,
        )
        state = state.copy(tabs = tabs)

        saveJob?.cancel()
        saveJob = scope.launch {
            delay(state.settings.autoSaveDelayMs.toLong())
            persistTab(index)
        }
        derivedJob?.cancel()
        derivedJob = scope.launch {
            delay(200)
            refreshDerived(adjusted.text)
        }
        if (state.find.open && adjusted.text != currentTab.text) {
            scanFind()
        }
        schedulePersistTabs()
    }

    /** Text coming from the native SurfaceView editor. */
    /** The editor view currently on screen, used by the bottom toolbar. */
    private var activeEditorView: NativeEditorView? = null

    @Volatile
    private var pendingColdStartSnapshot: ColdStartEditorSnapshot.Loaded? = null
    private var coldStartSnapshotUsed = false

    private fun preloadColdStartSnapshot(vaultKey: String) {
        if (vaultKey.isEmpty()) return
        Thread({
            val loaded = ColdStartEditorSnapshot.load(appContext, vaultKey) ?: return@Thread
            scope.launch(Dispatchers.Main) {
                if (coldStartSnapshotUsed) {
                    if (!loaded.bitmap.isRecycled) loaded.bitmap.recycle()
                    return@launch
                }
                val view = activeEditorView
                if (view != null) {
                    coldStartSnapshotUsed = true
                    pendingColdStartSnapshot = null
                    view.setColdStartSnapshot(loaded)
                } else {
                    pendingColdStartSnapshot?.bitmap?.let { if (!it.isRecycled) it.recycle() }
                    pendingColdStartSnapshot = loaded
                }
            }
        }, "vibecodium-snapshot-load").apply { isDaemon = true }.start()
    }

    fun saveColdStartSnapshot() {
        val key = locatorKey()
        if (key.isEmpty()) return
        activeEditorView?.saveColdStartSnapshot(key)
    }

    fun attachEditorView(view: NativeEditorView?) {
        activeEditorView = view
        if (view != null && !coldStartSnapshotUsed) {
            val loaded = pendingColdStartSnapshot
            if (loaded != null) {
                pendingColdStartSnapshot = null
                coldStartSnapshotUsed = true
                view.setColdStartSnapshot(loaded)
            }
        }
    }

    // ------------------------------------------------------------- dictation

    private fun registerDictationHost() {
        DictationService.controlListener = { pauseResume ->
            scope.launch {
                if (pauseResume) toggleDictationPause() else stopDictation()
            }
        }
        CoreBridge.setDictationHost(object : CoreBridge.DictationHost {
            override fun onWake() {
                dictationWake.trySend(Unit)
            }

            override fun isPlaybackSupported(): Boolean =
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

            override fun startMicrophone(): Int {
                val granted = ContextCompat.checkSelfPermission(
                    appContext,
                    Manifest.permission.RECORD_AUDIO,
                ) == PackageManager.PERMISSION_GRANTED
                return if (granted) Recording.start(null) else 0
            }

            override fun stopMicrophone() {
                Recording.stop(Recording.MICROPHONE)
            }

            override fun startPlayback() {
                val requester = playbackRequester
                if (requester != null) {
                    requester()
                } else {
                    CoreBridge.nativeDictationPlaybackRate(0)
                }
            }

            override fun stopPlayback() {
                DictationService.stopPlayback(appContext)
            }
        })
    }

    fun onPlaybackPermissionResult(resultCode: Int, data: Intent?) {
        if (resultCode == Activity.RESULT_OK && data != null) {
            DictationService.startPlayback(appContext, resultCode, data)
        } else {
            CoreBridge.nativeDictationPlaybackRate(0)
        }
    }

    private fun dictationEnglish(): Boolean = when (state.settings.dictationLanguage) {
        "ru" -> false
        "en" -> true
        else -> Locale.getDefault().language != "ru"
    }

    private fun envelope(raw: String): JSONObject? = runCatching {
        JSONObject(raw).takeIf { it.optBoolean("ok") }?.optJSONObject("data")
    }.getOrNull()

    private fun progressFrom(value: JSONObject?): DictationProgress = when (value?.optString("state")) {
        "running" -> DictationProgress.Running(
            done = value.optLong("done", 0).coerceAtLeast(0),
            total = value.optLong("total", 0).coerceAtLeast(0),
        )
        "failed" -> DictationProgress.Failed(value.optString("message", "download failed"))
        else -> DictationProgress.Idle
    }

    private fun readDictationStatus(tier: String, english: Boolean): DictationStatus? {
        val data = envelope(CoreBridge.nativeDictationStatus(tier, english)) ?: return null
        return DictationStatus(
            supported = data.optBoolean("supported", true),
            playbackSupported = data.optBoolean("playbackSupported", false),
            ready = data.optBoolean("ready", false),
            installed = data.optString("installed").takeIf { it.isNotBlank() && !data.isNull("installed") },
            progress = progressFrom(data.optJSONObject("progress")),
            disk = data.optLong("disk", 0).coerceAtLeast(0),
            target = data.optLong("target", 0).coerceAtLeast(0),
            missing = data.optLong("missing", 0).coerceAtLeast(0),
        )
    }

    /** Refreshes the model row from the core on the IO dispatcher. */
    fun refreshDictationStatus() {
        val tier = state.settings.dictationModel
        val english = dictationEnglish()
        scope.launch {
            val status = withContext(Dispatchers.IO) { readDictationStatus(tier, english) }
            if (status != null) dictationStatus = status
        }
    }

    fun pollDictationStatus() {
        dictationStatusJob?.cancel()
        dictationStatusJob = scope.launch {
            while (true) {
                val tier = state.settings.dictationModel
                val english = dictationEnglish()
                val status = withContext(Dispatchers.IO) { readDictationStatus(tier, english) }
                if (status != null) dictationStatus = status
                if (status?.progress !is DictationProgress.Running) break
                withTimeoutOrNull(400) { dictationWake.receive() }
            }
        }
    }

    fun installDictation() {
        val tier = state.settings.dictationModel
        val english = dictationEnglish()
        scope.launch {
            withContext(Dispatchers.IO) { CoreBridge.nativeDictationInstall(tier, english) }
            refreshDictationStatus()
            pollDictationStatus()
        }
    }

    fun cancelDictationDownload() {
        CoreBridge.nativeDictationCancel()
        pollDictationStatus()
    }

    fun removeDictation() {
        scope.launch {
            val raw = withContext(Dispatchers.IO) { CoreBridge.nativeDictationRemove() }
            if (!JSONObject(raw).optBoolean("ok", false)) {
                showMessage(JSONObject(raw).optString("error", "Could not remove the dictation models"))
            }
            refreshDictationStatus()
        }
    }

    fun setDictationModel(model: String) {
        if (model != "light" && model != "accurate") return
        updateSettings { it.copy(dictationModel = model) }
        refreshDictationStatus()
    }

    fun setDictationShowButton(enabled: Boolean) = updateSettings {
        it.copy(dictationShowButton = enabled)
    }

    fun setDictationInlinePreview(enabled: Boolean) {
        updateSettings { it.copy(dictationInlinePreview = enabled) }
        if (dictation.active) {
            activeEditorView?.setDictationPreview(if (enabled) dictation.preview else "")
        }
    }

    fun setDictationLanguage(language: String) {
        if (language != "auto" && language != "ru" && language != "en") return
        updateSettings { it.copy(dictationLanguage = language) }
        refreshDictationStatus()
    }

    fun setDictationSource(source: String) {
        if (source != "microphone" && source != "system" && source != "both") return
        updateSettings { it.copy(dictationSource = source) }
    }

    private fun dictationTerms(): List<String> {
        val title = state.tabs.getOrNull(state.activeTab)?.title.orEmpty()
        val text = state.markdownText.take(128 * 1024)
        val links = Regex("\\[\\[([^]]+)]]").findAll(text).map { match ->
            match.groupValues[1].split('|', '#', '/').last()
        }
        val terms = LinkedHashSet<String>()
        val titleWords = title.split(Regex("[^\\p{L}\\p{N}]+")).asSequence()
        for (word in titleWords + links.flatMap { it.split(Regex("[^\\p{L}\\p{N}]+")).asSequence() }) {
            if (word.length >= 3) terms += word
            if (terms.size >= 32) break
        }
        return terms.sortedBy { term -> if (term.any { it in 'A'..'Z' || it in 'a'..'z' }) 0 else 1 }
    }

    /** Handles the Android app-icon shortcuts ("New note" and "Daily note"). */
    fun handleQuickAction(action: QuickAction) {
        if (state.booting || state.loading || repository == null) {
            pendingQuickAction = action
            return
        }
        runQuickAction(action)
    }

    private fun runQuickAction(action: QuickAction) {
        when (action) {
            QuickAction.NewNote -> createNoteForQuickAction()
            QuickAction.DailyNote -> openDailyNote()
        }
    }

    private fun createNoteForQuickAction() {
        val repository = repository ?: return
        scope.launch {
            try {
                val (_, path) = createUniqueNote(repository, "", ".md")
                val lists = loadFileLists(repository)
                state = state.copy(
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                )
                openNote(
                    path,
                    modeOverride = EditorMode.Source,
                    focusEditor = true,
                )
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not create a note")
            }
        }
    }

    /** Synchronous readiness check used before asking for microphone access. */
    fun dictationReady(): Boolean {
        val status = readDictationStatus(state.settings.dictationModel, dictationEnglish()) ?: return false
        dictationStatus = status
        return status.ready
    }

    /** Starts microphone/playback dictation; the caller has already granted RECORD_AUDIO. */
    fun startDictation() {
        if (state.editorMode != EditorMode.Source) {
            showMessage("Switch to editing mode to dictate")
            return
        }
        val tier = state.settings.dictationModel
        val english = dictationEnglish()
        val source = state.settings.dictationSource
        val status = readDictationStatus(tier, english)
        if (status != null) dictationStatus = status
        if (status?.ready != true) {
            openSettings("Dictation")
            return
        }
        notificationPermissionRequester?.invoke()
        val activeTab = state.tabs.getOrNull(state.activeTab)
        val targetPath = activeTab?.path
        val targetTitle = activeTab?.title
        dictationPath = targetPath
        DictationService.startForegroundSession(appContext, targetTitle, DictationPhase.Loading)
        val raw = CoreBridge.nativeDictationStart(JSONArray(dictationTerms()).toString(), english, source)
        if (!JSONObject(raw).optBoolean("ok", false)) {
            DictationService.stop(appContext)
            showMessage(JSONObject(raw).optString("error", "Could not start dictation"))
            return
        }
        dictation = dictation.copy(
            phase = DictationPhase.Loading,
            targetPath = targetPath,
            targetTitle = targetTitle,
            stopping = false,
        )
        dictationDraftSource = null
        dictationJob?.cancel()
        dictationJob = scope.launch { pollDictation() }
    }

    fun toggleDictationPause() {
        if (dictation.stopping) return
        when (dictation.phase) {
            DictationPhase.Listening, DictationPhase.Loading -> CoreBridge.nativeDictationPause()
            DictationPhase.Paused -> startDictation()
            DictationPhase.Off -> Unit
        }
    }

    fun stopDictation() {
        if (!dictation.active || dictation.stopping) return
        dictation = dictation.copy(stopping = true, levels = emptyList())
        DictationService.updateNotification(
            appContext,
            dictation.targetTitle,
            dictation.phase,
            stopping = true,
        )
        CoreBridge.nativeDictationStop()
    }

    /** Cancels pending accurate processing immediately while keeping any draft text already heard. */
    fun discardDictation() {
        if (!dictation.active) return
        val draft = dictation.preview.trim()
        val draftSource = dictationDraftSource
        val targetPath = dictationPath
        CoreBridge.nativeDictationDiscard()
        DictationService.stop(appContext)
        dictationJob?.cancel()
        dictationJob = null
        dictationPath = null
        dictationDraftSource = null
        dictation = DictationUiState()
        activeEditorView?.setDictationPreview("")
        if (draft.isNotEmpty() && targetPath != null) {
            applyFinalDictation(targetPath, draft, draftSource)
        }
    }

    /** Finishes dictation synchronously when the app is closing so the last phrase is saved. */
    fun stopDictationNow() {
        if (!dictation.active && dictationJob == null) return
        dictationJob?.cancel()
        dictationJob = null
        CoreBridge.nativeDictationClose()
        DictationService.stop(appContext)
        val raw = CoreBridge.nativeDictationTake()
        val targetPath = dictationPath
        runCatching { JSONObject(raw) }.getOrNull()?.optJSONObject("data")?.let { data ->
            val updates = data.optJSONArray("updates")
            if (updates != null && targetPath != null) {
                for (index in 0 until updates.length()) {
                    val update = updates.optJSONObject(index) ?: continue
                    if (update.optString("kind") == "final") {
                        val text = update.optString("text")
                        if (text.isNotBlank()) applyFinalDictation(targetPath, text)
                    }
                }
            }
        }
        dictationPath = null
        dictationDraftSource = null
        dictation = DictationUiState()
        activeEditorView?.setDictationPreview("")
    }

    private fun dictationJoinedText(existing: String, phrase: String, source: String? = null): String {
        val clean = phrase.trim().replace('\n', ' ').replace('\r', ' ')
        if (clean.isEmpty()) return ""
        if (source != null) {
            val label = when (source) {
                "system" -> "**Phone audio:** "
                else -> "**Microphone:** "
            }
            val line = existing.substringAfterLast('\n')
            if (!line.startsWith(label)) {
                val breaks = if (existing.isEmpty()) {
                    2
                } else {
                    existing.reversed().takeWhile { it == '\n' }.length.coerceAtMost(2)
                }
                return "\n\n".substring(breaks) + label + clean
            }
        }
        val needsSpace = existing.isNotEmpty() && !existing.last().isWhitespace()
        return if (needsSpace) " $clean" else clean
    }

    private fun applyFinalDictation(targetPath: String, text: String, source: String? = null) {
        val currentPath = state.tabs.getOrNull(state.activeTab)?.path
        val onTargetEditor =
            currentPath == targetPath &&
                state.editorMode == EditorMode.Source &&
                activeEditorView != null
        if (onTargetEditor) {
            val tab = state.tabs.getOrNull(state.activeTab)
            val prefix = if (source != null && tab != null) {
                val label = if (source == "system") "**Phone audio:** " else "**Microphone:** "
                val before = tab.text.take(tab.selection.coerceIn(0, tab.text.length))
                val line = before.substringAfterLast('\n')
                if (line.startsWith(label)) text else dictationJoinedText(before, text, source).trimStart()
            } else {
                text
            }
            activeEditorView?.insertDictation(prefix)
            return
        }
        val tabIndex = state.tabs.indexOfFirst { it.path == targetPath }
        if (tabIndex >= 0 && state.tabs[tabIndex].isLoaded) {
            val tab = state.tabs[tabIndex]
            val piece = dictationJoinedText(tab.text, text, source)
            if (piece.isEmpty()) return
            val updated = tab.text + piece
            val tabs = state.tabs.toMutableList()
            tabs[tabIndex] = tab.copy(
                text = updated,
                selection = updated.length,
                dirty = true,
            )
            state = state.copy(tabs = tabs)
            if (tabIndex == state.activeTab) {
                scope.launch {
                    refreshDerived(updated, force = state.editorMode == EditorMode.Preview)
                }
            }
            scope.launch {
                persistTab(tabIndex)
                persistTabs()
            }
            return
        }
        val repository = repository ?: return
        scope.launch {
            runCatching {
                val existing = withContext(Dispatchers.IO) {
                    runCatching { repository.readNote(targetPath) }.getOrDefault("")
                }
                val piece = dictationJoinedText(existing, text, source)
                if (piece.isEmpty()) return@runCatching
                withContext(Dispatchers.IO) {
                    repository.writeNote(targetPath, existing + piece)
                }
                rememberRecentEdit(targetPath)
            }
        }
    }

    private suspend fun pollDictation() {
        var lastNotifiedPhase: DictationPhase? = null
        var lastNotifiedTitle: String? = null
        while (true) {
            val currentPath = state.tabs.getOrNull(state.activeTab)?.path
            val targetPath = dictationPath
            val onTargetEditor =
                targetPath != null &&
                    currentPath == targetPath &&
                    state.editorMode == EditorMode.Source &&
                    activeEditorView != null
            if (!onTargetEditor) {
                activeEditorView?.setDictationPreview("")
            }
            val raw = CoreBridge.nativeDictationTake()
            val envelope = runCatching { JSONObject(raw) }.getOrNull()
            if (envelope == null || !envelope.optBoolean("ok")) {
                val message = envelope?.optString("error").orEmpty()
                if (message.isNotBlank()) showMessage(message)
                dictation = DictationUiState()
                activeEditorView?.setDictationPreview("")
                DictationService.stop(appContext)
                break
            }
            val data = envelope.optJSONObject("data") ?: break
            val phase = when (data.optString("phase")) {
                "loading" -> DictationPhase.Loading
                "listening" -> DictationPhase.Listening
                "paused" -> DictationPhase.Paused
                else -> DictationPhase.Off
            }
            val updates = data.optJSONArray("updates")
            var preview = dictation.preview
            var draftDirty = false
            if (updates != null) {
                for (index in 0 until updates.length()) {
                    val update = updates.optJSONObject(index) ?: continue
                    val text = update.optString("text")
                    val source = update.optString("source").takeIf { it.isNotBlank() && !update.isNull("source") }
                    when (update.optString("kind")) {
                        "draft" -> {
                            preview = text
                            dictationDraftSource = source
                            draftDirty = true
                        }
                        "final" -> {
                            preview = ""
                            dictationDraftSource = null
                            if (text.isNotBlank() && targetPath != null) {
                                applyFinalDictation(targetPath, text, source)
                                draftDirty = false
                            } else {
                                draftDirty = true
                            }
                        }
                    }
                }
            }
            if (phase == DictationPhase.Off) {
                activeEditorView?.setDictationPreview("")
            } else if (onTargetEditor && (draftDirty || preview.isNotEmpty())) {
                val inline = if (state.settings.dictationInlinePreview) preview else ""
                activeEditorView?.setDictationPreview(inline)
            }
            val levels = mutableListOf<DictationLevel>()
            val levelArray = data.optJSONArray("levels")
            if (levelArray != null) {
                for (index in 0 until levelArray.length()) {
                    val level = levelArray.optJSONObject(index) ?: continue
                    levels += DictationLevel(
                        source = level.optString("source", "microphone"),
                        value = level.optInt("value", 0).coerceIn(0, 6),
                        lost = level.optBoolean("lost", false),
                    )
                }
            }
            val nextLevels = if (
                (phase == DictationPhase.Paused || phase == DictationPhase.Loading) &&
                levels.isEmpty()
            ) {
                dictation.levels
            } else {
                levels
            }
            val error = data.optJSONObject("error")?.optString("message")?.takeIf { it.isNotBlank() }
            val noticeObj = data.optJSONObject("notice")
            if (noticeObj != null && noticeObj.optString("kind") == "show") {
                val items = noticeObj.optJSONArray("items")
                val fallback = (0 until (items?.length() ?: 0)).mapNotNull { idx ->
                    val item = items?.optJSONObject(idx) ?: return@mapNotNull null
                    val name = item.optString("name")
                    if (item.optString("source") == "microphone" && name.isNotBlank()) {
                        "Selected microphone disconnected — using $name"
                    } else {
                        null
                    }
                }.joinToString(" ")
                if (fallback.isNotBlank()) showMessage(fallback)
            }
            val nextTitle = if (phase == DictationPhase.Off) null else dictationPath?.let(::titleOf)
            val stopping = if (phase == DictationPhase.Off) false else dictation.stopping
            dictation = dictation.copy(
                phase = phase,
                preview = if (phase == DictationPhase.Off) "" else preview,
                levels = if (phase == DictationPhase.Off || stopping) emptyList() else nextLevels,
                error = null,
                targetPath = if (phase == DictationPhase.Off) null else dictationPath,
                targetTitle = nextTitle,
                stopping = stopping,
            )
            if (phase == DictationPhase.Off) {
                DictationService.stop(appContext)
            } else if (!stopping && (phase != lastNotifiedPhase || nextTitle != lastNotifiedTitle)) {
                lastNotifiedPhase = phase
                lastNotifiedTitle = nextTitle
                DictationService.updateNotification(appContext, nextTitle, phase, stopping = false)
            }
            if (error != null) showMessage(error)
            if (phase == DictationPhase.Off) break
            dictationWake.receive()
        }
        dictationPath = null
        dictationJob = null
    }


    fun toggleActiveTableSource() {
        activeEditorView?.toggleTableSource()
    }

    fun undoEditor() {
        activeEditorView?.undo()
    }

    fun redoEditor() {
        activeEditorView?.redo()
    }

    fun setEditorHistoryState(canUndo: Boolean, canRedo: Boolean) {
        if (state.editorCanUndo == canUndo && state.editorCanRedo == canRedo) return
        state = state.copy(editorCanUndo = canUndo, editorCanRedo = canRedo)
    }

    /** Applies a read-only preview checkbox toggle back to the note. */
    fun applyPreviewText(path: String, text: String) {
        if (path.isBlank()) return
        val tabIndex = state.tabs.indexOfFirst { it.path == path }
        val tabText = state.tabs.getOrNull(tabIndex)?.text
        val previewText = if (state.filePreview.path == path) state.filePreview.text else null
        val calendarText =
            if (state.calendar.previewPath == path) state.calendar.previewText else null
        if (tabText == text && previewText == text && calendarText == text) return
        val tabs = if (tabIndex >= 0) {
            state.tabs.toMutableList().also {
                it[tabIndex] = it[tabIndex].copy(text = text, dirty = true)
            }
        } else {
            state.tabs
        }
        state = state.copy(
            tabs = tabs,
            filePreview = if (state.filePreview.path == path) {
                state.filePreview.copy(text = text)
            } else {
                state.filePreview
            },
            calendar = if (state.calendar.previewPath == path) {
                state.calendar.copy(previewText = text)
            } else {
                state.calendar
            },
        )
        if (tabIndex >= 0) {
            scope.launch { persistTab(tabIndex) }
        } else {
            val repo = repository
            if (repo != null) {
                scope.launch { runCatching { repo.writeNote(path, text) } }
            }
        }
    }

    fun updateNativeEditor(text: String, selection: Int) {        val index = state.activeTab
        val tab = state.tabs.getOrNull(index) ?: return
        if (!tab.isLoaded) return
        if (text == tab.text) {
            val tabs = state.tabs.toMutableList()
            tabs[index] = tab.copy(selection = selection.coerceIn(0, tab.text.length))
            state = state.copy(tabs = tabs)
            schedulePersistTabs()
            return
        }
        updateEditor(
            TextFieldValue(
                text = text,
                selection = TextRange(selection.coerceIn(0, text.length)),
            ),
        )
    }

    fun saveActiveNow() {
        saveJob?.cancel()
        val index = state.activeTab
        val tab = state.tabs.getOrNull(index)
        if (tab == null || !tab.isLoaded) return
        scope.launch {
            persistTab(index)
            persistTabs()
        }
    }

    private suspend fun persistTab(index: Int) {
        val repository = repository ?: return
        val tab = state.tabs.getOrNull(index) ?: return
        if (!tab.dirty || !tab.isLoaded) return
        try {
            repository.writeNote(tab.path, tab.text)
            rememberRecentEdit(tab.path)
            if (index == state.activeTab) {
                val key = locatorKey()
                if (key.isNotEmpty()) {
                    withContext(Dispatchers.IO) {
                        ActiveNoteCache.save(appContext, key, tab.path, tab.text)
                    }
                }
            }
            val tabs = state.tabs.toMutableList()
            val current = tabs.getOrNull(index)
            if (current != null && current.path == tab.path && current.text == tab.text) {
                tabs[index] = current.copy(dirty = false)
                state = state.copy(tabs = tabs)
            }
        } catch (error: Throwable) {
            error.rethrowIfCancelled()
            state = state.copy(message = error.message ?: "Could not save the note")
        }
    }

    private suspend fun refreshDerived(text: String, force: Boolean = false) {
        val language = state.tabs.getOrNull(state.activeTab)?.language
        try {
            if (language != null) {
                val stats = withContext(Dispatchers.IO) {
                    CoreJson.stats(CoreBridge.nativeStats(text))
                }
                if (state.tabs.getOrNull(state.activeTab)?.text == text) {
                    state = state.copy(
                        headings = emptyList(),
                        stats = stats,
                        lines = emptyList(),
                        markdownText = "",
                    )
                }
                return
            }
            // One native crossing builds the line model once and derives the
            // outline from it; opening a note used to parse it three times.
            val tooLarge = !force && (
                text.length > LIVE_MODEL_CHAR_LIMIT ||
                    text.count { it == '\n' } > LIVE_MODEL_LINE_LIMIT
                )
            if (tooLarge) {
                val stats = withContext(Dispatchers.IO) {
                    CoreJson.stats(CoreBridge.nativeStats(text))
                }
                if (state.tabs.getOrNull(state.activeTab)?.text == text) {
                    state = state.copy(
                        headings = emptyList(),
                        stats = stats,
                        lines = emptyList(),
                        markdownText = "",
                    )
                }
                return
            }
            val raw = withContext(Dispatchers.IO) {
                CoreBridge.nativeAnalyze(text)
            }
            val analysis = withContext(Dispatchers.IO) {
                CoreJson.analyze(raw)
            }
            if (state.tabs.getOrNull(state.activeTab)?.text == text) {
                state = state.copy(
                    headings = analysis.headings,
                    stats = analysis.stats,
                    lines = analysis.lines,
                    markdownText = text,
                )
            }
        } catch (error: Throwable) {
            error.rethrowIfCancelled()
            // Derived data is cosmetic; a failed parse must not break editing.
        }
    }

    fun selectTab(
        index: Int,
        modeOverride: EditorMode? = null,
        focusEditor: Boolean = false,
        pushHistory: Boolean = false,
        /**
         * Runs once the switched tab's first frame is on screen. The tab list
         * keeps its popup open until then, so neither the previous note nor a
         * blank editor flashes between the switch and the new render.
         */
        onReady: (() -> Unit)? = null,
    ) {
        flushPendingPropertyEdit()
        if (state.find.open) closeFindBar()
        if (index !in state.tabs.indices) {
            state = state.copy(drawer = null)
            onReady?.invoke()
            return
        }
        saveActiveNow()
        val target = state.tabs[index]
        val mode = modeOverride ?: target.mode
        val focusReq = if (focusEditor) state.focusRequestId + 1 else state.focusRequestId

        val wasPendingMenuSwitch = pendingMenuTabSwitch
        pendingMenuTabSwitch = false
        if (!target.isLoaded) {
            // Switch right away so the tab row turns active and the menu can
            // close once the first frame renders.
            state = state.copy(
                activeTab = index,
                editorMode = mode,
                recentFiles = RecentStore.remember(appContext, locatorKey(), target.path),
                viewerPath = null,
                focusRequestId = focusReq,
                drawer = null,
                titleRenamePath = null,
                titleRenameValue = "",
            )
            loadTabContent(index, modeOverride, focusEditor, pushHistory, onReady)
            return
        }

        val sameTab = index == state.activeTab && !wasPendingMenuSwitch
        val tabs = if (mode != target.mode) {
            val list = state.tabs.toMutableList()
            list[index] = target.copy(mode = mode)
            list
        } else {
            state.tabs
        }
        state = state.copy(
            tabs = tabs,
            activeTab = index,
            editorMode = mode,
            recentFiles = RecentStore.remember(appContext, locatorKey(), target.path),
            // Kept open until the editor has drawn the new tab.
            drawer = if (sameTab) null else state.drawer,
            viewerPath = null,
            focusRequestId = focusReq,
            titleRenamePath = if (sameTab) state.titleRenamePath else null,
            titleRenameValue = if (sameTab) state.titleRenameValue else "",
        )
        if (sameTab) {
            onReady?.invoke()
        } else {
            val view = if (state.viewerPath == null) activeEditorView else null
            val hitSnapshot = view?.showTabSnapshotIfCached(
                target.text,
                target.language,
                mode == EditorMode.Preview,
                target.path,
                propertiesCollapsed(),
            ) == true
            if (hitSnapshot) {
                // Close the menu on the very next frame while the cached 1:1
                // snapshot covers the editor; the live fast 1x render replaces
                // it invisibly as soon as its buffer latches.
                onReady?.invoke()
            } else {
                awaitTabFrame(target.path, onReady)
            }
            // Start loading the new note into the native surface immediately
            // instead of waiting ~40 ms for Compose's AndroidView.update pass.
            view?.let {
                it.setEditorPreview(mode == EditorMode.Preview)
                it.setEditor(
                    target.text,
                    target.selection,
                    target.language,
                    target.path,
                    propertiesCollapsed(),
                )
            }
        }
        if (pushHistory) pushHistory(target.path)
        scope.launch {
            refreshDerived(
                target.text,
                force = mode == EditorMode.Preview,
            )
        }
        persistTabs()
    }

    /** Loads an unloaded tab's body into memory and triggers outline/stats derivation. */
    private fun loadTabContent(
        index: Int,
        modeOverride: EditorMode? = null,
        focusEditor: Boolean = false,
        pushHistory: Boolean = false,
        onReady: (() -> Unit)? = null,
    ) {
        val repository = repository ?: return
        val target = state.tabs.getOrNull(index) ?: return
        val mode = modeOverride ?: target.mode
        val focusReq = if (focusEditor) state.focusRequestId + 1 else state.focusRequestId

        scope.launch {
            try {
                val text = repository.readNotePreferPath(target.path, target.uri)
                val loaded = target.copy(
                    text = text,
                    selection = target.selection.coerceIn(0, text.length),
                    mode = mode,
                    uri = repository.uriFor(target.path) ?: target.uri,
                    isLoaded = true,
                )
                val tabs = state.tabs.toMutableList()
                val cur = tabs.indexOfFirst { it.path == target.path }
                if (cur >= 0) {
                    tabs[cur] = loaded
                    // The user may have picked another tab while this body was
                    // loading; only the still-active tab owns the editor state.
                    val stillActive = state.tabs.getOrNull(state.activeTab)?.path == loaded.path
                    state = if (stillActive) {
                        state.copy(
                            tabs = tabs,
                            activeTab = cur,
                            editorMode = mode,
                            recentFiles = RecentStore.remember(appContext, locatorKey(), loaded.path),
                            // Kept open until the editor has drawn the new tab.
                            viewerPath = null,
                            focusRequestId = focusReq,
                            drawer = null,
                        )
                    } else {
                        state.copy(tabs = tabs)
                    }
                    if (pushHistory) pushHistory(loaded.path)
                    if (stillActive) awaitTabFrame(loaded.path, onReady)
                    refreshDerived(
                        loaded.text,
                        force = mode == EditorMode.Preview,
                    )
                    persistTabs()
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(
                    message = error.message ?: "Could not read the note",
                    drawer = null,
                )
                onReady?.invoke()
            }
        }
    }

    /** Called by the editor view once [path]'s first frame is on screen. */
    fun onTabFrameShown(path: String) {
        if (pendingFramePath != path) return
        finishPendingFrame()
    }

    private fun awaitTabFrame(path: String, onReady: (() -> Unit)?) {
        awaitTabFrame(path, onReady, 600L)
    }

    private fun awaitTabFrame(path: String, onReady: (() -> Unit)?, fallbackMs: Long) {
        pendingFramePath = path
        pendingFrameReady = onReady
        // Fallback for surfaces that never draw (not attached yet): never
        // leave the drawer or the tab list hanging on a missing callback.
        scope.launch {
            delay(fallbackMs)
            if (pendingFramePath == path) finishPendingFrame()
        }
    }

    private fun finishPendingFrame() {
        val ready = pendingFrameReady
        pendingFramePath = null
        pendingFrameReady = null
        if (state.drawer != null) state = state.copy(drawer = null)
        ready?.invoke()
    }

    fun closeTab(index: Int) {
        flushPendingPropertyEdit()
        if (index !in state.tabs.indices) return
        saveJob?.cancel()
        val closing = state.tabs[index]
        if (closing.dirty && closing.isLoaded) {
            val repository = repository
            if (repository != null) {
                scope.launch {
                    val saved = runCatching {
                        repository.writeNote(closing.path, closing.text)
                    }.isSuccess
                    if (saved) rememberRecentEdit(closing.path)
                }
            }
        }
        val closingActive = index == state.activeTab
        val keepMenuOpen = tabsMenuOpen
        menuVisualActiveTab = null
        val active = removeTabState(index)
        if (active >= 0) {
            if (keepMenuOpen) {
                if (closingActive) {
                    pendingMenuTabSwitch = true
                }
            } else {
                val target = state.tabs[active]
                if (!target.isLoaded) {
                    loadTabContent(active)
                } else {
                    val mode = target.mode
                    state = state.copy(editorMode = mode)
                    scope.launch {
                        refreshDerived(
                            target.text,
                            force = mode == EditorMode.Preview,
                        )
                    }
                }
            }
        } else {
            tabsMenuOpen = false
            popupCover = false
            pendingMenuTabSwitch = false
            menuVisualActiveTab = null
            state = state.copy(headings = emptyList(), stats = DocStats(0, 0, 0), lines = emptyList(), markdownText = "")
        }
        persistTabs()
    }

    /** Closes every open tab; dirty documents are saved first. */
    fun closeAllTabs() {
        tabsMenuOpen = false
        popupCover = false
        pendingMenuTabSwitch = false
        menuVisualActiveTab = null
        if (state.tabs.isEmpty()) return
        saveJob?.cancel()
        val dirty = state.tabs.filter { it.dirty && it.isLoaded }
        val repository = repository
        state = state.copy(
            tabs = emptyList(),
            activeTab = -1,
            headings = emptyList(),
            stats = DocStats(0, 0, 0),
            lines = emptyList(),
            markdownText = "",
            titleRenamePath = null,
            titleRenameValue = "",
        )
        persistTabs()
        if (repository != null && dirty.isNotEmpty()) {
            scope.launch {
                for (tab in dirty) {
                    val saved = runCatching {
                        repository.writeNote(tab.path, tab.text)
                    }.isSuccess
                    if (saved) rememberRecentEdit(tab.path)
                }
            }
        }
    }

    private fun removeTabState(index: Int): Int {
        if (index !in state.tabs.indices) return state.activeTab
        val tabs = state.tabs.toMutableList().also { it.removeAt(index) }
        val active = when {
            tabs.isEmpty() -> -1
            index < state.activeTab -> state.activeTab - 1
            index == state.activeTab -> index.coerceAtMost(tabs.lastIndex)
            else -> state.activeTab
        }
        val removedPath = state.tabs[index].path
        val clearTitleRename = state.titleRenamePath == removedPath
        state = state.copy(
            tabs = tabs,
            activeTab = active,
            titleRenamePath = if (clearTitleRename) null else state.titleRenamePath,
            titleRenameValue = if (clearTitleRename) "" else state.titleRenameValue,
        )
        return active
    }

    fun confirmDeleteActive() {
        state.tabs.getOrNull(state.activeTab)?.let { tab ->
            state = state.copy(deletePath = tab.path)
        }
    }

    fun dismissDelete() {
        state = state.copy(deletePath = null)
    }

    fun deleteConfirmed() {
        val path = state.deletePath ?: return
        val repository = repository ?: return
        val isFolder = isFolderPath(path)
        // A folder delete also closes every tab below it.
        val affected = state.tabs.indices
            .filter { index ->
                val tab = state.tabs[index]
                tab.path == path || tab.path.startsWith("$path/")
            }
            .sortedDescending()
        state = state.copy(deletePath = null)
        scope.launch {
            try {
                repository.deleteEntry(path, isFolder)
                val syncKey = locatorKey()
                if (syncKey.isNotEmpty()) syncRecords.removeTree(syncKey, path)
                for (index in affected) removeTabState(index)
                val active = state.activeTab
                if (active in state.tabs.indices) {
                    val target = state.tabs[active]
                    if (!target.isLoaded) {
                        loadTabContent(active)
                    } else {
                        refreshDerived(
                            target.text,
                            force = state.editorMode == EditorMode.Preview,
                        )
                    }
                } else {
                    state = state.copy(
                        headings = emptyList(),
                        stats = DocStats(0, 0, 0),
                        lines = emptyList(),
                        markdownText = "",
                    )
                }
                val bookmarks = state.bookmarks.removingTree(path)
                val history = state.history.filterNot {
                    it == path || it.startsWith("$path/")
                }
                val collapsed = state.collapsedFolders.filterNot {
                    it == path || it.startsWith("$path/")
                }.toSet()
                val lists = loadFileLists(repository)
                state = state.copy(
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                    bookmarks = bookmarks,
                    history = history,
                    collapsedFolders = collapsed,
                    recentFiles = RecentStore.removeTree(appContext, syncKey, path),
                    recentEditedFiles = RecentStore.removeTreeEdited(appContext, syncKey, path),
                )
                persistTabs()
                persistBookmarks()
                persistCollapsedFolders(collapsed)
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not delete")
            }
        }
    }

    // ----------------------------------------------------------------- rename

    fun beginRename() {
        val tab = state.tabs.getOrNull(state.activeTab) ?: return
        state = state.copy(renamePath = tab.path, renameValue = tab.title)
    }

    fun updateRenameValue(value: String) {
        state = state.copy(renameValue = value)
    }

    fun dismissRename() {
        state = state.copy(renamePath = null, renameValue = "")
    }

    /** Starts inline rename of the active note directly inside the header title pill. */
    fun beginTitleRename() {
        val tab = state.tabs.getOrNull(state.activeTab) ?: return
        state = state.copy(titleRenamePath = tab.path, titleRenameValue = tab.title)
    }

    fun updateTitleRenameValue(value: String) {
        if (state.titleRenamePath == null) return
        state = state.copy(titleRenameValue = value)
    }

    fun dismissTitleRename() {
        if (state.titleRenamePath == null) return
        state = state.copy(titleRenamePath = null, titleRenameValue = "")
    }

    // ------------------------------------------------------------ explorer rename

    /** Starts inline rename of a tree row; works for folders and files. */
    fun beginExplorerRename(path: String, isFolder: Boolean) {
        if (path.isBlank()) return
        state = state.copy(
            explorerRenamePath = path,
            explorerRenameValue = path.substringAfterLast('/'),
            explorerRenameFolder = isFolder,
            openAfterRenamePath = null,
            // The row must be visible for the editor to sit on it.
            fileQuery = "",
        )
    }

    fun dismissExplorerRename() {
        state = state.copy(
            explorerRenamePath = null,
            explorerRenameValue = "",
            explorerRenameFolder = false,
            openAfterRenamePath = null,
        )
    }

    /** Closes every explorer popup (inline rename, action menu, move picker). */
    private fun closeExplorerActions() {
        state = state.copy(
            explorerRenamePath = null,
            explorerRenameValue = "",
            explorerRenameFolder = false,
            openAfterRenamePath = null,
            explorerMenuPath = null,
            movePath = null,
        )
    }

    /** Mirrors the inline editor text so a tap in the tree can commit it. */
    fun updateExplorerRenameValue(value: String) {
        if (state.explorerRenamePath == null) return
        state = state.copy(explorerRenameValue = value)
    }

    fun confirmExplorerRename(value: String? = null) {
        val oldPath = state.explorerRenamePath ?: return
        val repository = repository ?: return
        val isFolder = state.explorerRenameFolder
        // Captured before dismissing the editor, which clears it.
        val openAfter = state.openAfterRenamePath
        val typed = (value ?: state.explorerRenameValue).trim()
        if (typed.isEmpty()) {
            dismissExplorerRename()
            return
        }
        if (typed == "." || typed == ".." || typed.contains('/') || typed.contains('\\')) {
            state = state.copy(message = if (isFolder) "Invalid folder name" else "Invalid note name")
            return
        }
        val parent = oldPath.substringBeforeLast('/', "")
        val fileName = if (isFolder) {
            typed
        } else {
            val oldExtension = oldPath.substringAfterLast('.', "")
            val newHasExtension = typed.substringAfterLast('.', "").isNotEmpty()
            when {
                isMarkdownName(oldPath) -> if (isMarkdownName(typed)) typed else "$typed.md"
                oldExtension.isNotEmpty() && !newHasExtension -> "$typed.$oldExtension"
                else -> typed
            }
        }
        val newPath = if (parent.isEmpty()) fileName else "$parent/$fileName"
        if (newPath == oldPath) {
            dismissExplorerRename()
            // The default name was accepted as is: go straight to the note.
            if (openAfter != null) openRenamedNote(openAfter)
            return
        }
        // Check the target against the tree before touching the disk: the
        // rename would otherwise fail only after the editor is gone, and the
        // SAF file path has no existence check of its own. Keeping the editor
        // open lets the user pick another name.
        if (state.entries.any { it.path == newPath } || newPath in state.folders) {
            state = state.copy(
                message = "Already exists: ${newPath.substringAfterLast('/')}",
            )
            return
        }
        // Close the editor before the IO round trip; otherwise IME "done" and
        // a tap outside could submit the same rename twice.
        dismissExplorerRename()
        // Paint the new name right away. Waiting for the disk round trip let
        // the row fall back to its old name for a moment and then re-sort,
        // which read as the whole tree rebuilding itself.
        applyExplorerRenameLocally(oldPath, newPath)
        scope.launch {
            try {
                if (isFolder) {
                    repository.renameFolder(oldPath, newPath)
                } else {
                    repository.renameNote(oldPath, newPath)
                }
                applyPathChange(oldPath, newPath)
                if (openAfter != null) openRenamedNote(renamePathUnder(openAfter, oldPath, newPath))
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                // Roll the optimistic rows back to what is actually on disk.
                val restored = runCatching { loadFileLists(repository, refresh = true) }.getOrNull()
                state = state.copy(
                    message = error.message ?: "Rename failed",
                    entries = restored?.entries ?: state.entries,
                    folders = restored?.folders ?: state.folders,
                    explorerTree = restored?.tree ?: state.explorerTree,
                    collapsedFolders = restored?.let { live ->
                        state.collapsedFolders.filterTo(mutableSetOf()) { it in live.folders }
                    } ?: state.collapsedFolders,
                )
            }
        }
    }

    /**
     * Rewrites the explorer rows before the rename reaches the disk. The tree
     * built here matches the one [applyPathChange] loads afterwards, so the
     * native list is repainted once instead of twice.
     */
    private fun applyExplorerRenameLocally(oldPath: String, newPath: String) {
        val entries = state.entries.map { entry ->
            val path = renamePathUnder(entry.path, oldPath, newPath)
            if (path == entry.path) {
                entry
            } else {
                entry.copy(
                    path = path,
                    name = path.substringAfterLast('/'),
                    isNote = isMarkdownName(path),
                    extension = path.substringAfterLast('.', "").lowercase(),
                    isCode = codeLanguageFor(path) != null,
                )
            }
        }
        val folders = state.folders.map { renamePathUnder(it, oldPath, newPath) }
        // Collapsed rows must follow the rename too, or a renamed folder
        // flashes open until the disk reload arrives.
        val collapsed = state.collapsedFolders.mapTo(mutableSetOf()) {
            renamePathUnder(it, oldPath, newPath)
        }
        state = state.copy(
            entries = entries,
            folders = folders,
            explorerTree = buildExplorerTree(entries, folders),
            collapsedFolders = collapsed,
        )
    }

    /**
     * Opens a note that was created from the explorer row menu once its inline
     * rename is done, so naming it is the last step before writing.
     */
    private fun openRenamedNote(path: String) {
        openNote(path, modeOverride = EditorMode.Source, focusEditor = true)
    }

    /** Rewrites every path-bearing piece of UI state after a rename or move. */
    private suspend fun applyPathChange(oldPath: String, newPath: String) {
        val repository = repository ?: return
        val syncKey = locatorKey()
        if (syncKey.isNotEmpty()) syncRecords.renameTree(syncKey, oldPath, newPath)
        val tabs = state.tabs.map { tab ->
            if (tab.path == oldPath || tab.path.startsWith("$oldPath/")) {
                val path = renamePathUnder(tab.path, oldPath, newPath)
                tab.copy(path = path, title = titleOf(path), language = codeLanguageFor(path))
            } else {
                tab
            }
        }
        val bookmarks = state.bookmarks.renamingTree(oldPath, newPath)
        val history = state.history.map { renamePathUnder(it, oldPath, newPath) }
        val collapsed = state.collapsedFolders.mapTo(mutableSetOf()) {
            renamePathUnder(it, oldPath, newPath)
        }
        val lists = loadFileLists(repository)
        state = state.copy(
            tabs = tabs,
            notes = lists.notes,
            entries = lists.entries,
            folders = lists.folders,
            explorerTree = lists.tree,
            bookmarks = bookmarks,
            history = history,
            collapsedFolders = collapsed,
            recentFiles = RecentStore.renameTree(appContext, syncKey, oldPath, newPath),
            recentEditedFiles = RecentStore.renameTreeEdited(appContext, syncKey, oldPath, newPath),
        )
        persistTabs()
        persistBookmarks()
        persistCollapsedFolders(collapsed)
        val active = state.activeTab
        dictationPath?.let { path ->
            val moved = renamePathUnder(path, oldPath, newPath)
            if (moved != path) {
                dictationPath = moved
                dictation = dictation.copy(targetPath = moved, targetTitle = titleOf(moved))
            }
        }
        if (active in tabs.indices && tabs[active].isLoaded) {
            refreshDerived(
                tabs[active].text,
                force = tabs[active].mode == EditorMode.Preview,
            )
        }
    }

    // ------------------------------------------------------------ explorer menu

    /** Opens the action sheet for a tree row (long press). */
    fun openExplorerMenu(path: String) {
        if (path.isBlank()) return
        val known = isFolderPath(path) || state.entries.any { it.path == path }
        if (!known) return
        dismissExplorerRename()
        state = state.copy(explorerMenuPath = path, movePath = null)
    }

    fun dismissExplorerMenu() {
        state = state.copy(explorerMenuPath = null)
    }

    fun menuNewNote(path: String) {
        // The sheet must go first: creating a note or a folder is async, and
        // the folder flow then opens the inline rename editor underneath it.
        state = state.copy(explorerMenuPath = null)
        // Rename before editing: the note stays closed until the user has
        // named it in the tree.
        createNoteUnder(parentFolderOf(path), open = false, renameInline = true)
    }

    fun menuNewFolder(path: String) {
        state = state.copy(explorerMenuPath = null)
        createFolderUnder(parentFolderOf(path))
    }

    fun menuRename(path: String) {
        state = state.copy(explorerMenuPath = null)
        beginExplorerRename(path, isFolderPath(path))
    }

    fun menuDuplicate(path: String) {
        val repository = repository ?: return
        val isFolder = isFolderPath(path)
        val used = (state.folders + state.entries.map { it.path }).toHashSet()
        val target = uniquePath(duplicatePath(path), used)
        state = state.copy(explorerMenuPath = null)
        scope.launch {
            try {
                repository.copyEntry(path, target, isFolder)
                val lists = loadFileLists(repository)
                state = state.copy(
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                    message = "Copied to ${target.substringAfterLast('/')}",
                )
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not copy")
            }
        }
    }

    fun menuCopyPath(path: String) {
        state = state.copy(explorerMenuPath = null)
        val clipboard = appContext.getSystemService(ClipboardManager::class.java)
        if (clipboard == null) {
            state = state.copy(message = "Clipboard is unavailable")
            return
        }
        clipboard.setPrimaryClip(ClipData.newPlainText("Vault path", path))
        state = state.copy(message = "Path copied")
    }

    fun menuMove(path: String) {
        state = state.copy(explorerMenuPath = null, movePath = path)
    }

    fun dismissMove() {
        state = state.copy(movePath = null)
    }

    fun moveTo(targetFolder: String) {
        val path = state.movePath ?: return
        val repository = repository ?: return
        val isFolder = isFolderPath(path)
        val parent = path.substringBeforeLast('/', "")
        if (parent == targetFolder) {
            dismissMove()
            return
        }
        if (isFolder && (targetFolder == path || targetFolder.startsWith("$path/"))) {
            state = state.copy(message = "Cannot move a folder into itself")
            return
        }
        val newPath = movePathTo(path, targetFolder)
        if (isFolderPath(newPath) || state.entries.any { it.path == newPath }) {
            state = state.copy(message = "Already exists: $newPath")
            return
        }
        state = state.copy(movePath = null)
        scope.launch {
            try {
                repository.moveEntry(path, newPath, isFolder)
                applyPathChange(path, newPath)
                expandAncestors(targetFolder)
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Move failed")
            }
        }
    }

    fun menuDelete(path: String) {
        state = state.copy(explorerMenuPath = null, deletePath = path)
    }

    private fun isFolderPath(path: String): Boolean = state.folders.contains(path)

    private fun parentFolderOf(path: String): String =
        if (isFolderPath(path)) path else path.substringBeforeLast('/', "")

    /** File and folder names directly inside [parent]. */
    private fun childNames(parent: String): Set<String> {
        val prefix = if (parent.isEmpty()) "" else "$parent/"
        val used = HashSet<String>()
        for (folder in state.folders) {
            if (folder.startsWith(prefix)) {
                val rest = folder.substring(prefix.length)
                if (rest.isNotEmpty() && '/' !in rest) used.add(rest)
            }
        }
        for (entry in state.entries) {
            if (entry.path.startsWith(prefix)) {
                val rest = entry.path.substring(prefix.length)
                if (rest.isNotEmpty() && '/' !in rest) used.add(rest)
            }
        }
        return used
    }

    private fun uniqueUntitled(parent: String, extension: String = ""): String {
        val baseName = appStringsFor(appLocale()).untitledName
        val used = childNames(parent).map { it.lowercase() }.toSet()
        var counter = 0
        var stem = baseName
        while ("$stem$extension".lowercase() in used) {
            counter += 1
            stem = "$baseName $counter"
        }
        return "$stem$extension"
    }

    /**
     * Picks the first free localized untitled note name under [parent] and
     * creates it. Loads the real vault listing when memory is still empty (for
     * example on a cold-start launcher shortcut) and retries on
     * `"Already exists"` so a stale tree can never block creating a new note.
     */
    private suspend fun createUniqueNote(
        repository: VaultRepository,
        parent: String,
        extension: String = ".md",
    ): Pair<String, String> {
        val baseName = appStringsFor(appLocale()).untitledName
        val used = childNames(parent).map { it.lowercase() }.toMutableSet()
        if (state.entries.isEmpty() && state.folders.isEmpty()) {
            val lists = runCatching { loadFileLists(repository) }.getOrNull()
            if (lists != null) {
                val prefix = if (parent.isEmpty()) "" else "$parent/"
                for (folder in lists.folders) {
                    if (folder.startsWith(prefix)) {
                        val rest = folder.substring(prefix.length)
                        if (rest.isNotEmpty() && '/' !in rest) used.add(rest.lowercase())
                    }
                }
                for (entry in lists.entries) {
                    if (entry.path.startsWith(prefix)) {
                        val rest = entry.path.substring(prefix.length)
                        if (rest.isNotEmpty() && '/' !in rest) used.add(rest.lowercase())
                    }
                }
            }
        }
        var counter = 0
        while (counter < 10_000) {
            val stem = if (counter == 0) baseName else "$baseName $counter"
            val name = "$stem$extension"
            if (name.lowercase() in used) {
                counter += 1
                continue
            }
            val path = if (parent.isEmpty()) name else "$parent/$name"
            try {
                repository.createNote(path, "")
                return name to path
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                val msg = error.message.orEmpty()
                if (msg.contains("Already exists", ignoreCase = true) ||
                    msg.contains("exists", ignoreCase = true)
                ) {
                    used.add(name.lowercase())
                    counter += 1
                    continue
                }
                throw error
            }
        }
        error("Could not find a free note name")
    }

    private fun expandAncestors(path: String) {
        if (path.isEmpty()) return
        val collapsed = state.collapsedFolders.toMutableSet()
        var current = path
        while (current.isNotEmpty()) {
            collapsed.remove(current)
            current = current.substringBeforeLast('/', "")
        }
        state = state.copy(collapsedFolders = collapsed)
        persistCollapsedFolders(collapsed)
    }

    /**
     * Creates "Untitled.md" inside [parent]. With [renameInline] the note is
     * not opened: the tree lands on its new row and starts the same inline
     * rename the new-folder flow uses, so the user can name it first.
     */
    private fun createNoteUnder(
        parent: String,
        open: Boolean,
        renameInline: Boolean = false,
    ) {
        val repository = repository ?: return
        scope.launch {
            try {
                val (name, path) = createUniqueNote(repository, parent, ".md")
                val lists = loadFileLists(repository)
                if (renameInline) {
                    val collapsed = expandedForNewEntry(parent)
                    state = state.copy(
                        notes = lists.notes,
                        entries = lists.entries,
                        folders = lists.folders,
                        explorerTree = lists.tree,
                        collapsedFolders = collapsed,
                        drawer = Drawer.Left,
                        drawerMode = DrawerMode.Files,
                        fileQuery = "",
                        explorerRenamePath = path,
                        explorerRenameValue = name,
                        explorerRenameFolder = false,
                        // Open it as soon as the name is confirmed.
                        openAfterRenamePath = path,
                    )
                    persistCollapsedFolders(collapsed)
                } else {
                    state = state.copy(
                        notes = lists.notes,
                        entries = lists.entries,
                        folders = lists.folders,
                        explorerTree = lists.tree,
                    )
                    if (open) {
                        // The drawer closes from openNote() once the note is loaded.
                        openNote(path, modeOverride = EditorMode.Source, focusEditor = true)
                    }
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not create a note")
            }
        }
    }

    /** Collapsed set with [parent] and its ancestors opened for a new row. */
    private fun expandedForNewEntry(parent: String): MutableSet<String> =
        state.collapsedFolders.toMutableSet().also { set ->
            var current = parent
            while (current.isNotEmpty()) {
                set.remove(current)
                current = current.substringBeforeLast('/', "")
            }
        }

    // ------------------------------------------------------------- new folder

    /**
     * Creates the folder first and then renames it inline, like Obsidian: the
     * tree always has a real row for the editor and an abandoned rename leaves
     * an "Untitled" folder instead of discarding the action.
     */
    fun beginNewFolder() = createFolderUnder("")

    private fun createFolderUnder(parent: String) {
        val repository = repository ?: return
        scope.launch {
            try {
                val name = uniqueUntitled(parent)
                val path = if (parent.isEmpty()) name else "$parent/$name"
                repository.createFolder(path)
                val lists = loadFileLists(repository)
                val collapsed = expandedForNewEntry(parent)
                state = state.copy(
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                    collapsedFolders = collapsed,
                    drawer = Drawer.Left,
                    drawerMode = DrawerMode.Files,
                    fileQuery = "",
                    explorerRenamePath = path,
                    explorerRenameValue = name,
                    explorerRenameFolder = true,
                    openAfterRenamePath = null,
                )
                persistCollapsedFolders(collapsed)
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not create the folder")
            }
        }
    }

    fun confirmRename() {
        val oldPath = state.renamePath ?: return
        val repository = repository ?: return
        val newPath = resolveNoteRenamePath(oldPath, state.renameValue)
        if (newPath == null) {
            state = state.copy(message = "Invalid note name")
            return
        }
        if (newPath == oldPath) {
            dismissRename()
            return
        }
        if (state.entries.any { it.path == newPath } || newPath in state.folders) {
            state = state.copy(message = "Already exists: ${newPath.substringAfterLast('/')}")
            return
        }
        executeNoteRename(repository, oldPath, newPath)
    }

    fun confirmTitleRename(value: String? = null) {
        val oldPath = state.titleRenamePath ?: return
        val repository = repository ?: return
        val raw = value ?: state.titleRenameValue
        if (raw.trim().isEmpty()) {
            dismissTitleRename()
            return
        }
        val newPath = resolveNoteRenamePath(oldPath, raw)
        if (newPath == null) {
            state = state.copy(message = "Invalid note name")
            return
        }
        if (newPath == oldPath) {
            dismissTitleRename()
            return
        }
        if (state.entries.any { it.path == newPath } || newPath in state.folders) {
            state = state.copy(message = "Already exists: ${newPath.substringAfterLast('/')}")
            return
        }
        executeNoteRename(repository, oldPath, newPath)
    }

    private fun executeNoteRename(
        repository: VaultRepository,
        oldPath: String,
        newPath: String,
    ) {
        val nextTitle = titleOf(newPath)
        val optimisticTabs = state.tabs.map { tab ->
            if (tab.path == oldPath) tab.copy(title = nextTitle) else tab
        }
        // Apply the new title and close the rename UI in one state update so
        // the pill never flashes the old file name while disk IO runs.
        state = state.copy(
            tabs = optimisticTabs,
            renamePath = null,
            renameValue = "",
            titleRenamePath = null,
            titleRenameValue = "",
        )
        scope.launch {
            try {
                repository.renameNote(oldPath, newPath)
                val tabs = state.tabs.toMutableList()
                val index = tabs.indexOfFirst { it.path == oldPath }
                if (index >= 0) {
                    tabs[index] = tabs[index].copy(
                        path = newPath,
                        title = nextTitle,
                        language = codeLanguageFor(newPath),
                    )
                }
                val bookmarks = state.bookmarks.renaming(oldPath, newPath)
                if (dictationPath == oldPath) {
                    dictationPath = newPath
                    dictation = dictation.copy(targetPath = newPath, targetTitle = nextTitle)
                }
                val syncKey = locatorKey()
                if (syncKey.isNotEmpty()) syncRecords.renameTree(syncKey, oldPath, newPath)
                val history = state.history.map { renamePathUnder(it, oldPath, newPath) }
                val lists = loadFileLists(repository)
                state = state.copy(
                    tabs = tabs,
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                    bookmarks = bookmarks,
                    history = history,
                    recentFiles = RecentStore.rename(appContext, syncKey, oldPath, newPath),
                    recentEditedFiles = RecentStore.renameEdited(appContext, syncKey, oldPath, newPath),
                )
                persistTabs()
                persistBookmarks()
                if (index >= 0 && index == state.activeTab && tabs[index].isLoaded) {
                    refreshDerived(
                        state.tabs[index].text,
                        force = state.tabs[index].mode == EditorMode.Preview,
                    )
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                val restoredTitle = titleOf(oldPath)
                val rolledBackTabs = state.tabs.map { tab ->
                    if (tab.path == oldPath) tab.copy(title = restoredTitle) else tab
                }
                state = state.copy(
                    tabs = rolledBackTabs,
                    message = error.message ?: "Rename failed",
                )
            }
        }
    }

    // -------------------------------------------------------------- bookmarks

    fun toggleBookmarkActive() {
        val path = state.tabs.getOrNull(state.activeTab)?.path ?: return
        toggleBookmark(path)
    }

    fun toggleBookmark(path: String) {
        if (path.isBlank()) return
        val current = state.bookmarks
        val next = if (current.contains(path)) {
            current.without(path)
        } else {
            current.copy(root = current.root + path)
        }
        state = state.copy(bookmarks = next)
        persistBookmarks()
    }

    /** Creates a bookmark folder and expands it; the row can be renamed right after. */
    fun createBookmarkGroup() {
        val base = "New folder"
        var title = base
        var counter = 2
        val groups = state.bookmarks.groups
        while (groups.any { it.title == title }) {
            title = "$base $counter"
            counter += 1
        }
        state = state.copy(
            bookmarks = state.bookmarks.copy(groups = groups + BookmarkGroup(title)),
            expandedBookmarkGroups = state.expandedBookmarkGroups + title,
        )
        persistBookmarks()
    }

    fun renameBookmarkGroup(index: Int, title: String) {
        val clean = title.trim()
        val groups = state.bookmarks.groups
        val old = groups.getOrNull(index) ?: return
        if (clean.isEmpty()) return
        var unique = clean
        var counter = 2
        while (groups.withIndex().any { (i, group) -> i != index && group.title == unique }) {
            unique = "$clean $counter"
            counter += 1
        }
        if (unique == old.title) return
        val updated = groups.toMutableList().also { it[index] = old.copy(title = unique) }
        val expanded = state.expandedBookmarkGroups.toMutableSet()
        if (expanded.remove(old.title)) expanded.add(unique)
        state = state.copy(
            bookmarks = state.bookmarks.copy(groups = updated),
            expandedBookmarkGroups = expanded,
        )
        persistBookmarks()
    }

    /** Deletes a folder but keeps its favourites by moving them to the root list. */
    fun deleteBookmarkGroup(index: Int) {
        val groups = state.bookmarks.groups
        val group = groups.getOrNull(index) ?: return
        val updated = groups.toMutableList().also { it.removeAt(index) }
        state = state.copy(
            bookmarks = Bookmarks(
                root = (state.bookmarks.root + group.paths).distinct(),
                groups = updated,
            ),
            expandedBookmarkGroups = state.expandedBookmarkGroups - group.title,
        )
        persistBookmarks()
    }

    /** Moves a favourite into a bookmark folder, or back to the root list. */
    fun moveBookmarkToGroup(path: String, groupIndex: Int?) {
        if (path.isBlank()) return
        val next = state.bookmarks.addingTo(path, groupIndex)
        val title = groupIndex?.let { next.groups.getOrNull(it)?.title }
        state = state.copy(
            bookmarks = next,
            expandedBookmarkGroups = if (title != null) {
                state.expandedBookmarkGroups + title
            } else {
                state.expandedBookmarkGroups
            },
        )
        persistBookmarks()
    }

    fun toggleBookmarkGroup(title: String) {
        val expanded = state.expandedBookmarkGroups.toMutableSet()
        if (!expanded.add(title)) expanded.remove(title)
        state = state.copy(expandedBookmarkGroups = expanded)
        persistBookmarks()
    }

    // ----------------------------------------------------------------- search

    fun search(query: String) {
        state = state.copy(searchQuery = query)
        searchJob?.cancel()
        val repository = repository
        if (query.isBlank() || repository == null) {
            state = state.copy(searchResults = emptyList())
            return
        }
        searchJob = scope.launch {
            delay(200)
            try {
                val results = repository.search(query, SEARCH_FILE_LIMIT)
                if (state.searchQuery == query) {
                    state = state.copy(searchResults = results)
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Search failed")
            }
        }
    }

    fun toggleSearchCollapsed(path: String) {
        val collapsed = state.searchCollapsedPaths
        state = state.copy(
            searchCollapsedPaths = if (path in collapsed) collapsed - path else collapsed + path,
        )
    }

    fun setAllSearchCollapsed(collapsed: Boolean) {
        state = state.copy(
            searchCollapsedPaths = if (collapsed) {
                state.searchResults.mapTo(HashSet()) { it.path }
            } else {
                emptySet()
            },
        )
    }

    /** Opens a search result and reveals its first match when it has one. */
    fun openSearchResult(result: SearchFileResult, match: SearchMatch?) {
        openNote(
            path = result.path,
            modeOverride = EditorMode.Source,
            revealOffset = match?.offset,
            revealLength = match?.length ?: 0,
        )
    }

    // ------------------------------------------------------------- in-page find

    fun openFindBar(replace: Boolean = false) {
        val source = state.editorMode == EditorMode.Source
        state = state.copy(
            find = state.find.copy(
                open = true,
                replaceOpen = replace && source,
            ),
        )
        scanFind()
    }

    fun closeFindBar() {
        findJob?.cancel()
        findJob = null
        activeEditorView?.clearFindHighlights()
        state = state.copy(find = FindUiState())
        activeEditorView?.focusEditor()
    }

    fun updateFindQuery(value: String) {
        state = state.copy(find = state.find.copy(query = value))
        scanFind()
    }

    fun updateFindReplace(value: String) {
        state = state.copy(find = state.find.copy(replace = value))
    }

    fun toggleFindCase() {
        state = state.copy(find = state.find.copy(caseSensitive = !state.find.caseSensitive))
        scanFind()
    }

    fun toggleFindWholeWord() {
        state = state.copy(find = state.find.copy(wholeWord = !state.find.wholeWord))
        scanFind()
    }

    fun findNext() = stepFind(1)

    fun findPrevious() = stepFind(-1)

    fun toggleFindReplace() {
        if (state.editorMode != EditorMode.Source) return
        state = state.copy(find = state.find.copy(replaceOpen = !state.find.replaceOpen))
    }

    private fun stepFind(delta: Int) {
        val find = state.find
        if (find.matches.isEmpty()) return
        val size = find.matches.size
        val next = Math.floorMod(find.active + delta, size)
        state = state.copy(find = find.copy(active = next))
        applyFindActive(reveal = true)
    }

    private fun scanFind() {
        findJob?.cancel()
        val find = state.find
        if (!find.open) return
        val tab = state.tabs.getOrNull(state.activeTab) ?: return
        val path = tab.path
        val text = tab.text
        val query = find.query
        if (query.isEmpty()) {
            activeEditorView?.clearFindHighlights()
            state = state.copy(
                find = find.copy(
                    matches = emptyList(),
                    active = -1,
                    truncated = false,
                    scanning = false,
                ),
            )
            return
        }
        state = state.copy(find = find.copy(scanning = true))
        findJob = scope.launch {
            val result = withContext(Dispatchers.Default) {
                scanFindText(
                    text = text,
                    query = query,
                    caseSensitive = find.caseSensitive,
                    wholeWord = find.wholeWord,
                )
            }
            val current = state.find
            val currentTab = state.tabs.getOrNull(state.activeTab)
            if (currentTab?.path != path || current.query != query ||
                current.caseSensitive != find.caseSensitive ||
                current.wholeWord != find.wholeWord
            ) {
                return@launch
            }
            state = state.copy(
                find = current.copy(
                    matches = result.first,
                    active = if (result.first.isEmpty()) -1 else 0,
                    truncated = result.second,
                    scanning = false,
                ),
            )
            applyFindActive(reveal = true)
        }
    }

    private fun applyFindActive(reveal: Boolean) {
        val find = state.find
        val match = find.matches.getOrNull(find.active)
        val view = activeEditorView
        if (match == null) {
            view?.clearFindHighlights()
            return
        }
        view?.setFindHighlights(find.matches.map { it.start until it.end }, find.active)
        if (reveal) {
            view?.revealOffset(match.start, match.end - match.start, focusEditor = false)
        }
    }

    fun replaceCurrentFind() {
        if (state.editorMode != EditorMode.Source || state.find.scanning) return
        val find = state.find
        val match = find.matches.getOrNull(find.active) ?: return
        activeEditorView?.replaceRange(match.start, match.end, find.replace)
        scanFind()
    }

    fun replaceAllFind() {
        if (state.editorMode != EditorMode.Source || state.find.scanning) return
        val find = state.find
        val tab = state.tabs.getOrNull(state.activeTab) ?: return
        if (find.matches.isEmpty()) return
        val text = tab.text
        val replacement = find.replace
        val builder = StringBuilder(text.length)
        var cursor = 0
        var replaced = 0
        for (match in find.matches) {
            if (match.start < cursor) continue
            builder.append(text, cursor, match.start)
            builder.append(replacement)
            cursor = match.end
            replaced++
        }
        builder.append(text, cursor, text.length)
        if (replaced == 0) return
        updateEditor(TextFieldValue(builder.toString(), TextRange(0)))
        scanFind()
    }

    private suspend fun scanFindText(
        text: String,
        query: String,
        caseSensitive: Boolean,
        wholeWord: Boolean,
    ): Pair<List<FindMatch>, Boolean> {
        if (query.isEmpty() || text.length < query.length) {
            return emptyList<FindMatch>() to false
        }
        val lineStarts = ArrayList<Int>()
        lineStarts.add(0)
        for (index in text.indices) {
            if (text[index] == '\n') lineStarts.add(index + 1)
        }
        fun lineAt(offset: Int): Int {
            val found = lineStarts.binarySearch(offset)
            return (if (found >= 0) found else -found - 2).coerceAtLeast(0) + 1
        }
        fun wordChar(character: Char): Boolean =
            character.isLetterOrDigit() || character == '_'

        val matches = ArrayList<FindMatch>()
        var search = 0
        var truncated = false
        while (search <= text.length - query.length) {
            if (matches.size % 256 == 0) yield()
            val start = text.indexOf(query, search, ignoreCase = !caseSensitive)
            if (start < 0) break
            val end = start + query.length
            val wholeWordBlocked = wholeWord && (
                (start > 0 && wordChar(text[start - 1])) ||
                    (end < text.length && wordChar(text[end]))
                )
            if (wholeWordBlocked) {
                search = start + 1
                continue
            }
            matches.add(FindMatch(start, end, lineAt(start)))
            if (matches.size >= MAX_FIND_MATCHES) {
                truncated = true
                break
            }
            search = end
        }
        return matches to truncated
    }

    // ------------------------------------------------------------------- mode

    fun setEditorMode(mode: EditorMode) {
        val previous = state.editorMode
        val index = state.activeTab
        if (index in state.tabs.indices) {
            val tabs = state.tabs.toMutableList()
            tabs[index] = tabs[index].copy(mode = mode)
            state = state.copy(tabs = tabs, editorMode = mode)
            persistTabs()
        } else {
            state = state.copy(editorMode = mode)
        }
        if (mode == EditorMode.Preview && previous != EditorMode.Preview) {
            val tab = state.tabs.getOrNull(index) ?: return
            if (tab.isLoaded && tab.language == null && tab.text.isNotBlank() && state.lines.isEmpty()) {
                scope.launch { refreshDerived(tab.text, force = true) }
            }
        }
    }

    suspend fun loadAttachment(target: String, notePath: String): ByteArray? =
        repository?.readAttachment(target, notePath)

    // -------------------------------------------------------------------- sync

    fun syncRemoteFolder(): String = remoteRootFor(state.vaultName ?: "vibecodium")

    // ---------------------------------------------------------------- settings

    fun openSettings(section: String? = null) {
        closeExplorerActions()
        refreshInstalledThemes()
        state = state.copy(
            settingsOpen = true,
            settingsSection = section,
            drawer = null,
        )
    }

    fun closeSettings() {
        val active = if (state.tabs.isNotEmpty() && state.activeTab !in state.tabs.indices) {
            0
        } else {
            state.activeTab
        }
        state = state.copy(settingsOpen = false, settingsSection = null, activeTab = active)
    }

    fun setTextScale(value: Float) = updateSettings {
        it.copy(
            textScale = value.coerceIn(
                AppSettingsJson.MIN_TEXT_SCALE,
                AppSettingsJson.MAX_TEXT_SCALE,
            ),
        )
    }

    fun setEditorFontSize(fontDp: Int) = updateSettings {
        it.copy(
            editorFontDp = fontDp.coerceIn(
                AppSettingsJson.MIN_EDITOR_FONT_DP,
                AppSettingsJson.MAX_EDITOR_FONT_DP,
            ),
        )
    }

    fun setAutoHideChrome(enabled: Boolean) = updateSettings { it.copy(autoHideChrome = enabled) }

    fun setCodeFontSize(fontDp: Int) = updateSettings {
        it.copy(
            codeFontDp = fontDp.coerceIn(
                AppSettingsJson.MIN_CODE_FONT_DP,
                AppSettingsJson.MAX_CODE_FONT_DP,
            ),
        )
    }

    fun setTextFontFace(face: EditorFontFace) = updateSettings { it.copy(textFontFace = face) }

    fun setCodeFontFace(face: EditorFontFace) = updateSettings { it.copy(codeFontFace = face) }

    fun setHeadingFontSize(level: Int, size: Int) = updateHeading(level) {
        it.copy(fontSize = size.coerceIn(6, 64))
    }

    fun setHeadingColor(level: Int, colorName: String) = updateHeading(level) {
        it.copy(colorName = colorName)
    }

    fun toggleHeadingBold(level: Int) = updateHeading(level) { it.copy(bold = !it.bold) }

    fun toggleHeadingItalic(level: Int) = updateHeading(level) { it.copy(italic = !it.italic) }

    private inline fun updateHeading(level: Int, transform: (HeadingStyle) -> HeadingStyle) {
        updateSettings {
            it.copy(headings = it.headings.with(level, transform(it.headings.style(level))))
        }
    }

    fun setNavbarEnabled(enabled: Boolean) = updateSettings { it.copy(navbarEnabled = enabled) }

    fun setLandscapePortraitWidth(enabled: Boolean) =
        updateSettings { it.copy(landscapePortraitWidth = enabled) }

    fun setDefaultEditorMode(mode: EditorMode) = updateSettings { it.copy(defaultEditorMode = mode) }

    fun setAutoSaveDelay(millis: Int) = updateSettings { it.copy(autoSaveDelayMs = millis) }

    fun setHighlightCurrentLine(enabled: Boolean) = updateSettings {
        it.copy(highlightCurrentLine = enabled)
    }

    fun setHighlightWrappedLineInGutter(enabled: Boolean) = updateSettings {
        it.copy(highlightWrappedLineInGutter = enabled)
    }

    fun setDailyNotesEnabled(enabled: Boolean) = updateSettings {
        it.copy(dailyNotes = it.dailyNotes.copy(enabled = enabled))
    }

    fun setDailyNoteFormat(format: String) = updateSettings {
        it.copy(dailyNotes = it.dailyNotes.copy(format = format.trim()))
    }

    fun setDailyNoteFolder(folder: String) = updateSettings {
        it.copy(dailyNotes = it.dailyNotes.copy(folder = normalizeDailyNoteFolder(folder)))
    }

    fun setDailyNoteTemplate(path: String) = updateSettings {
        it.copy(dailyNotes = it.dailyNotes.copy(template = path.trim()))
    }

    fun setTemplatesFolder(folder: String) = updateSettings {
        it.copy(templates = it.templates.copy(folder = normalizeDailyNoteFolder(folder)))
    }

    fun setDailyDateFormat(format: String) = updateSettings {
        it.copy(dailyNotes = it.dailyNotes.copy(dateFormat = format.trim()))
    }

    fun setDailyTimeFormat(format: String) = updateSettings {
        it.copy(dailyNotes = it.dailyNotes.copy(timeFormat = format.trim()))
    }

    fun setCalendarEnabled(enabled: Boolean) {
        updateSettings { it.copy(calendar = it.calendar.copy(enabled = enabled)) }
        if (!enabled && state.drawerMode == DrawerMode.Calendar) {
            state = state.copy(drawerMode = DrawerMode.Files)
        }
    }

    fun setCalendarFirstDayOfWeek(firstDayOfWeek: FirstDayOfWeek) = updateSettings {
        it.copy(calendar = it.calendar.copy(firstDayOfWeek = firstDayOfWeek))
    }

    // ----------------------------------------------------------- localization

    private fun appLocale(): java.util.Locale =
        resolveAppLocale(state.settings.localization.appLanguage)

    private fun appZoneId(): java.time.ZoneId =
        resolveAppZoneId(state.settings.localization.timeZoneId)

    fun setAppLanguage(language: AppLanguage) = updateSettings {
        it.copy(localization = it.localization.copy(appLanguage = language))
    }

    fun setTimeFormatMode(mode: TimeFormatMode) {
        val pattern = resolveTimePattern(mode, appContext)
        updateSettings {
            it.copy(
                localization = it.localization.copy(timeFormatMode = mode),
                dailyNotes = it.dailyNotes.copy(timeFormat = pattern),
            )
        }
    }

    fun setTimeZoneId(zoneId: String) {
        val clean = zoneId.trim()
        val valid = if (clean.isEmpty() || runCatching { java.time.ZoneId.of(clean) }.isSuccess) {
            clean
        } else {
            return
        }
        updateSettings {
            it.copy(localization = it.localization.copy(timeZoneId = valid))
        }
    }

    fun resetSettings() {
        updateSettings { AppSettings() }
        disableFilePreview()
        refreshThemeState()
        showMessage("Settings reset")
    }

    // ------------------------------------------------------------- appearance

    fun setThemeMode(mode: ThemeMode) {
        updateSettings { it.copy(themeMode = mode) }
        refreshThemeState()
    }

    /** Flips between explicit light and dark modes using the two theme slots. */
    fun toggleThemeMode() {
        setThemeMode(if (effectiveDark()) ThemeMode.Light else ThemeMode.Dark)
    }

    fun setThemeName(slot: ThemeSlot, name: String) {
        val clean = state.installedThemes.firstOrNull { it.name == name }?.name ?: ""
        updateSettings {
            when (slot) {
                ThemeSlot.Light -> it.copy(lightThemeName = clean)
                ThemeSlot.Dark -> it.copy(darkThemeName = clean)
            }
        }
        refreshThemeState()
    }

    fun setAccentColor(argb: Int?) {
        updateSettings { it.copy(accentColor = argb) }
        refreshThemeState()
    }

    fun clearThemeError() {
        if (state.themeError != null) state = state.copy(themeError = null)
    }

    fun refreshThemeState(loadInstalled: Boolean = false) {
        val settings = state.settings
        val configuration = appContext.resources.configuration
        val tablet = configuration.smallestScreenWidthDp >= 600
        themeJob?.cancel()
        themeJob = scope.launch {
            val lightDeferred = async(Dispatchers.IO) {
                themeManager.ensureConfig(settings.lightThemeName, dark = false)
            }
            val darkDeferred = async(Dispatchers.IO) {
                themeManager.ensureConfig(settings.darkThemeName, dark = true)
            }
            val lightConfig = lightDeferred.await()
            val darkConfig = darkDeferred.await()
            val installed = if (loadInstalled) {
                withContext(Dispatchers.IO) { themeManager.installed() }
            } else {
                state.installedThemes
            }
            val accentColor = state.settings.accentColor
            state = state.copy(
                themeLightPalette = lightConfig
                    .palette(dark = false, isTablet = tablet)
                    .withAccent(accentColor),
                themeDarkPalette = darkConfig
                    .palette(dark = true, isTablet = tablet)
                    .withAccent(accentColor),
                themeWarnings = ThemeManager.collapseWarnings(
                    lightConfig.warnings + darkConfig.warnings,
                ),
                installedThemes = installed,
            )
            applyNativePalette()
        }
    }

    fun refreshInstalledThemes() {
        scope.launch {
            val installed = withContext(Dispatchers.IO) { themeManager.installed() }
            state = state.copy(installedThemes = installed)
        }
    }

    fun loadThemeCatalog(force: Boolean = false) {
        if (state.themeCatalogLoading) return
        state = state.copy(themeCatalogLoading = true, themeError = null)
        scope.launch {
            try {
                val entries = themeManager.catalog(force)
                val installed = withContext(Dispatchers.IO) { themeManager.installed() }
                val installedByName = installed.associateBy { it.name }
                val updates = state.themeUpdates
                val merged = entries.map { entry ->
                    entry.copy(
                        installedVersion = installedByName[entry.name]?.version,
                        updateVersion = updates[entry.name],
                    )
                }
                state = state.copy(
                    themeCatalog = merged,
                    installedThemes = installed,
                    themeCatalogLoading = false,
                )
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(
                    themeCatalogLoading = false,
                    themeError = error.message ?: "Could not load community themes",
                )
            }
        }
    }

    fun installTheme(name: String, slot: ThemeSlot) {
        if (state.themeBusy != null) return
        state = state.copy(themeError = null)
        scope.launch {
            try {
                val entry = state.themeCatalog.firstOrNull { it.name == name }
                    ?: themeManager.catalog(false).firstOrNull { it.name == name }
                    ?: error("Theme “$name” was not found in the catalog")
                state = state.copy(themeBusy = name, themeError = null)
                val theme = withContext(Dispatchers.IO) { themeManager.install(entry) }
                val installed = withContext(Dispatchers.IO) { themeManager.installed() }
                updateSettings {
                    when (slot) {
                        ThemeSlot.Light -> it.copy(lightThemeName = entry.name)
                        ThemeSlot.Dark -> it.copy(darkThemeName = entry.name)
                    }
                }
                state = state.copy(
                    installedThemes = installed,
                    themeBusy = null,
                    themeUpdates = state.themeUpdates - entry.name,
                    themeCatalog = state.themeCatalog.map { item ->
                        if (item.name == entry.name) {
                            item.copy(installedVersion = theme.version, updateVersion = null)
                        } else {
                            item
                        }
                    },
                )
                refreshThemeState()
                showMessage("Installed theme “${entry.name}”")
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(
                    themeBusy = null,
                    themeError = error.message ?: "Could not install the theme",
                )
            }
        }
    }

    fun uninstallTheme(name: String) {
        if (state.themeBusy != null) return
        scope.launch {
            try {
                state = state.copy(themeBusy = name, themeError = null)
                withContext(Dispatchers.IO) { themeManager.remove(name) }
                val installed = withContext(Dispatchers.IO) { themeManager.installed() }
                if (state.settings.lightThemeName == name || state.settings.darkThemeName == name) {
                    updateSettings {
                        it.copy(
                            lightThemeName = if (it.lightThemeName == name) "" else it.lightThemeName,
                            darkThemeName = if (it.darkThemeName == name) "" else it.darkThemeName,
                        )
                    }
                }
                state = state.copy(
                    installedThemes = installed,
                    themeBusy = null,
                    themeUpdates = state.themeUpdates - name,
                    themeCatalog = state.themeCatalog.map { item ->
                        if (item.name == name) item.copy(installedVersion = null, updateVersion = null) else item
                    },
                )
                refreshThemeState()
                showMessage("Removed theme “$name”")
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(
                    themeBusy = null,
                    themeError = error.message ?: "Could not remove the theme",
                )
            }
        }
    }

    fun checkThemeUpdates() {
        if (state.themeCheckingUpdates || state.installedThemes.isEmpty()) return
        state = state.copy(themeCheckingUpdates = true, themeError = null)
        scope.launch {
            try {
                val entries = state.themeCatalog.ifEmpty { themeManager.catalog(false) }
                val installed = withContext(Dispatchers.IO) { themeManager.installed() }
                val updates = themeManager.updates(installed, entries)
                state = state.copy(
                    installedThemes = installed,
                    themeCatalog = entries.map { entry ->
                        entry.copy(
                            installedVersion = installed.firstOrNull { it.name == entry.name }?.version,
                            updateVersion = updates[entry.name],
                        )
                    },
                    themeUpdates = updates,
                    themeCheckingUpdates = false,
                )
                showMessage(
                    if (updates.isEmpty()) "No theme updates found"
                    else "Found ${updates.size} theme update${if (updates.size == 1) "" else "s"}",
                )
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(
                    themeCheckingUpdates = false,
                    themeError = error.message ?: "Could not check for theme updates",
                )
            }
        }
    }

    fun updateTheme(name: String) {
        if (state.themeBusy != null) return
        val entry = state.themeCatalog.firstOrNull { it.name == name } ?: return
        state = state.copy(themeBusy = name, themeError = null)
        scope.launch {
            try {
                val theme = withContext(Dispatchers.IO) { themeManager.install(entry) }
                val installed = withContext(Dispatchers.IO) { themeManager.installed() }
                state = state.copy(
                    installedThemes = installed,
                    themeBusy = null,
                    themeUpdates = state.themeUpdates - name,
                    themeCatalog = state.themeCatalog.map { item ->
                        if (item.name == name) {
                            item.copy(installedVersion = theme.version, updateVersion = null)
                        } else {
                            item
                        }
                    },
                )
                if (state.settings.lightThemeName == name || state.settings.darkThemeName == name) {
                    refreshThemeState()
                }
                showMessage("Updated theme “$name”")
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(
                    themeBusy = null,
                    themeError = error.message ?: "Could not update the theme",
                )
            }
        }
    }

    fun applyNativePalette(dark: Boolean = effectiveDark()) {
        val palette = if (dark) state.themeDarkPalette else state.themeLightPalette
        val previous = nativePaletteKey
        if (previous != null && previous.first == dark && previous.second === palette) return
        nativePaletteKey = dark to palette
        runCatching { CoreBridge.nativeThemeSetPalette(palette.toNativeJson()) }
        NativeSurfaceView.refreshTheme()
    }

    private fun effectiveDark(): Boolean = when (state.settings.themeMode) {
        ThemeMode.Dark -> true
        ThemeMode.Light -> false
        ThemeMode.System -> {
            val mode = appContext.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
            mode == Configuration.UI_MODE_NIGHT_YES
        }
    }

    fun resetCollapsedFolders() {
        state = state.copy(collapsedFolders = emptySet())
        persistCollapsedFolders(emptySet())
        showMessage("Folder state reset")
    }

    fun setSyncPaused(paused: Boolean) = updateVaultSync { it.copy(paused = paused) }

    fun setPreventSleep(enabled: Boolean) = updateVaultSync { it.copy(preventSleep = enabled) }

    fun setSyncDeviceName(name: String) = updateVaultSync { it.copy(deviceName = name.take(64)) }

    fun setSyncCategory(category: SyncFileCategory, enabled: Boolean) =
        updateVaultSync { it.withCategory(category, enabled) }

    fun addSyncExcludedFolder(folder: String) {
        val clean = folder.trim().replace('\\', '/').trim('/')
        if (clean.isEmpty()) return
        updateVaultSync {
            if (clean in it.excludedFolders) it else it.copy(excludedFolders = it.excludedFolders + clean)
        }
    }

    fun removeSyncExcludedFolder(folder: String) =
        updateVaultSync { it.copy(excludedFolders = it.excludedFolders - folder) }

    private inline fun updateVaultSync(transform: (VaultSyncSettings) -> VaultSyncSettings) {
        val next = transform(state.vaultSync)
        state = state.copy(vaultSync = next)
        val key = locatorKey()
        if (key.isNotEmpty()) VaultSyncStore.save(appContext, key, next)
    }

    fun rebuildSearchIndex() {
        val repository = repository ?: return
        scope.launch {
            try {
                repository.warmSearchIndex()
                showMessage("Search index refreshed")
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                showMessage(error.message ?: "Could not refresh the search index")
            }
        }
    }

    private inline fun updateSettings(transform: (AppSettings) -> AppSettings) {
        val next = transform(state.settings)
        state = state.copy(settings = next)
        SettingsStore.save(appContext, next)
    }

    fun refreshNotes() {
        val repository = repository ?: return
        scope.launch {
            try {
                val lists = loadFileLists(repository, refresh = true)
                state = state.copy(
                    notes = lists.notes,
                    entries = lists.entries,
                    folders = lists.folders,
                    explorerTree = lists.tree,
                )
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(message = error.message ?: "Could not refresh the file list")
            }
        }
    }

    fun toggleFolder(path: String) {
        val collapsed = state.collapsedFolders.toMutableSet()
        if (!collapsed.add(path)) collapsed.remove(path)
        state = state.copy(collapsedFolders = collapsed)
        persistCollapsedFolders(collapsed)
    }

    fun setFileQuery(value: String) {
        state = state.copy(fileQuery = value)
    }

    /** One toolbar action: collapse every folder, or expand every folder. */
    fun toggleAllFolders() {
        val folders = state.folders.toSet()
        if (folders.isEmpty()) return
        val collapse = folders.any { it !in state.collapsedFolders }
        val collapsed = if (collapse) folders else emptySet()
        state = state.copy(collapsedFolders = collapsed)
        persistCollapsedFolders(collapsed)
    }

    private fun persistCollapsedFolders(collapsed: Set<String>) {
        val key = locatorKey()
        if (key.isNotEmpty()) {
            FolderStore.save(appContext, key, collapsed)
        }
    }

    fun openAttachment(path: String) {
        if (isCodePath(path)) {
            openNote(path)
            return
        }
        val extension = path.substringAfterLast('.', "").lowercase()
        if (isImagePath(path)) {
            state = state.copy(
                viewerPath = path,
                drawer = null,
            )
        } else {
            state = state.copy(
                message = "Preview is not supported for ${extension.ifBlank { "this file" }} yet",
            )
        }
    }

    fun closeAttachment() {
        state = state.copy(viewerPath = null)
    }

    suspend fun loadFile(path: String): ByteArray? = repository?.readBytes(path)

    fun updateSyncClientId(value: String) {
        dropboxTokens.clientId = value
        state = state.copy(sync = state.sync.copy(clientId = dropboxTokens.clientId))
    }

    fun setAutoSync(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_SYNC_ON_OPEN, enabled).apply()
        state = state.copy(sync = state.sync.copy(autoSync = enabled))
    }

    fun connectDropbox() {
        if (state.sync.busy) return
        syncJob?.cancel()
        syncJob = scope.launch {
            state = state.copy(
                sync = state.sync.copy(busy = true, progress = "Opening Dropbox…", message = ""),
            )
            val server = LoopbackServer()
            syncServer = server
            try {
                server.start()
                val pkce = DropboxAuth.newPkce()
                val url = DropboxAuth.authUrl(dropboxTokens.clientId, pkce)
                openBrowser(url)
                val code = server.awaitCode(pkce.state, 180_000)
                val tokens = DropboxAuth.exchange(dropboxTokens.clientId, code, pkce.verifier)
                dropboxTokens.save(tokens)
                state = state.copy(
                    sync = state.sync.copy(
                        connected = true,
                        busy = true,
                        progress = "Connected. Starting sync…",
                        message = "",
                    ),
                )
                val account = runCatching { DropboxProvider(dropboxTokens).accountName() }
                    .getOrDefault("Dropbox")
                state = state.copy(
                    sync = state.sync.copy(
                        accountName = account,
                        busy = false,
                        progress = "",
                        message = "Connected to Dropbox",
                    ),
                )
                if (state.vaultSync.paused) {
                    state = state.copy(
                        sync = state.sync.copy(message = "Connected to Dropbox. Sync is paused"),
                    )
                } else {
                    runSync()
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                state = state.copy(
                    sync = state.sync.copy(
                        busy = false,
                        progress = "",
                        message = error.message ?: "Dropbox sign-in failed",
                    ),
                )
            } finally {
                server.close()
                syncServer = null
            }
        }
    }

    fun disconnectDropbox() {
        dropboxTokens.clear()
        state = state.copy(
            sync = state.sync.copy(
                connected = false,
                accountName = "",
                busy = false,
                progress = "",
                message = "Dropbox disconnected",
            ),
        )
    }

    fun syncNow() {
        if (state.sync.busy) return
        if (state.vaultSync.paused) {
            state = state.copy(sync = state.sync.copy(message = "Sync is paused"))
            return
        }
        if (!dropboxTokens.connected) {
            state = state.copy(sync = state.sync.copy(message = "Connect Dropbox first"))
            return
        }
        syncJob?.cancel()
        syncJob = scope.launch { runSync() }
    }

    /** The sidebar sync button: start, stop, or rescan when not configured. */
    fun refreshOrSync() {
        when {
            state.sync.busy -> cancelSync()
            state.sync.connected && !state.vaultSync.paused -> syncNow()
            else -> refreshNotes()
        }
    }

    fun cancelSync() {
        val job = syncJob ?: return
        if (!job.isActive) {
            syncJob = null
            return
        }
        job.cancel()
        syncJob = null
        releaseSyncWakeLock()
        state = state.copy(
            sync = state.sync.copy(
                busy = false,
                progress = "",
                message = "Sync cancelled",
            ),
        )
    }

    private suspend fun runSync() {
        val repository = repository ?: return
        val key = locatorKey()
        if (key.isEmpty()) return
        if (state.vaultSync.paused) {
            state = state.copy(sync = state.sync.copy(busy = false, progress = "", message = "Sync is paused"))
            return
        }
        acquireSyncWakeLock()
        syncProgressAt = 0L
        state = state.copy(
            sync = state.sync.copy(
                busy = true,
                progress = "Saving…",
                progressKind = SyncProgressKind.Preparing,
                progressDone = 0,
                progressTotal = 0,
                message = "",
                localFiles = 0,
                remoteFiles = 0,
                planned = 0,
            ),
        )
        try {
            saveJob?.cancel()
            for (index in state.tabs.indices) {
                persistTab(index)
            }
            val provider = DropboxProvider(dropboxTokens)
            val account = runCatching { provider.accountName() }.getOrDefault("Dropbox")
            val remoteRoot = remoteRootFor(state.vaultName ?: "vibecodium")
            val syncSettings = state.vaultSync
            val syncLog = FileSyncLog(java.io.File(appContext.filesDir, "sync.log"))
            val deviceLabel = syncDeviceLabel(syncSettings.deviceName)
            val engine = SyncEngine(
                repository,
                key,
                syncRecords,
                provider,
                filter = SyncFilter(
                    allowImages = syncSettings.allowImages,
                    allowAudio = syncSettings.allowAudio,
                    allowVideo = syncSettings.allowVideo,
                    allowPdf = syncSettings.allowPdf,
                    allowOther = syncSettings.allowOther,
                    excludedFolders = syncSettings.excludedFolders,
                ),
                log = syncLog,
                deviceLabel = deviceLabel,
            ) { progress ->
                val now = SystemClock.elapsedRealtime()
                val countsChanged = progress.localFiles != state.sync.localFiles ||
                    progress.remoteFiles != state.sync.remoteFiles ||
                    progress.planned != state.sync.planned
                val finished = progress.total == 0 || progress.done == progress.total
                if (countsChanged || finished || now - syncProgressAt >= 100) {
                    syncProgressAt = now
                    val hasTotal = progress.total > 0 &&
                        progress.kind != SyncProgressKind.Preparing
                    // Keep the last labelled counter through count-less phases
                    // (planning, listing) so the sidebar never reverts to a
                    // bare "Syncing…" after numbers have started.
                    val kind = if (progress.kind != SyncProgressKind.Preparing) {
                        progress.kind
                    } else {
                        state.sync.progressKind
                    }
                    state = state.copy(
                        sync = state.sync.copy(
                            progress = formatSyncProgress(progress),
                            progressKind = kind,
                            progressDone = if (hasTotal) progress.done else state.sync.progressDone,
                            progressTotal = if (hasTotal) progress.total else state.sync.progressTotal,
                            localFiles = progress.localFiles,
                            remoteFiles = progress.remoteFiles,
                            planned = progress.planned,
                        ),
                    )
                }
            }
            // One SAF walk feeds both the planner and the post-sync list; the
            // engine receives the snapshot instead of scanning a second time.
            val snapshot = repository.snapshot(refresh = true)
            val outcome = engine.sync(remoteRoot, snapshot.files)

            val lists = loadFileLists(repository, refresh = false)
            val existingPaths = lists.notes.mapTo(mutableSetOf()) { it.path }
            val bookmarks = state.bookmarks.keepingPaths(existingPaths)
            val tabs = mutableListOf<Tab>()
            for (tab in state.tabs) {
                val existsLocally = lists.entries.any { it.path == tab.path }
                if (!existsLocally && !tab.dirty) {
                    val readable = runCatching { repository.readNote(tab.path) }.isSuccess
                    if (!readable) continue
                }
                if (!tab.isLoaded) {
                    tabs.add(tab)
                } else if (tab.dirty) {
                    tabs.add(tab)
                } else {
                    val text = runCatching { repository.readNote(tab.path) }.getOrNull() ?: tab.text
                    tabs.add(
                        tab.copy(
                            text = text,
                            selection = tab.selection.coerceIn(0, text.length),
                        ),
                    )
                }
            }
            val active = if (tabs.isEmpty()) -1 else state.activeTab.coerceIn(0, tabs.lastIndex)
            state = state.copy(
                notes = lists.notes,
                entries = lists.entries,
                folders = lists.folders,
                explorerTree = lists.tree,
                bookmarks = bookmarks,
                tabs = tabs,
                activeTab = active,
                editorMode = if (active >= 0) tabs[active].mode else state.editorMode,
                sync = state.sync.copy(
                    connected = true,
                    accountName = account,
                    busy = false,
                    progress = "",
                    lastSync = outcome.lastSync,
                    message = describe(outcome),
                ),
            )
            if (active >= 0 && state.tabs[active].isLoaded) {
                refreshDerived(
                state.tabs[active].text,
                force = state.tabs[active].mode == EditorMode.Preview,
            )
            } else {
                state = state.copy(
                    headings = emptyList(),
                    stats = DocStats(0, 0, 0),
                    lines = emptyList(),
                    markdownText = "",
                )
            }
            persistTabs()
            persistBookmarks()
        } catch (error: Throwable) {
            error.rethrowIfCancelled()
            state = state.copy(
                sync = state.sync.copy(
                    busy = false,
                    progress = "",
                    message = error.message ?: "Sync failed",
                ),
            )
        } finally {
            releaseSyncWakeLock()
        }
    }

    private fun acquireSyncWakeLock() {
        if (!state.vaultSync.preventSleep || syncWakeLock != null) return
        val manager = appContext.getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
        syncWakeLock = manager
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "vibecodium:sync")
            .apply {
                setReferenceCounted(false)
                acquire(10 * 60 * 1000L)
            }
    }

    private fun releaseSyncWakeLock() {
        syncWakeLock?.let { lock ->
            if (lock.isHeld) lock.release()
        }
        syncWakeLock = null
    }

    private fun refreshSyncState() {
        val key = locatorKey()
        val stored = if (key.isEmpty()) null else syncRecords.state(key)
        state = state.copy(
            sync = SyncUiState(
                connected = dropboxTokens.connected,
                accountName = dropboxTokens.accountName,
                clientId = dropboxTokens.clientId,
                lastSync = stored?.lastSync ?: 0L,
                autoSync = prefs.getBoolean(KEY_SYNC_ON_OPEN, false),
            ),
        )
    }

    private fun openBrowser(url: String) {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        appContext.startActivity(intent)
    }

    private fun syncDeviceLabel(configuredName: String): String {
        val custom = configuredName.trim()
        if (custom.isNotEmpty()) return custom
        val id = prefs.getString(KEY_SYNC_DEVICE_ID, "").orEmpty().ifBlank {
            java.util.UUID.randomUUID().toString().replace("-", "").take(8).also { generated ->
                prefs.edit().putString(KEY_SYNC_DEVICE_ID, generated).apply()
            }
        }
        val model = android.os.Build.MODEL.orEmpty().trim().ifBlank { "android" }
        return "$model-$id"
    }

    private fun remoteRootFor(name: String): String {
        val clean = name.trim()
            .replace(Regex("[\\\\/:*?\"<>|]"), "_")
            .trim('_')
        return "/" + clean.ifEmpty { "vibecodium" }
    }

    private fun describe(outcome: SyncOutcome): String {
        val parts = mutableListOf("${outcome.uploaded} up", "${outcome.downloaded} down")
        if (outcome.conflicts > 0) parts.add("${outcome.conflicts} conflicts")
        val deleted = outcome.deletedLocal + outcome.deletedRemote
        if (deleted > 0) parts.add("$deleted deleted")
        if (outcome.skipped > 0) parts.add("${outcome.skipped} skipped")
        return "Synced: " + parts.joinToString(", ")
    }

    private fun formatSyncProgress(progress: SyncProgress): String = when {
        progress.total > 0 -> "${progress.phase} ${progress.done}/${progress.total}"
        progress.planned > 0 ->
            "Found ${progress.localFiles} local · ${progress.remoteFiles} remote · ${progress.planned} to sync"

        progress.remoteFiles > 0 ->
            "${progress.phase}: ${progress.localFiles} local · ${progress.remoteFiles} remote"

        progress.localFiles > 0 -> "${progress.phase}: ${progress.localFiles} local"
        else -> progress.phase
    }

    // --------------------------------------------------------------- overlays

    fun toggleDrawer(drawer: Drawer) {
        if (tabsMenuOpen) dismissTabsMenu(selectFallback = false)
        if (state.drawer != null) closeExplorerActions()
        val next = if (state.drawer == drawer) null else drawer
        state = state.copy(drawer = next, titleRenamePath = null, titleRenameValue = "")
        if (next == Drawer.Left && state.drawerMode == DrawerMode.Calendar) {
            syncCalendarPreview()
        }
        if (next == Drawer.Left && state.drawerMode == DrawerMode.Files) {
            followActiveFilePreview()
        }
    }

    fun setDrawerMode(mode: DrawerMode) {
        closeExplorerActions()
        state = state.copy(drawer = Drawer.Left, drawerMode = mode)
        if (mode == DrawerMode.Calendar) {
            syncCalendarPreview()
        }
    }

    // --------------------------------------------------------------- calendar

    fun calendarGoToToday() {
        val today = LocalDate.now(appZoneId())
        val cal = state.calendar
        state = state.copy(
            calendar = cal.copy(
                view = CalendarViewMode.Day,
                currentYear = today.year,
                currentMonth = today.monthValue,
                selectedDate = today,
                previewNoteIndex = 0,
                yearPage = findYearPage(cal.yearPages, today.year),
            ),
        )
        syncCalendarPreview()
    }

    fun calendarPrevMonth() {
        val cal = state.calendar
        val (year, month) = if (cal.currentMonth == 1) {
            (cal.currentYear - 1) to 12
        } else {
            cal.currentYear to (cal.currentMonth - 1)
        }
        state = state.copy(
            calendar = cal.copy(
                currentYear = year,
                currentMonth = month,
                yearPage = findYearPage(cal.yearPages, year),
            ),
        )
    }

    fun calendarNextMonth() {
        val cal = state.calendar
        val (year, month) = if (cal.currentMonth == 12) {
            (cal.currentYear + 1) to 1
        } else {
            cal.currentYear to (cal.currentMonth + 1)
        }
        state = state.copy(
            calendar = cal.copy(
                currentYear = year,
                currentMonth = month,
                yearPage = findYearPage(cal.yearPages, year),
            ),
        )
    }

    fun calendarPrevYearPage() {
        val cal = state.calendar
        if (!cal.hasPrevYearPage) return
        state = state.copy(calendar = cal.copy(yearPage = cal.yearPage - 1))
    }

    fun calendarNextYearPage() {
        val cal = state.calendar
        if (!cal.hasNextYearPage) return
        state = state.copy(calendar = cal.copy(yearPage = cal.yearPage + 1))
    }

    fun calendarToggleView(mode: CalendarViewMode) {
        val cal = state.calendar
        val next = if (cal.view == mode) CalendarViewMode.Day else mode
        state = state.copy(calendar = cal.copy(view = next))
        if (next == CalendarViewMode.Day) {
            syncCalendarPreview()
        }
    }

    fun calendarSelectMonth(month: Int) {
        val cal = state.calendar
        state = state.copy(
            calendar = cal.copy(
                currentMonth = month.coerceIn(1, 12),
                view = CalendarViewMode.Day,
            ),
        )
        syncCalendarPreview()
    }

    fun calendarSelectYear(year: Int) {
        val cal = state.calendar
        state = state.copy(
            calendar = cal.copy(
                currentYear = year,
                yearPage = findYearPage(cal.yearPages, year),
                view = CalendarViewMode.Day,
            ),
        )
        syncCalendarPreview()
    }

    fun calendarSelectDate(date: LocalDate) {
        val cal = state.calendar
        if (cal.selectedDate == date && cal.view == CalendarViewMode.Day) return
        state = state.copy(
            calendar = cal.copy(
                selectedDate = date,
                currentYear = date.year,
                currentMonth = date.monthValue,
                yearPage = findYearPage(cal.yearPages, date.year),
                previewNoteIndex = 0,
            ),
        )
        syncCalendarPreview()
    }

    fun calendarPrevPreviewNote(total: Int) {
        if (total <= 1) return
        val cal = state.calendar
        val next = if (cal.previewNoteIndex == 0) total - 1 else cal.previewNoteIndex - 1
        state = state.copy(calendar = cal.copy(previewNoteIndex = next))
        syncCalendarPreview()
    }

    fun calendarNextPreviewNote(total: Int) {
        if (total <= 1) return
        val cal = state.calendar
        val next = (cal.previewNoteIndex + 1) % total
        state = state.copy(calendar = cal.copy(previewNoteIndex = next))
        syncCalendarPreview()
    }

    fun syncCalendarPreview() {
        val cal = state.calendar
        val date = if (cal.view == CalendarViewMode.Day) cal.selectedDate else null
        val targetPath = date?.let { d ->
            val daily = state.settings.dailyNotes
            val index = buildDailyNotesIndex(state.notes, daily.folder, daily.format)
            val notesForDate = index[d].orEmpty()
            if (notesForDate.isEmpty()) {
                null
            } else {
                val safeIdx = cal.previewNoteIndex.coerceIn(0, notesForDate.lastIndex)
                if (safeIdx != cal.previewNoteIndex) {
                    state = state.copy(calendar = state.calendar.copy(previewNoteIndex = safeIdx))
                }
                notesForDate[safeIdx].path
            }
        }
        if (targetPath == null) {
            calendarPreviewJob?.cancel()
            if (cal.previewPath != null || cal.previewText.isNotEmpty() || cal.previewLoading) {
                state = state.copy(
                    calendar = state.calendar.copy(
                        previewPath = null,
                        previewText = "",
                        previewLoading = false,
                    ),
                )
            }
            return
        }

        val liveTab = state.tabs.firstOrNull { it.path == targetPath && it.isLoaded }
        if (liveTab != null &&
            cal.previewPath == targetPath &&
            cal.previewText == liveTab.text &&
            !cal.previewLoading
        ) {
            return
        }

        calendarPreviewJob?.cancel()
        val repository = repository
        state = state.copy(
            calendar = state.calendar.copy(
                previewPath = targetPath,
                previewLoading = liveTab == null,
            ),
        )
        calendarPreviewJob = scope.launch {
            try {
                val text = liveTab?.text ?: repository?.readNote(targetPath).orEmpty()
                if (state.calendar.previewPath == targetPath) {
                    state = state.copy(
                        calendar = state.calendar.copy(
                            previewText = text,
                            previewLoading = false,
                        ),
                    )
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                if (state.calendar.previewPath == targetPath) {
                    state = state.copy(
                        calendar = state.calendar.copy(
                            previewText = "",
                            previewLoading = false,
                        ),
                    )
                }
            }
        }
    }

    // --------------------------------------------------------- explorer preview

    /** Feature switch from Settings → Files & links. */
    fun setFilePreviewEnabled(enabled: Boolean) {
        updateSettings { it.copy(filePreview = enabled) }
        if (enabled) enableFilePreview() else disableFilePreview()
    }

    /** Persisted eye-toggle state; defaults to the feature flag on first run. */
    private fun savedFilePreviewEnabled(settings: AppSettings): Boolean =
        if (prefs.contains(FILE_PREVIEW_PANEL_KEY)) {
            prefs.getBoolean(FILE_PREVIEW_PANEL_KEY, false)
        } else {
            settings.filePreview
        }

    /** The explorer eye button: shows or hides the card, leaving the flag on. */
    fun toggleFilePreview() {
        if (state.filePreview.enabled) disableFilePreview() else enableFilePreview()
    }

    private fun enableFilePreview() {
        state = state.copy(filePreview = state.filePreview.copy(enabled = true))
        prefs.edit().putBoolean(FILE_PREVIEW_PANEL_KEY, true).apply()
        followActiveFilePreview()
    }

    private fun disableFilePreview() {
        filePreviewJob?.cancel()
        state = state.copy(filePreview = FilePreviewUiState())
        prefs.edit().putBoolean(FILE_PREVIEW_PANEL_KEY, false).apply()
    }

    /** A single tap in the tree: show the note in the card, keep the drawer open. */
    fun previewFile(path: String) {
        if (!state.filePreview.enabled) return
        loadFilePreview(path)
    }

    /**
     * An opened drawer (or a tab switch) selects the editor's note in the tree,
     * so the card shows it too. Tapping another file previews it without
     * opening, until the editor's note changes again.
     */
    fun followActiveFilePreview() {
        if (!state.filePreview.enabled) return
        val path = state.tabs.getOrNull(state.activeTab)?.path ?: return
        if (state.filePreview.path != path) loadFilePreview(path)
    }

    /** Picks up the live text of the previewed note when it is open in a tab. */
    fun syncFilePreviewText() {
        val preview = state.filePreview
        if (!preview.enabled || preview.image) return
        val path = preview.path
        if (path == null) {
            // The drawer can compose before the restored tab is active; start
            // the card on the editor's note as soon as it is known.
            val active = state.tabs.getOrNull(state.activeTab)?.path ?: return
            loadFilePreview(active)
            return
        }
        val live = state.tabs.firstOrNull { it.path == path && it.isLoaded }
        if (live == null) {
            if (preview.text.isEmpty() && !preview.loading) loadFilePreview(path)
            return
        }
        if (preview.text != live.text || preview.loading) {
            state = state.copy(filePreview = preview.copy(text = live.text, loading = false))
        }
    }

    private fun loadFilePreview(path: String) {
        val image = isImagePath(path)
        val currentPreview = state.filePreview
        if (currentPreview.path == path) {
            // Tapping the already selected item must not restart its read and
            // replace the preview with a loading frame. A live tab still wins
            // if its contents changed while the card was open.
            if (currentPreview.loading || image) return
            val live = state.tabs.firstOrNull { it.path == path && it.isLoaded }
            if (live == null || live.text == currentPreview.text) return
        }
        if (image) {
            // Images are decoded by the card from the vault bytes; there is no
            // markdown text to read.
            filePreviewJob?.cancel()
            state = state.copy(
                filePreview = state.filePreview.copy(
                    path = path,
                    text = "",
                    loading = false,
                    image = true,
                ),
            )
            return
        }
        val live = state.tabs.firstOrNull { it.path == path && it.isLoaded }
        if (live != null) {
            filePreviewJob?.cancel()
            state = state.copy(
                filePreview = state.filePreview.copy(
                    path = path,
                    text = live.text,
                    loading = false,
                    image = false,
                ),
            )
            return
        }
        filePreviewJob?.cancel()
        val repository = repository
        state = state.copy(
            filePreview = state.filePreview.copy(
                path = path,
                loading = true,
                image = false,
            ),
        )
        filePreviewJob = scope.launch {
            try {
                val text = repository?.readNote(path).orEmpty()
                if (state.filePreview.path == path) {
                    state = state.copy(
                        filePreview = state.filePreview.copy(text = text, loading = false),
                    )
                }
            } catch (error: Throwable) {
                error.rethrowIfCancelled()
                if (state.filePreview.path == path) {
                    state = state.copy(
                        filePreview = state.filePreview.copy(text = "", loading = false),
                    )
                }
            }
        }
    }

    /** Closes the outline and centers the active editor on a heading line. */
    fun revealHeading(heading: Heading) {
        val tab = state.tabs.getOrNull(state.activeTab) ?: return
        var offset = 0
        var line = 0
        val targetLine = (heading.line - 1).coerceAtLeast(0)
        while (line < targetLine) {
            val newline = tab.text.indexOf('\n', offset)
            if (newline < 0) break
            offset = newline + 1
            line++
        }
        closeOverlays()
        activeEditorView?.revealOffset(offset, 0, focusEditor = false)
    }

    fun closeOverlays() {
        closeExplorerActions()
        pendingFramePath = null
        pendingFrameReady = null
        state = state.copy(drawer = null, titleRenamePath = null, titleRenameValue = "")
    }

    fun back() {
        if (state.templatePickerOpen) {
            state = state.copy(templatePickerOpen = false)
            return
        }
        if (state.vaultChooserOpen) {
            state = state.copy(vaultChooserOpen = false)
            return
        }
        if (state.settingsOpen) {
            state = state.copy(settingsOpen = false, settingsSection = null)
            return
        }
        if (state.viewerPath != null) {
            state = state.copy(viewerPath = null)
            return
        }
        if (state.explorerMenuPath != null) {
            dismissExplorerMenu()
            return
        }
        if (state.movePath != null) {
            dismissMove()
            return
        }
        if (state.explorerRenamePath != null) {
            dismissExplorerRename()
            return
        }
        if (state.titleRenamePath != null) {
            dismissTitleRename()
            return
        }
        if (state.drawer != null) {
            state = state.copy(drawer = null)
            return
        }
        if (state.historyIndex > 0) {
            val next = state.historyIndex - 1
            state = state.copy(historyIndex = next)
            openNote(state.history[next], pushHistory = false)
        }
    }

    fun forward() {
        if (state.historyIndex >= 0 && state.historyIndex < state.history.lastIndex) {
            val next = state.historyIndex + 1
            state = state.copy(historyIndex = next)
            openNote(state.history[next], pushHistory = false)
        }
    }

    private fun pushHistory(path: String) {
        val trimmed = state.history.take(state.historyIndex + 1)
        if (trimmed.lastOrNull() == path) return
        val history = trimmed + path
        state = state.copy(history = history, historyIndex = history.lastIndex)
    }

    // -------------------------------------------------------------- lifecycle

    fun closeVault() {
        flushBlocking()
        syncJob?.cancel()
        calendarPreviewJob?.cancel()
        filePreviewJob?.cancel()
        syncServer?.close()
        releaseSyncWakeLock()
        scope.launch {
            closeRepository()
            VaultLocatorStore.clear(appContext)
            state = UiState(
                settings = state.settings,
                knownVaults = state.knownVaults,
                filePreview = FilePreviewUiState(
                    enabled = savedFilePreviewEnabled(state.settings),
                ),
            )
        }
    }

    /** Called from Activity.onStop: a small write on the main thread is cheaper
     *  than risking a lost edit when the process is killed. */
    fun flushBlocking() {
        val tab = state.tabs.getOrNull(state.activeTab)
        val repository = repository
        if (tab != null && tab.dirty && tab.isLoaded && repository != null) {
            val saved = runBlocking {
                runCatching { repository.writeNote(tab.path, tab.text) }
            }.isSuccess
            if (saved) rememberRecentEdit(tab.path)
        }
        persistTabs()
    }

    fun showMessage(message: String) {
        state = state.copy(message = message)
    }

    fun dismissMessage() {
        state = state.copy(message = null)
    }

    fun dispose() {
        pendingColdStartSnapshot?.let {
            if (!it.bitmap.isRecycled) it.bitmap.recycle()
        }
        pendingColdStartSnapshot = null
        coldStartSnapshotUsed = true
        DictationService.controlListener = null
        CoreBridge.setDictationHost(null)
        stopDictationNow()
        dictationStatusJob?.cancel()
        CoreBridge.nativeDictationClose()
        flushBlocking()
        syncJob?.cancel()
        syncServer?.close()
        releaseSyncWakeLock()
        scope.cancel()
        closeRepository()
    }

    // -------------------------------------------------------------- internals

    private fun locatorKey(): String = locator?.value ?: state.vaultRoot ?: ""

    private fun propertyTypesPrefsKey(vault: String): String = "property_types:$vault"

    private fun loadPropertyTypes(vault: String) {
        val raw = prefs.getString(propertyTypesPrefsKey(vault), null)
        propertyTypes = if (raw == null) {
            mutableMapOf()
        } else {
            runCatching {
                val json = JSONObject(raw)
                json.keys().asSequence().associate { key ->
                    key.trim().lowercase() to json.optString(key)
                }.toMutableMap()
            }.getOrDefault(mutableMapOf())
        }
        CoreBridge.nativeSetPropertyTypes(JSONObject(propertyTypes as Map<*, *>).toString())
        NativeSurfaceView.refreshAll()
    }

    private fun persistPropertyTypes() {
        val vault = locatorKey()
        if (vault.isEmpty()) return
        prefs.edit()
            .putString(
                propertyTypesPrefsKey(vault),
                JSONObject(propertyTypes as Map<*, *>).toString(),
            )
            .apply()
        CoreBridge.nativeSetPropertyTypes(JSONObject(propertyTypes as Map<*, *>).toString())
        NativeSurfaceView.refreshAll()
    }

    /** Note menu: create frontmatter if needed and open the add-property row. */
    fun requestAddProperty() {
        state = state.copy(propertyAddRequest = state.propertyAddRequest + 1)
    }

    fun consumePropertyAddRequest() {
        if (state.propertyAddRequest != 0L) {
            state = state.copy(propertyAddRequest = 0L)
        }
    }

    /** Note menu: reveal the raw YAML frontmatter for source editing. */
    fun showPropertiesSource() {
        activeEditorView?.showPropertiesSource()
    }

    /** Passing null clears the assignment (Automatic). */
    fun assignPropertyType(key: String, type: String?) {
        val normalized = key.trim().lowercase()
        if (normalized.isEmpty()) return
        if (type == null || type == "auto") {
            if (propertyTypes.remove(normalized) == null) return
        } else {
            if (propertyTypes[normalized] == type) return
            propertyTypes[normalized] = type
        }
        persistPropertyTypes()
    }

    /** Known property names for key autocomplete. */
    fun propertyTypeKeys(): List<String> = propertyTypes.keys.toList()

    /** Moves a type assignment with a renamed property. */
    fun movePropertyType(oldKey: String, newKey: String) {
        val old = oldKey.trim().lowercase()
        val next = newKey.trim().lowercase()
        if (old.isEmpty() || next.isEmpty() || old == next) return
        val value = propertyTypes.remove(old) ?: return
        propertyTypes[next] = value
        persistPropertyTypes()
    }

    fun propertiesCollapsed(): Boolean =
        prefs.getBoolean("properties_collapsed:${locatorKey()}", false)

    fun setPropertiesCollapsed(collapsed: Boolean) {
        prefs.edit()
            .putBoolean("properties_collapsed:${locatorKey()}", collapsed)
            .apply()
    }

    private fun persistBookmarks() {
        val key = locatorKey()
        if (key.isNotEmpty()) {
            BookmarkStore.save(appContext, key, state.bookmarks)
            BookmarkStore.saveExpanded(appContext, key, state.expandedBookmarkGroups)
        }
    }

    private fun persistTabs() {
        val key = locatorKey()
        if (key.isNotEmpty()) {
            val tabs = tabsWithUris(state.tabs)
            if (tabs != state.tabs) {
                state = state.copy(tabs = tabs)
            }
            TabStore.save(appContext, key, tabs, state.activeTab)
            val active = tabs.getOrNull(state.activeTab)?.takeIf { it.isLoaded }
            if (active != null) {
                scope.launch(Dispatchers.IO) {
                    ActiveNoteCache.save(appContext, key, active.path, active.text)
                }
            } else if (tabs.isEmpty()) {
                scope.launch(Dispatchers.IO) {
                    ActiveNoteCache.clear(appContext)
                }
            }
        }
    }

    private fun schedulePersistTabs() {
        tabPersistJob?.cancel()
        tabPersistJob = scope.launch {
            delay(400)
            persistTabs()
        }
    }

    private data class FileLists(
        val notes: List<NoteItem>,
        val entries: List<ExplorerEntry>,
        val folders: List<String>,
        val tree: List<ExplorerNode>,
    )

    private suspend fun loadFileLists(
        repository: VaultRepository,
        refresh: Boolean = false,
    ): FileLists {
        if (refresh) repository.invalidate()
        // One snapshot serves files and folders. For SAF it is also the cache
        // behind `listNotes`, so the vault is traversed only once.
        val snapshot = repository.snapshot()
        val notes = repository.listNotes()
        val entries = loadEntries(snapshot.files)
        val folders = snapshot.folders.filterNot { isServicePath(it) }
        val tree = withContext(Dispatchers.Default) { buildExplorerTree(entries, folders) }
        val key = locatorKey()
        if (key.isNotEmpty() && this.repository === repository) {
            withContext(Dispatchers.IO) {
                ExplorerListCache.save(appContext, key, entries, folders)
            }
        }
        return FileLists(
            notes = notes,
            entries = entries,
            folders = folders,
            tree = tree,
        )
    }

    private fun loadEntries(files: List<VaultFile>): List<ExplorerEntry> =
        files
            .filterNot { isServicePath(it.path) }
            .map { file ->
                ExplorerEntry(
                    path = file.path,
                    name = file.path.substringAfterLast('/'),
                    isNote = isMarkdownName(file.path),
                    extension = file.path.substringAfterLast('.', "").lowercase(),
                    isCode = codeLanguageFor(file.path) != null,
                )
            }
            .sortedBy { it.path.lowercase() }

    private fun titleOf(path: String): String {
        val name = path.substringAfterLast('/')
        return name.substringBeforeLast('.', name)
    }

    private companion object {
        const val KEY_SYNC_ON_OPEN = "sync_on_open"
        const val KEY_SYNC_DEVICE_ID = "sync_device_id"
    }
}

internal fun resolveNoteRenamePath(oldPath: String, rawName: String): String? {
    val name = rawName.trim()
    if (name.isEmpty() || name == "." || name == ".." || name.contains('/') || name.contains('\\')) {
        return null
    }
    val oldExtension = oldPath.substringAfterLast('.', "")
    val newHasExtension = name.substringAfterLast('.', "").isNotEmpty()
    val fileName = when {
        isMarkdownName(oldPath) -> if (isMarkdownName(name)) name else "$name.md"
        oldExtension.isNotEmpty() && !newHasExtension -> "$name.$oldExtension"
        else -> name
    }
    val parent = oldPath.substringBeforeLast('/', "")
    return if (parent.isEmpty()) fileName else "$parent/$fileName"
}

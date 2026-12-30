package md.vibecodium.mobile

import android.content.Context
import android.text.format.DateFormat
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.Month
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.TextStyle
import java.util.Locale

/** Resolves the effective [Locale] from user settings and the device default. */
fun resolveAppLocale(
    language: AppLanguage,
    deviceLocale: Locale = Locale.getDefault(),
): Locale = when (language) {
    AppLanguage.System -> deviceLocale
    AppLanguage.English -> Locale.ENGLISH
    AppLanguage.Russian -> Locale("ru", "RU")
}

/** Resolves the effective [ZoneId] from user settings and the device default. */
fun resolveAppZoneId(zoneId: String): ZoneId {
    val clean = zoneId.trim()
    if (clean.isEmpty()) return ZoneId.systemDefault()
    return runCatching { ZoneId.of(clean) }.getOrElse { ZoneId.systemDefault() }
}

/**
 * Resolves the effective Moment-style clock pattern (`"HH:mm"` or `"hh:mm A"`).
 * When [mode] is [TimeFormatMode.System], follows the Android 24-hour clock setting.
 */
fun resolveTimePattern(mode: TimeFormatMode, context: Context): String = when (mode) {
    TimeFormatMode.Hour24 -> "HH:mm"
    TimeFormatMode.Hour12 -> "hh:mm A"
    TimeFormatMode.System -> if (DateFormat.is24HourFormat(context)) "HH:mm" else "hh:mm A"
}

/** Formats epoch milliseconds as time using the active clock pattern and time zone. */
fun formatLocalizedTime(
    millis: Long,
    timePattern: String,
    locale: Locale,
    zoneId: ZoneId,
): String {
    val dt = LocalDateTime.ofInstant(Instant.ofEpochMilli(millis), zoneId)
    return formatDailyTimeText(timePattern, dt, locale)
}

/** Formats epoch milliseconds as date + time using the active formats, locale and time zone. */
fun formatLocalizedDateTime(
    millis: Long,
    dateFormat: String,
    timePattern: String,
    locale: Locale,
    zoneId: ZoneId,
): String {
    val dt = LocalDateTime.ofInstant(Instant.ofEpochMilli(millis), zoneId)
    val datePart = formatLocalizedDate(dt, dateFormat, locale)
    val timePart = formatDailyTimeText(timePattern, dt, locale)
    return "$datePart $timePart"
}

private fun formatLocalizedDate(
    dt: LocalDateTime,
    dateFormat: String,
    locale: Locale,
): String {
    val dateFmt = dateFormat.trim().ifEmpty { "{{YYYY}}-{{MM}}-{{DD}}" }
    return if ("{{" in dateFmt) {
        expandDailyNoteFormat(dateFmt, dt, locale)
    } else {
        formatMomentDateTime(dateFmt, dt, locale)
    }
}

/**
 * Formats a sync timestamp relative to [today] in [zoneId]:
 * - Today: localized time (e.g. 22:32 or 10:32 PM)
 * - Yesterday: [yesterdayLabel] (e.g. yesterday / вчера)
 * - Any other day: localized date using [dateFormat]
 */
fun formatLocalizedSyncStamp(
    millis: Long,
    dateFormat: String,
    timePattern: String,
    locale: Locale,
    zoneId: ZoneId,
    yesterdayLabel: String,
    today: LocalDate = LocalDate.now(zoneId),
): String {
    val dt = LocalDateTime.ofInstant(Instant.ofEpochMilli(millis), zoneId)
    return when (dt.toLocalDate()) {
        today -> formatDailyTimeText(timePattern, dt, locale)
        today.minusDays(1) -> yesterdayLabel
        else -> formatLocalizedDate(dt, dateFormat, locale)
    }
}

/** Returns a capitalized standalone month name in [locale]. */
fun localizedMonthName(month: Int, locale: Locale): String {
    val raw = Month.of(month.coerceIn(1, 12)).getDisplayName(TextStyle.FULL_STANDALONE, locale)
    return raw.replaceFirstChar { if (it.isLowerCase()) it.titlecase(locale) else it.toString() }
}

/** Returns a short 2-letter weekday header label in [locale]. */
fun localizedWeekdayShort(day: DayOfWeek, locale: Locale): String {
    if (locale.language.equals("ru", ignoreCase = true)) {
        return when (day) {
            DayOfWeek.MONDAY -> "Пн"
            DayOfWeek.TUESDAY -> "Вт"
            DayOfWeek.WEDNESDAY -> "Ср"
            DayOfWeek.THURSDAY -> "Чт"
            DayOfWeek.FRIDAY -> "Пт"
            DayOfWeek.SATURDAY -> "Сб"
            DayOfWeek.SUNDAY -> "Вс"
        }
    }
    if (locale.language.equals("en", ignoreCase = true)) {
        return when (day) {
            DayOfWeek.SUNDAY -> "Su"
            DayOfWeek.MONDAY -> "Mo"
            DayOfWeek.TUESDAY -> "Tu"
            DayOfWeek.WEDNESDAY -> "We"
            DayOfWeek.THURSDAY -> "Th"
            DayOfWeek.FRIDAY -> "Fr"
            DayOfWeek.SATURDAY -> "Sa"
        }
    }
    val raw = day.getDisplayName(TextStyle.SHORT_STANDALONE, locale).trim().trimEnd('.')
    val two = raw.take(2)
    return two.replaceFirstChar { if (it.isLowerCase()) it.titlecase(locale) else it.toString() }
}

/** Formats a calendar date heading (e.g. `December 25, 2026` or `25 декабря 2026`). */
fun localizedDateHeading(date: LocalDate, locale: Locale): String {
    val month = date.month.getDisplayName(TextStyle.FULL, locale)
    return if (locale.language.equals("ru", ignoreCase = true)) {
        "${date.dayOfMonth} $month ${date.year}"
    } else {
        "$month ${date.dayOfMonth}, ${date.year}"
    }
}

private val CURATED_TIME_ZONES = listOf(
    "UTC",
    "Europe/London",
    "Europe/Berlin",
    "Europe/Warsaw",
    "Europe/Kyiv",
    "Europe/Minsk",
    "Europe/Moscow",
    "Europe/Istanbul",
    "Asia/Tbilisi",
    "Asia/Yerevan",
    "Asia/Dubai",
    "Asia/Almaty",
    "Asia/Yekaterinburg",
    "Asia/Novosibirsk",
    "Asia/Vladivostok",
    "Asia/Kolkata",
    "Asia/Bangkok",
    "Asia/Shanghai",
    "Asia/Tokyo",
    "Asia/Seoul",
    "Australia/Sydney",
    "America/New_York",
    "America/Chicago",
    "America/Denver",
    "America/Los_Angeles",
    "America/Sao_Paulo",
)

private fun formatZoneLabel(id: String, nowInstant: Instant): String {
    val zone = runCatching { ZoneId.of(id) }.getOrNull() ?: return id
    val offset = ZonedDateTime.ofInstant(nowInstant, zone).offset
    val offsetLabel = if (offset.totalSeconds == 0) "UTC+00:00" else "UTC${offset.id}"
    val city = id.substringAfterLast('/').replace('_', ' ')
    return if (id == "UTC") "UTC+00:00 · UTC" else "$offsetLabel · $city"
}

/** Builds selectable time-zone options: System default plus curated IANA zones. */
fun timeZoneOptions(
    currentId: String,
    systemLabel: String,
    nowInstant: Instant = Instant.now(),
): List<Pair<String, String>> = buildList {
    val deviceZone = ZoneId.systemDefault().id
    add("$systemLabel (${formatZoneLabel(deviceZone, nowInstant)})" to "")
    val ids = LinkedHashSet<String>()
    ids.addAll(CURATED_TIME_ZONES)
    if (currentId.isNotBlank() && runCatching { ZoneId.of(currentId) }.isSuccess) {
        ids.add(currentId)
    }
    for (id in ids) {
        add(formatZoneLabel(id, nowInstant) to id)
    }
}

/** Display string for a single time-zone value. */
fun timeZoneSummary(
    zoneId: String,
    systemLabel: String,
    nowInstant: Instant = Instant.now(),
): String {
    if (zoneId.isBlank()) {
        return "$systemLabel (${formatZoneLabel(ZoneId.systemDefault().id, nowInstant)})"
    }
    return formatZoneLabel(zoneId, nowInstant)
}

/** Localized strings for the core shell, Settings root, Localization screen, and Calendar. */
@Immutable
interface AppStrings {
    val settingsTitle: String
    val settingsOptions: String
    val back: String
    val closeSettings: String
    val sectionAppearance: String
    val sectionLocalization: String
    val sectionEditor: String
    val sectionDictation: String
    val sectionFiles: String
    val sectionDailyNotes: String
    val sectionSync: String
    val sectionAdvanced: String
    val sectionAbout: String
    val locGroupLanguage: String
    val locGroupDateTime: String
    val locGroupPreview: String
    val locAppLanguageTitle: String
    val locAppLanguageDesc: String
    val locDictationLanguageTitle: String
    val locDictationLanguageDesc: String
    val locTimeFormatTitle: String
    val locTimeFormatDesc: String
    val locDateFormatTitle: String
    val locDateFormatDesc: String
    val locFirstDayTitle: String
    val locFirstDayDesc: String
    val locTimeZoneTitle: String
    val locTimeZoneDesc: String
    val locPreviewDateTitle: String
    val locPreviewTimeTitle: String
    val locPreviewCalendarTitle: String
    val locPreviewHint: String
    val optionSystem: String
    val optionAutomatic: String
    val optionEnglish: String
    val optionRussian: String
    val optionTime24h: String
    val optionTime12h: String
    val optionMonday: String
    val optionSunday: String
    val optionCustom: String
    val optionIsoFallback: String
    val calendarTitle: String
    val calendarToday: String
    val calendarNoDailyNote: String
    val calendarCreate: String
    val calendarAddEntry: String
    val calendarOpenNote: String
    val syncedPrefix: String
    val syncingLabel: String
    val readingLocalFiles: String
    val syncingCloudFiles: String
    val dropboxConnected: String
    val safVault: String
    val never: String
    val yesterdayLabel: String
    val cancel: String
    val apply: String
    val delete: String
    val retry: String
    val download: String
    // Appearance
    val appGroupTheme: String
    val appBaseSchemeTitle: String
    val appBaseSchemeDesc: String
    val appDark: String
    val appLight: String
    val appAdaptSystem: String
    val appLightThemeTitle: String
    val appLightThemeDesc: String
    val appDarkThemeTitle: String
    val appDarkThemeDesc: String
    val appDefaultBuiltin: String
    val appMissingSuffix: String
    val appManageThemesTitle: String
    val appManageThemesDesc: String
    val appLoadingCatalog: String
    val appCheckUpdatesTitle: String
    val appCheckingThemes: String
    val appCompareGithub: String
    val appGroupAccent: String
    val appAccentTitle: String
    val appAccentDesc: String
    val appAccentTheme: String
    val appAccentViolet: String
    val appAccentRed: String
    val appAccentGreen: String
    val appAccentBlue: String
    val appAccentOrange: String
    val appAccentPink: String
    val appGroupCompatibility: String
    val appThemeNotes: String
    val appGroupText: String
    val appTextScaleTitle: String
    val appTextScaleDesc: String
    val appEditorFontSizeTitle: String
    val appEditorFontSizeDesc: String
    val appCodeFontSizeTitle: String
    val appCodeFontSizeDesc: String
    val appTextFontTitle: String
    val appTextFontDesc: String
    val appCodeFontTitle: String
    val appCodeFontDesc: String
    val appFontSystem: String
    val appFontMono: String
    val appFontSerif: String
    val appGroupInterface: String
    val appAutoHideHeaderTitle: String
    val appAutoHideHeaderDesc: String
    val appBottomNavbarTitle: String
    val appBottomNavbarDesc: String
    // Editor
    val edGroupView: String
    val edDefaultViewTitle: String
    val edDefaultViewDesc: String
    val edEditing: String
    val edReading: String
    val edHighlightLineTitle: String
    val edHighlightLineDesc: String
    val edHighlightGutterTitle: String
    val edHighlightGutterDesc: String
    val edGroupSaving: String
    val edAutosaveTitle: String
    val edAutosaveDesc: String
    val edGroupHeadings: String
    val edColorSuffix: String
    // Dictation
    val dictGroupModel: String
    val dictQualityTitle: String
    val dictQualityDesc: String
    val dictQualityLight: String
    val dictQualityAccurate: String
    val dictAudioSourceTitle: String
    val dictAudioSourceDesc: String
    val dictSourceMic: String
    val dictSourceSystem: String
    val dictSourceBoth: String
    val dictGroupModelFiles: String
    val dictModelTitle: String
    val dictGroupButton: String
    val dictFloatingBtnTitle: String
    val dictFloatingBtnDesc: String
    val dictLiveTextTitle: String
    val dictLiveTextDesc: String
    // Files & links
    val filesGroupExplorer: String
    val filesPreviewTitle: String
    val filesPreviewDesc: String
    val filesGroupVault: String
    val filesName: String
    val filesStorage: String
    val filesSafFolder: String
    val filesLocalFolder: String
    val filesLocation: String
    val filesVaultFolder: String
    val filesGroupActions: String
    val filesRefreshTitle: String
    val filesRefreshDesc: String
    val filesResetFoldersTitle: String
    val filesResetFoldersDesc: String
    // Daily notes
    val dailyEnableTitle: String
    val dailyEnableDesc: String
    val dailyCalendarPanelTitle: String
    val dailyCalendarPanelDesc: String
    val dailyGroupNote: String
    val dailyDateFormatDesc: String
    val dailyFileNameFormatTitle: String
    val dailyFileNameFormatDesc: String
    val dailyTimeEntryFormatTitle: String
    val dailyTimeEntryFormatDesc: String
    val dailyFolderTitle: String
    val dailyFolderDesc: String
    val dailyVaultRoot: String
    val dailyTemplateTitle: String
    val dailyTemplateDesc: String
    val dailyNoTemplate: String
    // Templates
    val templatesInsertTitle: String
    val templatesSearchPlaceholder: String
    val templatesEmpty: String
    val templatesGroup: String
    val templatesFolderTitle: String
    val templatesFolderDesc: String
    val templatesChooseFolder: String
    // Sync
    val syncGroupConnection: String
    val syncStatus: String
    val syncPaused: String
    val syncConnected: String
    val syncNotConnected: String
    val syncRemoteFolder: String
    val syncRemoteFolderDetail: String
    val syncFiles: String
    val syncLocalLabel: String
    val syncRemoteLabel: String
    val syncToSync: String
    val syncLastSync: String
    val syncLastResult: String
    val syncGroupAccount: String
    val syncDisconnectTitle: String
    val syncDisconnectDesc: String
    val syncConnectTitle: String
    val syncConnectDesc: String
    val syncGroupSetup: String
    val syncAppKeyTitle: String
    val syncAppKeyDesc: String
    val syncGroupAutomatic: String
    val syncOnOpenTitle: String
    val syncOnOpenDesc: String
    val syncPauseTitle: String
    val syncPauseDesc: String
    val syncPreventSleepTitle: String
    val syncPreventSleepDesc: String
    val syncGroupSelective: String
    val syncNotesTitle: String
    val syncNotesDesc: String
    val syncImagesTitle: String
    val syncAudioTitle: String
    val syncVideoTitle: String
    val syncPdfsTitle: String
    val syncPdfsDesc: String
    val syncOtherTitle: String
    val syncOtherDesc: String
    val syncGroupExcluded: String
    val syncGroupAdvanced: String
    val syncDeviceNameTitle: String
    val syncDeviceNameDesc: String
    val syncDevicePlaceholder: String
    val syncConflictTitle: String
    val syncConflictValue: String
    val syncConflictDetail: String
    val syncHistoryTitle: String
    val syncHistoryDetail: String
    val syncDeletedTitle: String
    val syncDeletedDetail: String
    val syncSizeTitle: String
    val syncSizeDetail: String
    val syncGroupVaultConfig: String
    val syncAppSettingsTitle: String
    val syncLocalOnly: String
    val syncAppSettingsDetail: String
    val syncStopTitle: String
    val syncNowTitle: String
    val syncWorking: String
    val syncPausedDesc: String
    val syncConnectFirst: String
    val syncRunNowDesc: String
    // Advanced & About
    val advGroupPreferences: String
    val advResetTitle: String
    val advResetDesc: String
    val advReindexTitle: String
    val advReindexDesc: String
    val aboutGroupApp: String
    val aboutRustCore: String
    val aboutPlatform: String
    val aboutNoVault: String
    // Common extra
    val ok: String
    val close: String
    val dismiss: String
    val remove: String
    val rename: String
    val copy: String
    val current: String
    val plainText: String
    val untitledName: String
    // Start screen & vault chooser
    val startTagline: String
    val startChooseVault: String
    val startOpenFolder: String
    val startCreateDemo: String
    val startSafNote: String
    val vaultsTitle: String
    val vaultsEmpty: String
    val vaultCurrent: String
    val vaultRemoveFromList: String
    // Note chrome, menus & bottom navbar
    val noteOpenExplorer: String
    val noteNew: String
    val noteDaily: String
    val noteOpenTabs: String
    val noteNamePlaceholder: String
    val noteConfirmRename: String
    val noteCloseAll: String
    val noteMoreOptions: String
    val noteReadingView: String
    val noteEditView: String
    val noteFindReplace: String
    val noteSave: String
    val noteShare: String
    val noteRename: String
    val noteRemoveBookmark: String
    val noteToggleBookmark: String
    val noteShowMic: String
    val noteShowNavbar: String
    val noteLandscapePortraitWidth: String
    val noteAddProperty: String
    val notePropertiesSource: String
    val noteOutline: String
    val noteTableSourceGrid: String
    val noteCloseTab: String
    val noteDelete: String
    val noteOpenAnotherVault: String
    val noteEmptyNoTabs: String
    val noteOpenANote: String
    val noteUndo: String
    val noteRedo: String
    val noteFindInNote: String
    val noteMenu: String
    val noteDeleteText: String
    val noteInsertNewLine: String
    val noteShowKeyboard: String
    // Drawers
    val drawerFiles: String
    val drawerSearch: String
    val drawerBookmarks: String
    val drawerRecent: String
    val drawerCalendar: String
    val drawerChooseVault: String
    val drawerQuickFilter: String
    val drawerClearFilter: String
    val drawerVaultEmpty: String
    val drawerNoMatchingFiles: String
    val drawerNoHeadings: String
    val drawerNewBookmarkFolder: String
    val drawerNoBookmarks: String
    val drawerRenameFolder: String
    val drawerDeleteFolder: String
    val drawerFolderName: String
    val drawerMoveToFolder: String
    val drawerBookmarksRoot: String
    val drawerFolderActions: String
    val drawerBookmarkActions: String
    val drawerShowRecentOpened: String
    val drawerShowRecentEdited: String
    val drawerClearAll: String
    val drawerEmptyEdited: String
    val drawerEmptyOpened: String
    val drawerSearchNotes: String
    val drawerClearSearch: String
    val drawerSearchFilesLabel: String
    val drawerSearchMatchesLabel: String
    val drawerExpandAll: String
    val drawerCollapseAll: String
    val drawerCloseExplorer: String
    val drawerSwitchToLight: String
    val drawerSwitchToDark: String
    val drawerVaultFallback: String
    val drawerNewFolder: String
    val drawerExpandAllFolders: String
    val drawerCollapseAllFolders: String
    val drawerHidePreview: String
    val drawerShowPreview: String
    val drawerRecentlyEdited: String
    val drawerRecentFiles: String
    val drawerBookmarked: String
    val drawerSearchHint: String
    val drawerSearchNoMatches: String
    // Find & replace
    val findPlaceholder: String
    val findPrevMatch: String
    val findNextMatch: String
    val findReplace: String
    val findClose: String
    val findClearReplacement: String
    val findReplacePlaceholder: String
    val findAll: String
    // Dialogs & themes
    val moveTitlePrefix: String
    val deleteFolderTitle: String
    val deleteFileTitle: String
    val deleteFolderNote: String
    val renameNoteTitle: String
    val renameNameLabel: String
    val themeShowAll: String
    val themeInstalledOnly: String
    val themeSearchPlaceholder: String
    val themeNoInstalled: String
    val themeNoMatch: String
    val themeBadgeActive: String
    val themeBadgeLightDark: String
    val themeBadgeLight: String
    val themeBadgeDark: String
    val themeBadgeInstalled: String
    val themeInstall: String
    val themeUse: String
    val themeUpdate: String
    val excludedAdd: String
    val excludedEmpty: String
    val excludedRemovePrefix: String
    // Property menus
    val propValueMismatch: String
    val propEditKey: String
    val propToggleValue: String
    val propEditValue: String
    val propType: String
    val propCopyKey: String
    val propCopyValue: String
    val propMoveUp: String
    val propMoveDown: String
    val propAutomatic: String
    val propText: String
    val propList: String
    val propNumber: String
    val propCheckbox: String
    val propDate: String
    // Preview & attachments
    val previewNoNoteSelected: String
    val previewOpenNote: String
    val previewCannotLoadPrefix: String
    val previewUnsupportedImagePrefix: String
    val previewEmptyNote: String
    val previewEmptyImageTarget: String
    val previewExternalImagePrefix: String
    val previewImageNotFoundPrefix: String
    // Calendar nav & tab list
    val calPrev: String
    val calNext: String
    val calPrevNote: String
    val calNextNote: String
    val tabClose: String
    // Dictation status & overlay
    val dictNotInstalledTemplate: String
    val dictInstalledTemplate: String
    val dictSwitchNeedsTemplate: String
    val dictDownloadingTemplate: String
    val dictStart: String
    val dictSignalLost: String
    val dictPaused: String
    val dictPhoneListening: String
    val dictMicListening: String
    val dictDiscardDraft: String
    val dictStop: String
    val dictResume: String
    val dictPause: String
    val dictWritingToTemplate: String
    // Formatting context menu
    val fmtCut: String
    val fmtCopy: String
    val fmtPaste: String
    val fmtSelectAll: String
    val fmtMore: String
    val fmtSectionFormatting: String
    val fmtSectionParagraph: String
    val fmtSectionGrammar: String
    val fmtSectionInsert: String
    val fmtBold: String
    val fmtItalic: String
    val fmtStrikethrough: String
    val fmtHighlight: String
    val fmtInlineCode: String
    val fmtHeading: String
    val fmtBulletList: String
    val fmtNumberedList: String
    val fmtTaskList: String
    val fmtQuote: String
    val fmtSubject: String
    val fmtPredicate: String
    val fmtDefinition: String
    val fmtObject: String
    val fmtAdverbial: String
    val fmtAddress: String
    val fmtIntroductory: String
    val fmtInternalLink: String
    val fmtExternalLink: String
    val fmtCallout: String
    val fmtCodeBlock: String
    val fmtTable: String
    val fmtMathBlock: String
    val fmtFootnote: String
}

object EnglishStrings : AppStrings {
    override val settingsTitle = "Settings"
    override val settingsOptions = "Options"
    override val back = "Back"
    override val closeSettings = "Close settings"
    override val sectionAppearance = "Appearance"
    override val sectionLocalization = "Localization"
    override val sectionEditor = "Editor"
    override val sectionDictation = "Dictation"
    override val sectionFiles = "Files & links"
    override val sectionDailyNotes = "Daily notes"
    override val sectionSync = "Sync"
    override val sectionAdvanced = "Advanced"
    override val sectionAbout = "About"
    override val locGroupLanguage = "Language"
    override val locGroupDateTime = "Date & time"
    override val locGroupPreview = "Preview"
    override val locAppLanguageTitle = "App language"
    override val locAppLanguageDesc = "Language for interface labels, calendar months, and date formats"
    override val locDictationLanguageTitle = "Dictation language"
    override val locDictationLanguageDesc = "Default streaming recognition language for voice input"
    override val locTimeFormatTitle = "Time format"
    override val locTimeFormatDesc = "Clock style for timestamp headings (## HH:mm), sync status, and calendar"
    override val locDateFormatTitle = "Date format"
    override val locDateFormatDesc = "Preset examples for daily note names and date templates"
    override val locFirstDayTitle = "First day of week"
    override val locFirstDayDesc = "Choose which weekday starts each row in the calendar grid"
    override val locTimeZoneTitle = "Time zone"
    override val locTimeZoneDesc = "Used for daily notes, timestamps, and displayed dates"
    override val locPreviewDateTitle = "Date"
    override val locPreviewTimeTitle = "Time"
    override val locPreviewCalendarTitle = "Calendar"
    override val locPreviewHint = "Live sample using your selected language, formats, and time zone"
    override val optionSystem = "System"
    override val optionAutomatic = "Automatic"
    override val optionEnglish = "English"
    override val optionRussian = "Русский"
    override val optionTime24h = "24-hour (HH:mm)"
    override val optionTime12h = "12-hour (hh:mm A)"
    override val optionMonday = "Monday"
    override val optionSunday = "Sunday"
    override val optionCustom = "custom"
    override val optionIsoFallback = "ISO date fallback"
    override val calendarTitle = "Calendar"
    override val calendarToday = "Today"
    override val calendarNoDailyNote = "No daily note yet"
    override val calendarCreate = "Create"
    override val calendarAddEntry = "Add entry"
    override val calendarOpenNote = "Open note"
    override val syncedPrefix = "Synced"
    override val syncingLabel = "Syncing…"
    override val readingLocalFiles = "Reading local files"
    override val syncingCloudFiles = "Syncing cloud files"
    override val dropboxConnected = "Dropbox connected"
    override val safVault = "SAF vault"
    override val never = "Never"
    override val yesterdayLabel = "yesterday"
    override val cancel = "Cancel"
    override val apply = "Apply"
    override val delete = "Delete"
    override val retry = "Retry"
    override val download = "Download"
    override val appGroupTheme = "Theme"
    override val appBaseSchemeTitle = "Base color scheme"
    override val appBaseSchemeDesc = "Obsidian's palette for the built-in theme and community themes"
    override val appDark = "Dark"
    override val appLight = "Light"
    override val appAdaptSystem = "Adapt to system"
    override val appLightThemeTitle = "Light theme"
    override val appLightThemeDesc = "Independent theme used when the light scheme is active"
    override val appDarkThemeTitle = "Dark theme"
    override val appDarkThemeDesc = "Independent theme used when the dark scheme is active"
    override val appDefaultBuiltin = "Default (built-in)"
    override val appMissingSuffix = "missing"
    override val appManageThemesTitle = "Manage themes"
    override val appManageThemesDesc = "Install, update and remove themes; installs into the current scheme slot"
    override val appLoadingCatalog = "Loading the catalog…"
    override val appCheckUpdatesTitle = "Check for updates"
    override val appCheckingThemes = "Checking installed themes…"
    override val appCompareGithub = "Compare installed themes with GitHub"
    override val appGroupAccent = "Accent"
    override val appAccentTitle = "Accent color"
    override val appAccentDesc = "Used by buttons, links and selection; “Theme” keeps the theme's own accent"
    override val appAccentTheme = "Theme"
    override val appAccentViolet = "Violet"
    override val appAccentRed = "Red"
    override val appAccentGreen = "Green"
    override val appAccentBlue = "Blue"
    override val appAccentOrange = "Orange"
    override val appAccentPink = "Pink"
    override val appGroupCompatibility = "Compatibility"
    override val appThemeNotes = "Theme notes"
    override val appGroupText = "Text"
    override val appTextScaleTitle = "Text scale"
    override val appTextScaleDesc = "Scales interface text."
    override val appEditorFontSizeTitle = "Editor font size"
    override val appEditorFontSizeDesc = "Body text in the source editor. Line spacing follows it."
    override val appCodeFontSizeTitle = "Code block font size"
    override val appCodeFontSizeDesc = "Fenced code blocks. Can be smaller than body text."
    override val appTextFontTitle = "Text font"
    override val appTextFontDesc = "Markdown prose, lists, quotes and headings"
    override val appCodeFontTitle = "Code font"
    override val appCodeFontDesc = "Fenced and inline code, and code files"
    override val appFontSystem = "System"
    override val appFontMono = "Monospace"
    override val appFontSerif = "Serif"
    override val appGroupInterface = "Interface"
    override val appAutoHideHeaderTitle = "Auto-hide header"
    override val appAutoHideHeaderDesc = "Hide the header and floating buttons while scrolling"
    override val appBottomNavbarTitle = "Bottom navbar"
    override val appBottomNavbarDesc = "Experimental floating navigation bar"
    override val edGroupView = "View"
    override val edDefaultViewTitle = "Default view"
    override val edDefaultViewDesc = "Used when a note is opened in a new tab"
    override val edEditing = "Editing"
    override val edReading = "Reading"
    override val edHighlightLineTitle = "Highlight current line"
    override val edHighlightLineDesc = "Tint the line with the caret while editing"
    override val edHighlightGutterTitle = "Highlight wrapped lines in gutter"
    override val edHighlightGutterDesc = "Tint the whole wrapped line in the gutter instead of only the caret row"
    override val edGroupSaving = "Saving"
    override val edAutosaveTitle = "Autosave delay"
    override val edAutosaveDesc = "How long to wait after the last edit"
    override val edGroupHeadings = "Headings"
    override val edColorSuffix = "color"
    override val dictGroupModel = "Model"
    override val dictQualityTitle = "Quality"
    override val dictQualityDesc = "Light is faster; Accurate adds punctuation and understands speech better."
    override val dictQualityLight = "Light"
    override val dictQualityAccurate = "Accurate"
    override val dictAudioSourceTitle = "Audio source"
    override val dictAudioSourceDesc = "Phone audio captures calls or media on Android 10+; choosing both suppresses speaker echo and labels speakers."
    override val dictSourceMic = "Microphone"
    override val dictSourceSystem = "Phone audio"
    override val dictSourceBoth = "Both"
    override val dictGroupModelFiles = "Model files"
    override val dictModelTitle = "Dictation model"
    override val dictGroupButton = "Button"
    override val dictFloatingBtnTitle = "Floating microphone button"
    override val dictFloatingBtnDesc = "Record without leaving the editor; the panel shows live text and levels."
    override val dictLiveTextTitle = "Show live text in the editor"
    override val dictLiveTextDesc = "The streaming draft appears underlined at the caret and is replaced by the final recognized phrase."
    override val filesGroupExplorer = "Explorer"
    override val filesPreviewTitle = "File preview"
    override val filesPreviewDesc = "Read-only preview card below the file tree: tap a note or image to preview it, open it with the card header button"
    override val filesGroupVault = "Vault"
    override val filesName = "Name"
    override val filesStorage = "Storage"
    override val filesSafFolder = "SAF folder"
    override val filesLocalFolder = "Local folder"
    override val filesLocation = "Location"
    override val filesVaultFolder = "Vault folder"
    override val filesGroupActions = "Actions"
    override val filesRefreshTitle = "Refresh files"
    override val filesRefreshDesc = "Rescan the vault tree"
    override val filesResetFoldersTitle = "Reset folder state"
    override val filesResetFoldersDesc = "Expand every folder again"
    override val dailyEnableTitle = "Enable daily notes"
    override val dailyEnableDesc = "Show the daily note button in the sidebar"
    override val dailyCalendarPanelTitle = "Calendar panel"
    override val dailyCalendarPanelDesc = "Monthly calendar in the sidebar linked to your daily notes"
    override val dailyGroupNote = "Note"
    override val dailyDateFormatDesc = "Preset examples; the custom format below stays editable"
    override val dailyFileNameFormatTitle = "File name format"
    override val dailyFileNameFormatDesc = "Placeholders: {{YYYY}} year, {{YY}} short year, {{MM}}/{{M}} month, {{DD}}/{{D}} day, {{HH}}/{{H}} hour, {{mm}}/{{m}} minute, {{ss}}/{{s}} second. Other text is used as is."
    override val dailyTimeEntryFormatTitle = "Time entry format"
    override val dailyTimeEntryFormatDesc = "Format for timestamp headings (## HH:mm) and the calendar + entry button"
    override val dailyFolderTitle = "Folder"
    override val dailyFolderDesc = "Relative to the vault root; the note folder is created when needed"
    override val dailyVaultRoot = "Vault root"
    override val dailyTemplateTitle = "Template"
    override val dailyTemplateDesc = "Markdown note copied into a new daily note"
    override val dailyNoTemplate = "No template"
    override val templatesInsertTitle = "Insert template"
    override val templatesSearchPlaceholder = "Enter template name..."
    override val templatesEmpty = "No templates found"
    override val templatesGroup = "Templates"
    override val templatesFolderTitle = "Templates folder"
    override val templatesFolderDesc = "Folder containing Markdown templates for quick insertion"
    override val templatesChooseFolder = "Choose folder"
    override val syncGroupConnection = "Connection"
    override val syncStatus = "Status"
    override val syncPaused = "Paused"
    override val syncConnected = "Connected"
    override val syncNotConnected = "Not connected"
    override val syncRemoteFolder = "Remote folder"
    override val syncRemoteFolderDetail = "Dropbox folder for this vault"
    override val syncFiles = "Files"
    override val syncLocalLabel = "local"
    override val syncRemoteLabel = "remote"
    override val syncToSync = "To sync"
    override val syncLastSync = "Last sync"
    override val syncLastResult = "Last result"
    override val syncGroupAccount = "Dropbox account"
    override val syncDisconnectTitle = "Disconnect Dropbox"
    override val syncDisconnectDesc = "Remove the stored Dropbox token from this device"
    override val syncConnectTitle = "Connect Dropbox"
    override val syncConnectDesc = "Sign in and start syncing this vault"
    override val syncGroupSetup = "Setup"
    override val syncAppKeyTitle = "Dropbox app key"
    override val syncAppKeyDesc = "Loopback redirect: http://127.0.0.1:47219/"
    override val syncGroupAutomatic = "Automatic"
    override val syncOnOpenTitle = "Sync on open"
    override val syncOnOpenDesc = "Run a pass when this vault opens"
    override val syncPauseTitle = "Pause sync"
    override val syncPauseDesc = "Block manual and automatic passes"
    override val syncPreventSleepTitle = "Prevent sleep"
    override val syncPreventSleepDesc = "Keep the device awake while a sync pass runs"
    override val syncGroupSelective = "Selective sync"
    override val syncNotesTitle = "Notes"
    override val syncNotesDesc = "Markdown notes always sync"
    override val syncImagesTitle = "Images"
    override val syncAudioTitle = "Audio"
    override val syncVideoTitle = "Video"
    override val syncPdfsTitle = "PDFs"
    override val syncPdfsDesc = "Portable document files"
    override val syncOtherTitle = "Other files"
    override val syncOtherDesc = "Code, documents and extensions not listed above"
    override val syncGroupExcluded = "Excluded folders"
    override val syncGroupAdvanced = "Advanced"
    override val syncDeviceNameTitle = "Device name"
    override val syncDeviceNameDesc = "Stored with this vault's sync profile"
    override val syncDevicePlaceholder = "Android device"
    override val syncConflictTitle = "Conflict handling"
    override val syncConflictValue = "Conflict copy"
    override val syncConflictDetail = "Automatic merge is not available for Dropbox sync"
    override val syncHistoryTitle = "Version history"
    override val syncHistoryDetail = "Use the Dropbox app to restore previous versions"
    override val syncDeletedTitle = "Deleted files"
    override val syncDeletedDetail = "Use the Dropbox app to restore deleted files"
    override val syncSizeTitle = "Vault size"
    override val syncSizeDetail = "Storage usage is shown in the Dropbox account"
    override val syncGroupVaultConfig = "Vault configuration"
    override val syncAppSettingsTitle = "App settings"
    override val syncLocalOnly = "Local only"
    override val syncAppSettingsDetail = "Plugins, hotkeys and themes are not synchronised by this build"
    override val syncStopTitle = "Stop sync"
    override val syncNowTitle = "Sync now"
    override val syncWorking = "Working…"
    override val syncPausedDesc = "Sync is paused"
    override val syncConnectFirst = "Connect Dropbox first"
    override val syncRunNowDesc = "Run a sync pass now"
    override val advGroupPreferences = "Preferences"
    override val advResetTitle = "Reset settings"
    override val advResetDesc = "Restore every app preference to its default"
    override val advReindexTitle = "Refresh search index"
    override val advReindexDesc = "Rebuild the full-text index for this vault"
    override val aboutGroupApp = "App"
    override val aboutRustCore = "Rust core"
    override val aboutPlatform = "Platform"
    override val aboutNoVault = "No vault open"
    override val ok = "OK"
    override val close = "Close"
    override val dismiss = "Dismiss"
    override val remove = "Remove"
    override val rename = "Rename"
    override val copy = "Copy"
    override val current = "Current"
    override val plainText = "plain text"
    override val untitledName = "Untitled"
    override val startTagline = "Rust core · Compose shell"
    override val startChooseVault = "Choose existing vault"
    override val startOpenFolder = "Open folder"
    override val startCreateDemo = "Create demo vault"
    override val startSafNote = "Folder access uses Android's Storage Access Framework. The read/write permission is persisted, and the app edits the original files."
    override val vaultsTitle = "Vaults"
    override val vaultsEmpty = "No saved vaults yet. Open a folder to add one."
    override val vaultCurrent = "Current vault"
    override val vaultRemoveFromList = "Remove from list"
    override val noteOpenExplorer = "Open explorer"
    override val noteNew = "New note"
    override val noteDaily = "Daily note"
    override val noteOpenTabs = "Open tabs"
    override val noteNamePlaceholder = "Note name"
    override val noteConfirmRename = "Confirm rename"
    override val noteCloseAll = "Close all"
    override val noteMoreOptions = "More options"
    override val noteReadingView = "Reading view"
    override val noteEditView = "Edit view"
    override val noteFindReplace = "Find and replace"
    override val noteSave = "Save note"
    override val noteShare = "Share note"
    override val noteRename = "Rename note"
    override val noteRemoveBookmark = "Remove bookmark"
    override val noteToggleBookmark = "Toggle bookmark"
    override val noteShowMic = "Show microphone"
    override val noteShowNavbar = "Show bottom navbar"
    override val noteLandscapePortraitWidth = "Portrait width in landscape"
    override val noteAddProperty = "Add property"
    override val notePropertiesSource = "Properties source"
    override val noteOutline = "Outline"
    override val noteTableSourceGrid = "Table source / grid"
    override val noteCloseTab = "Close tab"
    override val noteDelete = "Delete note"
    override val noteOpenAnotherVault = "Open another vault"
    override val noteEmptyNoTabs = "No tabs open"
    override val noteOpenANote = "Open a note"
    override val noteUndo = "Undo"
    override val noteRedo = "Redo"
    override val noteFindInNote = "Find in note"
    override val noteMenu = "Menu"
    override val noteDeleteText = "Delete text"
    override val noteInsertNewLine = "Insert new line"
    override val noteShowKeyboard = "Show keyboard"
    override val drawerFiles = "Files"
    override val drawerSearch = "Search"
    override val drawerBookmarks = "Bookmarks"
    override val drawerRecent = "Recent"
    override val drawerCalendar = "Calendar"
    override val drawerChooseVault = "Choose vault"
    override val drawerQuickFilter = "Quick filter..."
    override val drawerClearFilter = "Clear filter"
    override val drawerVaultEmpty = "This vault has no files yet."
    override val drawerNoMatchingFiles = "No matching files."
    override val drawerNoHeadings = "No headings in the active note."
    override val drawerNewBookmarkFolder = "New bookmark folder"
    override val drawerNoBookmarks = "No bookmarks yet.\nUse the star in the note header."
    override val drawerRenameFolder = "Rename folder"
    override val drawerDeleteFolder = "Delete folder"
    override val drawerFolderName = "Folder name"
    override val drawerMoveToFolder = "Move to folder"
    override val drawerBookmarksRoot = "Bookmarks (root)"
    override val drawerFolderActions = "Folder actions"
    override val drawerBookmarkActions = "Bookmark actions"
    override val drawerShowRecentOpened = "Show recently opened"
    override val drawerShowRecentEdited = "Show recently edited"
    override val drawerClearAll = "Clear all"
    override val drawerEmptyEdited = "Notes you edit will appear here."
    override val drawerEmptyOpened = "Notes you open will appear here."
    override val drawerSearchNotes = "Search..."
    override val drawerClearSearch = "Clear search"
    override val drawerSearchFilesLabel = "files"
    override val drawerSearchMatchesLabel = "matches"
    override val drawerExpandAll = "Expand all"
    override val drawerCloseExplorer = "Close explorer"
    override val drawerSwitchToLight = "Switch to light theme"
    override val drawerSwitchToDark = "Switch to dark theme"
    override val drawerVaultFallback = "Vault"
    override val drawerNewFolder = "New folder"
    override val drawerExpandAllFolders = "Expand all folders"
    override val drawerCollapseAllFolders = "Collapse all folders"
    override val drawerHidePreview = "Hide file preview"
    override val drawerShowPreview = "Show file preview"
    override val drawerRecentlyEdited = "Edited"
    override val drawerRecentFiles = "Recent"
    override val drawerBookmarked = "Bookmarked"
    override val drawerSearchHint = "Type to search file names and note content."
    override val drawerSearchNoMatches = "No matches."
    override val drawerCollapseAll = "Collapse all"
    override val findPlaceholder = "Find..."
    override val findPrevMatch = "Previous match"
    override val findNextMatch = "Next match"
    override val findReplace = "Replace"
    override val findClose = "Close find"
    override val findClearReplacement = "Clear replacement"
    override val findReplacePlaceholder = "Replace with..."
    override val findAll = "All"
    override val moveTitlePrefix = "Move"
    override val deleteFolderTitle = "Delete folder?"
    override val deleteFileTitle = "Delete file?"
    override val deleteFolderNote = "All files inside it will be deleted."
    override val renameNoteTitle = "Rename note"
    override val renameNameLabel = "Name"
    override val themeShowAll = "Show all"
    override val themeInstalledOnly = "Installed only"
    override val themeSearchPlaceholder = "Search themes"
    override val themeNoInstalled = "No installed themes yet."
    override val themeNoMatch = "No themes match this search."
    override val themeBadgeActive = "Active"
    override val themeBadgeLightDark = "Light + Dark"
    override val themeBadgeLight = "Light"
    override val themeBadgeDark = "Dark"
    override val themeBadgeInstalled = "Installed"
    override val themeInstall = "Install"
    override val themeUse = "Use"
    override val themeUpdate = "Update"
    override val excludedAdd = "Add excluded folder"
    override val excludedEmpty = "No folders excluded"
    override val excludedRemovePrefix = "Remove"
    override val propValueMismatch = "Value does not match the assigned type"
    override val propEditKey = "Edit key"
    override val propToggleValue = "Toggle value"
    override val propEditValue = "Edit value"
    override val propType = "Property type"
    override val propCopyKey = "Copy key"
    override val propCopyValue = "Copy value"
    override val propMoveUp = "Move up"
    override val propMoveDown = "Move down"
    override val propAutomatic = "Automatic"
    override val propText = "Text"
    override val propList = "List"
    override val propNumber = "Number"
    override val propCheckbox = "Checkbox"
    override val propDate = "Date"
    override val previewNoNoteSelected = "No note selected"
    override val previewOpenNote = "Open note"
    override val previewCannotLoadPrefix = "Cannot load"
    override val previewUnsupportedImagePrefix = "Unsupported image:"
    override val previewEmptyNote = "Empty note"
    override val previewEmptyImageTarget = "Image target is empty"
    override val previewExternalImagePrefix = "External image:"
    override val previewImageNotFoundPrefix = "Image not found:"
    override val calPrev = "Previous"
    override val calNext = "Next"
    override val calPrevNote = "Previous note"
    override val calNextNote = "Next note"
    override val tabClose = "Close tab"
    override val dictNotInstalledTemplate = "Not installed — download {size}."
    override val dictInstalledTemplate = "Installed ({tier}), {size} on disk."
    override val dictSwitchNeedsTemplate = "Installed: {installed}. Switching to {selected} needs {missing}."
    override val dictDownloadingTemplate = "Downloading {percent}% · {done} of {total}"
    override val dictStart = "Start dictation"
    override val dictSignalLost = "Audio signal lost"
    override val dictPaused = "Dictation paused"
    override val dictPhoneListening = "Phone audio listening"
    override val dictMicListening = "Microphone listening"
    override val dictDiscardDraft = "Finish dictation with draft"
    override val dictStop = "Stop dictation"
    override val dictResume = "Resume dictation"
    override val dictPause = "Pause dictation"
    override val dictWritingToTemplate = "Writing to “{title}”"
    override val fmtCut = "Cut"
    override val fmtCopy = "Copy"
    override val fmtPaste = "Paste"
    override val fmtSelectAll = "Select all"
    override val fmtMore = "More"
    override val fmtSectionFormatting = "Formatting"
    override val fmtSectionParagraph = "Paragraph"
    override val fmtSectionGrammar = "School parsing"
    override val fmtSectionInsert = "Insert"
    override val fmtBold = "Bold"
    override val fmtItalic = "Italic"
    override val fmtStrikethrough = "Strikethrough"
    override val fmtHighlight = "Highlight"
    override val fmtInlineCode = "Inline code"
    override val fmtHeading = "Heading"
    override val fmtBulletList = "Bullet list"
    override val fmtNumberedList = "Numbered list"
    override val fmtTaskList = "Task list"
    override val fmtQuote = "Quote"
    override val fmtSubject = "Subject"
    override val fmtPredicate = "Predicate"
    override val fmtDefinition = "Definition"
    override val fmtObject = "Object"
    override val fmtAdverbial = "Adverbial"
    override val fmtAddress = "Address"
    override val fmtIntroductory = "Introductory"
    override val fmtInternalLink = "Internal link"
    override val fmtExternalLink = "External link"
    override val fmtCallout = "Callout"
    override val fmtCodeBlock = "Code block"
    override val fmtTable = "Table"
    override val fmtMathBlock = "Math block"
    override val fmtFootnote = "Footnote"
}

object RussianStrings : AppStrings {
    override val settingsTitle = "Настройки"
    override val settingsOptions = "Разделы"
    override val back = "Назад"
    override val closeSettings = "Закрыть настройки"
    override val sectionAppearance = "Оформление"
    override val sectionLocalization = "Локализация"
    override val sectionEditor = "Редактор"
    override val sectionDictation = "Диктовка"
    override val sectionFiles = "Файлы и ссылки"
    override val sectionDailyNotes = "Ежедневные заметки"
    override val sectionSync = "Синхронизация"
    override val sectionAdvanced = "Дополнительно"
    override val sectionAbout = "О приложении"
    override val locGroupLanguage = "Язык"
    override val locGroupDateTime = "Дата и время"
    override val locGroupPreview = "Предпросмотр"
    override val locAppLanguageTitle = "Язык интерфейса"
    override val locAppLanguageDesc = "Язык элементов интерфейса, месяцев в календаре и форматов дат"
    override val locDictationLanguageTitle = "Язык диктовки"
    override val locDictationLanguageDesc = "Язык распознавания речи по умолчанию при голосовом вводе"
    override val locTimeFormatTitle = "Формат времени"
    override val locTimeFormatDesc = "Стиль часов для заголовков времени (## HH:mm), синхронизации и календаря"
    override val locDateFormatTitle = "Формат даты"
    override val locDateFormatDesc = "Готовые шаблоны для ежедневных заметок и подстановки дат"
    override val locFirstDayTitle = "Первый день недели"
    override val locFirstDayDesc = "Какой день недели начинает каждую строку в сетке календаря"
    override val locTimeZoneTitle = "Часовой пояс"
    override val locTimeZoneDesc = "Используется для ежедневных заметок, меток времени и отображения дат"
    override val locPreviewDateTitle = "Дата"
    override val locPreviewTimeTitle = "Время"
    override val locPreviewCalendarTitle = "Календарь"
    override val locPreviewHint = "Живой пример с выбранным языком, форматами и часовым поясом"
    override val optionSystem = "Как в системе"
    override val optionAutomatic = "Автоматически"
    override val optionEnglish = "English"
    override val optionRussian = "Русский"
    override val optionTime24h = "24-часовой (HH:mm)"
    override val optionTime12h = "12-часовой (hh:mm A)"
    override val optionMonday = "Понедельник"
    override val optionSunday = "Воскресенье"
    override val optionCustom = "свой"
    override val optionIsoFallback = "ISO-дата по умолчанию"
    override val calendarTitle = "Календарь"
    override val calendarToday = "Сегодня"
    override val calendarNoDailyNote = "Ежедневной заметки пока нет"
    override val calendarCreate = "Создать"
    override val calendarAddEntry = "Добавить запись"
    override val calendarOpenNote = "Открыть заметку"
    override val syncedPrefix = "Синхронизировано"
    override val syncingLabel = "Синхронизация…"
    override val readingLocalFiles = "Чтение локальных файлов"
    override val syncingCloudFiles = "Синхронизация с облаком"
    override val dropboxConnected = "Dropbox подключён"
    override val safVault = "Хранилище SAF"
    override val never = "Никогда"
    override val yesterdayLabel = "вчера"
    override val cancel = "Отмена"
    override val apply = "Применить"
    override val delete = "Удалить"
    override val retry = "Повторить"
    override val download = "Скачать"
    override val appGroupTheme = "Тема"
    override val appBaseSchemeTitle = "Базовая цветовая схема"
    override val appBaseSchemeDesc = "Палитра для встроенной темы и тем сообщества"
    override val appDark = "Тёмная"
    override val appLight = "Светлая"
    override val appAdaptSystem = "Как в системе"
    override val appLightThemeTitle = "Светлая тема"
    override val appLightThemeDesc = "Отдельная тема, используемая в светлой схеме"
    override val appDarkThemeTitle = "Тёмная тема"
    override val appDarkThemeDesc = "Отдельная тема, используемая в тёмной схеме"
    override val appDefaultBuiltin = "По умолчанию (встроенная)"
    override val appMissingSuffix = "отсутствует"
    override val appManageThemesTitle = "Управление темами"
    override val appManageThemesDesc = "Установка, обновление и удаление тем в слот текущей схемы"
    override val appLoadingCatalog = "Загрузка каталога…"
    override val appCheckUpdatesTitle = "Проверить обновления"
    override val appCheckingThemes = "Проверка установленных тем…"
    override val appCompareGithub = "Сравнить установленные темы с GitHub"
    override val appGroupAccent = "Акцент"
    override val appAccentTitle = "Акцентный цвет"
    override val appAccentDesc = "Используется в кнопках, ссылках и выделении; «Тема» оставляет цвет самой темы"
    override val appAccentTheme = "Тема"
    override val appAccentViolet = "Фиолетовый"
    override val appAccentRed = "Красный"
    override val appAccentGreen = "Зелёный"
    override val appAccentBlue = "Синий"
    override val appAccentOrange = "Оранжевый"
    override val appAccentPink = "Розовый"
    override val appGroupCompatibility = "Совместимость"
    override val appThemeNotes = "Примечания к теме"
    override val appGroupText = "Текст"
    override val appTextScaleTitle = "Масштаб текста"
    override val appTextScaleDesc = "Масштабирует текст интерфейса."
    override val appEditorFontSizeTitle = "Размер шрифта редактора"
    override val appEditorFontSizeDesc = "Основной текст в редакторе. Межстрочный интервал подстраивается."
    override val appCodeFontSizeTitle = "Размер шрифта кода"
    override val appCodeFontSizeDesc = "Блоки кода. Может быть меньше основного текста."
    override val appTextFontTitle = "Шрифт текста"
    override val appTextFontDesc = "Текст Markdown, списки, цитаты и заголовки"
    override val appCodeFontTitle = "Шрифт кода"
    override val appCodeFontDesc = "Блоки и строчный код, а также файлы с кодом"
    override val appFontSystem = "Системный"
    override val appFontMono = "Моноширинный"
    override val appFontSerif = "С засечками"
    override val appGroupInterface = "Интерфейс"
    override val appAutoHideHeaderTitle = "Скрывать шапку при прокрутке"
    override val appAutoHideHeaderDesc = "Прятать верхнюю панель и плавающие кнопки при скролле"
    override val appBottomNavbarTitle = "Нижняя панель навигации"
    override val appBottomNavbarDesc = "Экспериментальная плавающая панель навигации"
    override val edGroupView = "Вид"
    override val edDefaultViewTitle = "Режим по умолчанию"
    override val edDefaultViewDesc = "Используется при открытии заметки в новой вкладке"
    override val edEditing = "Редактирование"
    override val edReading = "Чтение"
    override val edHighlightLineTitle = "Подсветка текущей строки"
    override val edHighlightLineDesc = "Подсвечивать строку с курсором при редактировании"
    override val edHighlightGutterTitle = "Подсвечивать переносы на поле"
    override val edHighlightGutterDesc = "Подсвечивать всю перенесённую строку на поле, а не только строку с курсором"
    override val edGroupSaving = "Сохранение"
    override val edAutosaveTitle = "Задержка автосохранения"
    override val edAutosaveDesc = "Сколько ждать после последней правки"
    override val edGroupHeadings = "Заголовки"
    override val edColorSuffix = "цвет"
    override val dictGroupModel = "Модель"
    override val dictQualityTitle = "Качество"
    override val dictQualityDesc = "Лёгкая быстрее; Точная добавляет пунктуацию и лучше распознаёт речь."
    override val dictQualityLight = "Лёгкая"
    override val dictQualityAccurate = "Точная"
    override val dictAudioSourceTitle = "Источник звука"
    override val dictAudioSourceDesc = "Звук телефона записывает звонки или медиа (Android 10+); оба источника подавляют эхо и размечают говорящих."
    override val dictSourceMic = "Микрофон"
    override val dictSourceSystem = "Звук телефона"
    override val dictSourceBoth = "Оба источника"
    override val dictGroupModelFiles = "Файлы модели"
    override val dictModelTitle = "Модель диктовки"
    override val dictGroupButton = "Кнопка"
    override val dictFloatingBtnTitle = "Плавающая кнопка микрофона"
    override val dictFloatingBtnDesc = "Запись прямо из редактора; панель показывает живой текст и уровень сигнала."
    override val dictLiveTextTitle = "Показывать живой текст в редакторе"
    override val dictLiveTextDesc = "Потоковый черновик подчёркивается у курсора и заменяется итоговой фразой."
    override val filesGroupExplorer = "Проводник"
    override val filesPreviewTitle = "Предпросмотр файлов"
    override val filesPreviewDesc = "Карточка просмотра под деревом файлов: нажатие показывает заметку или картинку, кнопка в шапке открывает её"
    override val filesGroupVault = "Хранилище"
    override val filesName = "Имя"
    override val filesStorage = "Тип хранилища"
    override val filesSafFolder = "Папка SAF"
    override val filesLocalFolder = "Локальная папка"
    override val filesLocation = "Расположение"
    override val filesVaultFolder = "Папка хранилища"
    override val filesGroupActions = "Действия"
    override val filesRefreshTitle = "Обновить файлы"
    override val filesRefreshDesc = "Пересканировать дерево хранилища"
    override val filesResetFoldersTitle = "Сбросить состояние папок"
    override val filesResetFoldersDesc = "Снова развернуть все папки"
    override val dailyEnableTitle = "Включить ежедневные заметки"
    override val dailyEnableDesc = "Показывать кнопку ежедневной заметки в боковой панели"
    override val dailyCalendarPanelTitle = "Панель календаря"
    override val dailyCalendarPanelDesc = "Месячный календарь в боковой панели, связанный с ежедневными заметками"
    override val dailyGroupNote = "Заметка"
    override val dailyDateFormatDesc = "Готовые примеры; свой формат ниже можно редактировать вручную"
    override val dailyFileNameFormatTitle = "Формат имени файла"
    override val dailyFileNameFormatDesc = "Подстановки: {{YYYY}} год, {{YY}} краткий год, {{MM}}/{{M}} месяц, {{DD}}/{{D}} день, {{HH}}/{{H}} час, {{mm}}/{{m}} минута, {{ss}}/{{s}} секунда. Остальной текст остаётся как есть."
    override val dailyTimeEntryFormatTitle = "Формат записи времени"
    override val dailyTimeEntryFormatDesc = "Формат заголовков времени (## HH:mm) и кнопки + в календаре"
    override val dailyFolderTitle = "Папка"
    override val dailyFolderDesc = "Относительно корня хранилища; папка создаётся автоматически"
    override val dailyVaultRoot = "Корень хранилища"
    override val dailyTemplateTitle = "Шаблон"
    override val dailyTemplateDesc = "Заметка Markdown, копируемая в новую ежедневную заметку"
    override val dailyNoTemplate = "Без шаблона"
    override val templatesInsertTitle = "Вставить шаблон"
    override val templatesSearchPlaceholder = "Введите имя шаблона..."
    override val templatesEmpty = "Шаблоны не найдены"
    override val templatesGroup = "Шаблоны"
    override val templatesFolderTitle = "Папка шаблонов"
    override val templatesFolderDesc = "Папка с Markdown-шаблонами для быстрой вставки"
    override val templatesChooseFolder = "Выбрать папку"
    override val syncGroupConnection = "Подключение"
    override val syncStatus = "Статус"
    override val syncPaused = "На паузе"
    override val syncConnected = "Подключено"
    override val syncNotConnected = "Не подключено"
    override val syncRemoteFolder = "Удалённая папка"
    override val syncRemoteFolderDetail = "Папка Dropbox для этого хранилища"
    override val syncFiles = "Файлы"
    override val syncLocalLabel = "лок."
    override val syncRemoteLabel = "обл."
    override val syncToSync = "К синхронизации"
    override val syncLastSync = "Последняя синхронизация"
    override val syncLastResult = "Последний результат"
    override val syncGroupAccount = "Аккаунт Dropbox"
    override val syncDisconnectTitle = "Отключить Dropbox"
    override val syncDisconnectDesc = "Удалить сохранённый токен Dropbox с устройства"
    override val syncConnectTitle = "Подключить Dropbox"
    override val syncConnectDesc = "Войти и начать синхронизацию этого хранилища"
    override val syncGroupSetup = "Настройка"
    override val syncAppKeyTitle = "Ключ приложения Dropbox"
    override val syncAppKeyDesc = "Loopback redirect: http://127.0.0.1:47219/"
    override val syncGroupAutomatic = "Автоматически"
    override val syncOnOpenTitle = "Синхронизация при открытии"
    override val syncOnOpenDesc = "Запускать проверку при открытии хранилища"
    override val syncPauseTitle = "Пауза синхронизации"
    override val syncPauseDesc = "Блокировать ручные и автоматические запуски"
    override val syncPreventSleepTitle = "Не усыплять устройство"
    override val syncPreventSleepDesc = "Держать экран/устройство активным во время синхронизации"
    override val syncGroupSelective = "Выборочная синхронизация"
    override val syncNotesTitle = "Заметки"
    override val syncNotesDesc = "Заметки Markdown синхронизируются всегда"
    override val syncImagesTitle = "Изображения"
    override val syncAudioTitle = "Аудио"
    override val syncVideoTitle = "Видео"
    override val syncPdfsTitle = "PDF-файлы"
    override val syncPdfsDesc = "Документы PDF"
    override val syncOtherTitle = "Прочие файлы"
    override val syncOtherDesc = "Код, документы и остальные расширения"
    override val syncGroupExcluded = "Исключённые папки"
    override val syncGroupAdvanced = "Дополнительно"
    override val syncDeviceNameTitle = "Имя устройства"
    override val syncDeviceNameDesc = "Сохраняется в профиле синхронизации хранилища"
    override val syncDevicePlaceholder = "Устройство Android"
    override val syncConflictTitle = "Конфликты"
    override val syncConflictValue = "Копия конфликта"
    override val syncConflictDetail = "Автоматическое слияние недоступно для Dropbox"
    override val syncHistoryTitle = "История версий"
    override val syncHistoryDetail = "Используйте приложение Dropbox для восстановления версий"
    override val syncDeletedTitle = "Удалённые файлы"
    override val syncDeletedDetail = "Используйте приложение Dropbox для восстановления файлов"
    override val syncSizeTitle = "Размер хранилища"
    override val syncSizeDetail = "Занятое место отображается в аккаунте Dropbox"
    override val syncGroupVaultConfig = "Конфигурация хранилища"
    override val syncAppSettingsTitle = "Настройки приложения"
    override val syncLocalOnly = "Только локально"
    override val syncAppSettingsDetail = "Плагины, горячие клавиши и темы в этой сборке не синхронизируются"
    override val syncStopTitle = "Остановить"
    override val syncNowTitle = "Синхронизировать"
    override val syncWorking = "Выполняется…"
    override val syncPausedDesc = "Синхронизация на паузе"
    override val syncConnectFirst = "Сначала подключите Dropbox"
    override val syncRunNowDesc = "Запустить синхронизацию сейчас"
    override val advGroupPreferences = "Параметры"
    override val advResetTitle = "Сбросить настройки"
    override val advResetDesc = "Вернуть все параметры приложения к значениям по умолчанию"
    override val advReindexTitle = "Обновить индекс поиска"
    override val advReindexDesc = "Перестроить полнотекстовый индекс хранилища"
    override val aboutGroupApp = "Приложение"
    override val aboutRustCore = "Ядро Rust"
    override val aboutPlatform = "Платформа"
    override val aboutNoVault = "Хранилище не открыто"
    override val ok = "ОК"
    override val close = "Закрыть"
    override val dismiss = "Скрыть"
    override val remove = "Удалить"
    override val rename = "Переименовать"
    override val copy = "Копировать"
    override val current = "Текущая"
    override val plainText = "обычный текст"
    override val untitledName = "Без названия"
    override val startTagline = "Ядро Rust · Оболочка Compose"
    override val startChooseVault = "Выбрать существующее хранилище"
    override val startOpenFolder = "Открыть папку"
    override val startCreateDemo = "Создать демо-хранилище"
    override val startSafNote = "Доступ к папке использует Android Storage Access Framework. Права чтения и записи сохраняются, приложение редактирует исходные файлы."
    override val vaultsTitle = "Хранилища"
    override val vaultsEmpty = "Сохранённых хранилищ пока нет. Откройте папку, чтобы добавить."
    override val vaultCurrent = "Текущее хранилище"
    override val vaultRemoveFromList = "Убрать из списка"
    override val noteOpenExplorer = "Открыть проводник"
    override val noteNew = "Новая заметка"
    override val noteDaily = "Ежедневная заметка"
    override val noteOpenTabs = "Открытые вкладки"
    override val noteNamePlaceholder = "Имя заметки"
    override val noteConfirmRename = "Подтвердить переименование"
    override val noteCloseAll = "Закрыть все"
    override val noteMoreOptions = "Ещё действия"
    override val noteReadingView = "Режим чтения"
    override val noteEditView = "Редактирование"
    override val noteFindReplace = "Найти и заменить"
    override val noteSave = "Сохранить заметку"
    override val noteShare = "Поделиться заметкой"
    override val noteRename = "Переименовать заметку"
    override val noteRemoveBookmark = "Удалить закладку"
    override val noteToggleBookmark = "Добавить/убрать закладку"
    override val noteShowMic = "Показывать микрофон"
    override val noteShowNavbar = "Показывать нижнюю панель"
    override val noteLandscapePortraitWidth = "Портретная ширина в альбоме"
    override val noteAddProperty = "Добавить свойство"
    override val notePropertiesSource = "Исходник свойств"
    override val noteOutline = "Структура"
    override val noteTableSourceGrid = "Таблица: исходник / сетка"
    override val noteCloseTab = "Закрыть вкладку"
    override val noteDelete = "Удалить заметку"
    override val noteOpenAnotherVault = "Открыть другое хранилище"
    override val noteEmptyNoTabs = "Нет открытых вкладок"
    override val noteOpenANote = "Открыть заметку"
    override val noteUndo = "Отменить"
    override val noteRedo = "Повторить"
    override val noteFindInNote = "Поиск в заметке"
    override val noteMenu = "Меню"
    override val noteDeleteText = "Удалить текст"
    override val noteInsertNewLine = "Новая строка"
    override val noteShowKeyboard = "Показать клавиатуру"
    override val drawerFiles = "Файлы"
    override val drawerSearch = "Поиск"
    override val drawerBookmarks = "Закладки"
    override val drawerRecent = "Недавние"
    override val drawerCalendar = "Календарь"
    override val drawerChooseVault = "Выбрать хранилище"
    override val drawerQuickFilter = "Быстрый фильтр…"
    override val drawerClearFilter = "Очистить фильтр"
    override val drawerVaultEmpty = "В этом хранилище пока нет файлов."
    override val drawerNoMatchingFiles = "Нет подходящих файлов."
    override val drawerNoHeadings = "В активной заметке нет заголовков."
    override val drawerNewBookmarkFolder = "Новая папка закладок"
    override val drawerNoBookmarks = "Закладок пока нет.\nНажмите на звёздочку в шапке заметки."
    override val drawerRenameFolder = "Переименовать папку"
    override val drawerDeleteFolder = "Удалить папку"
    override val drawerFolderName = "Название папки"
    override val drawerMoveToFolder = "Переместить в папку"
    override val drawerBookmarksRoot = "Закладки (корень)"
    override val drawerFolderActions = "Действия с папкой"
    override val drawerBookmarkActions = "Действия с закладкой"
    override val drawerShowRecentOpened = "Показать недавно открытые"
    override val drawerShowRecentEdited = "Показать недавно изменённые"
    override val drawerClearAll = "Очистить всё"
    override val drawerEmptyEdited = "Здесь появятся заметки, которые вы редактируете."
    override val drawerEmptyOpened = "Здесь появятся заметки, которые вы открываете."
    override val drawerSearchNotes = "Поиск…"
    override val drawerClearSearch = "Очистить поиск"
    override val drawerSearchFilesLabel = "файлов"
    override val drawerSearchMatchesLabel = "совпадений"
    override val drawerExpandAll = "Развернуть все"
    override val drawerCloseExplorer = "Закрыть проводник"
    override val drawerSwitchToLight = "Переключить на светлую тему"
    override val drawerSwitchToDark = "Переключить на тёмную тему"
    override val drawerVaultFallback = "Хранилище"
    override val drawerNewFolder = "Новая папка"
    override val drawerExpandAllFolders = "Развернуть все папки"
    override val drawerCollapseAllFolders = "Свернуть все папки"
    override val drawerHidePreview = "Скрыть предпросмотр"
    override val drawerShowPreview = "Показать предпросмотр"
    override val drawerRecentlyEdited = "Изменённые"
    override val drawerRecentFiles = "Недавние"
    override val drawerBookmarked = "В закладках"
    override val drawerSearchHint = "Введите текст для поиска по именам файлов и содержимому заметок."
    override val drawerSearchNoMatches = "Совпадений нет."
    override val drawerCollapseAll = "Свернуть все"
    override val findPlaceholder = "Найти…"
    override val findPrevMatch = "Предыдущее совпадение"
    override val findNextMatch = "Следующее совпадение"
    override val findReplace = "Заменить"
    override val findClose = "Закрыть поиск"
    override val findClearReplacement = "Очистить замену"
    override val findReplacePlaceholder = "Заменить на…"
    override val findAll = "Все"
    override val moveTitlePrefix = "Переместить"
    override val deleteFolderTitle = "Удалить папку?"
    override val deleteFileTitle = "Удалить файл?"
    override val deleteFolderNote = "Все файлы внутри неё будут удалены."
    override val renameNoteTitle = "Переименовать заметку"
    override val renameNameLabel = "Имя"
    override val themeShowAll = "Показать все"
    override val themeInstalledOnly = "Только установленные"
    override val themeSearchPlaceholder = "Поиск тем"
    override val themeNoInstalled = "Установленных тем пока нет."
    override val themeNoMatch = "Темы не найдены."
    override val themeBadgeActive = "Активна"
    override val themeBadgeLightDark = "Светлая + Тёмная"
    override val themeBadgeLight = "Светлая"
    override val themeBadgeDark = "Тёмная"
    override val themeBadgeInstalled = "Установлена"
    override val themeInstall = "Установить"
    override val themeUse = "Выбрать"
    override val themeUpdate = "Обновить"
    override val excludedAdd = "Добавить исключённую папку"
    override val excludedEmpty = "Нет исключённых папок"
    override val excludedRemovePrefix = "Удалить"
    override val propValueMismatch = "Значение не соответствует выбранному типу"
    override val propEditKey = "Изменить ключ"
    override val propToggleValue = "Переключить значение"
    override val propEditValue = "Изменить значение"
    override val propType = "Тип свойства"
    override val propCopyKey = "Копировать ключ"
    override val propCopyValue = "Копировать значение"
    override val propMoveUp = "Переместить вверх"
    override val propMoveDown = "Переместить вниз"
    override val propAutomatic = "Автоматически"
    override val propText = "Текст"
    override val propList = "Список"
    override val propNumber = "Число"
    override val propCheckbox = "Флажок"
    override val propDate = "Дата"
    override val previewNoNoteSelected = "Заметка не выбрана"
    override val previewOpenNote = "Открыть заметку"
    override val previewCannotLoadPrefix = "Не удалось загрузить"
    override val previewUnsupportedImagePrefix = "Неподдерживаемое изображение:"
    override val previewEmptyNote = "Пустая заметка"
    override val previewEmptyImageTarget = "Пустой адрес изображения"
    override val previewExternalImagePrefix = "Внешнее изображение:"
    override val previewImageNotFoundPrefix = "Изображение не найдено:"
    override val calPrev = "Назад"
    override val calNext = "Вперёд"
    override val calPrevNote = "Предыдущая заметка"
    override val calNextNote = "Следующая заметка"
    override val tabClose = "Закрыть вкладку"
    override val dictNotInstalledTemplate = "Не установлена — скачайте {size}."
    override val dictInstalledTemplate = "Установлена ({tier}), {size} на диске."
    override val dictSwitchNeedsTemplate = "Установлена: {installed}. Для переключения на {selected} нужно {missing}."
    override val dictDownloadingTemplate = "Загрузка {percent}% · {done} из {total}"
    override val dictStart = "Начать диктовку"
    override val dictSignalLost = "Звуковой сигнал потерян"
    override val dictPaused = "Диктовка на паузе"
    override val dictPhoneListening = "Слушаем звук телефона"
    override val dictMicListening = "Слушаем микрофон"
    override val dictDiscardDraft = "Завершить с черновиком"
    override val dictStop = "Остановить диктовку"
    override val dictResume = "Продолжить диктовку"
    override val dictPause = "Пауза диктовки"
    override val dictWritingToTemplate = "Запись в «{title}»"
    override val fmtCut = "Вырезать"
    override val fmtCopy = "Копировать"
    override val fmtPaste = "Вставить"
    override val fmtSelectAll = "Выбрать всё"
    override val fmtMore = "Ещё"
    override val fmtSectionFormatting = "Форматирование"
    override val fmtSectionParagraph = "Абзац"
    override val fmtSectionGrammar = "Разбор предложения"
    override val fmtSectionInsert = "Вставка"
    override val fmtBold = "Жирный"
    override val fmtItalic = "Курсив"
    override val fmtStrikethrough = "Зачёркнутый"
    override val fmtHighlight = "Выделение"
    override val fmtInlineCode = "Строчный код"
    override val fmtHeading = "Заголовок"
    override val fmtBulletList = "Маркированный список"
    override val fmtNumberedList = "Нумерованный список"
    override val fmtTaskList = "Список задач"
    override val fmtQuote = "Цитата"
    override val fmtSubject = "Подлежащее"
    override val fmtPredicate = "Сказуемое"
    override val fmtDefinition = "Определение"
    override val fmtObject = "Дополнение"
    override val fmtAdverbial = "Обстоятельство"
    override val fmtAddress = "Обращение"
    override val fmtIntroductory = "Вводное слово"
    override val fmtInternalLink = "Внутренняя ссылка"
    override val fmtExternalLink = "Внешняя ссылка"
    override val fmtCallout = "Блок-сноска"
    override val fmtCodeBlock = "Блок кода"
    override val fmtTable = "Таблица"
    override val fmtMathBlock = "Формула"
    override val fmtFootnote = "Сноска"
}

fun appStringsFor(locale: Locale): AppStrings =
    if (locale.language.equals("ru", ignoreCase = true)) RussianStrings else EnglishStrings

val LocalAppLocale = compositionLocalOf { Locale.ENGLISH }
val LocalAppZoneId = compositionLocalOf { ZoneId.systemDefault() }
val LocalAppTimePattern = compositionLocalOf { "HH:mm" }
val LocalAppStrings = compositionLocalOf<AppStrings> { EnglishStrings }

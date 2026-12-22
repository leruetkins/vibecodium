package md.vibecodium.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalDateTime

class CalendarNotesTest {
    private fun d(year: Int, month: Int, day: Int): LocalDate = LocalDate.of(year, month, day)

    @Test
    fun parsesCommonAndPrefixedFilenameFormats() {
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("2026-05-12.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("12.05.2026.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("05-12-2026.md", "{{MM}}-{{DD}}-{{YYYY}}"),
        )
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("20260512.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("Daily 2026_05_12 - Sync.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("12 мая 2026.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("May 12, 2026.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
    }

    @Test
    fun parsesDatesInsideYearAndMonthSubfolders() {
        assertEquals(
            d(2026, 1, 15),
            parseDateFromRelativePath("2026/2026-01-15.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2025, 5, 12),
            parseDateFromRelativePath("2025/12-05.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2026, 5, 12),
            parseDateFromRelativePath("2026/05/12.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
        assertEquals(
            d(2026, 5, 9),
            parseDateFromRelativePath("2026/Май/9.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        )
    }

    @Test
    fun rejectsInvalidCalendarDates() {
        assertNull(parseDateFromRelativePath("2026-02-30.md", "{{YYYY}}-{{MM}}-{{DD}}"))
        assertNull(parseDateFromRelativePath("notes.md", "{{YYYY}}-{{MM}}-{{DD}}"))
    }

    @Test
    fun indexScansVaultRootWhenFolderIsEmpty() {
        val notes = listOf(
            NoteItem("2026-05-12.md", "2026-05-12.md", "2026-05-12", "md"),
            NoteItem("notes.md", "notes.md", "notes", "md"),
        )
        val idx = buildDailyNotesIndex(notes, "", "{{YYYY}}-{{MM}}-{{DD}}")
        assertEquals(1, idx.size)
        assertTrue(idx.containsKey(d(2026, 5, 12)))
    }

    @Test
    fun indexScansConfiguredFolderAndYearSubfoldersOnly() {
        val notes = listOf(
            NoteItem("Daily/2026/2026-05-12.md", "2026-05-12.md", "2026-05-12", "md"),
            NoteItem("Daily/2025/31.12.2025.md", "31.12.2025.md", "31.12.2025", "md"),
            NoteItem("2026-05-10.md", "2026-05-10.md", "2026-05-10", "md"),
        )
        val idx = buildDailyNotesIndex(notes, "Daily", "{{YYYY}}-{{MM}}-{{DD}}")
        assertEquals(2, idx.size)
        assertTrue(idx.containsKey(d(2026, 5, 12)))
        assertTrue(idx.containsKey(d(2025, 12, 31)))
        assertFalse(idx.containsKey(d(2026, 5, 10)))
    }

    @Test
    fun indexPrioritizesCanonicalFormatStemWhenMultipleNotesExist() {
        val notes = listOf(
            NoteItem("Daily/12.05.2026.md", "12.05.2026.md", "12.05.2026", "md"),
            NoteItem("Daily/2026-05-12.md", "2026-05-12.md", "2026-05-12", "md"),
        )
        val idx = buildDailyNotesIndex(notes, "Daily", "{{YYYY}}-{{MM}}-{{DD}}")
        val list = idx[d(2026, 5, 12)].orEmpty()
        assertEquals(2, list.size)
        assertEquals("Daily/2026-05-12.md", list[0].path)
    }

    @Test
    fun daysInMonthGridRespectsFirstDayOfWeek() {
        // December 2026 starts on Tuesday, 31 days.
        val monGrid = daysInMonthGrid(2026, 12, FirstDayOfWeek.Monday)
        assertEquals(DayOfWeek.MONDAY, monGrid.first().first().dayOfWeek)
        assertEquals(LocalDate.of(2026, 11, 30), monGrid.first().first())
        assertEquals(5, monGrid.size)

        val sunGrid = daysInMonthGrid(2026, 12, FirstDayOfWeek.Sunday)
        assertEquals(DayOfWeek.SUNDAY, sunGrid.first().first().dayOfWeek)
        assertEquals(LocalDate.of(2026, 11, 29), sunGrid.first().first())
        assertEquals(5, sunGrid.size)
    }

    @Test
    fun expandsTemplatesAndFormatsTimeHeading() {
        val now = LocalDateTime.of(2026, 11, 11, 9, 5, 7)
        assertEquals("09:05", formatDailyTimeText("HH:mm", now))
        assertEquals("09:05", formatDailyTimeText("  ", now))
        assertEquals("## 09:05", formatDailyTimeHeading("HH:mm", now))
        assertEquals("## 09:05:07", formatDailyTimeHeading("HH:mm:ss", now))

        val expanded = expandTemplateContent(
            raw = "# {{title}}\nFolder: {{folder}}\nDate: {{date:DD.MM.YYYY}} / {{yesterday}} / {{tomorrow}}",
            title = "2026-11-11",
            folder = "Daily",
            now = now,
            dateFormat = "YYYY-MM-DD",
            timeFormat = "HH:mm",
        )
        assertEquals(
            "# 2026-11-11\nFolder: Daily\nDate: 11.11.2026 / 2026-11-10 / 2026-11-12",
            expanded,
        )
    }

    @Test
    fun computeDailyEntryEditAppendsAndDeduplicatesHeading() {
        val e1 = computeDailyEntryEdit("## 09:00\nFirst entry", "## 14:30")
        assertTrue(e1.changed)
        assertEquals("## 09:00\nFirst entry\n\n\n## 14:30\n", e1.text)
        assertEquals(e1.text.length, e1.cursor)

        val e2 = computeDailyEntryEdit("## 09:00\nFirst entry\n", "## 09:00")
        assertFalse(e2.changed)
        assertEquals("## 09:00\nFirst entry\n", e2.text)

        val e3 = computeDailyEntryEdit("", "## 09:00")
        assertTrue(e3.changed)
        assertEquals("## 09:00\n", e3.text)

        val e4 = computeDailyEntryEdit("---\ntags: [daily]\n---\n", "## 09:00")
        assertTrue(e4.changed)
        assertEquals("---\ntags: [daily]\n---\n## 09:00\n", e4.text)
    }

    @Test
    fun calendarSettingsRoundTrip() {
        val original = AppSettings(
            dailyNotes = DailyNoteSettings(
                enabled = true,
                format = "{{DD}}.{{MM}}.{{YYYY}}",
                folder = "Journal",
                template = "Templates/Daily.md",
                dateFormat = "DD.MM.YYYY",
                timeFormat = "HH:mm:ss",
            ),
            calendar = CalendarSettings(
                enabled = false,
                firstDayOfWeek = FirstDayOfWeek.Sunday,
            ),
        )
        val decoded = AppSettingsJson.decode(AppSettingsJson.encode(original))
        assertEquals(original.dailyNotes, decoded.dailyNotes)
        assertEquals(original.calendar, decoded.calendar)
    }
}

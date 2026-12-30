package md.vibecodium.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TemplatesTest {
    private fun note(path: String): NoteItem {
        val name = path.substringAfterLast('/')
        return NoteItem(
            path = path,
            name = name,
            basename = name.substringBeforeLast('.', name),
            extension = name.substringAfterLast('.', ""),
        )
    }

    @Test
    fun collectsTemplatesRecursivelySkippingHiddenDirsAndSorting() {
        val notes = listOf(
            note("Templates/Сегодня.md"),
            note("Templates/Анализ.md"),
            note("Templates/Работа/Фирма.md"),
            note("templates/lower/CaseCheck.markdown"),
            note("Templates/.obsidian/ignore.md"),
            note("Templates/image.png"),
            note("Other/NotATemplate.md"),
        )
        val items = collectTemplates(notes, "Templates")
        assertEquals(
            listOf(
                TemplateItem("CaseCheck", "lower", "templates/lower/CaseCheck.markdown"),
                TemplateItem("Анализ", null, "Templates/Анализ.md"),
                TemplateItem("Сегодня", null, "Templates/Сегодня.md"),
                TemplateItem("Фирма", "Работа", "Templates/Работа/Фирма.md"),
            ),
            items,
        )
    }

    @Test
    fun filtersTemplatesByTitleSubtitleAndPath() {
        val items = listOf(
            TemplateItem("Анализ", null, "Templates/Анализ.md"),
            TemplateItem("Фирма", "Работа", "Templates/Работа/Фирма.md"),
            TemplateItem("Meeting", "Work/Projects", "Templates/Work/Projects/Meeting.md"),
        )
        assertEquals(3, filterTemplates(items, "   ").size)
        assertEquals(listOf("Фирма"), filterTemplates(items, "работ").map { it.title })
        assertEquals(listOf("Meeting"), filterTemplates(items, "meet").map { it.title })
        assertEquals(emptyList<TemplateItem>(), filterTemplates(items, "missing"))
    }

    @Test
    fun insertsFullTemplateWhenNoMergeNeeded() {
        val tpl = "---\ntags:\n  - note\n---\n# Title\nBody"
        val plan = computeTemplateInsertEdits("", 0, 0, tpl)
        assertNull(plan.frontmatterEdit)
        val (result, cursor) = applyTemplateInsertPlan("", 0, 0, plan)
        assertEquals(tpl, result)
        assertEquals(tpl.length, cursor)
    }

    @Test
    fun mergesFrontmatterPreservingNonEmptyAndFillingEmptyProperties() {
        val doc = "---\ntitle: Existing\nstatus:\ntags:\n  - keep\n---\nHello world"
        val tpl = "---\ntitle: Template Title\nstatus: draft\ndate: 2026-12-28\n---\n## Section\n"
        val caret = doc.length
        val plan = computeTemplateInsertEdits(doc, caret, caret, tpl)
        val (result, cursor) = applyTemplateInsertPlan(doc, caret, caret, plan)
        val expected = "---\ntitle: Existing\nstatus: draft\ntags:\n  - keep\ndate: 2026-12-28\n---\nHello world## Section\n"
        assertEquals(expected, result)
        assertEquals(expected.length, cursor)
    }

    @Test
    fun prependsMergedFrontmatterWhenCursorIsPastZeroWithoutDocFrontmatter() {
        val doc = "Existing intro\n"
        val tpl = "---\ntype: meeting\n---\nAgenda:"
        val plan = computeTemplateInsertEdits(doc, doc.length, doc.length, tpl)
        val (result, cursor) = applyTemplateInsertPlan(doc, doc.length, doc.length, plan)
        val expected = "---\ntype: meeting\n---\nExisting intro\nAgenda:"
        assertEquals(expected, result)
        assertEquals(expected.length, cursor)
    }

    @Test
    fun templateSettingsRoundTripAndDefaultOnLegacyJson() {
        val legacy = AppSettingsJson.decode("""{"dailyNotes":{"folder":"Daily"}}""")
        assertEquals("Templates", legacy.templates.folder)
        assertEquals("YYYY-MM-DD", legacy.templates.dateFormat)
        assertEquals("HH:mm", legacy.templates.timeFormat)

        val custom = AppSettings(
            templates = TemplateSettings(
                folder = "Шаблоны",
                dateFormat = "DD.MM.YYYY",
                timeFormat = "HH:mm:ss",
            ),
        )
        assertEquals(custom.templates, AppSettingsJson.decode(AppSettingsJson.encode(custom)).templates)
    }
}

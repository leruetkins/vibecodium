package md.vibecodium.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SyncMergeTest {
    @Test
    fun keepsLocalAndExternalEditsOnDifferentLines() {
        val result = SyncMerge.mergeExternalChange(
            base = "один\nдва\nтри\n",
            external = "один\nдва\nтри!\n",
            current = "один!\nдва\nтри\n",
        )
        assertEquals("один!\nдва\nтри!\n", result.text)
        assertTrue(result.displaced.isEmpty())
        assertFalse(result.coarse)
    }

    @Test
    fun externalWinsSharedLineAndPreservesLocalOne() {
        val result = SyncMerge.mergeExternalChange(
            base = "один\nдва\nтри\n",
            external = "один\nдва от агента\nтри\n",
            current = "один\nдва от меня\nтри\n",
        )
        assertEquals("один\nдва от агента\nтри\n", result.text)
        assertEquals(listOf("два от меня"), result.displaced)
    }

    @Test
    fun emptyDocumentTakesExternalFileExactly() {
        val result = SyncMerge.mergeExternalChange("", "первая\nвторая", "")
        assertEquals("первая\nвторая", result.text)
        assertTrue(result.displaced.isEmpty())
    }

    @Test
    fun identicalEditsOnBothSidesAreNotDisplaced() {
        val result = SyncMerge.mergeExternalChange(
            base = "один\nдва\nтри\n",
            external = "один\nДВА\nтри\n",
            current = "один\nДВА\nтри\nчетыре\n",
        )
        assertEquals("один\nДВА\nтри\nчетыре\n", result.text)
        assertTrue(result.displaced.isEmpty())
    }

    @Test
    fun insertionsAtSamePointKeepBothLines() {
        val result = SyncMerge.mergeExternalChange("1-4\n", "1-9\n1-4\n", "1-6\n1-4\n")
        assertTrue(result.text.contains("1-9"))
        assertTrue(result.text.contains("1-6"))
        assertTrue(result.displaced.isEmpty())
    }

    @Test
    fun alreadyMergedInsertionIsNotDuplicated() {
        val result = SyncMerge.mergeExternalChange("1-4\n", "1-9\n1-4\n", "1-9\n1-6\n1-4\n")
        assertEquals(1, Regex("1-9").findAll(result.text).count())
        assertTrue(result.text.contains("1-6"))
        assertTrue(result.displaced.isEmpty())
    }

    @Test
    fun handlesLastLineWithoutTrailingNewline() {
        val result = SyncMerge.mergeExternalChange("один\nдва", "один\nдва и хвост", "один\nдва")
        assertEquals("один\nдва и хвост", result.text)
    }

    @Test
    fun doesNothingWhenExternalDidNotMove() {
        val result = SyncMerge.mergeExternalChange("один\nдва\n", "один\nдва\n", "один\nдва изменённый\n")
        assertFalse(result.changed)
        assertFalse(result.coarse)
    }

    @Test
    fun coarseMergeNeverDropsLocalLines() {
        val base = (0 until 20).joinToString("\n") { "строка $it" }
        val external = (0 until SyncMerge.COARSE_MERGE_THRESHOLD + 5).joinToString("\n") { "совсем другое $it" }
        val current = base.replace("строка 5", "моя правка")
        val result = SyncMerge.mergeExternalChange(base, external, current)
        assertTrue(result.coarse)
        assertTrue(result.displaced.contains("моя правка"))
    }

    @Test
    fun mergesDisjointWordEditsOnSameLine() {
        val result = SyncMerge.mergeExternalChange(
            base = "Привет, мир и все вокруг",
            external = "Привет, добрый мир и все вокруг",
            current = "Привет, мир и все вокруг!",
        )
        assertEquals("Привет, добрый мир и все вокруг!", result.text)
        assertTrue(result.displaced.isEmpty())
        assertFalse(result.coarse)
    }

    @Test
    fun overlappingWordEditFallsBackToWholeDisplacedLine() {
        val result = SyncMerge.mergeExternalChange(
            base = "Старт проверка финиш",
            external = "Старт отчёт финиш",
            current = "Старт заметка финиш",
        )
        assertEquals("Старт отчёт финиш", result.text)
        assertEquals(listOf("Старт заметка финиш"), result.displaced)
    }
}

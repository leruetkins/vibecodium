package md.vibecodium.mobile

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LineCapsTest {
    @Test
    fun emptyDocumentStartsLine() {
        assertTrue(cursorAtMarkdownLineStart("", 0))
    }

    @Test
    fun startOfTextAndAfterNewline() {
        assertTrue(cursorAtMarkdownLineStart("hello", 0))
        assertTrue(cursorAtMarkdownLineStart("hello\n", 6))
        assertTrue(cursorAtMarkdownLineStart("one\ntwo", 4))
        assertTrue(cursorAtMarkdownLineStart("one\n   ", 7))
    }

    @Test
    fun insideExistingTextIsNotALineStart() {
        assertFalse(cursorAtMarkdownLineStart("hello", 1))
        assertFalse(cursorAtMarkdownLineStart("one\ntwo", 5))
        assertFalse(cursorAtMarkdownLineStart("- item", 4))
        assertFalse(cursorAtMarkdownLineStart("    code", 8))
        assertFalse(cursorAtMarkdownLineStart("```", 3))
    }

    @Test
    fun markdownBlockMarkersCountAsLineStart() {
        assertTrue(cursorAtMarkdownLineStart("- ", 2))
        assertTrue(cursorAtMarkdownLineStart("* ", 2))
        assertTrue(cursorAtMarkdownLineStart("1. ", 3))
        assertTrue(cursorAtMarkdownLineStart("   - ", 5))
        assertTrue(cursorAtMarkdownLineStart("- [ ] ", 6))
        assertTrue(cursorAtMarkdownLineStart("- [x] ", 6))
        assertTrue(cursorAtMarkdownLineStart("12. [ ] ", 8))
        assertTrue(cursorAtMarkdownLineStart("> ", 2))
        assertTrue(cursorAtMarkdownLineStart(">> ", 3))
        assertTrue(cursorAtMarkdownLineStart("# ", 2))
        assertTrue(cursorAtMarkdownLineStart("###### ", 7))
    }

    @Test
    fun textAfterTheMarkerIsNotALineStart() {
        assertFalse(cursorAtMarkdownLineStart("- text", 6))
        assertFalse(cursorAtMarkdownLineStart("- [ ] task", 11))
        assertFalse(cursorAtMarkdownLineStart("# heading", 9))
    }

    @Test
    fun cursorIsClampedToTheText() {
        // Past the end clamps to the text end, which is inside "hello".
        assertFalse(cursorAtMarkdownLineStart("hello", 99))
        assertTrue(cursorAtMarkdownLineStart("line\n  ", -5))
    }
}

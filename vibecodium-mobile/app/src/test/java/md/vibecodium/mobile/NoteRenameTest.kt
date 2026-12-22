package md.vibecodium.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NoteRenameTest {
    @Test
    fun keepsParentFolderAndMarkdownExtension() {
        assertEquals("folder/Renamed.md", resolveNoteRenamePath("folder/Demo.md", "Renamed"))
        assertEquals("folder/Renamed.md", resolveNoteRenamePath("folder/Demo.md", "  Renamed.md  "))
        assertEquals("Renamed.md", resolveNoteRenamePath("Demo.md", "Renamed"))
    }

    @Test
    fun preservesNonMarkdownExtensionWhenOmitted() {
        assertEquals("notes/todo.txt", resolveNoteRenamePath("notes/list.txt", "todo"))
        assertEquals("notes/script.py", resolveNoteRenamePath("notes/list.txt", "script.py"))
    }

    @Test
    fun rejectsEmptyAndPathSeparatorNames() {
        assertNull(resolveNoteRenamePath("Demo.md", ""))
        assertNull(resolveNoteRenamePath("Demo.md", "   "))
        assertNull(resolveNoteRenamePath("Demo.md", "."))
        assertNull(resolveNoteRenamePath("Demo.md", ".."))
        assertNull(resolveNoteRenamePath("Demo.md", "sub/name"))
        assertNull(resolveNoteRenamePath("Demo.md", "sub\\name"))
    }
}

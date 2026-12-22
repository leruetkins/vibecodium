package md.vibecodium.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DictationModelsTest {
    @Test
    fun activeReflectsNonOffPhasesAndTracksTargetNote() {
        val idle = DictationUiState()
        assertFalse(idle.active)
        assertNull(idle.targetPath)

        val listening = idle.copy(
            phase = DictationPhase.Listening,
            targetPath = "Notes/Meeting.md",
            targetTitle = "Meeting",
        )
        assertTrue(listening.active)
        assertEquals("Notes/Meeting.md", listening.targetPath)
        assertEquals("Meeting", listening.targetTitle)

        val paused = listening.copy(phase = DictationPhase.Paused)
        assertTrue(paused.active)

        val stopping = listening.copy(stopping = true, levels = emptyList())
        assertTrue(stopping.active)
        assertTrue(stopping.stopping)
    }
}

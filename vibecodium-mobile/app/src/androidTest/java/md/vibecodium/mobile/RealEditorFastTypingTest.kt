package md.vibecodium.mobile

import android.os.ParcelFileDescriptor
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test

/**
 * Drives the real MainActivity editor (Compose + controller roundtrip) through
 * fast IME-style edits and checks text/caret stay in sync after each step.
 *
 * The device IMEs are disabled for the run: the test drives its own
 * InputConnection, and a live system keyboard would interleave its own
 * setComposingRegion/setComposingText calls with the probe.
 */
class RealEditorFastTypingTest {
    private fun shell(command: String): String {
        val pfd = InstrumentationRegistry.getInstrumentation()
            .uiAutomation
            .executeShellCommand(command)
        return ParcelFileDescriptor.AutoCloseInputStream(pfd).bufferedReader().use { it.readText() }
    }

    private fun findEditorView(root: View): NativeEditorView? {
        if (root is NativeEditorView) return root
        if (root is ViewGroup) {
            for (i in 0 until root.childCount) {
                findEditorView(root.getChildAt(i))?.let { return it }
            }
        }
        return null
    }

    private fun state(view: NativeEditorView): JSONObject =
        JSONObject(CoreBridge.nativeEditorState(view.surfaceId))

    @Test
    fun fastTypingInRealActivityKeepsTextAndCaret() {
        val enabledImes = shell("ime list -s").lines().map { it.trim() }.filter { it.isNotEmpty() }
        val defaultIme = shell("settings get secure default_input_method").trim()
        try {
            enabledImes.forEach { shell("ime disable $it") }
            runTyping()
        } finally {
            enabledImes.forEach { shell("ime enable $it") }
            if (defaultIme.isNotEmpty()) shell("ime set $defaultIme")
        }
    }

    private fun runTyping() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            var editorRef: NativeEditorView? = null
            var createdDemo = false
            var createdNote = false
            val deadline = System.currentTimeMillis() + 15_000
            while (editorRef == null && System.currentTimeMillis() < deadline) {
                scenario.onActivity { activity ->
                    editorRef = findEditorView(activity.window.decorView)
                    if (editorRef == null) {
                        val field = activity.javaClass.getDeclaredField("controller")
                        field.isAccessible = true
                        val controller = field.get(activity) as VibecodiumController
                        val s = controller.state
                        if (s.vaultName == null && !s.booting && !s.loading && !createdDemo) {
                            createdDemo = true
                            controller.createDemoVault()
                        } else if (s.vaultName != null && !s.loading && s.tabs.isEmpty() && !createdNote) {
                            createdNote = true
                            controller.newNote()
                        } else if (s.tabs.isNotEmpty() && s.editorMode != EditorMode.Source) {
                            controller.setEditorMode(EditorMode.Source)
                        }
                    }
                }
                if (editorRef == null) Thread.sleep(150)
            }
            val view = editorRef
            assertNotNull("Expected NativeEditorView to be mounted", view)
            view!!
            Thread.sleep(800)

            var input: InputConnection? = null
            scenario.onActivity {
                input = view.onCreateInputConnection(EditorInfo())
            }
            val connection = input
            assertNotNull("Expected input connection", connection)
            val conn = connection!!

            val initial = state(view).optString("text")
            val instr = InstrumentationRegistry.getInstrumentation()
            var expected = ""

            fun check(label: String) {
                val s = state(view)
                val text = s.optString("text")
                val sel = s.optInt("selection")
                val want = initial + expected
                if (text != want || sel != want.length) {
                    throw AssertionError(
                        "Mismatch after $label: textLen=${text.length} wantLen=${want.length} " +
                            "sel=$sel wantSel=${want.length} textTail='${text.takeLast(48)}' " +
                            "wantTail='${want.takeLast(48)}'",
                    )
                }
            }

            fun step(label: String, block: () -> Unit) {
                instr.runOnMainSync { block() }
                Thread.sleep(4)
                check(label)
            }

            // Fast composing + commit of several words; frames can interleave
            // between keystrokes, which used to let a stale Compose snapshot
            // reset the document and composing range.
            val words = listOf("быстрый", "ввод", "текста", "каретки", "перенос", "строк")
            for (word in words) {
                val base = expected
                for (len in 1..word.length) {
                    expected = base + word.substring(0, len)
                    step("compose $word/$len") { conn.setComposingText(word.substring(0, len), 1) }
                }
                expected = base + word + " "
                step("commit $word+space") { conn.commitText("$word ", 1) }
            }
            Thread.sleep(600)
            check("composing settle")

            // Fast commitText per char (some keyboards do this).
            for (ch in "ещё текст") {
                expected += ch
                step("commit char $ch") { conn.commitText(ch.toString(), 1) }
            }
            Thread.sleep(400)
            check("per-char settle")

            // Composing then backspace via key events during composing.
            val tail = "слово"
            val base = expected
            for (len in 1..tail.length) {
                expected = base + tail.substring(0, len)
                step("compose2 $len") { conn.setComposingText(tail.substring(0, len), 1) }
            }
            repeat(2) { i ->
                expected = expected.dropLast(1)
                step("del key $i") {
                    conn.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL))
                }
            }
            Thread.sleep(400)
            check("backspace settle")

            // Empty composing region from the IME must not anchor the next
            // composing edit at a stale offset.
            step("finish composing") { conn.finishComposingText() }
            expected += "аб"
            step("commit аб") { conn.commitText("аб", 1) }
            step("compose empty region") { conn.setComposingRegion(expected.length - 1, expected.length - 1) }
            expected += "вг"
            step("compose after empty region") { conn.setComposingText("вг", 1) }
            Thread.sleep(200)
            check("empty region settle")
        }
    }
}

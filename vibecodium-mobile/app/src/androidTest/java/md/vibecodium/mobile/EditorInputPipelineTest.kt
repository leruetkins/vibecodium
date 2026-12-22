package md.vibecodium.mobile

import android.util.Log
import android.view.KeyEvent
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.test.core.app.ActivityScenario
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test
import java.io.File
import java.util.Locale
import kotlin.math.ceil

/**
 * End-to-end checks for the native editor's Android InputConnection path.
 * Runs against the real Rust core on a device: text, caret, composing and
 * UTF-16 offsets must stay in sync, and the input hot path is timed on a
 * large note for before/after comparisons.
 */
class EditorInputPipelineTest {
    companion object {
        /**
         * NativeSurfaceView.refreshTheme() iterates a WeakHashMap, and a GC
         * pass during that iteration throws NoSuchElementException. Keeping the
         * test views strongly referenced avoids the crash in the harness.
         */
        private val keepAlive = ArrayList<NativeEditorView>()
    }

    private class Harness(
        val scenario: ActivityScenario<MainActivity>,
        val view: NativeEditorView,
        val input: InputConnection,
        val outDir: File?,
    ) {
        fun onMain(block: () -> Unit) = scenario.onActivity { block() }
    }

    private fun withEditor(block: (Harness) -> Unit) {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            var viewRef: NativeEditorView? = null
            var inputRef: InputConnection? = null
            var outDir: File? = null
            scenario.onActivity { activity ->
                val view = NativeEditorView(activity, onTextChanged = { _, _ -> })
                activity.setContentView(
                    view,
                    ViewGroup.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT,
                        ViewGroup.LayoutParams.MATCH_PARENT,
                    ),
                )
                val connection = view.onCreateInputConnection(EditorInfo())
                assertNotNull("Editor must expose its Android input connection", connection)
                keepAlive.add(view)
                viewRef = view
                inputRef = connection!!
                outDir = activity.getExternalFilesDir(null)
            }
            // Let TextureView surface callbacks run on the main thread before
            // the test starts polling or timing input calls.
            Thread.sleep(400)
            block(Harness(scenario, viewRef!!, inputRef!!, outDir))
        }
    }

    private fun state(view: NativeEditorView): JSONObject =
        JSONObject(CoreBridge.nativeEditorState(view.surfaceId))

    private fun waitState(
        view: NativeEditorView,
        timeoutMs: Long = 3000,
        predicate: (JSONObject) -> Boolean,
    ): JSONObject {
        val deadline = System.currentTimeMillis() + timeoutMs
        var last = state(view)
        while (System.currentTimeMillis() < deadline) {
            last = state(view)
            if (predicate(last)) return last
            Thread.sleep(10)
        }
        return last
    }

    private fun seed(h: Harness, text: String, selection: Int, path: String) {
        h.onMain { h.view.setEditor(text, selection, "", path) }
        val finalState = waitState(h.view) { s ->
            s.optString("text") == text && s.optInt("selection") == selection
        }
        assertEquals("seed text", text, finalState.optString("text"))
        assertEquals("seed selection", selection, finalState.optInt("selection"))
    }

    private fun assertState(
        view: NativeEditorView,
        expectedText: String,
        expectedSelection: Int,
    ) {
        val s = waitState(view) { it.optString("text") == expectedText }
        assertEquals("text", expectedText, s.optString("text"))
        assertEquals("selection", expectedSelection, s.optInt("selection"))
    }

    @Test
    fun rapidCommittedTypingAndBackspaceKeepTextAndCaretInSync() = withEditor { h ->
        seed(h, "", 0, "input-connection-stress.md")
        val typed = buildString {
            repeat(160) { append("быстрый ввод abc ") }
        }
        h.onMain {
            typed.forEach { character ->
                h.input.commitText(character.toString(), 1)
            }
        }
        assertState(h.view, typed, typed.length)
        h.onMain {
            repeat(typed.length) {
                h.input.deleteSurroundingText(1, 0)
            }
        }
        assertState(h.view, "", 0)
    }

    @Test
    fun repeatedComposingUpdatesReplaceOnlyTheActiveComposition() = withEditor { h ->
        seed(h, "начало ", 7, "input-connection-composition.md")
        h.onMain {
            listOf("б", "бы", "быст", "быстро", "быстрый").forEach { composing ->
                h.input.setComposingText(composing, 1)
            }
            h.input.finishComposingText()
        }
        val expected = "начало быстрый"
        assertState(h.view, expected, expected.length)
        h.onMain {
            repeat("быстрый".length) {
                h.input.deleteSurroundingText(1, 0)
            }
        }
        assertState(h.view, "начало ", 7)
    }

    @Test
    fun utf16CaretAfterEmojiAndCursorContext() = withEditor { h ->
        seed(h, "a🙂b", 3, "input-connection-unicode-caret.md")
        var before = ""
        var after = ""
        h.onMain {
            h.input.commitText("x", 1)
            before = h.input.getTextBeforeCursor(3, 0).toString()
            after = h.input.getTextAfterCursor(1, 0).toString()
        }
        assertState(h.view, "a🙂xb", 4)
        assertEquals("getTextBeforeCursor after emoji", "🙂x", before)
        assertEquals("getTextAfterCursor after emoji", "b", after)
    }

    @Test
    fun utf16SelectionAfterEmojiStaysInSync() = withEditor { h ->
        seed(h, "🙂", 2, "input-connection-unicode-seed.md")
        h.onMain { h.input.commitText("a", 1) }
        assertState(h.view, "🙂a", 3)
        var before = ""
        h.onMain { before = h.input.getTextBeforeCursor(1, 0).toString() }
        assertEquals("cursor context must not split the surrogate pair", "a", before)
    }

    @Test
    fun deleteSurroundingTextCountsUtf16Units() = withEditor { h ->
        seed(h, "a🙂", 3, "input-connection-unicode-delete.md")
        h.onMain { h.input.deleteSurroundingText(2, 0) }
        assertState(h.view, "a", 1)
    }

    @Test
    fun deleteSurroundingTextInCodePointsDeletesOneCodePoint() = withEditor { h ->
        seed(h, "a🙂", 3, "input-connection-unicode-codepoints.md")
        h.onMain { h.input.deleteSurroundingTextInCodePoints(1, 0) }
        assertState(h.view, "a", 1)
    }

    @Test
    fun setSelectionAndComposingRegionUseUtf16() = withEditor { h ->
        seed(h, "🙂abc", 5, "input-connection-unicode-selection.md")
        h.onMain { h.input.setSelection(2, 2) }
        h.onMain { h.input.commitText("x", 1) }
        assertState(h.view, "🙂xabc", 3)

        seed(h, "🙂 ", 3, "input-connection-unicode-region.md")
        h.onMain {
            h.input.setComposingRegion(2, 3)
            h.input.setComposingText("x", 1)
            h.input.finishComposingText()
        }
        assertState(h.view, "🙂x", 3)
    }

    @Test
    fun backspaceKeyEventDuringComposingKeepsComposingRangeValid() = withEditor { h ->
        seed(h, "abc def", 3, "input-connection-composing-del.md")
        h.onMain {
            h.input.setComposingText("XY", 1)
            h.input.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL))
            h.input.setComposingText("XZ", 1)
            h.input.finishComposingText()
        }
        assertState(h.view, "abcXZ def", 5)
    }

    private fun largeNote(targetChars: Int): String {
        val sb = StringBuilder(targetChars + 256)
        var line = 0
        while (sb.length < targetChars) {
            when {
                line % 12 == 0 -> sb.append("## Раздел ").append(line / 12 + 1).append('\n')
                line % 12 == 1 -> sb.append('\n')
                line % 12 == 2 -> sb.append("- пункт списка с быстрым набором текста и проверкой каретки\n")
                else -> sb.append("Строка ").append(line)
                    .append(": быстрый ввод текста для замера каретки и переносов строк в заметке.\n")
            }
            line++
        }
        return sb.toString()
    }

    private fun summarize(label: String, timesNs: LongArray): JSONObject {
        val sorted = timesNs.sorted()
        val n = sorted.size
        fun pct(p: Double): Long = sorted[ceil(p * n).toInt().coerceIn(1, n) - 1]
        val mean = sorted.sum() / n.toDouble()
        return JSONObject().apply {
            put("label", label)
            put("count", n)
            put("mean_ms", mean / 1_000_000.0)
            put("p50_ms", pct(0.50) / 1_000_000.0)
            put("p95_ms", pct(0.95) / 1_000_000.0)
            put("max_ms", sorted.last() / 1_000_000.0)
            put("samples_ms", JSONArray(sorted.map { it / 1_000_000.0 }))
        }
    }

    @Test
    fun measureInputHotPathLatency() = withEditor { h ->
        val note = largeNote(90_000)
        val results = JSONArray()
        fun record(label: String, times: LongArray) {
            val summary = summarize(label, times)
            results.put(summary)
            Log.i(
                "VibecodiumInputPerf",
                String.format(
                    Locale.US,
                    "%s n=%d mean=%.3f p50=%.3f p95=%.3f max=%.3f ms",
                    label,
                    summary.getInt("count"),
                    summary.getDouble("mean_ms"),
                    summary.getDouble("p50_ms"),
                    summary.getDouble("p95_ms"),
                    summary.getDouble("max_ms"),
                ),
            )
        }
        fun timed(count: Int, block: (Int) -> Unit): LongArray {
            val times = LongArray(count)
            h.onMain {
                for (i in 0 until count) {
                    val t0 = System.nanoTime()
                    block(i)
                    times[i] = System.nanoTime() - t0
                }
            }
            return times
        }
        fun settle() = Thread.sleep(600)

        // Warm-up small note.
        seed(h, "начало ", 7, "perf-warmup.md")
        settle()
        record("small_commit", timed(60) { h.input.commitText("а", 1) })
        assertState(h.view, "начало " + "а".repeat(60), 67)

        // Large note, typing at the end.
        seed(h, note, note.length, "perf-large-end.md")
        settle()
        record("large_commit_end", timed(80) { h.input.commitText("а", 1) })
        assertState(h.view, note + "а".repeat(80), note.length + 80)

        // Large note, typing in the middle.
        seed(h, note, note.length / 2, "perf-large-mid.md")
        settle()
        record("large_commit_mid", timed(80) { h.input.commitText("а", 1) })

        // Large note, composing updates (word by word, 12 words).
        seed(h, note, note.length, "perf-large-composing.md")
        settle()
        val words = listOf("быстрый", "ввод", "текста", "каретки", "перенос", "строк", "заметки", "пакет")
        val composingCalls = words.sumOf { it.length } * 2
        val composingTimes = LongArray(composingCalls)
        h.onMain {
            var index = 0
            repeat(2) {
                for (word in words) {
                    for (length in 1..word.length) {
                        val t0 = System.nanoTime()
                        h.input.setComposingText(word.substring(0, length), 1)
                        composingTimes[index++] = System.nanoTime() - t0
                    }
                    h.input.finishComposingText()
                }
            }
        }
        record("large_composing", composingTimes)
        val composed = note + words.joinToString("") + words.joinToString("")
        assertState(h.view, composed, composed.length)

        // Large note, Backspace via UTF-16 units.
        seed(h, note, note.length, "perf-large-backspace.md")
        settle()
        record("large_backspace_utf16", timed(80) { h.input.deleteSurroundingText(1, 0) })
        assertState(h.view, note.dropLast(80), note.length - 80)

        // Large note, Backspace via code points.
        seed(h, note, note.length, "perf-large-backspace-cp.md")
        settle()
        record("large_backspace_codepoints", timed(80) { h.input.deleteSurroundingTextInCodePoints(1, 0) })
        assertState(h.view, note.dropLast(80), note.length - 80)

        val json = JSONObject().apply {
            put("device", android.os.Build.MODEL)
            put("android", android.os.Build.VERSION.RELEASE)
            put("note_chars", note.length)
            put("results", results)
        }.toString(2)
        val file = File(h.outDir, "input_latency.json")
        file.writeText(json)
        Log.i("VibecodiumInputPerf", "wrote ${file.absolutePath}")
    }
}

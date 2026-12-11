package md.vibecodium.mobile

import android.graphics.Bitmap
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import androidx.test.core.app.ActivityScenario
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.io.FileOutputStream

class DictationInlinePreviewTest {
    private fun findEditorView(root: View): NativeEditorView? {
        if (root is NativeEditorView) return root
        if (root is ViewGroup) {
            for (i in 0 until root.childCount) {
                findEditorView(root.getChildAt(i))?.let { return it }
            }
        }
        return null
    }

    private fun saveBitmap(dir: File, name: String, bitmap: Bitmap) {
        FileOutputStream(File(dir, name)).use { out ->
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
        }
    }

    private fun waitForRender(editor: NativeEditorView, timeoutMs: Long = 3000) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (System.currentTimeMillis() < deadline) {
            var hasTexture = false
            editor.post {
                val tv = editor.getChildAt(0) as? TextureView
                hasTexture = tv?.isAvailable == true && tv.width > 0 && tv.height > 0
            }
            if (hasTexture) break
            Thread.sleep(50)
        }
        Thread.sleep(350)
    }

    @Test
    fun draftAppearsUnderlinedInEditorAndIsReplacedByFinal() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            var editorRef: NativeEditorView? = null
            var filesDir: File? = null
            var createdDemo = false
            var createdNote = false
            val deadline = System.currentTimeMillis() + 10_000
            while (editorRef == null && System.currentTimeMillis() < deadline) {
                scenario.onActivity { activity ->
                    filesDir = activity.getExternalFilesDir(null) ?: activity.filesDir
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
            val editor = editorRef
            assertNotNull("Expected NativeEditorView to be mounted", editor)
            editor!!
            waitForRender(editor)

            // Seed a clean note at caret offset 6 ("Привет|").
            scenario.onActivity {
                editor.setEditor("Привет", 6, "", "test-dictation.md")
            }
            waitForRender(editor)
            val baselineState = JSONObject(CoreBridge.nativeEditorState(editor.surfaceId))
            assertEquals("Привет", baselineState.getString("text"))
            assertFalse(editor.canUndo())

            var baseBitmap: Bitmap? = null
            scenario.onActivity {
                val tv = editor.getChildAt(0) as TextureView
                baseBitmap = tv.bitmap
            }
            assertNotNull(baseBitmap)
            saveBitmap(filesDir!!, "emu_test_01_base.png", baseBitmap!!)

            // 1. Streaming draft arrives: rendered inline & underlined across
            // wrapped rows without mutating document text or undo history.
            scenario.onActivity {
                editor.setDictationPreview("это длинный потоковый черновик диктовки который переносится на следующую строку")
            }
            waitForRender(editor)
            val draftState = JSONObject(CoreBridge.nativeEditorState(editor.surfaceId))
            assertEquals("Привет", draftState.getString("text"))
            assertEquals(6, draftState.getInt("selection"))
            assertFalse("Draft must not create an undo step", editor.canUndo())

            var draftBitmap: Bitmap? = null
            scenario.onActivity {
                val tv = editor.getChildAt(0) as TextureView
                draftBitmap = tv.bitmap
            }
            assertNotNull(draftBitmap)
            saveBitmap(filesDir!!, "emu_test_02_draft.png", draftBitmap!!)

            // The rendered pixels must visibly differ from baseline (draft text + underline).
            var diffPixels = 0
            for (y in 0 until minOf(baseBitmap!!.height, draftBitmap!!.height)) {
                for (x in 0 until minOf(baseBitmap!!.width, draftBitmap!!.width)) {
                    if (baseBitmap!!.getPixel(x, y) != draftBitmap!!.getPixel(x, y)) {
                        diffPixels++
                    }
                }
            }
            assertTrue("Expected rendered draft & underline pixels to change ($diffPixels)", diffPixels > 500)

            // 2. Final refined phrase arrives: replaces the draft right in the
            // editor and records one clean undo step.
            scenario.onActivity {
                editor.insertDictation("Это длинный потоковый черновик диктовки, который переносится на следующую строку.")
            }
            waitForRender(editor)
            val finalState = JSONObject(CoreBridge.nativeEditorState(editor.surfaceId))
            assertEquals(
                "Привет Это длинный потоковый черновик диктовки, который переносится на следующую строку.",
                finalState.getString("text"),
            )
            assertTrue(editor.canUndo())

            var finalBitmap: Bitmap? = null
            scenario.onActivity {
                val tv = editor.getChildAt(0) as TextureView
                finalBitmap = tv.bitmap
            }
            assertNotNull(finalBitmap)
            saveBitmap(filesDir!!, "emu_test_03_final.png", finalBitmap!!)

            // 3. One undo reverts the finalized phrase cleanly back to "Привет".
            scenario.onActivity {
                editor.undo()
            }
            waitForRender(editor)
            val undoneState = JSONObject(CoreBridge.nativeEditorState(editor.surfaceId))
            assertEquals("Привет", undoneState.getString("text"))
            assertFalse(editor.canUndo())
        }
    }
}

package md.vibecodium.mobile;

/**
 * Static JNI surface for the Rust core. The class name and package are part of
 * the exported symbol names (Java_md_vibecodium_mobile_CoreBridge_*).
 *
 * Every method returns a JSON envelope:
 *   {"ok":true,"data":...} or {"ok":false,"error":"..."}
 */
public final class CoreBridge {
    static {
        System.loadLibrary("vibecodium_core");
    }

    private CoreBridge() {
    }

    public static native String nativeVersion();

    public static native String nativeOpenVault(String path);

    public static native String nativeCreateVault(String path);

    public static native String nativeCloseVault();

    public static native String nativeVaultRoot();

    public static native String nativeListNotes();

    public static native String nativeReadNote(String path);

    public static native String nativeWriteNote(String path, String text);

    public static native String nativeCreateNote(String path, String text);

    public static native String nativeDeleteNote(String path);

    public static native String nativeRenameNote(String oldPath, String newPath);

    public static native String nativeSearch(String query, int limit);

    // -------------------------------------------------------- indexed search

    public static native String nativeSearchIndexReset();

    public static native String nativeSearchIndexAdd(String path, String text, long mtime, long len);

    public static native String nativeSearchIndexRemove(String path);

    public static native String nativeSearchIndexFinish();

    public static native String nativeSearchIndexStatus();

    public static native String nativeSearchIndexLoad(String path);

    public static native String nativeSearchIndexSave(String path);

    public static native String nativeSearchIndexQuery(String query, int limit);

    public static native String nativeSearchLocate(String query, String text);

    public static native String nativeSearchLocateAll(String query, String text);

    public static native String nativeOutline(String text);

    public static native String nativeStats(String text);

    public static native String nativeMarkdown(String text);

    public static native String nativeAnalyze(String text);

    public static native void nativeSurfaceAttach(
            int id, android.view.Surface surface, int width, int height, float density);

    public static native void nativeSurfaceDetach(int id);

    public static native void nativeSurfaceResize(int id, int width, int height);

    public static native void nativeSurfaceBeginUpdate(int id);

    public static native void nativeSurfaceEndUpdate(int id);

    public static native float nativeSurfaceRender(int id);

    public static native void nativeSurfaceInvalidate(int id);

    public static native void nativeSurfaceSetTree(int id, String json);

    /** Applies a theme palette (JSON produced by ThemePalette.toNativeJson()). */
    public static native void nativeThemeSetPalette(String json);

    /** Loads the shared font sets ahead of the first editor surface. */
    public static native void nativePrewarmFonts();

    public static native void nativeSurfaceSetEditor(int id, String text, int selection, String language);

    public static native String nativeSurfaceTouch(int id, float x, float y, int action);

    /**
     * Runs before a tap places the caret. Returns a JSON action when the tap
     * hit the code-block copy control or folded a code block, or an empty
     * string when it is an ordinary caret tap.
     */
    public static native String nativeEditorTapAction(int id, float x, float y);

    /**
     * Marks a code block as just copied so its header icon switches to a check
     * mark for a short feedback window.
     */
    public static native void nativeEditorMarkCodeCopied(int id, int key);

    /**
     * Lock-free absolute scroll request: stores the value for the next paint
     * without taking the surface lock, so input and fling ticks never wait on
     * a frame in progress.
     */
    public static native void nativeSurfaceScroll(int id, float y);

    public static native float nativeTreeScroll(int id);

    public static native String nativeTreeViewport(int id);

    public static native void nativeTreeSetScroll(int id, float y);

    public static native void nativeTreeSetBand(int id, float origin);

    public static native void nativeTreeSetScrollX(int id, float x);

    public static native void nativeEditorSetDictationPreview(int id, String text);

    public static native String nativeEditorInsert(int id, String text);

    public static native String nativeEditorReplace(int id, int start, int end, String text);

    public static native String nativeEditorDelete(int id, int before, int after);

    public static native String nativeEditorUndo(int id);

    public static native String nativeEditorRedo(int id);

    public static native boolean nativeEditorCanUndo(int id);

    public static native boolean nativeEditorCanRedo(int id);

    public static native void nativeEditorSelection(int id, int start, int end);

    public static native void nativeEditorSelectAt(int id, float x, float y, boolean extend);

    public static native void nativeEditorSelectWord(int id, float x, float y);

    public static native String nativeEditorState(int id);

    public static native String nativeEditorSelectionState(int id);

    public static native long nativeEditorGetSelection(int id);

    public static native String nativeEditorLayoutInfo(int id);

    public static native String nativeEditorSelectionHandles(int id);

    public static native boolean nativeEditorDragHandle(int id, int which, float x, float y);

    public static native void nativeEditorSetBottomInset(int id, float inset);

    public static native void nativeEditorScrollToCursor(int id);

    public static native void nativeEditorScrollToCursorCentered(int id);

    public static native void nativeEditorSetFindHighlights(int id, String ranges, int active);

    public static native void nativeEditorClearFindHighlights(int id);

    public static native void nativeEditorSetTopInset(int id, float inset);

    public static native void nativeEditorSetCaretVisible(int id, boolean visible);

    /** Reads the last painted caret rect (x, docY, w, h) and ARGB color from lock-free atomics. */
    public static native boolean nativeEditorCaretRect(int id, float[] outRect, int[] outColor);

    public static native void nativeEditorSetInsertionHandleVisible(int id, boolean visible);

    public static native void nativeEditorSetPreview(int id, boolean preview);

    /** Preview cards never edit the note: hides the property add/delete controls. */
    public static native void nativeEditorSetReadOnly(int id, boolean readOnly);

    /** Resets the reading-view properties panel to expanded for a new note. */
    public static native void nativeEditorResetPropertiesCollapsed(int id);

    /**
     * Rewrites one property; a negative index inserts before the closing fence.
     * Returns the written property index, or -1 when the edit was rejected.
     */
    public static native int nativeEditorApplyProperty(
        int id, int index, String key, String value);

    /** Current rect/text of one property field after a scroll or resize. */
    public static native String nativeEditorPropertyInline(int id, int index, String field);

    /** Tags from the note frontmatter, for tag autocomplete. */
    public static native String nativeEditorPropertyTags(int id);

    /** Existing property names, for key autocomplete. */
    public static native String nativeEditorPropertyKeys(int id);

    /** Accessibility rows for the properties widget (JSON). */
    public static native String nativeEditorPropertyAccessibility(int id);

    /** Long-press payload for a property row. */
    public static native String nativeEditorPropertyContext(int id, float x, float y);

    /** Moves one property by one adjacent slot. */
    public static native boolean nativeEditorMoveProperty(int id, int index, int delta);

    /** Type-menu payload for an existing property. */
    public static native String nativeEditorPropertyTypeMenu(int id, int index);

    /** Creates an empty frontmatter block when the note has none. */
    public static native boolean nativeEditorEnsureFrontmatter(int id);

    /** Reveals the raw YAML frontmatter for source editing. */
    public static native boolean nativeEditorShowPropertiesSource(int id);

    /** Vault-wide type assignments as a JSON object. */
    public static native void nativeSetPropertyTypes(String json);

    /** 0 usable, 1 empty, 2 duplicate; exclude is -1 for a new property. */
    public static native int nativeEditorPropertyKeyState(int id, String key, int exclude);

    /** Renames a property without touching its value spelling. */
    public static native boolean nativeEditorRenameProperty(int id, int index, String key);

    /** Restores/reads the persisted per-note properties fold state. */
    public static native void nativeEditorSetPropertiesCollapsed(int id, boolean collapsed);
    public static native void nativeEditorSetPropertiesAddActive(int id, boolean active);
    public static native void nativeEditorSetPropertyEditingActive(int id, boolean active);
    public static native void nativeEditorSetAddPropertyType(int id, String type);

    public static native boolean nativeEditorPropertiesCollapsed(int id);

    /** Rewrites a property in the spelling of the selected type. */
    public static native boolean nativeEditorSetPropertyType(
        int id, int index, String type, String defaultDate);

    /** Removes one property from the type menu's Remove action. */
    public static native boolean nativeEditorDeleteProperty(int id, int index);

    public static native void nativeEditorSetCurrentLineHighlight(int id, boolean enabled);

    public static native void nativeEditorSetGutterWrappedLineHighlight(int id, boolean enabled);

    public static native void nativeEditorSetShowGutter(int id, boolean show);

    public static native void nativeEditorSetFontSize(int id, float fontDp, float lineDp);

    /** Fenced-code size, independent from the body text size. */
    public static native void nativeEditorSetCodeFontSize(int id, float fontDp);

    public static native void nativeEditorSetFonts(int id, int textFace, int codeFace);

    public static native void nativeEditorSetHeadings(int id, String json);

    public static native float nativeEditorScroll(int id);

    public static native void nativeEditorSetBand(int id, float origin);
    public static native void nativeEditorSetFastFirstFrame(int id, boolean enabled);

    public static native void nativeSurfaceSetViewportHeight(int id, int height);

    public static native String nativeEditorViewport(int id);

    public static native void nativeEditorSetScroll(int id, float y, float x);

    /** Horizontal overflow of the table under `y`, in device pixels. */
    public static native float nativeEditorTableScrollMax(int id, float y);

    /** Current horizontal pan of the table under `y`, in device pixels. */
    public static native float nativeEditorTableScrollX(int id, float y);

    /** Pans the table under `y`; the offset is stored per table. */
    public static native void nativeEditorSetTableScroll(int id, float y, float x);

    /**
     * Renders the visible rows of the wide table under {@code y} into an ARGB strip
     * for GPU-translated horizontal panning. Returns {@code null} if unavailable or
     * too large for a cached bitmap.
     */
    public static native Object[] nativeEditorRenderTableStrip(int id, float y);

    /** Toggles the table under the caret between grid and raw source. */
    public static native boolean nativeEditorToggleTableSource(int id);

    // ------------------------------------------------------------- dictation

    /** Host callback target for Rust dictation wakeups and Android audio capture. */
    public interface DictationHost {
        void onWake();
        boolean isPlaybackSupported();
        int startMicrophone();
        void stopMicrophone();
        void startPlayback();
        void stopPlayback();
    }

    private static volatile DictationHost dictationHost;

    public static void setDictationHost(DictationHost host) {
        dictationHost = host;
    }

    public static void onDictationWake() {
        DictationHost host = dictationHost;
        if (host != null) host.onWake();
    }

    public static boolean dictationPlaybackSupported() {
        DictationHost host = dictationHost;
        return host != null && host.isPlaybackSupported();
    }

    public static int dictationStartMic() {
        DictationHost host = dictationHost;
        return host != null ? host.startMicrophone() : 0;
    }

    public static void dictationStopMic() {
        DictationHost host = dictationHost;
        if (host != null) host.stopMicrophone();
    }

    public static void dictationStartPlayback() {
        DictationHost host = dictationHost;
        if (host != null) host.startPlayback();
    }

    public static void dictationStopPlayback() {
        DictationHost host = dictationHost;
        if (host != null) host.stopPlayback();
    }

    /** Creates the dictation handle; `dataDir` is the app's files directory. */
    public static native String nativeDictationInit(String dataDir);

    /** Starts recognition; `termsJson` is a JSON array of hotwords, `source` is microphone/system/both. */
    public static native String nativeDictationStart(String termsJson, boolean english, String source);

    public static native void nativeDictationPause();

    public static native void nativeDictationStop();

    public static native void nativeDictationDiscard();

    public static native void nativeDictationClose();

    /** Drains draft/final updates, levels and the current phase as JSON. */
    public static native String nativeDictationTake();

    /** Installed tier, download progress, disk usage and missing bytes. */
    public static native String nativeDictationStatus(String tier, boolean english);

    public static native String nativeDictationInstall(String tier, boolean english);

    public static native void nativeDictationCancel();

    public static native String nativeDictationRemove();

    /** Delivers captured PCM16 mono samples from Android AudioRecord to the Rust capture lane. */
    public static native void nativeDictationAudio(int lane, short[] samples, int count);

    /** Reports the negotiated MediaProjection sample rate (or 0 on refusal/failure). */
    public static native void nativeDictationPlaybackRate(int rate);

    public static int[] rasterizeEmoji(String text, float px) {
        if (text == null || text.isEmpty()) return null;
        android.text.TextPaint paint = new android.text.TextPaint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        paint.setTextSize(px);
        int w = Math.max(1, (int) Math.ceil(paint.measureText(text)));
        android.graphics.Paint.FontMetrics fm = paint.getFontMetrics();
        int h = Math.max(1, (int) Math.ceil(fm.bottom - fm.top));
        android.graphics.Bitmap bitmap = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888);
        android.graphics.Canvas canvas = new android.graphics.Canvas(bitmap);
        paint.setColor(0xFFFFFFFF);
        canvas.drawText(text, 0, -fm.top, paint);
        int[] result = new int[w * h + 2];
        result[0] = w;
        result[1] = h;
        bitmap.getPixels(result, 2, w, 0, 0, w, h);
        bitmap.recycle();
        return result;
    }
}

package md.vibecodium.mobile

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.ContextWrapper
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PointF
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.SurfaceTexture
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.text.InputType
import android.text.TextUtils
import android.view.Choreographer
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Surface
import android.view.TextureView
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.Magnifier
import android.widget.Toast
import java.lang.ref.WeakReference
import kotlin.math.roundToInt

import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.SurroundingText
import androidx.annotation.RequiresApi
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.customview.widget.ExploreByTouchHelper
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executor
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

/**
 * Speed-adaptive exponential decay rate (`dv/dt = -k(v0) * v`).
 *
 * Gentle flicks use higher decay ([FLING_DECAY_LOW_SPEED]) so they stop
 * quickly for reading; fast multi-flick streaks use lower decay
 * ([FLING_DECAY_HIGH_SPEED]) so they carry car-like momentum farther while
 * still feathering out smoothly at the end without abrupt braking.
 */
private const val FLING_DECAY_LOW_SPEED = 1.45f
private const val FLING_DECAY_HIGH_SPEED = 0.85f
private const val FLING_DECAY_BLEND_MIN_V = 10_000f

/** Speed (px/s) below which a fling settles cleanly to rest without sub-pixel crawl. */
private const val FLING_MIN_ACTIVE_VELOCITY = 140f

/** Launch speed scale for editor flicks so single flicks feel effortless and responsive. */
private const val FLING_VELOCITY_SCALE = 1.15f

/** Maximum duration of a catch-and-flick gesture that keeps stacking prior fling speed. */
private const val FLING_STACK_MAX_DURATION_MS = 350L

/** Share of a caught fling's remaining speed added to a same-direction flick. */
private const val FLING_STACK_CARRY = 0.90f

/** Progressive multiplier added per consecutive same-direction flick (1.0, 1.45, 1.9, 2.35...). */
private const val FLING_STACK_STEP = 0.45f

/** Maximum streak index contributing to [FLING_STACK_STEP]. */
private const val FLING_STACK_MAX_STREAK = 8

/** Safety cap for stacked fling speed, in px/s (covered by velocity-biased band lookahead). */
private const val FLING_STACK_MAX_VELOCITY = 120_000f

/**
 * Platform-independent speed-adaptive exponential-decay fling scroller.
 *
 * Replaces `android.widget.OverScroller` because some OEM skins (e.g. Huawei
 * EMUI / HarmonyOS) override `SplineOverScroller` and ignore `setFriction()`.
 * Picking a lower decay rate for higher launch speeds gives car-like coasting
 * on rapid multi-flick streaks while preserving the soft exponential landing
 * at low speeds.
 */
internal class FlingScroller {
    var currY: Float = 0f
        private set
    /** Non-negative speed magnitude in px/s. */
    var currVelocity: Float = 0f
        private set
    var isFinished: Boolean = true
        private set

    private var startY = 0f
    private var initialVelocity = 0f
    private var decayRate = FLING_DECAY_LOW_SPEED
    private var startTimeNanos = 0L

    fun abortAnimation() {
        isFinished = true
        currVelocity = 0f
    }

    fun fling(startY: Float, velocityY: Float, nowNanos: Long = System.nanoTime()) {
        val speed = kotlin.math.abs(velocityY)
        val t = ((speed - FLING_DECAY_BLEND_MIN_V) /
            (FLING_STACK_MAX_VELOCITY - FLING_DECAY_BLEND_MIN_V)).coerceIn(0f, 1f)
        this.startY = startY
        this.currY = startY
        this.initialVelocity = velocityY
        this.decayRate = FLING_DECAY_LOW_SPEED + t * (FLING_DECAY_HIGH_SPEED - FLING_DECAY_LOW_SPEED)
        this.currVelocity = speed
        this.startTimeNanos = nowNanos
        this.isFinished = speed < FLING_MIN_ACTIVE_VELOCITY
    }

    fun computeScrollOffset(nowNanos: Long): Boolean {
        if (isFinished) return false
        val dt = ((nowNanos - startTimeNanos) / 1_000_000_000.0).coerceAtLeast(0.0)
        val decay = kotlin.math.exp(-decayRate * dt).toFloat()
        val signedVel = initialVelocity * decay
        currY = startY + initialVelocity * (1f - decay) / decayRate
        currVelocity = kotlin.math.abs(signedVel)
        if (currVelocity < FLING_MIN_ACTIVE_VELOCITY) {
            isFinished = true
            currVelocity = 0f
            return false
        }
        return true
    }
}

/**
 * Remembers the velocity of an active fling caught at touch-down so consecutive
 * same-direction flicks stack momentum like Obsidian/WebView instead of resetting
 * to zero on every swipe.
 */
internal class FlingMomentum {
    private var caughtVelocity = 0f
    private var caughtAtMs = 0L
    private var streak = 0

    fun reset() {
        caughtVelocity = 0f
        caughtAtMs = 0L
        streak = 0
    }

    /** Captures signed finger-convention velocity (`+` = finger moving down). */
    fun capture(activeFling: Boolean, signedVelocity: Float, nowMs: Long) {
        if (activeFling && signedVelocity != 0f) {
            caughtVelocity = signedVelocity
            caughtAtMs = nowMs
        } else {
            reset()
        }
    }

    /**
     * Adds carried speed and ramps up a progressive multiplier with each
     * consecutive same-direction flick so long notes can be traversed quickly.
     */
    fun combine(vy: Float, nowMs: Long, minVelocity: Float): Float {
        val carried = caughtVelocity
        val elapsed = nowMs - caughtAtMs
        val prevStreak = streak
        reset()
        val base = vy.coerceIn(-FLING_STACK_MAX_VELOCITY, FLING_STACK_MAX_VELOCITY)
        if (carried == 0f || elapsed < 0L || elapsed > FLING_STACK_MAX_DURATION_MS ||
            kotlin.math.abs(base) <= minVelocity || (base > 0f) != (carried > 0f)
        ) {
            streak = if (kotlin.math.abs(base) > minVelocity) 1 else 0
            return base
        }
        val nextStreak = (prevStreak + 1).coerceAtLeast(2)
        streak = nextStreak
        val multiplier = 1f + (nextStreak - 1).coerceAtMost(FLING_STACK_MAX_STREAK) * FLING_STACK_STEP
        return (base * multiplier + carried * FLING_STACK_CARRY)
            .coerceIn(-FLING_STACK_MAX_VELOCITY, FLING_STACK_MAX_VELOCITY)
    }
}

/** Extra rows rendered above and below the viewport, as a fraction of its height. */
private const val BAND_MARGIN_RATIO = 1.0f

/** How much of the margin is shifted toward the direction of travel. */
private const val BAND_DIRECTION_BIAS = 0.35f

/** Request the next band while this much of the leading margin is still left. */
private const val BAND_TRIGGER_RATIO = 0.55f

/** Smallest band origin move worth a repaint. */
private const val BAND_MIN_MOVE_RATIO = 0.15f

/** Safety timeout to release an in-flight band slot if TextureView stops drawing. */
private const val BAND_TEX_UPDATE_TIMEOUT_MS = 100L
/** Maximum cached 1x viewport snapshots kept for instant tab switching. */
private const val TAB_SNAPSHOT_MAX_ENTRIES = 6

/** Largest edge stretch, as a fraction of the viewport height. */
private const val OVERSCROLL_MAX_RATIO = 0.30f

/** Tension of the rubber-band curve (0.55 is the iOS/browser feel). */
private const val OVERSCROLL_TENSION = 0.55f

/** Spring stiffness and damping ratio of the release bounce. */
private const val OVERSCROLL_STIFFNESS = 380f
private const val OVERSCROLL_DAMPING_RATIO = 0.72f

/** Share of the release velocity carried into the spring-back. */
private const val OVERSCROLL_RELEASE_VELOCITY = 0.5f

/** Share of a fling's speed handed to the edge spring when it hits the end. */
private const val OVERSCROLL_FLING_BOUNCE = 0.45f

/** Raw pull is remembered up to this many viewports, keeping reversal finite. */
private const val OVERSCROLL_PULL_RANGE_VIEWPORTS = 3f

/**
 * Content displacement for a raw finger travel [pull] past an edge. A positive
 * [pull] means the finger dragged past the last line, a negative one past the
 * first; the result has the same sign and saturates at [OVERSCROLL_MAX_RATIO]
 * of the viewport, so the stretch never runs away.
 */
internal fun rubberBandOffset(pull: Float, viewportHeight: Int): Float {
    if (pull == 0f) return 0f
    val limit = viewportHeight.coerceAtLeast(1) * OVERSCROLL_MAX_RATIO
    val x = kotlin.math.abs(pull)
    val damped = limit * (1f - 1f / (x * OVERSCROLL_TENSION / limit + 1f))
    return if (pull < 0f) -damped else damped
}

/** Inverse of [rubberBandOffset]: the raw pull that produces [offset]. */
internal fun rubberBandPull(offset: Float, viewportHeight: Int): Float {
    if (offset == 0f) return 0f
    val limit = viewportHeight.coerceAtLeast(1) * OVERSCROLL_MAX_RATIO
    val x = kotlin.math.abs(offset).coerceAtMost(limit - 0.01f)
    val pull = limit / OVERSCROLL_TENSION * (x / (limit - x))
    return if (offset < 0f) -pull else pull
}

/**
 * Keeps the drag that runs past the first or last line separate from the
 * scroll itself. The raw travel is remembered so reversing the finger first
 * removes the stretch before the document starts moving again, exactly like a
 * browser's rubber band.
 */
internal class EdgeOverscroll {
    var pull = 0f
        private set

    fun reset() {
        pull = 0f
    }

    /** Restores a raw pull, e.g. when catching a settling edge mid-flight. */
    fun restore(rawPull: Float) {
        pull = rawPull
    }

    /**
     * Applies a drag of [delta] pixels (positive scrolls the text up) and
     * returns the new, still clamped scroll position. [pullLimit] bounds the
     * remembered raw travel in pixels.
     */
    fun drag(delta: Float, scroll: Float, maxScroll: Float, pullLimit: Float): Float {
        if (pull != 0f && ((pull < 0f && scroll > 1f) || (pull > 0f && scroll < maxScroll - 1f))) {
            // A pull belonging to the opposite edge (or mid-document) must
            // never trap the gesture against a boundary it isn't on.
            pull = 0f
        }
        if (pull == 0f) {
            val raw = scroll + delta
            return when {
                raw < 0f -> {
                    pull = raw.coerceAtLeast(-pullLimit)
                    0f
                }
                raw > maxScroll -> {
                    pull = (raw - maxScroll).coerceAtMost(pullLimit)
                    maxScroll
                }
                else -> raw
            }
        }
        val next = pull + delta
        if (next == 0f || (next < 0f) != (pull < 0f)) {
            // The finger came back past the edge: spend the reversal on the
            // stretch and only then start scrolling again.
            pull = 0f
            return (scroll + next).coerceIn(0f, maxScroll)
        }
        pull = next.coerceIn(-pullLimit, pullLimit)
        return scroll
    }
}

/**
 * Where the Compose selection toolbar should sit and which clipboard actions
 * are available. All rectangles are in window pixels.
 */
data class SelectionToolbarState(
    /** Top line of the selection (or the caret line) — the toolbar floats above it. */
    val anchor: RectF,
    /** Bottom of the caret / selection end — the expanded menu opens under it. */
    val caret: RectF,
    val canCut: Boolean,
    val canCopy: Boolean,
    val canPaste: Boolean,
    val hasSelection: Boolean,
    /** Preview surfaces only offer copy and select-all. */
    val readOnly: Boolean = false,
)

/**
 * Shared TextureView plumbing: one native ANativeWindow per view and a single
 * render thread so JNI never blocks the UI thread with buffer locks.
 */
abstract class NativeSurfaceView(context: Context) : FrameLayout(context), TextureView.SurfaceTextureListener {
    val surfaceId: Int = NEXT_ID.incrementAndGet()
    private var currentSurface: Surface? = null

    protected val renderer: java.util.concurrent.Executor get() = RENDERER

    /** UI-thread handler used by callbacks that run on the render thread. */
    protected val mainHandler: Handler = Handler(Looper.getMainLooper())

    @Volatile
    private var attached = false

    @Volatile
    private var pendingState: (() -> Unit)? = null

    protected val textureView: TextureView = TextureView(context)
    private val resizeSnapshotOverlay = ImageView(context).apply {
        scaleType = ImageView.ScaleType.MATRIX
        isClickable = false
        isFocusable = false
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        visibility = View.GONE
    }
    @Volatile
    private var restoreSnapshotAfterResizeFrame = false
    @Volatile
    private var resizeFrameRendered = false

    /**
     * While non-zero, the texture keeps the buffer geometry of this viewport
     * height and only the view is clipped. A preview divider drag then changes
     * the visible area without resizing or re-rendering the native surface.
     */
    @Volatile
    protected var frozenViewportHeight: Int = 0
        private set
    @Volatile
    protected var frozenViewportWidth: Int = 0
        private set

    fun setResizeFrozen(frozen: Boolean) {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            mainHandler.post { setResizeFrozen(frozen) }
            return
        }
        if (frozen) {
            if (frozenViewportHeight == 0) {
                frozenViewportHeight = height.coerceAtLeast(1)
                frozenViewportWidth = width.coerceAtLeast(1)
            }
        } else {
            if (frozenViewportHeight == 0) return
            val layoutW = width.coerceAtLeast(1)
            val layoutH = height.coerceAtLeast(1)
            val margin = computeBandMargin(layoutH)
            // `textureView` is laid out from `-margin` to `layoutH + margin`,
            // so its full height is `layoutH + 2 * margin`. Using `layoutH + margin`
            // falsely triggered a resize snapshot when the size stayed unchanged
            // (for example, resizing a pinned sidebar while portrait-width mode
            // keeps the editor capped), leaving the frozen snapshot stuck over
            // the live TextureView because onSurfaceTextureSizeChanged never fires.
            val textureWillResize =
                textureView.width != layoutW || textureView.height != layoutH + 2 * margin
            if (needsResizeSnapshot() && textureWillResize) beginResizeSnapshot()
            frozenViewportHeight = 0
            frozenViewportWidth = 0
            requestLayout()
            invalidate()
        }
    }

    /** Whether unfreezing needs a snapshot to hide the resize frame. */
    protected open fun needsResizeSnapshot(): Boolean = false

    protected fun layoutViewportHeight(): Int =
        if (frozenViewportHeight > 0) frozenViewportHeight else height

    protected fun layoutViewportWidth(): Int =
        if (frozenViewportWidth > 0) frozenViewportWidth else width

    /** Vertical slice of the texture visible at the top of the view. */
    protected open fun visibleTextureOffset(): Int = 0

    /**
     * Shows the current frame 1:1 top-aligned while the native surface catches
     * up with a new size, instead of letting TextureView stretch the old
     * buffer to the new bounds for a frame.
     */
    protected fun beginResizeSnapshot() {
        val snapshot = textureView.bitmap ?: return
        val offsetY = visibleTextureOffset().toFloat()
        resizeSnapshotOverlay.setImageBitmap(snapshot)
        resizeSnapshotOverlay.imageMatrix = Matrix().apply {
            setTranslate(0f, -offsetY)
        }
        resizeSnapshotOverlay.visibility = View.VISIBLE
        restoreSnapshotAfterResizeFrame = true
        resizeFrameRendered = false
        textureView.alpha = 0f
    }

    private fun finishResizeSnapshotIfReady() {
        if (!restoreSnapshotAfterResizeFrame || !resizeFrameRendered) return
        restoreSnapshotAfterResizeFrame = false
        resizeFrameRendered = false
        textureView.alpha = 1f
        resizeSnapshotOverlay.setImageDrawable(null)
        resizeSnapshotOverlay.visibility = View.GONE
    }

    protected open fun computeBandMargin(viewportHeight: Int): Int = 0

    protected open fun onBandLayoutChanged() = Unit

    /** Called when this surface's viewport changes after its first layout. */
    protected open fun onViewportSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = Unit

    /** Called after TextureView has latched a newly rendered surface frame. */
    protected open fun onSurfaceFrameUpdated() = Unit

    /** Called after a resize has been rendered into the surface buffer. */
    protected open fun onSurfaceResizeRenderComplete() = Unit

    init {
        LIVE_VIEWS.add(this)
        textureView.surfaceTextureListener = this
        addView(textureView, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(resizeSnapshotOverlay, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        clipChildren = true
        clipToPadding = true
        isFocusable = true
        isFocusableInTouchMode = true
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (oldw > 0 && oldh > 0 && (w != oldw || h != oldh) &&
            frozenViewportHeight == 0 && frozenViewportWidth == 0
        ) {
            onViewportSizeChanged(w, h, oldw, oldh)
        }
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        val w = right - left
        val h = bottom - top
        val layoutW = layoutViewportWidth()
        val layoutH = layoutViewportHeight()
        val margin = computeBandMargin(layoutH)
        var textureMoved = false
        if (textureView.left != 0 || textureView.top != -margin || textureView.right != layoutW || textureView.bottom != layoutH + margin) {
            textureView.layout(0, -margin, layoutW, layoutH + margin)
            textureMoved = true
        }
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            if (child != textureView) {
                if (child.left != 0 || child.top != 0 || child.right != w || child.bottom != h) {
                    child.layout(0, 0, w, h)
                }
            }
        }
        if (changed || textureMoved) {
            onBandLayoutChanged()
        }
    }

    override fun onSurfaceTextureAvailable(surfaceTexture: SurfaceTexture, width: Int, height: Int) {
        val w = width.coerceAtLeast(1)
        val h = height.coerceAtLeast(1)
        surfaceTexture.setDefaultBufferSize(w, h)
        val surface = Surface(surfaceTexture)
        currentSurface = surface
        val viewportH = this.height.coerceAtLeast(1)
        renderer.execute {
            val density = resources.displayMetrics.density
            CoreBridge.nativeSurfaceAttach(surfaceId, surface, w, h, density)
            CoreBridge.nativeSurfaceSetViewportHeight(surfaceId, viewportH)
            attached = true
            // Publish text, insets and the stored viewport before the first
            // frame, so a recreated Surface never flashes the top of the note.
            CoreBridge.nativeSurfaceBeginUpdate(surfaceId)
            onSurfaceReady()
            val hadPendingState = pendingState != null
            pendingState?.let { update ->
                pendingState = null
                update()
            }
            CoreBridge.nativeSurfaceEndUpdate(surfaceId)
            if (!hadPendingState && shouldSkipEmptyInitialRender()) {
                return@execute
            }
            val rendered = CoreBridge.nativeSurfaceRender(surfaceId)
            if (restoreSnapshotAfterResizeFrame) resizeFrameRendered = true
            onRenderFinished(rendered)
            onSurfaceResizeRenderComplete()
            mainHandler.post {
                textureView.postInvalidateOnAnimation()
            }
        }
    }

    override fun onSurfaceTextureSizeChanged(surfaceTexture: SurfaceTexture, width: Int, height: Int) {
        val w = width.coerceAtLeast(1)
        val h = height.coerceAtLeast(1)
        surfaceTexture.setDefaultBufferSize(w, h)
        val viewportH = this.height.coerceAtLeast(1)
        renderer.execute {
            if (!attached) return@execute
            CoreBridge.nativeSurfaceBeginUpdate(surfaceId)
            CoreBridge.nativeSurfaceResize(surfaceId, w, h)
            CoreBridge.nativeSurfaceSetViewportHeight(surfaceId, viewportH)
            pendingState?.let { update ->
                pendingState = null
                update()
            }
            CoreBridge.nativeSurfaceEndUpdate(surfaceId)
            val rendered = CoreBridge.nativeSurfaceRender(surfaceId)
            if (restoreSnapshotAfterResizeFrame) resizeFrameRendered = true
            onRenderFinished(rendered)
            onSurfaceResizeRenderComplete()
            mainHandler.post {
                textureView.postInvalidateOnAnimation()
            }
        }
    }

    override fun onSurfaceTextureDestroyed(surfaceTexture: SurfaceTexture): Boolean {
        val s = currentSurface
        currentSurface = null
        attached = false
        vsyncScheduled.set(false)
        renderDirty.set(false)
        mainHandler.post {
            Choreographer.getInstance().removeFrameCallback(vsyncRender)
        }
        renderer.execute {
            CoreBridge.nativeSurfaceDetach(surfaceId)
            s?.release()
        }
        return true
    }

    override fun onSurfaceTextureUpdated(surfaceTexture: SurfaceTexture) {
        finishResizeSnapshotIfReady()
        onSurfaceFrameUpdated()
    }

    protected open fun onRenderFinished(rendered: Float) = Unit

    protected fun postState(block: () -> Unit) {
        renderer.execute {
            if (attached) {
                pendingState = null
                block()
                val rendered = CoreBridge.nativeSurfaceRender(surfaceId)
                onRenderFinished(rendered)
                mainHandler.post {
                    textureView.postInvalidateOnAnimation()
                }
            } else {
                pendingState = block
            }
        }
    }

    /** Re-publishes Kotlin-owned state after a Surface is recreated. */
    protected open fun onSurfaceReady() = Unit

    /** Allows an editor surface to skip a redundant full 3x empty render when
     *  `setEditor` is about to arrive with the real document. */
    protected open fun shouldSkipEmptyInitialRender(): Boolean = false

    protected fun isSurfaceAttached(): Boolean = attached

    protected var editorBackgroundColor = 0

    /**
     * Paints the strip an edge overscroll reveals with the editor colour, so
     * the rubber band reads as one surface instead of a gap.
     */
    fun setEditorBackground(color: Int) {
        if (color == editorBackgroundColor) return
        editorBackgroundColor = color
        setBackgroundColor(color)
    }

    private val vsyncScheduled = AtomicBoolean(false)
    private val renderDirty = AtomicBoolean(false)
    private val renderRunning = AtomicBoolean(false)

    private val vsyncRender = Choreographer.FrameCallback {
        vsyncScheduled.set(false)
        if (!renderDirty.get()) return@FrameCallback
        if (renderRunning.compareAndSet(false, true)) {
            renderDirty.set(false)
            renderer.execute {
                try {
                    if (attached) {
                        CoreBridge.nativeSurfaceRender(surfaceId)
                    }
                } finally {
                    renderRunning.set(false)
                    if (renderDirty.get() && attached) {
                        scheduleVsync()
                    }
                }
            }
        } else {
            scheduleVsync()
        }
    }

    private fun scheduleVsync() {
        if (!vsyncScheduled.compareAndSet(false, true)) return
        if (Looper.myLooper() == Looper.getMainLooper()) {
            Choreographer.getInstance().postFrameCallback(vsyncRender)
        } else {
            mainHandler.post {
                if (vsyncScheduled.get()) {
                    Choreographer.getInstance().postFrameCallback(vsyncRender)
                }
            }
        }
    }

    /**
     * Renders on the dedicated render thread synchronized with hardware VSYNC.
     * High-frequency touch moves update atomic scroll state; UI-thread Choreographer
     * guarantees at most one frame is rendered per display refresh interval, eliminating
     * buffer queue congestion, thread blocking in ANativeWindow_lock, and stutter in TextureView.
     */
    protected open fun requestRender() {
        renderDirty.set(true)
        scheduleVsync()
    }

    /** Invalidates and repaints on the render thread. */
    protected open fun requestFullRender() {
        renderer.execute {
            if (!attached) return@execute
            CoreBridge.nativeSurfaceInvalidate(surfaceId)
            requestRender()
        }
    }

    /** Schedules an animation callback on the UI thread's vsync clock. */
    protected fun postFrame(callback: Choreographer.FrameCallback) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            Choreographer.getInstance().postFrameCallback(callback)
        } else {
            mainHandler.post { Choreographer.getInstance().postFrameCallback(callback) }
        }
    }

    protected fun cancelFrame(callback: Choreographer.FrameCallback) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            Choreographer.getInstance().removeFrameCallback(callback)
        } else {
            mainHandler.post { Choreographer.getInstance().removeFrameCallback(callback) }
        }
    }

    /** Queues the latest scroll for the next paint without blocking on one. */
    protected fun submitScroll(y: Float) {
        CoreBridge.nativeSurfaceScroll(surfaceId, y)
    }

    /** Runs a background task in the same serial order as native rendering. */
    protected fun postRenderTask(task: () -> Unit) {
        renderer.execute(task)
    }

    override fun onDetachedFromWindow() {
        vsyncScheduled.set(false)
        renderDirty.set(false)
        if (Looper.myLooper() == Looper.getMainLooper()) {
            Choreographer.getInstance().removeFrameCallback(vsyncRender)
        } else {
            mainHandler.post { Choreographer.getInstance().removeFrameCallback(vsyncRender) }
        }
        super.onDetachedFromWindow()
        // surfaceDestroyed is responsible for the native window; the executor
        // is left alive until the view is fully detached so that queued state
        // updates still run in order.
    }

    companion object {
        val NEXT_ID = AtomicInteger(1)

        /** Attached surfaces, weakly held; used to repaint after a theme change. */
        private val LIVE_VIEWS: MutableSet<NativeSurfaceView> =
            java.util.Collections.newSetFromMap(java.util.WeakHashMap())

        fun refreshTheme() {
            for (view in LIVE_VIEWS.toList()) view.requestFullRender()
        }

        /** Repaint every attached surface after global property types change. */
        fun refreshAll() {
            for (view in LIVE_VIEWS.toList()) view.requestFullRender()
        }

        /**
         * One dedicated render thread shared by every surface. It keeps a
         * Looper so `Choreographer` can drive frames from here instead of the
         * UI thread.
         */
        val RENDER_THREAD: HandlerThread =
            HandlerThread("native-surface", Process.THREAD_PRIORITY_DISPLAY).apply { start() }
        val RENDER_HANDLER: Handler = Handler(RENDER_THREAD.looper)
        val RENDERER: Executor = Executor { command -> RENDER_HANDLER.post(command) }

        @Volatile
        var RENDER_CHOREOGRAPHER: Choreographer? = null

        /** Must only be called on the render thread; it owns that vsync clock. */
        fun renderChoreographer(): Choreographer {
            RENDER_CHOREOGRAPHER?.let { return it }
            return Choreographer.getInstance().also { RENDER_CHOREOGRAPHER = it }
        }
    }
}



private const val COMMIT_RENAME_ACTION = "{\"kind\":\"commit_rename\"}"

/** Native explorer. Kotlin computes the visible rows; Rust paints and hit-tests. */
class NativeTreeView(
    context: Context,
    private val onAction: (String) -> Unit,
    private val onTouchStart: () -> Unit = {},
    /** Reports the row held under the finger, or null when the hold ends. */
    private val onPress: (String?) -> Unit = {},
) : NativeSurfaceView(context) {
    private data class TreeRowInfo(
        val name: String,
        val path: String,
        val folder: Boolean,
        val note: Boolean,
    )

    private var rows: List<TreeRowInfo> = emptyList()
    private var lastJson: String? = null

    /**
     * Explorer preview mode: a tap on a note shows it in the card below the
     * tree instead of opening it. The card's header button opens the editor.
     * Off keeps the old one-tap-opens behavior.
     */
    private var previewMode = false

    private val helper: ExploreByTouchHelper by lazy {
        object : ExploreByTouchHelper(this) {
            private fun rowHeight() = (36f * resources.displayMetrics.density).roundToInt().toFloat()

            override fun getVirtualViewAt(x: Float, y: Float): Int {
                val scroll = CoreBridge.nativeTreeScroll(surfaceId)
                val index = ((y + scroll) / rowHeight()).toInt()
                return if (index in rows.indices) index else View.NO_ID
            }

            override fun getVisibleVirtualViews(virtualViewIds: MutableList<Int>) {
                if (rows.isEmpty()) return
                val rowHeight = rowHeight()
                val scroll = CoreBridge.nativeTreeScroll(surfaceId)
                val first = (scroll / rowHeight).toInt().coerceAtLeast(0)
                val visible = (height / rowHeight).toInt() + 2
                for (index in first until minOf(rows.size, first + visible)) {
                    virtualViewIds.add(index)
                }
            }

            override fun onPopulateNodeForVirtualView(
                virtualViewId: Int,
                node: AccessibilityNodeInfoCompat,
            ) {
                val row = rows.getOrNull(virtualViewId)
                if (row == null) {
                    node.contentDescription = ""
                    node.setBoundsInParent(Rect(0, 0, 1, 1))
                    return
                }
                node.text = row.name
                node.contentDescription = when {
                    row.folder -> "Folder ${row.name}"
                    row.note -> "Note ${row.name}"
                    else -> "File ${row.name}"
                }
                node.isFocusable = true
                node.isClickable = true
                node.isEnabled = true
                node.addAction(AccessibilityNodeInfoCompat.ACTION_CLICK)
                val rowHeight = rowHeight()
                val scroll = CoreBridge.nativeTreeScroll(surfaceId)
                val top = (virtualViewId * rowHeight - scroll).toInt()
                node.setBoundsInParent(Rect(0, top, width, top + rowHeight.toInt()))
            }

            override fun onPerformActionForVirtualView(
                virtualViewId: Int,
                action: Int,
                arguments: Bundle?,
            ): Boolean {
                if (action != AccessibilityNodeInfoCompat.ACTION_CLICK) return false
                val row = rows.getOrNull(virtualViewId) ?: return false
                val kind = when {
                    row.folder -> "toggle"
                    row.note -> "open_note"
                    else -> "open_file"
                }
                val actionJson = JSONObject()
                    .put("kind", kind)
                    .put("path", row.path)
                    .toString()
                post { onAction(actionJson) }
                return true
            }
        }
    }

    private val treeScroller = FlingScroller()
    private val treeFlingMomentum = FlingMomentum()
    private var treeFlingDirection = 0f
    @Volatile private var treeMaxScroll = 0f
    private var velocityTracker: VelocityTracker? = null
    @Volatile private var treeFlinging = false
    private val edgeOverscroll = EdgeOverscroll()
    /** Visual edge stretch of the tree texture, in pixels. */
    private var treeOverscroll = 0f
    private var treeOverscrollVelocity = 0f
    private var treeSettling = false
    private var treeSettleLastNanos = 0L
    /** Scroll position shown by the tree texture (single UI-thread source of truth). */
    @Volatile private var knownTreeScroll = 0f
    /** Top offset of the currently rendered tree band inside the 3x viewport buffer. */
    private var treeBandOrigin = 0f
    @Volatile private var treeRebaseOrigin: Float? = null
    @Volatile private var treeRebaseDisplayScroll: Float? = null
    private val treeBandGeneration = AtomicInteger(0)
    private class TreeRenderedBand(val origin: Float, val generation: Int) {
        @Volatile var finalOrigin: Float = origin
        @Volatile var renderDone: Boolean = false
        @Volatile var texDone: Boolean = false
        @Volatile var finished: Boolean = false
        @Volatile var tableScrollApplied: Boolean = false
        @Volatile var timeout: Runnable? = null
    }
    private data class TreePendingBand(val origin: Float, val generation: Int)
    private val pendingTreeRenderedOrigin = AtomicReference<TreeRenderedBand?>(null)
    private val isRenderingTreeBand = AtomicBoolean(false)
    @Volatile private var forcePendingTreeBandRender = false
    @Volatile private var pendingTreeBandOrigin: TreePendingBand? = null
    private var treeBandLastScroll = 0f
    private var treeBandScrollDirection = 0
    /** Scroll position when the current gesture started. */
    private var gestureStartScroll = 0f
    /** Predicted clamped position from the latest vertical drag sample. */
    private var gestureCurrentScroll = 0f
    /** Scroll range when the current gesture started. */
    private var gestureMaxScroll = 0f
    /** True once the finger crossed the drag threshold on the vertical axis. */
    private var treeVerticalDragStarted = false
    /** Vertical touch coordinate offset by the initial slop so reversal never jumps. */
    private var treeDragAnchorY = 0f
    private var lastTreeHorizontalX = 0f
    private val treeSettleFrame = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!treeSettling) return
            if (treeSettleLastNanos == 0L) {
                treeSettleLastNanos = frameTimeNanos
                postFrame(this)
                return
            }
            val dt = ((frameTimeNanos - treeSettleLastNanos) / 1_000_000_000f).coerceIn(0f, 0.05f)
            treeSettleLastNanos = frameTimeNanos
            val damping = 2f * OVERSCROLL_DAMPING_RATIO * kotlin.math.sqrt(OVERSCROLL_STIFFNESS)
            treeOverscrollVelocity +=
                (-OVERSCROLL_STIFFNESS * treeOverscroll - damping * treeOverscrollVelocity) * dt
            val viewportH = safeTreeViewportHeight()
            val maxStretch = rubberBandOffset(
                viewportH * OVERSCROLL_PULL_RANGE_VIEWPORTS,
                viewportH,
            )
            val prevOverscroll = treeOverscroll
            val next = treeOverscroll + treeOverscrollVelocity * dt
            if (prevOverscroll != 0f && (next == 0f || (next < 0f) != (prevOverscroll < 0f))) {
                // Never cross zero into the opposite edge's stretch sign.
                treeOverscroll = 0f
                treeOverscrollVelocity = 0f
                treeSettling = false
                applyTreeOverscroll()
                helper.invalidateRoot()
                return
            }
            if (next > maxStretch) {
                treeOverscroll = maxStretch
                if (treeOverscrollVelocity > 0f) treeOverscrollVelocity = 0f
            } else if (next < -maxStretch) {
                treeOverscroll = -maxStretch
                if (treeOverscrollVelocity < 0f) treeOverscrollVelocity = 0f
            } else {
                treeOverscroll = next
            }
            if (kotlin.math.abs(treeOverscroll) < 0.5f &&
                kotlin.math.abs(treeOverscrollVelocity) < 24f
            ) {
                treeOverscroll = 0f
                treeOverscrollVelocity = 0f
                treeSettling = false
                applyTreeOverscroll()
                helper.invalidateRoot()
                return
            }
            applyTreeOverscroll()
            postFrame(this)
        }
    }
    private val treeFling = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!treeFlinging) return
            val more = treeScroller.computeScrollOffset(frameTimeNanos)
            val rawY = treeScroller.currY
            val clampedY = rawY.coerceIn(0f, treeMaxScroll)
            val currentY = clampedY.roundToInt().toFloat()
            val overhang = rawY - clampedY
            val atEdge = overhang != 0f
            knownTreeScroll = currentY
            treeOverscroll = if (atEdge) -rubberBandOffset(overhang, safeTreeViewportHeight()) else 0f
            applyTreeScrollTranslation()
            submitScroll(currentY)
            scrollbarOverlay.update(currentY, treeMaxScroll)
            checkTreeBandRender(currentY)
            if (atEdge) {
                // Same snappy handoff as the editor: the fling speed becomes
                // the spring impulse instead of a long platform overfling.
                treeFlinging = false
                val edgeVelocity = treeScroller.currVelocity
                treeScroller.abortAnimation()
                val bounceDirection = if (rawY < 0f) 1f else -1f
                postRenderTask { CoreBridge.nativeTreeSetScroll(surfaceId, currentY) }
                startTreeSettle(bounceDirection * edgeVelocity * OVERSCROLL_FLING_BOUNCE)
                mainHandler.postDelayed({ helper.invalidateRoot() }, 100L)
                return
            }
            if (more && !treeScroller.isFinished) {
                postFrame(this)
            } else {
                treeFlinging = false
                postRenderTask { CoreBridge.nativeTreeSetScroll(surfaceId, currentY) }
                checkTreeBandRender(currentY)
                if (treeOverscroll != 0f) startTreeSettle(0f)
                mainHandler.postDelayed({ helper.invalidateRoot() }, 100L)
            }
        }
    }

    private var drawerVisible = false
    private var drawerTouchFloor = 0L
    @Volatile
    private var interactive = true
    /** While true, a completed tap commits the inline editor instead of acting on the row. */
    @Volatile
    private var renaming = false

    private var scrollbarThumbColor = 0x55ffffff.toInt()
    private var scrollbarTrackColor = 0

    /**
     * The native tree paints its scrollbar into the same texture as the rows,
     * so an edge stretch would drag the bar with the content. This overlay
     * covers that strip with the drawer surface and draws a stationary bar on
     * top: the rows stay rubbery, the scrollbar does not.
     */
    private inner class TreeScrollbarOverlay(context: Context) : View(context) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private var curScroll = 0f
        private var curMax = 0f

        fun update(scroll: Float, max: Float) {
            if (scroll == curScroll && max == curMax) return
            curScroll = scroll
            curMax = max
            postInvalidateOnAnimation()
        }

        override fun onDraw(canvas: Canvas) {
            if (curMax <= 0.5f) return
            val w = width.toFloat()
            val h = height.toFloat()
            if (w <= 0f || h <= 0f) return
            val density = resources.displayMetrics.density
            val barW = 3f * density
            val right = w - 2f * density
            val left = right - barW
            paint.color = scrollbarTrackColor
            canvas.drawRect(w - 6f * density, 0f, w, h, paint)
            // While the sidebar widens, the frozen tree texture still paints
            // its old scrollbar at the previous right edge; cover that strip
            // until the single resize after release.
            val frozenWidth = frozenViewportWidth
            if (frozenWidth > 0 && frozenWidth != width) {
                val oldRight = frozenWidth.toFloat()
                canvas.drawRect(oldRight - 6f * density, 0f, oldRight, h, paint)
            }
            val trackTop = 6f * density
            val trackH = (h - 12f * density).coerceAtLeast(1f)
            val ratio = (h / (curMax + h)).coerceIn(0f, 1f)
            val minThumb = minOf(28f * density, trackH)
            val thumbH = (trackH * ratio).coerceIn(minThumb, trackH)
            val progress = (curScroll / curMax).coerceIn(0f, 1f)
            val thumbTop = trackTop + (trackH - thumbH) * progress
            paint.color = scrollbarThumbColor
            canvas.drawRoundRect(left, thumbTop, right, thumbTop + thumbH, barW / 2f, barW / 2f, paint)
        }
    }

    private val scrollbarOverlay = TreeScrollbarOverlay(context).apply {
        isClickable = false
        isFocusable = false
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    /** Match the palette scrollbar the native renderer used for the tree. */
    fun setScrollbarColors(thumb: Int, track: Int) {
        if (thumb == scrollbarThumbColor && track == scrollbarTrackColor) return
        scrollbarThumbColor = thumb
        scrollbarTrackColor = track
        scrollbarOverlay.invalidate()
    }

    private fun updateTreeScrollbar(scrollOverride: Float? = null) {
        val max = treeMaxScrollForGesture()
        val scroll = scrollOverride?.coerceIn(0f, max)
            ?: CoreBridge.nativeTreeScroll(surfaceId)
        scrollbarOverlay.update(scroll, max)
    }

    /** Predicts the native tree's clamped drag position without a JNI read. */
    private fun treeScrollForTouch(y: Float): Float? {
        if (!treeVerticalDragStarted || horizontalDrag) return null
        val effectiveDy = y - treeDragAnchorY
        return (gestureStartScroll - effectiveDy).coerceIn(0f, gestureMaxScroll).also {
            gestureCurrentScroll = it
        }
    }

    fun setRenaming(value: Boolean) {
        renaming = value
        cancelTreeOverscroll()
        // The inline editor is positioned without a horizontal offset; bring
        // the row back to its left edge when renaming starts.
        if (value) {
            CoreBridge.nativeTreeSetScrollX(surfaceId, 0f)
            requestRender()
        }
    }

    private val touchSlopPx = ViewConfiguration.get(context).scaledTouchSlop.toFloat()
    private var downX = 0f
    private var downY = 0f
    /** True once the current gesture clearly moves horizontally. */
    private var horizontalDrag = false
    private var longPressRow: TreeRowInfo? = null
    private var longPressAtX = 0f
    private var longPressAtY = 0f
    private var longPressFired = false
    /** Row highlighted while the finger is down; the menu opens on release. */
    private var pressedPath: String? = null
    private val longPressAction = Runnable {
        val row = longPressRow ?: return@Runnable
        longPressRow = null
        longPressFired = true
        pressedPath = row.path
        performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
        post { onPress(row.path) }
    }

    init {
        textureView.isOpaque = true
        addView(scrollbarOverlay, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        ViewCompat.setAccessibilityDelegate(this, helper)
    }

    private fun safeTreeViewportHeight(): Int {
        if (frozenViewportHeight > 0) return frozenViewportHeight
        if (height > 0) return height
        if (measuredHeight > 0) return measuredHeight
        return resources.displayMetrics.heightPixels
    }

    private fun applyTreeScrollTranslation() {
        val h = safeTreeViewportHeight()
        val m = computeBandMargin(h)
        val scroll = treeRebaseDisplayScroll ?: knownTreeScroll
        val translation = ((treeBandOrigin + m) - scroll + treeOverscroll).roundToInt().toFloat()
        textureView.translationY = translation
        val textureH = textureView.height
        val textureW = textureView.width
        if (textureH > 0 && textureW > 0) {
            val visibleH = if (height > 0) height else h
            val top = (m - translation).roundToInt().coerceIn(0, textureH)
            val bottom = (top + visibleH).coerceIn(top, textureH)
            val clip = Rect(0, top, textureW, bottom)
            if (textureView.clipBounds != clip) textureView.clipBounds = clip
        }
    }

    override fun visibleTextureOffset(): Int {
        val h = safeTreeViewportHeight()
        val m = computeBandMargin(h)
        val scroll = treeRebaseDisplayScroll ?: knownTreeScroll
        val translation = ((treeBandOrigin + m) - scroll + treeOverscroll).roundToInt()
        return (m - translation).coerceIn(0, textureView.height.coerceAtLeast(0))
    }

    private fun invalidateTreeBandGeneration() {
        treeBandGeneration.incrementAndGet()
        pendingTreeRenderedOrigin.getAndSet(null)?.let { old ->
            old.timeout?.let { mainHandler.removeCallbacks(it) }
            if (old.renderDone && !old.finished) {
                old.finished = true
                isRenderingTreeBand.set(false)
            }
        }
        pendingTreeBandOrigin = null
        treeRebaseOrigin = null
        treeRebaseDisplayScroll = null
    }

    private fun noteTreeBandDirection(scroll: Float) {
        val delta = scroll - treeBandLastScroll
        if (kotlin.math.abs(delta) > 1f) {
            treeBandScrollDirection = if (delta > 0f) 1 else -1
            treeBandLastScroll = scroll
        }
    }

    private fun treeBandAboveFactor(): Float = when (treeBandScrollDirection) {
        1 -> 1f - BAND_DIRECTION_BIAS
        -1 -> 1f + BAND_DIRECTION_BIAS
        else -> 1f
    }

    private fun treeBandTargetOrigin(scroll: Float, maxOrigin: Float): Float {
        val m = computeBandMargin(safeTreeViewportHeight()).toFloat()
        return (scroll - m * treeBandAboveFactor())
            .coerceIn(0f, maxOrigin)
            .roundToInt()
            .toFloat()
    }

    private fun treeBandCoversScroll(origin: Float, scroll: Float): Boolean {
        val h = safeTreeViewportHeight()
        if (h <= 0) return true
        val m = computeBandMargin(h).toFloat()
        return scroll >= origin - 0.5f && scroll + h <= origin + h + 2f * m + 0.5f
    }

    private fun ensureTreeBandCoversScroll(previousScroll: Float) {
        cancelTreeOverscroll()
        noteTreeBandDirection(knownTreeScroll)
        if (treeBandCoversScroll(treeBandOrigin, knownTreeScroll)) {
            applyTreeScrollTranslation()
            return
        }
        val maxOrigin = maxOf(treeMaxScrollForGesture(), knownTreeScroll)
        val target = treeBandTargetOrigin(knownTreeScroll, maxOrigin)
        val queued = treeRebaseOrigin
        if (queued != null && kotlin.math.abs(queued - target) < 1f) {
            return
        }
        invalidateTreeBandGeneration()
        treeRebaseDisplayScroll = previousScroll
        treeRebaseOrigin = target
        scheduleTreeBandRender(target, force = true)
    }

    private fun applyTreeRenderedBand(origin: Float) {
        val rounded = origin.roundToInt().toFloat()
        val maxOrigin = maxOf(treeMaxScrollForGesture(), knownTreeScroll)
        if (rounded > knownTreeScroll + 0.5f && knownTreeScroll >= 0f) {
            val target = treeBandTargetOrigin(knownTreeScroll, maxOrigin)
            treeRebaseOrigin = target
            treeRebaseDisplayScroll = knownTreeScroll
            scheduleTreeBandRender(target, force = true)
            return
        }
        treeBandOrigin = rounded
        treeRebaseOrigin = null
        treeRebaseDisplayScroll = null
        applyTreeScrollTranslation()
    }

    override fun onRenderFinished(rendered: Float) {
        val gen = treeBandGeneration.get()
        val flight = TreeRenderedBand(rendered, gen).apply { renderDone = true }
        pendingTreeRenderedOrigin.set(flight)
        mainHandler.post {
            textureView.postInvalidateOnAnimation()
        }
    }

    override fun onSurfaceTextureUpdated(surfaceTexture: SurfaceTexture) {
        super.onSurfaceTextureUpdated(surfaceTexture)
        val pending = pendingTreeRenderedOrigin.getAndSet(null)
        if (pending != null) {
            pending.timeout?.let { mainHandler.removeCallbacks(it) }
            pending.texDone = true
            if (pending.generation == treeBandGeneration.get()) {
                applyTreeRenderedBand(pending.finalOrigin)
            }
            if (pending.renderDone) {
                finishTreeBandFlight(pending)
            }
        }
    }

    private fun finishTreeBandFlight(flight: TreeRenderedBand?) {
        if (flight != null) {
            flight.timeout?.let { mainHandler.removeCallbacks(it) }
            if (flight.finished) return
            flight.finished = true
        }
        isRenderingTreeBand.set(false)
        val pending = pendingTreeBandOrigin
        val m = computeBandMargin(safeTreeViewportHeight()).toFloat()
        val force = forcePendingTreeBandRender
        forcePendingTreeBandRender = false
        val lastOrigin = flight?.finalOrigin ?: treeBandOrigin
        val shouldRender = pending != null &&
            pending.generation == treeBandGeneration.get() &&
            (force || kotlin.math.abs(pending.origin - lastOrigin) > m * BAND_MIN_MOVE_RATIO)
        if (shouldRender && pending != null) {
            scheduleTreeBandRender(pending.origin, force = force)
        } else {
            pendingTreeBandOrigin = null
        }
    }

    private fun checkTreeBandRender(scroll: Float) {
        val h = safeTreeViewportHeight()
        if (h <= 0) return
        val m = computeBandMargin(h).toFloat()
        if (m <= 0f) return
        noteTreeBandDirection(scroll)
        val above = m * treeBandAboveFactor()
        val below = 2f * m - above
        val topTrigger = above * BAND_TRIGGER_RATIO
        val bottomTrigger = below * BAND_TRIGGER_RATIO
        val minMove = m * BAND_MIN_MOVE_RATIO
        val maxOrigin = maxOf(treeMaxScrollForGesture(), knownTreeScroll)
        val reference = pendingTreeBandOrigin?.origin ?: treeBandOrigin
        if (reference > scroll + 0.5f) {
            scheduleTreeBandRender(treeBandTargetOrigin(scroll, maxOrigin), force = true)
            return
        }
        val topHeadroom = scroll - reference
        val bottomHeadroom = (reference + 2f * m) - scroll
        val needTop = topHeadroom < topTrigger && treeBandScrollDirection <= 0
        val needBottom = bottomHeadroom < bottomTrigger && treeBandScrollDirection >= 0
        if ((needTop && reference > 0.5f) ||
            (needBottom && reference < maxOrigin - 0.5f)
        ) {
            val targetOrigin = treeBandTargetOrigin(scroll, maxOrigin)
            if (kotlin.math.abs(targetOrigin - reference) >= minMove) {
                scheduleTreeBandRender(targetOrigin)
            }
        }
    }

    private fun scheduleTreeBandRender(targetOrigin: Float, force: Boolean = false) {
        val maxOrigin = maxOf(treeMaxScrollForGesture(), knownTreeScroll)
        val origin = targetOrigin.coerceIn(0f, maxOrigin).roundToInt().toFloat()
        if (force) {
            forcePendingTreeBandRender = true
        } else if (kotlin.math.abs(origin - treeBandOrigin) < 1f && !isRenderingTreeBand.get()) {
            return
        }
        val generation = treeBandGeneration.get()
        pendingTreeBandOrigin = TreePendingBand(origin, generation)
        if (isRenderingTreeBand.compareAndSet(false, true)) {
            forcePendingTreeBandRender = false
            dispatchTreeBandRender(origin, generation)
        }
    }

    override fun requestRender() {
        scheduleTreeBandRender(treeRebaseOrigin ?: treeBandOrigin, force = true)
    }

    override fun requestFullRender() {
        scheduleTreeBandRender(treeRebaseOrigin ?: treeBandOrigin, force = true)
    }

    private fun dispatchTreeBandRender(origin: Float, generation: Int = treeBandGeneration.get()) {
        val roundedOrigin = origin.roundToInt().toFloat()
        renderer.execute {
            var flight: TreeRenderedBand? = null
            var posted = false
            try {
                if (!isSurfaceAttached() || generation != treeBandGeneration.get()) {
                    return@execute
                }
                CoreBridge.nativeTreeSetBand(surfaceId, roundedOrigin)
                if (generation != treeBandGeneration.get()) {
                    return@execute
                }
                val created = TreeRenderedBand(roundedOrigin, generation)
                flight = created
                pendingTreeRenderedOrigin.set(created)
                val rendered = CoreBridge.nativeSurfaceRender(surfaceId)
                created.finalOrigin = rendered
                posted = true
            } finally {
                val f = flight
                mainHandler.post {
                    if (f != null && posted) {
                        textureView.postInvalidateOnAnimation()
                        f.renderDone = true
                        if (f.texDone || f.generation != treeBandGeneration.get() || f.finished) {
                            finishTreeBandFlight(f)
                        } else {
                            val timeout = Runnable {
                                pendingTreeRenderedOrigin.compareAndSet(f, null)
                                f.texDone = true
                                finishTreeBandFlight(f)
                            }
                            f.timeout = timeout
                            mainHandler.postDelayed(timeout, BAND_TEX_UPDATE_TIMEOUT_MS)
                        }
                    } else {
                        finishTreeBandFlight(f)
                    }
                }
            }
        }
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        updateTreeScrollbar()
    }

    override fun onViewportSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onViewportSizeChanged(w, h, oldw, oldh)
        // When the preview is toggled, Compose changes the tree height in one
        // layout pass. TextureView otherwise scales its previous buffer to the
        // new bounds until the resized native surface has rendered a frame.
        // Cover only large jumps with an unscaled copy of the old frame; small
        // divider-drag updates stay live and do not allocate a bitmap.
        val resizeThreshold = (24f * resources.displayMetrics.density).roundToInt()
        if (kotlin.math.abs(h - oldh) >= resizeThreshold) {
            beginResizeSnapshot()
            scrollbarOverlay.bringToFront()
        }
    }

    override fun computeBandMargin(viewportHeight: Int): Int {
        val h = if (viewportHeight > 0) viewportHeight else height.coerceAtLeast(1)
        return h
    }

    override fun onBandLayoutChanged() {
        applyTreeOverscroll()
    }

    override fun needsResizeSnapshot(): Boolean = true

    /**
     * The drawer stays in the hierarchy while closed (to keep this surface
     * warm). On the first open its surface can still be positioned off-screen,
     * so force a layout and a full redraw after it moves in.
     */
    /** The native tree must not consume gestures while a Compose overlay
     *  (Search/Bookmarks/Recent) covers it. */
    fun setInteractive(value: Boolean) {
        if (value == interactive) return
        interactive = value
        if (!value) {
            treeFlingMomentum.reset()
            stopTreeFling()
            cancelTreeOverscroll()
            recycleTreeVelocity()
            clearPressFeedback()
        }
    }

    /** Taps preview notes instead of opening them; see [previewMode]. */
    fun setPreviewMode(value: Boolean) {
        previewMode = value
    }

    private fun clearPressFeedback() {
        pressedPath?.let { path ->
            pressedPath = null
            post { onPress(null) }
        }
    }

    fun setDrawerVisible(visible: Boolean) {
        if (visible == drawerVisible) return
        drawerVisible = visible
        if (!visible) return
        // The tap that opened the drawer can leave an ACTION_UP or a second
        // contact behind. Those events must not select a tree row and close
        // the drawer again.
        drawerTouchFloor = android.os.SystemClock.uptimeMillis() + 180L
        post {
            requestLayout()
            invalidate()
            updateTreeScrollbar()
            requestFullRender()
            postDelayed({ requestFullRender() }, 80L)
        }
    }

    override fun onSurfaceReady() {
        val maxScroll = treeMaxScrollForGesture()
        val scroll = knownTreeScroll.coerceIn(0f, maxScroll).roundToInt().toFloat()
        val origin = treeBandTargetOrigin(scroll, maxScroll)
        lastJson?.let { CoreBridge.nativeSurfaceSetTree(surfaceId, it) }
        CoreBridge.nativeTreeSetScroll(surfaceId, scroll)
        CoreBridge.nativeTreeSetBand(surfaceId, origin)
    }

    override fun dispatchHoverEvent(event: MotionEvent): Boolean {
        return helper.dispatchHoverEvent(event) || super.dispatchHoverEvent(event)
    }

    override fun onTouchEvent(event: android.view.MotionEvent): Boolean {
        if (!interactive) return false
        if (event.eventTime < drawerTouchFloor) {
            if (event.actionMasked == android.view.MotionEvent.ACTION_DOWN) {
                stopTreeFling()
                recycleTreeVelocity()
            }
            return true
        }
        val action = when (event.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> 0
            android.view.MotionEvent.ACTION_MOVE -> 1
            android.view.MotionEvent.ACTION_UP -> 2
            android.view.MotionEvent.ACTION_CANCEL -> -1
            else -> return true
        }
        if (action == 0) {
            onTouchStart()
            treeFlingMomentum.capture(
                activeFling = treeFlinging,
                signedVelocity = if (treeFlinging) treeFlingDirection * treeScroller.currVelocity else 0f,
                nowMs = event.eventTime,
            )
            stopTreeFling()
            // Catch a spring-back mid-flight, then let the drag continue from
            // the same stretch instead of snapping to the edge.
            gestureMaxScroll = treeMaxScrollForGesture()
            val atTopEdge = knownTreeScroll <= 1f
            val atBottomEdge = knownTreeScroll >= gestureMaxScroll - 1f
            if ((treeOverscroll > 0f && atTopEdge) || (treeOverscroll < 0f && atBottomEdge)) {
                val viewportH = safeTreeViewportHeight()
                val pullLimit = viewportH * OVERSCROLL_PULL_RANGE_VIEWPORTS
                edgeOverscroll.restore(
                    rubberBandPull(-treeOverscroll, viewportH).coerceIn(-pullLimit, pullLimit)
                )
            } else {
                edgeOverscroll.reset()
                if (treeOverscroll != 0f) {
                    treeOverscroll = 0f
                    applyTreeOverscroll()
                }
            }
            stopTreeSettle()
            treeOverscrollVelocity = 0f
            knownTreeScroll = knownTreeScroll.coerceIn(0f, gestureMaxScroll)
            CoreBridge.nativeTreeSetScroll(surfaceId, knownTreeScroll)
            gestureStartScroll = knownTreeScroll
            gestureCurrentScroll = gestureStartScroll
            treeVerticalDragStarted = false
            velocityTracker?.recycle()
            velocityTracker = VelocityTracker.obtain().also { it.addMovement(event) }
            downX = event.x
            downY = event.y
            treeDragAnchorY = event.y
            lastTreeHorizontalX = event.x
            horizontalDrag = false
            beginLongPress(event.x, event.y)
        } else if (action == 1 || action == 2) {
            velocityTracker?.addMovement(event)
        }
        if (action == 1) {
            val dx = event.x - downX
            val dy = event.y - downY
            val threshold = 8f * resources.displayMetrics.density
            // Lock the gesture axis once on crossing the slop threshold so
            // dragging back and forth near downY with slight sideways drift
            // never flips a vertical scroll into a horizontal pan mid-gesture.
            if (!treeVerticalDragStarted && !horizontalDrag &&
                (kotlin.math.abs(dx) > threshold || kotlin.math.abs(dy) > threshold)
            ) {
                if (kotlin.math.abs(dx) > kotlin.math.abs(dy)) {
                    horizontalDrag = true
                } else {
                    treeVerticalDragStarted = true
                    treeDragAnchorY = downY + kotlin.math.sign(dy) * threshold
                }
            }
            val moved = movedPastLongPressSlop(event)
            if (longPressRow != null && moved) {
                // Still waiting for the threshold: this gesture is a scroll.
                cancelRenameLongPress()
            } else if (longPressFired && moved) {
                // The row was highlighted; dragging it turns into a scroll.
                longPressFired = false
                clearPressFeedback()
            }
            if (horizontalDrag) {
                edgeOverscroll.reset()
                if (treeOverscroll != 0f) {
                    treeOverscroll = 0f
                    applyTreeOverscroll()
                }
            } else {
                updateTreeOverscroll(event.y)
            }
        }
        if (action == 2 || action == -1) {
            val menuPath = if (longPressFired) pressedPath else null
            cancelRenameLongPress()
            longPressFired = false
            if (menuPath != null) {
                clearPressFeedback()
                if (action == 2) {
                    post {
                        onAction(JSONObject().put("kind", "menu").put("path", menuPath).toString())
                    }
                }
                recycleTreeVelocity()
                requestRender()
                return true
            }
        }
        val result = if (action in 0..2) {
            CoreBridge.nativeSurfaceTouch(surfaceId, event.x, event.y, action)
        } else {
            ""
        }
        val scrollForTouch = if (action == 1 || action == 2) {
            treeScrollForTouch(event.y)
        } else {
            null
        }
        if (action == 2) {
            if (result.isNotEmpty()) {
                treeFlingMomentum.reset()
                val actionJson = if (renaming) {
                    COMMIT_RENAME_ACTION
                } else {
                    previewTapAction(result)
                }
                post { onAction(actionJson) }
            } else {
                val tracker = velocityTracker
                tracker?.computeCurrentVelocity(1000)
                val vy = tracker?.yVelocity ?: 0f
                recycleTreeVelocity()
                val minimum = ViewConfiguration.get(context).scaledMinimumFlingVelocity.toFloat()
                if (edgeOverscroll.pull != 0f || treeOverscroll != 0f) {
                    // Released while the first/last row was stretched: spring
                    // back with the finger speed instead of flinging.
                    treeFlingMomentum.reset()
                    edgeOverscroll.reset()
                    startTreeSettle(vy * OVERSCROLL_RELEASE_VELOCITY)
                    val scrollForRust = knownTreeScroll
                    postRenderTask { CoreBridge.nativeTreeSetScroll(surfaceId, scrollForRust) }
                    checkTreeBandRender(knownTreeScroll)
                } else if (!horizontalDrag && kotlin.math.abs(vy) > minimum) {
                    startTreeFling(treeFlingMomentum.combine(vy, event.eventTime, minimum))
                } else if (!horizontalDrag && treeVerticalDragStarted) {
                    treeFlingMomentum.reset()
                    val scrollForRust = knownTreeScroll
                    postRenderTask { CoreBridge.nativeTreeSetScroll(surfaceId, scrollForRust) }
                    checkTreeBandRender(knownTreeScroll)
                } else {
                    treeFlingMomentum.reset()
                }
            }
        } else if (action == -1) {
            treeFlingMomentum.reset()
            recycleTreeVelocity()
            if (edgeOverscroll.pull != 0f || treeOverscroll != 0f) {
                edgeOverscroll.reset()
                startTreeSettle(0f)
            }
        }
        if (action == 2) helper.invalidateRoot()
        if (scrollForTouch != null) {
            val rounded = scrollForTouch.roundToInt().toFloat()
            if (rounded != knownTreeScroll) {
                if (treeRebaseOrigin != null) invalidateTreeBandGeneration()
                treeRebaseDisplayScroll = null
                knownTreeScroll = rounded
                applyTreeScrollTranslation()
                submitScroll(rounded)
                scrollbarOverlay.update(rounded, gestureMaxScroll)
                checkTreeBandRender(rounded)
            }
        }
        if (horizontalDrag && (action == 1 || action == 2)) {
            if (action == 2 || event.x != lastTreeHorizontalX) {
                lastTreeHorizontalX = event.x
                requestRender()
            }
        }
        return true
    }

    private fun recycleTreeVelocity() {
        velocityTracker?.recycle()
        velocityTracker = null
    }

    /**
     * In preview mode a tap on a note shows it in the card. Folder toggles and
     * attachment taps keep their one-tap behavior; opening a note is the card
     * header's button (or the row's long-press menu).
     */
    private fun previewTapAction(json: String): String {
        if (!previewMode) return json
        val value = runCatching { JSONObject(json) }.getOrNull() ?: return json
        val kind = value.optString("kind")
        return when {
            kind == "open_note" -> value.put("kind", "preview_note").toString()
            kind == "open_file" && isImagePath(value.optString("path")) ->
                value.put("kind", "preview_file").toString()
            else -> json
        }
    }

    private fun treeRowHeightPx(): Float =
        (36f * resources.displayMetrics.density).roundToInt().toFloat()

    private fun beginLongPress(x: Float, y: Float) {
        cancelRenameLongPress()
        longPressFired = false
        if (!interactive) return
        val scroll = knownTreeScroll
        val index = ((y + scroll) / treeRowHeightPx()).toInt()
        val row = rows.getOrNull(index) ?: return
        longPressRow = row
        longPressAtX = x
        longPressAtY = y
        mainHandler.postDelayed(longPressAction, ViewConfiguration.getLongPressTimeout().toLong())
    }

    private fun cancelRenameLongPress() {
        mainHandler.removeCallbacks(longPressAction)
        longPressRow = null
    }

    private fun movedPastLongPressSlop(event: android.view.MotionEvent): Boolean {
        val dx = event.x - longPressAtX
        val dy = event.y - longPressAtY
        return dx * dx + dy * dy > touchSlopPx * touchSlopPx
    }

    /**
     * Scrolls the tree so row [index] is fully visible; used by inline rename.
     *
     * Runs on the render thread: when the keyboard settles the drawer shrinks
     * and the surface is resized in the same layout pass, and the reveal must
     * see the new viewport instead of clamping to the old, taller one.
     */
    fun revealRow(index: Int) {
        cancelTreeOverscroll()
        val rowCount = rows.size
        if (index !in 0 until rowCount) return
        val rowHeight = treeRowHeightPx()
        val viewportHeight = height.toFloat()
        val contentHeight = rowCount * rowHeight
        postRenderTask {
            if (viewportHeight <= 0f) return@postRenderTask
            val scroll = CoreBridge.nativeTreeScroll(surfaceId)
            val top = index * rowHeight
            val bottom = top + rowHeight
            val target = when {
                top < scroll -> top
                bottom > scroll + viewportHeight -> bottom - viewportHeight
                else -> return@postRenderTask
            }
            // Own the content height so a resize still queued behind this task
            // cannot leave the row just below the keyboard.
            val maxScroll = (contentHeight - viewportHeight).coerceAtLeast(0f)
            val clamped = target.coerceIn(0f, maxScroll).roundToInt().toFloat()
            if (clamped != scroll) {
                CoreBridge.nativeTreeSetScroll(surfaceId, clamped)
                mainHandler.post {
                    val previous = knownTreeScroll
                    knownTreeScroll = clamped
                    submitScroll(clamped)
                    ensureTreeBandCoversScroll(previous)
                    updateTreeScrollbar(clamped)
                }
            }
        }
    }

    private fun stopTreeFling() {
        treeFlinging = false
        treeScroller.abortAnimation()
        cancelFrame(treeFling)
    }

    /** Applies the current edge stretch to the tree texture. */
    private fun applyTreeOverscroll() {
        applyTreeScrollTranslation()
    }

    private fun stopTreeSettle() {
        if (!treeSettling && treeSettleLastNanos == 0L) return
        treeSettling = false
        treeSettleLastNanos = 0L
        cancelFrame(treeSettleFrame)
    }

    private fun startTreeSettle(initialVelocity: Float) {
        stopTreeSettle()
        if (treeOverscroll == 0f && kotlin.math.abs(initialVelocity) < 1f) {
            treeOverscroll = 0f
            applyTreeOverscroll()
            return
        }
        treeOverscrollVelocity = initialVelocity.coerceIn(-4000f, 4000f)
        treeSettling = true
        treeSettleLastNanos = 0L
        postFrame(treeSettleFrame)
    }

    /** Drops an in-flight edge stretch, e.g. when a native scroll takes over. */
    private fun cancelTreeOverscroll() {
        if (!treeSettling && edgeOverscroll.pull == 0f && treeOverscroll == 0f) return
        stopTreeSettle()
        edgeOverscroll.reset()
        treeOverscroll = 0f
        treeOverscrollVelocity = 0f
        applyTreeOverscroll()
    }

    /** Scroll range of the tree as Rust will clamp to it for this gesture. */
    private fun treeMaxScrollForGesture(): Float {
        val contentHeight = rows.size * treeRowHeightPx()
        return (contentHeight - height).coerceAtLeast(0f)
    }

    /**
     * Mirrors a vertical drag into the rubber-band state. Rust keeps the tree
     * scroll clamped; this only decides how far the texture is stretched past
     * the first or last row.
     */
    private fun updateTreeOverscroll(y: Float) {
        if (!treeVerticalDragStarted || horizontalDrag) return
        val effective = y - treeDragAnchorY
        val rawScroll = gestureStartScroll - effective
        val clamped = rawScroll.coerceIn(0f, gestureMaxScroll)
        edgeOverscroll.restore(rawScroll - clamped)
        val next = -rubberBandOffset(rawScroll - clamped, safeTreeViewportHeight())
        if (next != treeOverscroll) {
            treeOverscroll = next
            applyTreeOverscroll()
        }
    }

    private fun startTreeFling(vy: Float) {
        val scroll = gestureCurrentScroll
        val maxY = treeMaxScrollForGesture()
        if (maxY <= 0f) return
        cancelTreeOverscroll()
        treeMaxScroll = maxY
        treeScroller.abortAnimation()
        // Like the editor, the fling may overhang the edge; the overhang is
        // folded into the rubber band and then springs back.
        treeFlingDirection = if (vy >= 0f) 1f else -1f
        treeScroller.fling(scroll, -vy)
        treeFlinging = true
        postFrame(treeFling)
    }

    override fun onDetachedFromWindow() {
        treeFlingMomentum.reset()
        stopTreeFling()
        stopTreeSettle()
        edgeOverscroll.reset()
        treeOverscroll = 0f
        treeOverscrollVelocity = 0f
        recycleTreeVelocity()
        super.onDetachedFromWindow()
    }

    fun setRows(json: String) {
        // Compose calls AndroidView.update on every recomposition of the
        // drawer, including unrelated state (settings sections, sync
        // progress). Re-parsing and re-sending a large tree costs more than
        // the frame, so keep the last payload.
        if (json == lastJson) return
        lastJson = json
        val parsed = runCatching {
            val array = JSONObject(json).optJSONArray("rows") ?: JSONArray()
            List(array.length()) { index ->
                val row = array.getJSONObject(index)
                TreeRowInfo(
                    name = row.optString("name"),
                    path = row.optString("path"),
                    folder = row.optBoolean("folder"),
                    note = row.optBoolean("note"),
                )
            }
        }.getOrDefault(emptyList())
        rows = parsed
        contentDescription = "File tree, ${parsed.size} rows"
        val maxScroll = treeMaxScrollForGesture()
        val scrollSnapshot = knownTreeScroll.coerceIn(0f, maxScroll).roundToInt().toFloat()
        if (scrollSnapshot != knownTreeScroll) {
            knownTreeScroll = scrollSnapshot
            applyTreeScrollTranslation()
        }
        val targetOrigin = treeBandTargetOrigin(scrollSnapshot, maxScroll)
        invalidateTreeBandGeneration()
        helper.invalidateRoot()
        updateTreeScrollbar(scrollSnapshot)
        postState {
            CoreBridge.nativeSurfaceSetTree(surfaceId, json)
            CoreBridge.nativeTreeSetScroll(surfaceId, scrollSnapshot)
            CoreBridge.nativeTreeSetBand(surfaceId, targetOrigin)
        }
    }
}

/**
 * Native source editor. Text layout, cursor and scroll are Rust-owned; the
 * Android IME still comes from the normal InputConnection path.
 */
class NativeEditorView(
    context: Context,
    private val onTextChanged: (String, Int) -> Unit,
    private val idleBottomInsetPx: Float = 64f * context.resources.displayMetrics.density,
    private val readOnly: Boolean = false,
    /** Opens the inline Compose field over one property row. */
    private val onPropertyInline: ((PropertyInlineUi) -> Unit)? = null,
    /** Opens the property type menu anchored at the left glyph. */
    private val onPropertyTypeMenu: ((PropertyTypeMenuUi) -> Unit)? = null,
    /** Reports a collapse toggle so the host can persist it per note. */
    private val onPropertiesCollapsedChanged: ((Boolean) -> Unit)? = null,
    /** Opens the long-press context menu for a property row. */
    private val onPropertyContext: ((PropertyContextUi) -> Unit)? = null,
    /** Opens a wikilink value painted inside a property row. */
    private val onOpenLink: ((String) -> Unit)? = null,
) : NativeSurfaceView(context) {
    init {
        // The renderer needs the read-only flag to know whether the properties
        // panel may offer add/delete controls.
        postRenderTask {
            CoreBridge.nativeEditorSetReadOnly(surfaceId, readOnly)
        }
    }

    override fun computeBandMargin(viewportHeight: Int): Int {
        val h = if (viewportHeight > 0) viewportHeight else safeViewportHeight()
        return (h * BAND_MARGIN_RATIO).roundToInt()
    }

    private fun safeViewportHeight(): Int {
        if (frozenViewportHeight > 0) return frozenViewportHeight
        if (height > 0) return height
        if (measuredHeight > 0) return measuredHeight
        return resources.displayMetrics.heightPixels
    }

    /**
     * Code-block chrome taps. Returns true when the tap was consumed by the
     * copy control or by folding/unfolding a block, so the caret stays put.
     */
    private fun handleCodeTap(x: Float, y: Float): Boolean {
        val raw = CoreBridge.nativeEditorTapAction(surfaceId, x, y)
        if (raw.isEmpty()) return false
        val action = runCatching { JSONObject(raw) }.getOrNull() ?: return false
        when (action.optString("kind")) {
            "copy_code" -> {
                val text = action.optString("text")
                val key = action.optInt("key", -1)
                val clipboard =
                    context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                val ok = clipboard != null && runCatching {
                    clipboard.setPrimaryClip(ClipData.newPlainText("Code", text))
                }.isSuccess
                if (ok) {
                    if (key >= 0) {
                        CoreBridge.nativeEditorMarkCodeCopied(surfaceId, key)
                        removeCallbacks(resetCopiedCode)
                        postDelayed(resetCopiedCode, 1550L)
                        requestRender()
                    }
                    Toast.makeText(context, "Copied", Toast.LENGTH_SHORT).show()
                    android.util.Log.d("VibecodiumTap", "copied code block: ${text.length} chars")
                }
            }
            "code_toggle" -> {
                val scrollScheduled = syncScrollFromNative()
                refreshLayoutInfo()
                syncHandles()
                if (!scrollScheduled) requestRender()
            }
            // The reading view's properties panel toggled its collapse; the
            // content height changed, so refresh the viewport metrics too.
            "properties_toggle" -> {
                val scrollScheduled = syncScrollFromNative()
                refreshLayoutInfo()
                syncHandles()
                if (!scrollScheduled) requestRender()
                onPropertiesCollapsedChanged?.invoke(
                    CoreBridge.nativeEditorPropertiesCollapsed(surfaceId),
                )
            }
            // Taps inside the properties rows are consumed so they never move
            // the caret into the hidden YAML.
            "properties_noop" -> Unit
            // A wikilink value in a property row opens its note.
            "properties_link" -> onOpenLink?.invoke(action.optString("target"))
            // A property row opens a Compose field exactly over that row,
            // instead of exposing the raw YAML frontmatter.
            "properties_inline" -> if (!readOnly) {
                parsePropertyInline(action)?.let { onPropertyInline?.invoke(it) }
            }
            "properties_type_menu" -> if (!readOnly) {
                parsePropertyTypeMenu(action)?.let { onPropertyTypeMenu?.invoke(it) }
            }
            // Add/delete or a live preview checkbox rewrote the text.
            "properties_edit_text" -> {
                syncFromNative(notify = true)
                syncSelectionFromNative()
                refreshLayoutInfo()
                syncHandles()
                requestRender()
            }
            "table_source" -> if (!readOnly) requestRender()
            "task_toggle" -> if (!readOnly) {
                syncFromNative(notify = true)
                syncSelectionFromNative()
                applyInsertionHandleVisible(true)
                requestRender()
            }
            "table_cell" -> if (!readOnly) {
                syncSelectionFromNative()
                composingStart = -1
                composingEnd = -1
                requestFocus()
                startCaretBlink()
                applyInsertionHandleVisible(true)
                onCaretPlaced?.invoke()
                requestRender()
            }
        }
        helper.invalidateRoot()
        return true
    }

    /** Switches the table under the caret between its grid and raw source. */
    fun toggleTableSource(): Boolean {
        val toggled = CoreBridge.nativeEditorToggleTableSource(surfaceId)
        if (toggled) {
            syncSelectionFromNative()
            refreshLayoutInfo()
            syncHandles()
            requestRender()
        }
        return toggled
    }

    private fun ensureScrollMaxY(): Float {
        val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
        if (info != null && info.has("max_y")) {
            scrollMaxY = info.optDouble("max_y", 0.0).toFloat().coerceAtLeast(0f)
        }
        return maxOf(scrollMaxY, knownScroll)
    }

    @Volatile private var bandOrigin = 0f
    /** Pending band for a programmatic scroll jump; old texture stays until rendered. */
    @Volatile
    private var rebaseOrigin: Float? = null
    @Volatile
    private var rebaseDisplayScroll: Float? = null
    /** Version of the viewport the queued band requests belong to. */
    private val bandGeneration = AtomicInteger(0)
    private class RenderedBand(val origin: Float, val generation: Int) {
        @Volatile var finalOrigin: Float = origin
        @Volatile var renderDone: Boolean = false
        @Volatile var texDone: Boolean = false
        @Volatile var finished: Boolean = false
        @Volatile var tableScrollApplied: Boolean = false
        @Volatile var timeout: Runnable? = null
    }
    private data class PendingBand(val origin: Float, val generation: Int)
    private val pendingRenderedOrigin = AtomicReference<RenderedBand?>(null)
    private val isRenderingBand = AtomicBoolean(false)
    @Volatile
    private var forcePendingBandRender = false
    @Volatile
    private var pendingBandOrigin: PendingBand? = null

    private inner class ScrollbarOverlayView(context: Context) : View(context) {
        private val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = 0x55ffffff
            style = Paint.Style.FILL
        }
        private var curScroll = 0f
        private var curMax = 0f

        fun update(scroll: Float, max: Float) {
            curScroll = scroll
            curMax = max
            postInvalidateOnAnimation()
        }

        override fun onDraw(canvas: Canvas) {
            if (curMax <= 0.5f) return
            val w = width.toFloat()
            val h = height.toFloat()
            if (w <= 0f || h <= 0f) return
            val density = resources.displayMetrics.density
            val barW = 3f * density
            val right = w - 2f * density
            val left = right - barW
            val trackTop = 6f * density
            val bottomOffset = if (bottomInset > idleBottomInsetPx + 10f) bottomInset + 6f * density else 6f * density
            val trackH = (h - trackTop - bottomOffset).coerceAtLeast(1f)
            val visibleH = (h - (if (bottomInset > idleBottomInsetPx + 10f) bottomInset else 0f)).coerceAtLeast(1f)
            val contentH = curMax + visibleH
            val ratio = (visibleH / contentH).coerceIn(0f, 1f)
            val minThumb = minOf(28f * density, trackH)
            val thumbH = (trackH * ratio).coerceIn(minThumb, trackH)
            val progress = (curScroll / curMax).coerceIn(0f, 1f)
            val thumbTop = trackTop + (trackH - thumbH) * progress
            canvas.drawRoundRect(left, thumbTop, right, thumbTop + thumbH, barW / 2f, barW / 2f, barPaint)
        }
    }

    private val scrollbarOverlay = ScrollbarOverlayView(context).apply {
        isClickable = false
        isFocusable = false
    }

    private fun applyScrollTranslation() {
        val h = safeViewportHeight()
        val m = computeBandMargin(h)
        // While a rebased band is still rendering, keep the old texture's
        // translation so the screen does not flash empty. The edge stretch is
        // a pure translation on top of the scroll: no band repaint is needed
        // while the user drags past the first or last line.
        val scroll = rebaseDisplayScroll ?: knownScroll
        val translation = ((bandOrigin + m) - scroll + overscroll).roundToInt().toFloat()
        textureView.translationY = translation
        // The band texture is taller than the view and may be translated
        // outside it. Clip the TextureView itself so the margin cannot paint
        // over the toolbar or the system status bar.
        val textureH = textureView.height
        val textureW = textureView.width
        if (textureH > 0 && textureW > 0) {
            val visibleH = if (height > 0) height else h
            val top = (m - translation).roundToInt().coerceIn(0, textureH)
            val bottom = (top + visibleH).coerceIn(top, textureH)
            val clip = Rect(0, top, textureW, bottom)
            if (textureView.clipBounds != clip) textureView.clipBounds = clip
        }
        updateCaretOverlayScreenY()
    }

    override fun needsResizeSnapshot(): Boolean = true

    override fun visibleTextureOffset(): Int {
        val h = safeViewportHeight()
        val m = computeBandMargin(h)
        val scroll = rebaseDisplayScroll ?: knownScroll
        val translation = ((bandOrigin + m) - scroll + overscroll).roundToInt()
        return (m - translation).coerceIn(0, textureView.height.coerceAtLeast(0))
    }

    /** Drops band frames queued for a previous viewport position. */
    private fun invalidateBandGeneration() {
        bandGeneration.incrementAndGet()
        pendingRenderedOrigin.getAndSet(null)?.let { old ->
            old.timeout?.let { mainHandler.removeCallbacks(it) }
            if (old.renderDone && !old.finished) {
                old.finished = true
                isRenderingBand.set(false)
            }
        }
        pendingBandOrigin = null
        rebaseOrigin = null
        rebaseDisplayScroll = null
    }

    private var bandLastScroll = 0f
    private var bandScrollDirection = 0

    /**
     * Remembers which way the content is moving so the band can keep more
     * buffered content ahead of the scroll instead of splitting it evenly.
     */
    protected fun noteBandDirection(scroll: Float) {        val delta = scroll - bandLastScroll
        if (kotlin.math.abs(delta) > 1f) {
            bandScrollDirection = if (delta > 0f) 1 else -1
            bandLastScroll = scroll
        }
    }

    /** Dynamic direction bias (0.35 normally, ramping up to 0.90 on fast streaks). */
    private fun bandDirectionBias(): Float {
        if (!flinging) return BAND_DIRECTION_BIAS
        val v = scroller.currVelocity
        if (v <= 25_000f) return BAND_DIRECTION_BIAS
        val t = ((v - 25_000f) / 65_000f).coerceIn(0f, 1f)
        return BAND_DIRECTION_BIAS + t * (0.90f - BAND_DIRECTION_BIAS)
    }

    /** Dynamic trigger ratio (0.55 normally, ramping up to 0.88 on fast streaks). */
    private fun bandTriggerRatio(): Float {
        if (!flinging) return BAND_TRIGGER_RATIO
        val v = scroller.currVelocity
        if (v <= 25_000f) return BAND_TRIGGER_RATIO
        val t = ((v - 25_000f) / 65_000f).coerceIn(0f, 1f)
        return BAND_TRIGGER_RATIO + t * (0.88f - BAND_TRIGGER_RATIO)
    }

    /** Fraction of the symmetric margin kept above the viewport. */
    private fun bandAboveFactor(): Float = when (bandScrollDirection) {
        1 -> 1f - bandDirectionBias()
        -1 -> 1f + bandDirectionBias()
        else -> 1f
    }

    /** Band origin with the buffer biased toward the direction of travel. */
    protected fun bandTargetOrigin(scroll: Float, maxOrigin: Float): Float {
        val m = computeBandMargin(safeViewportHeight()).toFloat()
        return (scroll - m * bandAboveFactor())
            .coerceIn(0f, maxOrigin)
            .roundToInt()
            .toFloat()
    }

    private fun bandCoversScroll(origin: Float, scroll: Float): Boolean {
        val h = safeViewportHeight()
        if (h <= 0) return true
        val m = computeBandMargin(h).toFloat()
        // The band texture is laid out from -margin to height + margin, so it
        // holds `2 * margin` of content beyond the viewport on each side. The
        // bottom check must use that full buffer; using one margin made every
        // scroll-down (for example the IME reveal) look uncovered and forced a
        // repaint on each animation frame.
        return scroll >= origin - 0.5f && scroll + h <= origin + h + 2f * m + 0.5f
    }

    /**
     * Native scrolling (caret reveal, typing) can jump far from the rendered
     * band. Queue a render for the new position but keep the old frame visible
     * until it arrives.
     */
    private fun ensureBandCoversScroll(previousScroll: Float) {
        cancelOverscroll()
        noteBandDirection(knownScroll)
        if (bandCoversScroll(bandOrigin, knownScroll)) {
            applyScrollTranslation()
            return
        }
        val target = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
        val queued = rebaseOrigin
        if (queued != null && kotlin.math.abs(queued - target) < 1f) {
            // The same jump is already being rendered.
            return
        }
        invalidateBandGeneration()
        rebaseDisplayScroll = previousScroll
        rebaseOrigin = target
        scheduleBandRender(target, force = true)
    }

    override fun onBandLayoutChanged() {
        // If setEditor ran before the first layout (height == 0), bandOrigin was
        // deferred or computed against a fallback height. Recompute it once the
        // real viewport height is known and before the first live frame latches.
        if (!liveFrameReady && pendingRenderedOrigin.get() == null && height > 0) {
            bandOrigin = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
        }
        applyScrollTranslation()
        maybeApplyColdStartSnapshot()
    }

    /**
     * Applies the origin of a freshly painted band. A band that starts below
     * the current scroll would leave a blank strip at the top, because the
     * texture has no content above its own first row. In that case keep the
     * previous frame and ask for a band at the current scroll instead.
     */
    private fun applyRenderedBand(origin: Float) {
        val rounded = origin.roundToInt().toFloat()
        if (rounded > knownScroll + 0.5f) {
            android.util.Log.d(
                "VibecodiumRender",
                "reject band origin=$rounded knownScroll=$knownScroll maxY=$scrollMaxY",
            )
            val target = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
            rebaseOrigin = target
            rebaseDisplayScroll = knownScroll
            scheduleBandRender(target, force = true)
            return
        }
        bandOrigin = rounded
        rebaseOrigin = null
        rebaseDisplayScroll = null
        applyScrollTranslation()
    }

    override fun onSurfaceTextureUpdated(surfaceTexture: SurfaceTexture) {
        super.onSurfaceTextureUpdated(surfaceTexture)
        val pending = pendingRenderedOrigin.getAndSet(null)
        if (pending != null) {
            pending.timeout?.let { mainHandler.removeCallbacks(it) }
            pending.texDone = true
            if (pending.generation == bandGeneration.get()) {
                applyRenderedBand(pending.finalOrigin)
                if (tablePanHidePending && !tableDragX && pending.tableScrollApplied &&
                    !pendingTableScrollDirty && pending.generation >= tablePanHideGeneration
                ) {
                    clearTablePanStrip()
                }
            }
            if (pending.renderDone) {
                finishBandFlight(pending)
            }
        }
        syncCaretOverlay()
    }

    private fun finishBandFlight(flight: RenderedBand?) {
        if (flight != null) {
            flight.timeout?.let { mainHandler.removeCallbacks(it) }
            if (flight.finished) return
            flight.finished = true
        }
        isRenderingBand.set(false)
        val pending = pendingBandOrigin
        val m = computeBandMargin(safeViewportHeight()).toFloat()
        val force = forcePendingBandRender
        forcePendingBandRender = false
        val lastOrigin = flight?.finalOrigin ?: bandOrigin
        val shouldRender = pending != null &&
            pending.generation == bandGeneration.get() &&
            (force || kotlin.math.abs(pending.origin - lastOrigin) > m * BAND_MIN_MOVE_RATIO)
        if (shouldRender && pending != null) {
            scheduleBandRender(
                pending.origin,
                force = force,
                queryMaxY = !pendingTableScrollDirty,
            )
        } else {
            pendingBandOrigin = null
        }
    }

    private fun checkBandRender(scroll: Float) {
        val h = safeViewportHeight()
        if (h <= 0) return
        val m = computeBandMargin(h).toFloat()
        if (m <= 0f) return
        noteBandDirection(scroll)
        // The margin is split unevenly: more of it trails behind the scroll so
        // a fast fling has content ahead of it.
        val above = m * bandAboveFactor()
        val below = 2f * m - above
        val triggerRatio = bandTriggerRatio()
        val topTrigger = above * triggerRatio
        val bottomTrigger = below * triggerRatio
        val minMove = m * BAND_MIN_MOVE_RATIO
        val maxOrigin = maxOf(scrollMaxY, knownScroll)
        // Compare against the newest requested band, not only the last applied
        // one: while a swap is in flight, the old origin makes the next check
        // queue a second, nearly identical render (visible as a small jump).
        val reference = pendingBandOrigin?.origin ?: bandOrigin
        if (reference > scroll + 0.5f) {
            // The band starts below the viewport top, so that strip is blank
            // until the next paint. Never throttle this correction: near the
            // top of the document the required move is smaller than the
            // regular threshold, but the gap is still visible.
            val targetOrigin = bandTargetOrigin(scroll, maxOrigin)
            scheduleBandRender(targetOrigin, force = true)
            return
        }
        val topHeadroom = scroll - reference
        val bottomHeadroom = (reference + 2f * m) - scroll
        // Look at the leading side only: the trailing one was deliberately made
        // smaller by the direction bias, so checking it would schedule a repaint
        // almost immediately after every render.
        val needTop = topHeadroom < topTrigger && bandScrollDirection <= 0
        val needBottom = bottomHeadroom < bottomTrigger && bandScrollDirection >= 0
        if ((needTop && reference > 0.5f) ||
            (needBottom && reference < maxOrigin - 0.5f)) {
            val targetOrigin = bandTargetOrigin(scroll, maxOrigin)
            if (kotlin.math.abs(targetOrigin - reference) >= minMove) {
                scheduleBandRender(targetOrigin)
            }
        }
    }

    private fun scheduleBandRender(
        targetOrigin: Float,
        force: Boolean = false,
        queryMaxY: Boolean = true,
    ) {
        val maxOrigin = if (queryMaxY) maxOf(ensureScrollMaxY(), knownScroll) else maxOf(scrollMaxY, knownScroll)
        val origin = targetOrigin.coerceIn(0f, maxOrigin).roundToInt().toFloat()
        if (force) {
            forcePendingBandRender = true
        } else if (kotlin.math.abs(origin - bandOrigin) < 1f && !isRenderingBand.get()) {
            return
        }
        val generation = bandGeneration.get()
        pendingBandOrigin = PendingBand(origin, generation)
        if (isRenderingBand.compareAndSet(false, true)) {
            forcePendingBandRender = false
            dispatchBandRender(origin, generation)
        }
    }

    private fun scheduleTablePanRender(y: Float, x: Float) {
        pendingTableScrollY = y
        pendingTableScrollX = x
        pendingTableScrollDirty = true
        scheduleBandRender(rebaseOrigin ?: bandOrigin, force = true, queryMaxY = false)
    }

    protected override fun requestRender() {
        scheduleBandRender(rebaseOrigin ?: bandOrigin, force = true)
    }

    protected override fun requestFullRender() {
        scheduleBandRender(rebaseOrigin ?: bandOrigin, force = true)
    }

    private fun dispatchBandRender(origin: Float, generation: Int = bandGeneration.get()) {
        val roundedOrigin = origin.roundToInt().toFloat()
        renderer.execute {
            var flight: RenderedBand? = null
            var posted = false
            try {
                if (!isSurfaceAttached()) {
                    return@execute
                }
                if (generation != bandGeneration.get()) {
                    return@execute
                }
                val appliedTableScroll = pendingTableScrollDirty
                if (appliedTableScroll) {
                    pendingTableScrollDirty = false
                    CoreBridge.nativeEditorSetTableScroll(
                        surfaceId,
                        pendingTableScrollY,
                        pendingTableScrollX,
                    )
                }
                CoreBridge.nativeEditorSetBand(surfaceId, roundedOrigin)
                if (generation != bandGeneration.get()) {
                    return@execute
                }
                val created = RenderedBand(roundedOrigin, generation)
                created.tableScrollApplied = appliedTableScroll
                flight = created
                pendingRenderedOrigin.set(created)
                val rendered = CoreBridge.nativeSurfaceRender(surfaceId)
                created.finalOrigin = rendered
                posted = true
            } finally {
                val f = flight
                mainHandler.post {
                    if (f != null && posted) {
                        textureView.postInvalidateOnAnimation()
                        f.renderDone = true
                        if (f.texDone || f.generation != bandGeneration.get() || f.finished) {
                            finishBandFlight(f)
                        } else {
                            val timeout = Runnable {
                                pendingRenderedOrigin.compareAndSet(f, null)
                                f.texDone = true
                                finishBandFlight(f)
                            }
                            f.timeout = timeout
                            mainHandler.postDelayed(timeout, BAND_TEX_UPDATE_TIMEOUT_MS)
                        }
                    } else {
                        finishBandFlight(f)
                    }
                }
            }
        }
    }

    private var mirrorText = ""
    private var mirrorSelection = 0
    private var mirrorAnchor = 0
    /** Texts recently reported to the host; used to drop stale Compose echoes. */
    private val emittedTexts = ArrayDeque<WeakReference<String>>()
    private var dictationPreview = ""
    private var lastLanguage = ""
    @Volatile
    private var lastPath: String? = null
    private val prefs = context.getSharedPreferences("vibecodium", Context.MODE_PRIVATE)
    private var downX = 0f
    private var downY = 0f
    private var lastMotionY = 0f
    private var activePointerId = android.view.MotionEvent.INVALID_POINTER_ID
    private var dragged = false
    private var selecting = false
    private var selectingDrag = false
    private var longPressWordStart = -1
    private var longPressWordEnd = -1
    /** Property row whose menu opens when the long-press finger lifts. */
    private var pendingPropertyMenu = -1
    private var lastTapTime = 0L
    private var lastTapX = 0f
    private var lastTapY = 0f
    private var layoutRowHeight = (22f * resources.displayMetrics.density).roundToInt().toFloat()
    private var layoutTop = 0f
    /** Top offset and height of every logical line, including heading rows. */
    private var layoutTops = FloatArray(0)
    private var layoutHeights = FloatArray(0)
    private var startHandle: PointF? = null
    private var endHandle: PointF? = null
    private var insertionHandle: PointF? = null
    /** Native scroll value that [startHandle]/[endHandle]/[insertionHandle] were computed for. */
    private var handlesScrollY = 0f
    private var handleSize = 24f * resources.displayMetrics.density
    private var handleRowHeight = (22f * resources.displayMetrics.density).roundToInt().toFloat()
    private var draggingHandle = -1
    private var dragOffsetX = 0f
    private var dragOffsetY = 0f
    private var dragLastX = 0f
    private var dragMirrorOffsetX = 0f
    private var dragRowHeight = 0f
    private var dragLockedRowTop = 0f
    private var dragLockedRowBottom = 0f
    private var dragHasLockedRow = false
    private var selectionToolbarVisible = false
    private var onSelectionToolbarChange: ((SelectionToolbarState?) -> Unit)? = null
    private var magnifier: Magnifier? = null
    private val hideInsertionRunnable = Runnable { applyInsertionHandleVisible(false) }
    private val resetCopiedCode = Runnable { requestRender() }
    private var bottomInset = -1f
    private var topInset = -1f
    private var inPreview = false
    /** Type size the core holds; `MIN_VALUE` forces the first send. */
    private var editorFontDp = Float.MIN_VALUE
    private var editorLineDp = Float.MIN_VALUE
    /** Fenced-code size the core holds; `MIN_VALUE` forces the first send. */
    private var codeFontDp = Float.MIN_VALUE
    private var fontRequestInFlight = false
    /** Faces the core holds; `null` forces the first send. */
    private var textFace: EditorFontFace? = null
    private var codeFace: EditorFontFace? = null
    private var faceRequestInFlight = false
    /** Heading styles the core holds; `null` forces the first send. */
    private var headingStyles: HeadingsSettings? = null
    /** Whether the core tints the caret line; matches the settings default. */
    private var highlightCurrentLine = true
    /** Whether the gutter wash follows every wrapped row; off by default. */
    private var gutterWrappedLineHighlight = false
    /** Whether line numbers are painted on the left; false for compact previews. */
    private var showGutter = true
    private var onHistoryChanged: ((Boolean, Boolean) -> Unit)? = null
    private var reportedCanUndo = false
    private var reportedCanRedo = false
    private var caretVisible = true
    private val caretRectBuf = FloatArray(4)
    private val caretColorBuf = IntArray(1)
    private val caretOverlay = CaretOverlayView(context).apply {
        isClickable = false
        isFocusable = false
    }

    /**
     * Draws the blinking caret bar on the GPU above the editor texture so each
     * 500 ms blink tick updates a single rectangle instead of repainting the
     * entire 3x viewport CPU band.
     */
    private inner class CaretOverlayView(context: Context) : View(context) {
        private val paint = Paint()
        var blinkOn = true
        var present = false
        var caretX = 0f
        var caretDocY = 0f
        var caretW = 0f
        var caretH = 0f
        var screenY = 0f

        override fun onDraw(canvas: Canvas) {
            if (!blinkOn || !present || readOnly || inPreview || !this@NativeEditorView.isFocused || selectionNonEmpty()) {
                return
            }
            if (caretW <= 0f || caretH <= 0f) return
            val y = screenY
            if (y + caretH < 0f || y > height.toFloat()) return
            // Match Rust rect(): floor start, ceil end.
            val x0 = kotlin.math.floor(caretX)
            val y0 = kotlin.math.floor(y)
            val x1 = kotlin.math.ceil(caretX + caretW)
            val y1 = kotlin.math.ceil(y + caretH)
            canvas.drawRect(x0, y0, x1, y1, paint)
        }

        fun setColor(argb: Int) {
            paint.color = argb
        }
    }

    private fun updateCaretOverlayScreenY() {
        val displayScroll = rebaseDisplayScroll ?: knownScroll
        val nextY = caretOverlay.caretDocY - displayScroll + overscroll
        if (nextY != caretOverlay.screenY) {
            caretOverlay.screenY = nextY
            if (caretOverlay.present && caretOverlay.blinkOn) {
                caretOverlay.invalidate()
            }
        }
    }

    private fun syncCaretOverlay() {
        val present = runCatching {
            CoreBridge.nativeEditorCaretRect(surfaceId, caretRectBuf, caretColorBuf)
        }.getOrDefault(false)
        val prevPresent = caretOverlay.present
        val prevX = caretOverlay.caretX
        val prevDocY = caretOverlay.caretDocY
        val prevW = caretOverlay.caretW
        val prevH = caretOverlay.caretH
        caretOverlay.present = present
        if (present) {
            caretOverlay.caretX = caretRectBuf[0]
            caretOverlay.caretDocY = caretRectBuf[1]
            caretOverlay.caretW = caretRectBuf[2]
            caretOverlay.caretH = caretRectBuf[3]
            caretOverlay.setColor(caretColorBuf[0])
            val displayScroll = rebaseDisplayScroll ?: knownScroll
            caretOverlay.screenY = caretOverlay.caretDocY - displayScroll + overscroll
        }
        if (present != prevPresent || prevX != caretOverlay.caretX ||
            prevDocY != caretOverlay.caretDocY || prevW != caretOverlay.caretW ||
            prevH != caretOverlay.caretH
        ) {
            caretOverlay.invalidate()
        }
    }

    private val caretBlink = object : Runnable {
        override fun run() {
            if ((!isFocused && !inPreview) || selectionNonEmpty()) {
                applyCaretVisible(true)
                return
            }
            applyCaretVisible(!caretVisible)
            postDelayed(this, 500L)
        }
    }
    private val scroller = FlingScroller()
    private val flingMomentum = FlingMomentum()
    private var flingDirection = 0f
    private val saveAfterFling = Runnable { postRenderTask { saveViewport() } }
    @Volatile private var flinging = false
    private val edgeOverscroll = EdgeOverscroll()
    /** Visual edge stretch in pixels: positive pushes the text down at the top. */
    private var overscroll = 0f
    private var overscrollVelocity = 0f
    private var settling = false
    private var settleLastNanos = 0L
    private val settleFrame = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!settling) return
            if (settleLastNanos == 0L) {
                settleLastNanos = frameTimeNanos
                postFrame(this)
                return
            }
            val dt = ((frameTimeNanos - settleLastNanos) / 1_000_000_000f).coerceIn(0f, 0.05f)
            settleLastNanos = frameTimeNanos
            val damping = 2f * OVERSCROLL_DAMPING_RATIO * kotlin.math.sqrt(OVERSCROLL_STIFFNESS)
            overscrollVelocity +=
                (-OVERSCROLL_STIFFNESS * overscroll - damping * overscrollVelocity) * dt
            val viewportH = safeViewportHeight()
            val maxStretch = rubberBandOffset(
                viewportH * OVERSCROLL_PULL_RANGE_VIEWPORTS,
                viewportH,
            )
            val prevOverscroll = overscroll
            val next = overscroll + overscrollVelocity * dt
            if (prevOverscroll != 0f && (next == 0f || (next < 0f) != (prevOverscroll < 0f))) {
                // Never cross zero into the opposite edge's stretch sign.
                overscroll = 0f
                overscrollVelocity = 0f
                settling = false
                applyScrollTranslation()
                saveViewport()
                helper.invalidateRoot()
                return
            }
            if (next > maxStretch) {
                overscroll = maxStretch
                if (overscrollVelocity > 0f) overscrollVelocity = 0f
            } else if (next < -maxStretch) {
                overscroll = -maxStretch
                if (overscrollVelocity < 0f) overscrollVelocity = 0f
            } else {
                overscroll = next
            }
            if (kotlin.math.abs(overscroll) < 0.5f && kotlin.math.abs(overscrollVelocity) < 24f) {
                overscroll = 0f
                overscrollVelocity = 0f
                settling = false
                applyScrollTranslation()
                saveViewport()
                helper.invalidateRoot()
                return
            }
            applyScrollTranslation()
            postFrame(this)
        }
    }
    private var velocityTracker: VelocityTracker? = null
    @Volatile private var scrollMaxY = 0f
    private var dragStartScroll = 0f
    private var onScrollChanged: ((Float, Float, Boolean) -> Unit)? = null
    private var onCaretPlaced: (() -> Unit)? = null
    private var onEditorTap: (() -> Unit)? = null
    /** A Compose property cell owns the text input; keep the note anchored. */
    @Volatile private var propertyEditingActive = false
    /**
     * Runs once a newly switched tab's first frame is on screen. Callers keep
     * their drawer or popup over the editor until then; otherwise the previous
     * note shows for the frames between the switch and the new render.
     */
    private var onTabFrameShown: ((String) -> Unit)? = null
    /** Path whose first painted frame should notify [onTabFrameShown]. */
    @Volatile private var pendingShownPath: String? = null
    /** Set once the new tab's state is applied; promoted to [pendingShownArmed] after render completes. */
    @Volatile private var pendingShownReady = false
    /** Armed right after the new tab's render finishes so stale frames never fire [onTabFrameShown]. */
    @Volatile private var pendingShownArmed = false
    @Volatile private var knownScroll = 0f
    /** Horizontal pan of a table wider than the viewport. */
    private var knownScrollX = 0f
    private var tableScrollMaxX = 0f
    private var tableScrollX = 0f
    private var tableDragStartX = 0f
    @Volatile
    private var pendingTableScrollDirty = false
    @Volatile
    private var pendingTableScrollY = 0f
    @Volatile
    private var pendingTableScrollX = 0f
    private var tableDragX = false
    private var downScrollX = 0f
    private var tablePanSession = 0
    private var tablePanReady = false
    private var tablePanHidePending = false
    private var tablePanHideGeneration = 0
    private val tablePanView = TablePanOverlayView(context).apply {
        visibility = View.GONE
        isClickable = false
        isFocusable = false
    }

    private data class TabSnapshotKey(
        val path: String,
        val textLen: Int,
        val textHash: Int,
        val language: String,
        val preview: Boolean,
        val scrollY: Int,
        val width: Int,
        val height: Int,
        val bgColor: Int,
        val fontDp: Float,
        val codeFontDp: Float,
        val textFace: EditorFontFace?,
        val codeFace: EditorFontFace?,
        val headings: HeadingsSettings?,
        val highlightCurrentLine: Boolean,
        val gutterWrappedLineHighlight: Boolean,
        val propertiesCollapsed: Boolean?,
    )

    private class TabSnapshotOverlayView(context: Context) : View(context) {
        var bitmap: Bitmap? = null

        override fun onDraw(canvas: Canvas) {
            val bmp = bitmap ?: return
            if (!bmp.isRecycled) {
                canvas.drawBitmap(bmp, 0f, 0f, null)
            }
        }
    }

    private val tabSnapshotView = TabSnapshotOverlayView(context).apply {
        visibility = View.GONE
        isClickable = false
        isFocusable = false
    }
    private val tabSnapshots = LinkedHashMap<TabSnapshotKey, Bitmap>(8, 0.75f, true)
    private var lastPropertiesCollapsed: Boolean? = null
    @Volatile private var snapshotHidePath: String? = null
    private val pendingRecycleSnapshots = mutableListOf<Bitmap>()
    private var coldStartSnapshot: ColdStartEditorSnapshot.Loaded? = null
    private var coldStartPendingCheck = false
    private var coldStartConsumed = false
    @Volatile private var liveFrameReady = false

    private fun tabSnapshotKeyFor(
        path: String,
        text: String,
        language: String,
        preview: Boolean,
        scrollY: Int,
        propertiesCollapsed: Boolean?,
    ): TabSnapshotKey = TabSnapshotKey(
        path = path,
        textLen = text.length,
        textHash = text.hashCode(),
        language = language,
        preview = preview,
        scrollY = scrollY,
        width = width,
        height = height,
        bgColor = editorBackgroundColor,
        fontDp = editorFontDp,
        codeFontDp = codeFontDp,
        textFace = textFace,
        codeFace = codeFace,
        headings = headingStyles,
        highlightCurrentLine = highlightCurrentLine,
        gutterWrappedLineHighlight = gutterWrappedLineHighlight,
        propertiesCollapsed = propertiesCollapsed,
    )

    private fun captureViewportBitmap(): Bitmap? {
        if (!isSurfaceAttached() || readOnly) return null
        if (tabSnapshotView.visibility == View.VISIBLE || tableDragX) return null
        if (width <= 0 || height <= 0) return null
        val full = textureView.bitmap ?: return null
        val fw = full.width
        val fh = full.height
        val visW = width.coerceAtMost(fw)
        val visH = height.coerceAtMost(fh)
        // `textureView` is laid out at `top = -bandMargin`, so parent y=0 maps
        // to `-(top + translationY)` inside the band bitmap.
        val srcTop = (-(textureView.top + textureView.translationY))
            .roundToInt()
            .coerceIn(0, (fh - visH).coerceAtLeast(0))
        return runCatching {
            if (srcTop == 0 && visW == fw && visH == fh) {
                full
            } else {
                Bitmap.createBitmap(full, 0, srcTop, visW, visH).also {
                    if (it !== full) full.recycle()
                }
            }
        }.getOrElse {
            full.recycle()
            null
        }
    }

    /** Captures the currently displayed viewport into the LRU cache so returning
     *  to this tab from the dropdown can close the menu in a single frame. */
    fun captureCurrentTabSnapshot() {
        val path = lastPath ?: return
        if (path.isEmpty()) return
        val key = tabSnapshotKeyFor(
            path = path,
            text = mirrorText,
            language = lastLanguage,
            preview = inPreview,
            scrollY = knownScroll.roundToInt(),
            propertiesCollapsed = lastPropertiesCollapsed,
        )
        if (tabSnapshots.containsKey(key)) {
            // Touch LRU order.
            tabSnapshots[key]
            return
        }
        val cropped = captureViewportBitmap() ?: return
        tabSnapshots[key] = cropped
        val iter = tabSnapshots.entries.iterator()
        while (tabSnapshots.size > TAB_SNAPSHOT_MAX_ENTRIES && iter.hasNext()) {
            val evicted = iter.next().value
            iter.remove()
            if (evicted === tabSnapshotView.bitmap) {
                pendingRecycleSnapshots.add(evicted)
            } else if (!evicted.isRecycled) {
                evicted.recycle()
            }
        }
    }

    /** Persists the current viewport bitmap to `cacheDir` so the next cold start
     *  can show the active note on the first shell frame. */
    fun saveColdStartSnapshot(vaultKey: String) {
        if (vaultKey.isEmpty() || !liveFrameReady) return
        val path = lastPath ?: return
        if (path.isEmpty() || mirrorText.isEmpty()) return
        val cropped = captureViewportBitmap() ?: return
        val meta = ColdStartEditorSnapshot.Meta(
            vaultKey = vaultKey,
            path = path,
            textLen = mirrorText.length,
            textHash = mirrorText.hashCode(),
            language = lastLanguage,
            preview = inPreview,
            scrollY = knownScroll.roundToInt(),
            width = cropped.width,
            height = cropped.height,
            bgColor = editorBackgroundColor,
            fontDp = editorFontDp,
            codeFontDp = codeFontDp,
            textFace = textFace?.nativeValue?.toString().orEmpty(),
            codeFace = codeFace?.nativeValue?.toString().orEmpty(),
            highlightCurrentLine = highlightCurrentLine,
            gutterWrappedLineHighlight = gutterWrappedLineHighlight,
            propertiesCollapsed = lastPropertiesCollapsed?.toString() ?: "null",
            headingsHash = headingStyles?.hashCode() ?: 0,
        )
        ColdStartEditorSnapshot.saveAsync(context, cropped, meta)
    }

    /** Supplies a preloaded disk snapshot for the initial cold-start document. */
    fun setColdStartSnapshot(loaded: ColdStartEditorSnapshot.Loaded?) {
        if (loaded == null) return
        if (coldStartConsumed || readOnly) {
            if (!loaded.bitmap.isRecycled) loaded.bitmap.recycle()
            return
        }
        coldStartSnapshot?.bitmap?.let { if (it !== loaded.bitmap && !it.isRecycled) it.recycle() }
        coldStartSnapshot = loaded
        maybeApplyColdStartSnapshot()
    }

    private fun discardColdStartSnapshot() {
        val stale = coldStartSnapshot ?: return
        coldStartSnapshot = null
        if (stale.bitmap === tabSnapshotView.bitmap) {
            pendingRecycleSnapshots.add(stale.bitmap)
        } else if (!stale.bitmap.isRecycled) {
            stale.bitmap.recycle()
        }
    }

    private fun maybeApplyColdStartSnapshot() {
        if (!coldStartPendingCheck || coldStartConsumed || readOnly) return
        val loaded = coldStartSnapshot ?: return
        if (width <= 0 || height <= 0) return
        val path = lastPath ?: return
        if (path.isEmpty()) return
        coldStartPendingCheck = false
        coldStartConsumed = true
        val m = loaded.meta
        val matches = m.path == path &&
            m.textLen == mirrorText.length &&
            m.textHash == mirrorText.hashCode() &&
            m.language == lastLanguage &&
            m.preview == inPreview &&
            m.scrollY == knownScroll.roundToInt() &&
            m.width == width &&
            m.height == height &&
            m.bgColor == editorBackgroundColor &&
            m.fontDp == editorFontDp &&
            m.codeFontDp == codeFontDp &&
            m.textFace == textFace?.nativeValue?.toString().orEmpty() &&
            m.codeFace == codeFace?.nativeValue?.toString().orEmpty() &&
            m.highlightCurrentLine == highlightCurrentLine &&
            m.gutterWrappedLineHighlight == gutterWrappedLineHighlight &&
            m.propertiesCollapsed == (lastPropertiesCollapsed?.toString() ?: "null") &&
            m.headingsHash == (headingStyles?.hashCode() ?: 0) &&
            !loaded.bitmap.isRecycled
        if (!matches) {
            discardColdStartSnapshot()
            return
        }
        coldStartSnapshot = null
        pendingRecycleSnapshots.add(loaded.bitmap)
        tabSnapshotView.bitmap = loaded.bitmap
        tabSnapshotView.visibility = View.VISIBLE
        tabSnapshotView.invalidate()
        snapshotHidePath = path
    }

    /** Displays a cached 1:1 viewport snapshot for the target tab immediately if
     *  all visual inputs match; returns true when the menu can dismiss right away. */
    fun showTabSnapshotIfCached(
        text: String,
        language: String?,
        preview: Boolean,
        path: String,
        propertiesCollapsed: Boolean?,
    ): Boolean {
        if (readOnly || !isSurfaceAttached() || width <= 0 || height <= 0) return false
        val scrollY = (loadViewport(path)?.first ?: 0f).roundToInt()
        val key = tabSnapshotKeyFor(
            path = path,
            text = text,
            language = language.orEmpty(),
            preview = preview,
            scrollY = scrollY,
            propertiesCollapsed = propertiesCollapsed,
        )
        val bmp = tabSnapshots[key] ?: return false
        if (bmp.isRecycled) {
            tabSnapshots.remove(key)
            return false
        }
        tabSnapshotView.bitmap = bmp
        tabSnapshotView.visibility = View.VISIBLE
        tabSnapshotView.invalidate()
        snapshotHidePath = path
        return true
    }

    private fun clearTabSnapshotOverlay(onlyPath: String? = null) {
        if (onlyPath != null && snapshotHidePath != null && snapshotHidePath != onlyPath) return
        snapshotHidePath = null
        if (tabSnapshotView.visibility != View.GONE || tabSnapshotView.bitmap != null) {
            val old = tabSnapshotView.bitmap
            tabSnapshotView.bitmap = null
            tabSnapshotView.visibility = View.GONE
            tabSnapshotView.invalidate()
            if (old != null && pendingRecycleSnapshots.remove(old) && !old.isRecycled) {
                old.recycle()
            }
        }
    }

    private fun recycleAllTabSnapshots() {
        discardColdStartSnapshot()
        clearTabSnapshotOverlay()
        for (bmp in tabSnapshots.values) {
            if (!bmp.isRecycled) bmp.recycle()
        }
        tabSnapshots.clear()
        for (bmp in pendingRecycleSnapshots) {
            if (!bmp.isRecycled) bmp.recycle()
        }
        pendingRecycleSnapshots.clear()
    }

    /**
     * Draws a pre-rasterized wide table strip on the GPU during horizontal drag
     * so panning stays locked to display refresh instead of repainting the full
     * 3x viewport CPU band on every move.
     */
    private class TablePanOverlayView(context: Context) : View(context) {
        var strip: Bitmap? = null
        var btn: Bitmap? = null
        var gutter = 0f
        var visTop = 0f
        var stripH = 0f
        var indent = 0f
        var scrollX = 0f
        var btnX = 0f
        var btnY = 0f

        override fun onDraw(canvas: Canvas) {
            val bmp = strip ?: return
            if (bmp.isRecycled) return
            canvas.save()
            canvas.clipRect(gutter, visTop, width.toFloat(), visTop + stripH)
            canvas.drawBitmap(bmp, (gutter + indent - scrollX).roundToInt().toFloat(), visTop, null)
            val b = btn
            if (b != null && !b.isRecycled) {
                canvas.drawBitmap(b, btnX.roundToInt().toFloat(), btnY.roundToInt().toFloat(), null)
            }
            canvas.restore()
        }
    }

    private fun clearTablePanStrip() {
        tablePanReady = false
        tablePanHidePending = false
        tablePanView.visibility = View.GONE
        val oldStrip = tablePanView.strip
        val oldBtn = tablePanView.btn
        tablePanView.strip = null
        tablePanView.btn = null
        if (oldStrip != null && !oldStrip.isRecycled) oldStrip.recycle()
        if (oldBtn != null && !oldBtn.isRecycled) oldBtn.recycle()
    }

    private fun prepareTablePanStrip(y: Float, session: Int, scrollForRust: Float) {
        postRenderTask {
            if (!isSurfaceAttached() || session != tablePanSession) return@postRenderTask
            if (pendingTableScrollDirty) {
                pendingTableScrollDirty = false
                CoreBridge.nativeEditorSetTableScroll(surfaceId, pendingTableScrollY, pendingTableScrollX)
            }
            CoreBridge.nativeEditorSetScroll(surfaceId, scrollForRust, knownScrollX)
            val packed = runCatching {
                CoreBridge.nativeEditorRenderTableStrip(surfaceId, y)
            }.getOrNull() ?: return@postRenderTask
            val stripPixels = packed.getOrNull(0) as? IntArray ?: return@postRenderTask
            val meta = packed.getOrNull(1) as? FloatArray ?: return@postRenderTask
            if (meta.size < 11) return@postRenderTask
            val stripW = meta[0].roundToInt()
            val stripH = meta[1].roundToInt()
            if (stripW <= 0 || stripH <= 0 || stripPixels.size < stripW * stripH) return@postRenderTask
            val stripBmp = Bitmap.createBitmap(stripPixels, stripW, stripH, Bitmap.Config.ARGB_8888)
            val btnPixels = packed.getOrNull(2) as? IntArray
            val btnW = meta[9].roundToInt()
            val btnH = meta[10].roundToInt()
            val btnBmp = if (btnPixels != null && btnW > 0 && btnH > 0 && btnPixels.size >= btnW * btnH) {
                Bitmap.createBitmap(btnPixels, btnW, btnH, Bitmap.Config.ARGB_8888)
            } else {
                null
            }
            mainHandler.post {
                if (session != tablePanSession || !isSurfaceAttached() || (!tableDragX && dragged)) {
                    stripBmp.recycle()
                    btnBmp?.recycle()
                    return@post
                }
                val oldStrip = tablePanView.strip
                val oldBtn = tablePanView.btn
                tablePanView.strip = stripBmp
                tablePanView.btn = btnBmp
                tablePanView.visTop = meta[2]
                tablePanView.gutter = meta[3]
                tablePanView.indent = meta[4]
                tablePanView.stripH = stripH.toFloat()
                tablePanView.btnX = meta[7]
                tablePanView.btnY = meta[8]
                tablePanView.scrollX = tableScrollX.roundToInt().toFloat()
                tablePanReady = true
                if (tableDragX) {
                    tablePanView.visibility = View.VISIBLE
                    tablePanView.invalidate()
                }
                if (oldStrip != null && !oldStrip.isRecycled) oldStrip.recycle()
                if (oldBtn != null && !oldBtn.isRecycled) oldBtn.recycle()
            }
        }
    }

    private var wasHidden = false
    private val flingRunnable = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!flinging) return
            val more = scroller.computeScrollOffset(frameTimeNanos)
            val rawY = scroller.currY
            val clampedY = rawY.coerceIn(0f, scrollMaxY)
            val currentY = clampedY.roundToInt().toFloat()
            val overhang = rawY - clampedY
            val atEdge = overhang != 0f
            overscroll = if (atEdge) -rubberBandOffset(overhang, safeViewportHeight()) else 0f
            knownScroll = currentY
            applyScrollTranslation()
            onScrollChanged?.invoke(currentY, scrollMaxY, true)
            scrollbarOverlay.update(currentY, scrollMaxY)
            checkBandRender(currentY)
            if (atEdge) {
                // Hand the overhang to the spring right away. The platform's
                // overfling spline would keep the content drifting along the
                // edge for hundreds of milliseconds, which reads as a slow,
                // mushy bounce. The fling speed becomes the spring impulse.
                flinging = false
                val edgeVelocity = scroller.currVelocity
                scroller.abortAnimation()
                val bounceDirection = if (rawY < 0f) 1f else -1f
                postRenderTask {
                    CoreBridge.nativeEditorSetScroll(surfaceId, currentY, knownScrollX)
                }
                startSettle(bounceDirection * edgeVelocity * OVERSCROLL_FLING_BOUNCE)
                mainHandler.post {
                    resumeCaretBlink()
                    removeCallbacks(saveAfterFling)
                    postDelayed(saveAfterFling, 400L)
                    postDelayed({ helper.invalidateRoot() }, 100L)
                }
                return
            }
            if (more && !scroller.isFinished) {
                postFrame(this)
            } else {
                flinging = false
                val settledScroll = knownScroll
                postRenderTask {
                    CoreBridge.nativeEditorSetScroll(surfaceId, settledScroll, knownScrollX)
                }
                checkBandRender(knownScroll)
                if (overscroll != 0f) startSettle(0f)
                mainHandler.post {
                    resumeCaretBlink()
                    removeCallbacks(saveAfterFling)
                    postDelayed(saveAfterFling, 400L)
                    postDelayed({ helper.invalidateRoot() }, 100L)
                }
            }
        }
    }
    private var composingStart = -1
    private var composingEnd = -1
    private var lineStarts = intArrayOf(0)
    private val longPress = Runnable {
        if (!dragged) {
            val contextRaw =
                CoreBridge.nativeEditorPropertyContext(surfaceId, downX, downY) ?: ""
            if (contextRaw.isNotEmpty()) {
                val index = runCatching {
                    JSONObject(contextRaw).optInt("index", -1)
                }.getOrDefault(-1)
                if (index >= 0) {
                    pendingPropertyMenu = index
                    return@Runnable
                }
            }
            draggingHandle = -1
            dismissMagnifier()
            selecting = true
            selectingDrag = false
            CoreBridge.nativeEditorSetScroll(surfaceId, knownScroll, knownScrollX)
            CoreBridge.nativeEditorSelectWord(surfaceId, downX, downY)
            syncFromNative(notify = true)
            syncScrollFromNative()
            longPressWordStart = minOf(mirrorAnchor, mirrorSelection)
            longPressWordEnd = maxOf(mirrorAnchor, mirrorSelection)
            requestRender()
            helper.invalidateRoot()
            showActionsForSelection()
        }
    }

    private fun updateMagnifier(sourceX: Float, sourceY: Float) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            try {
                if (magnifier == null) {
                    magnifier = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        Magnifier.Builder(this)
                            .setSize(
                                (110f * resources.displayMetrics.density).roundToInt(),
                                (48f * resources.displayMetrics.density).roundToInt(),
                            )
                            .setCornerRadius(24f * resources.displayMetrics.density)
                            .setInitialZoom(1.25f)
                            .build()
                    } else {
                        Magnifier(this)
                    }
                }
                magnifier?.show(sourceX.coerceIn(0f, width.toFloat()), sourceY.coerceIn(0f, height.toFloat()))
            } catch (_: Throwable) {
            }
        }
    }

    private fun dismissMagnifier() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            try {
                magnifier?.dismiss()
            } catch (_: Throwable) {
            }
        }
    }

    private data class A11yPropertyRow(
        val index: Int,
        val lineStart: Int,
        val lineEnd: Int,
        val label: String,
        val key: String,
        val type: String,
        val checked: Boolean,
    )

    private var a11yRows: List<A11yPropertyRow> = emptyList()
    private var a11yHeading = false
    private var a11yLoaded = false

    /** Property fields for accessibility; raw YAML never reaches TalkBack. */
    private fun loadA11yProperties() {
        if (a11yLoaded) return
        a11yLoaded = true
        val raw = runCatching {
            CoreBridge.nativeEditorPropertyAccessibility(surfaceId)
        }.getOrNull() ?: return
        if (raw.isEmpty()) {
            a11yRows = emptyList()
            a11yHeading = false
            return
        }
        val root = runCatching { JSONObject(raw) }.getOrNull() ?: return
        a11yHeading = root.optBoolean("heading", false)
        val array = root.optJSONArray("properties") ?: JSONArray()
        a11yRows = List(array.length()) { index ->
            val value = array.getJSONObject(index)
            A11yPropertyRow(
                index = value.optInt("index", index),
                lineStart = value.optInt("lineStart", 0),
                lineEnd = value.optInt("lineEnd", 0),
                label = value.optString("label"),
                key = value.optString("key"),
                type = value.optString("type", "text"),
                checked = value.optBoolean("checked", false),
            )
        }
    }

    private fun a11yPropertyAt(line: Int): A11yPropertyRow? =
        a11yRows.firstOrNull { line in it.lineStart..it.lineEnd }

    private val helper: ExploreByTouchHelper by lazy {
        object : ExploreByTouchHelper(this) {
            private fun lineText(index: Int): String {
                if (index !in lineStarts.indices) return ""
                loadA11yProperties()
                a11yPropertyAt(index)?.let { property ->
                    return if (index == property.lineStart) property.label else ""
                }
                if (index == 0 && a11yHeading) return "Properties"
                val start = lineStarts[index].coerceIn(0, mirrorText.length)
                val end = if (index + 1 < lineStarts.size) {
                    (lineStarts[index + 1] - 1).coerceIn(start, mirrorText.length)
                } else {
                    mirrorText.length
                }
                return mirrorText.substring(start, end)
            }

            override fun getVirtualViewAt(x: Float, y: Float): Int {
                refreshLayoutInfo()
                val scroll = CoreBridge.nativeEditorScroll(surfaceId)
                val line = lineAtY(y + scroll - layoutTop)
                if (line < 0) return View.NO_ID
                a11yLoaded = false
                loadA11yProperties()
                return a11yPropertyAt(line)?.lineStart ?: line
            }

            override fun getVisibleVirtualViews(virtualViewIds: MutableList<Int>) {
                if (mirrorText.isEmpty()) return
                refreshLayoutInfo()
                a11yLoaded = false
                loadA11yProperties()
                val scroll = CoreBridge.nativeEditorScroll(surfaceId)
                val top = scroll - layoutTop
                val bottom = top + height
                val firstLine = lineAtY(top).let { if (it >= 0) it else 0 }
                for (index in firstLine until lineStarts.size) {
                    val lineTop = layoutTops.getOrElse(index) { bottom + 1f }
                    if (lineTop > bottom) break
                    val property = a11yPropertyAt(index)
                    if (property != null && index != property.lineStart) continue
                    virtualViewIds.add(index)
                }
            }

            override fun onPopulateNodeForVirtualView(
                virtualViewId: Int,
                node: AccessibilityNodeInfoCompat,
            ) {
                if (virtualViewId !in lineStarts.indices) {
                    node.contentDescription = ""
                    node.setBoundsInParent(Rect(0, 0, 1, 1))
                    return
                }
                refreshLayoutInfo()
                a11yLoaded = false
                loadA11yProperties()
                val property = a11yPropertyAt(virtualViewId)
                val heading = virtualViewId == 0 && a11yHeading && property == null
                val text = if (property != null) {
                    property.label
                } else if (heading) {
                    "Properties"
                } else {
                    lineText(virtualViewId)
                }
                node.text = text
                node.contentDescription = when {
                    property != null -> "Property ${property.label}"
                    heading -> "Properties, ${if (CoreBridge.nativeEditorPropertiesCollapsed(surfaceId)) "collapsed" else "expanded"}"
                    else -> "Line ${virtualViewId + 1}: $text"
                }
                node.isFocusable = true
                node.isClickable = true
                node.isEnabled = true
                node.addAction(AccessibilityNodeInfoCompat.ACTION_CLICK)
                val scroll = CoreBridge.nativeEditorScroll(surfaceId)
                val top = (lineTop(virtualViewId) - scroll).toInt()
                val lineHeight = linePixelHeight(virtualViewId).toInt()
                node.setBoundsInParent(Rect(0, top, width, top + lineHeight))
            }

            override fun onPerformActionForVirtualView(
                virtualViewId: Int,
                action: Int,
                arguments: Bundle?,
            ): Boolean {
                if (action != AccessibilityNodeInfoCompat.ACTION_CLICK) return false
                if (virtualViewId !in lineStarts.indices) return false
                refreshLayoutInfo()
                a11yLoaded = false
                loadA11yProperties()
                val property = a11yPropertyAt(virtualViewId)
                if (property != null) {
                    if (readOnly) return false
                    if (property.type == "checkbox") {
                        CoreBridge.nativeEditorApplyProperty(
                            surfaceId,
                            property.index,
                            property.key,
                            (!property.checked).toString(),
                        )
                        afterPropertyMutation()
                    } else {
                        propertyInline(property.index, "value")?.let { payload ->
                            onPropertyInline?.invoke(payload)
                        }
                    }
                    invalidateRoot()
                    return true
                }
                if (virtualViewId == 0 && a11yHeading) {
                    val collapsed =
                        !CoreBridge.nativeEditorPropertiesCollapsed(surfaceId)
                    CoreBridge.nativeEditorSetPropertiesCollapsed(surfaceId, collapsed)
                    onPropertiesCollapsedChanged?.invoke(collapsed)
                    refreshLayoutInfo()
                    syncScrollFromNative()
                    requestRender()
                    invalidateRoot()
                    return true
                }
                val scroll = CoreBridge.nativeEditorScroll(surfaceId)
                val y = lineTop(virtualViewId) - scroll + linePixelHeight(virtualViewId) / 2f
                CoreBridge.nativeEditorSelectAt(surfaceId, 0f, y, false)
                syncFromNative(notify = true)
                syncScrollFromNative()
                requestFocus()
                val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
                imm?.showSoftInput(this@NativeEditorView, InputMethodManager.SHOW_IMPLICIT)
                requestRender()
                return true
            }
        }
    }

    init {
        textureView.isOpaque = true
        addView(caretOverlay, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(tablePanView, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(tabSnapshotView, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        ViewCompat.setAccessibilityDelegate(this, helper)
        bottomInset = idleBottomInsetPx
        if (readOnly) {
            isFocusable = false
            isFocusableInTouchMode = false
        }
    }

    fun setOnScrollChanged(listener: ((Float, Float, Boolean) -> Unit)?) {
        if (onScrollChanged === listener) return
        onScrollChanged = listener
        if (listener != null) {
            listener.invoke(knownScroll, scrollMaxY, false)
        }
    }

    fun setOnTabFrameShown(listener: ((String) -> Unit)?) {
        onTabFrameShown = listener
    }

    fun setBottomInset(inset: Float) {
        val next = inset.coerceAtLeast(0f)
        if (kotlin.math.abs(next - bottomInset) < 0.5f) return
        val wasIncreased = next > bottomInset + 10f
        // When the keyboard animates away, Compose replaces the shrinking IME
        // inset with the idle (navigation-bar) inset. That value is larger than
        // the last few animation frames but the keyboard is no longer visible,
        // so this is not an opening: do not scroll back to the caret.
        val imeVisibleNow = ViewCompat.getRootWindowInsets(this)
            ?.isVisible(WindowInsetsCompat.Type.ime()) == true
        val idleTransition = wasIncreased && !imeVisibleNow
        bottomInset = next
        postRenderTask {
            if (!isSurfaceAttached()) return@postRenderTask
            // While a property cell owns the input, the native caret must not
            // pull the note to its old position when the IME opens.
            val keepScroll = propertyEditingActive
            CoreBridge.nativeEditorSetBottomInset(surfaceId, next)
            if (idleTransition || keepScroll) {
                CoreBridge.nativeEditorSetScroll(surfaceId, knownScroll, knownScrollX)
            }
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: scrollMaxY
            val rustScroll = info?.optDouble("scroll", knownScroll.toDouble())?.toFloat() ?: knownScroll
            val nextScroll = if (wasIncreased && !idleTransition && !keepScroll) {
                rustScroll
            } else {
                knownScroll.coerceIn(0f, newMaxY)
            }
            mainHandler.post {
                val previousScroll = knownScroll
                val scrollChanged = nextScroll != knownScroll
                knownScroll = nextScroll
                scrollMaxY = newMaxY
                noteBandDirection(nextScroll)
                if (scrollChanged) {
                    // The IME animates over many frames. Keep the existing
                    // texture translated while it moves and only rebase when the
                    // band no longer covers the viewport, otherwise every frame
                    // would repaint and the text would flicker.
                    ensureBandCoversScroll(previousScroll)
                } else {
                    applyScrollTranslation()
                }
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
            }
        }
    }

    fun setTopInset(inset: Float) {
        val next = inset.coerceAtLeast(0f)
        if (kotlin.math.abs(next - topInset) < 0.5f) return
        topInset = next
        postRenderTask {
            if (!isSurfaceAttached()) return@postRenderTask
            CoreBridge.nativeEditorSetTopInset(surfaceId, next)
            mainHandler.post { syncScrollFromNative() }
        }
        requestRender()
    }

    fun setEditorPreview(preview: Boolean) {
        if (preview == inPreview) return
        inPreview = preview
        if (preview) dictationPreview = ""
        postRenderTask {
            CoreBridge.nativeEditorSetPreview(surfaceId, preview)
            if (preview) CoreBridge.nativeEditorSetDictationPreview(surfaceId, "")
        }
        stopFling()
        cancelOverscroll()
        recycleVelocity()
        hideSelectionToolbar()
        hideSelectionToolbar()
        if (preview) {
            applyInsertionHandleVisible(false)
            hideKeyboard()
            clearFocus()
        }
        applyCaretVisible(true)
        startCaretBlink()
        requestFullRender()
    }

    /**
     * Applies an editor type size. Metrics, wrap and scroll range are rewritten
     * once on the render thread; the visible band is re-rendered a single time
     * afterwards, so an ongoing scroll keeps its pre-rendered texture path.
     */
    fun setEditorFont(fontDp: Int, lineDp: Float) = setEditorFont(fontDp.toFloat(), lineDp)

    fun setEditorFont(fontDp: Float, lineDp: Float) {
        if (kotlin.math.abs(fontDp - editorFontDp) < 0.01f && kotlin.math.abs(lineDp - editorLineDp) < 0.01f) return
        if (fontRequestInFlight) return
        fontRequestInFlight = true
        editorFontDp = fontDp
        editorLineDp = lineDp
        postRenderTask {
            if (!isSurfaceAttached()) {
                // Keep the cached values: onSurfaceReady applies them before
                // the first frame after the surface attaches.
                mainHandler.post { fontRequestInFlight = false }
                return@postRenderTask
            }
            CoreBridge.nativeEditorSetFontSize(surfaceId, fontDp, lineDp)
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: 0f
            mainHandler.post {
                fontRequestInFlight = false
                scrollMaxY = maxOf(newMaxY, 0f)
                val target = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
                // Keep the old texture translated in place until the band in the
                // new metrics arrives, exactly like a programmatic scroll jump.
                invalidateBandGeneration()
                rebaseDisplayScroll = knownScroll
                rebaseOrigin = target
                scheduleBandRender(target, force = true)
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
                refreshLayoutInfo()
                syncHandles()
            }
        }
    }

    /**
     * Fenced-code size, independent from the body text. Code rows re-wrap, so
     * the scroll extent is refreshed like a body font change.
     */
    fun setEditorCodeFont(fontDp: Int) = setEditorCodeFont(fontDp.toFloat())

    fun setEditorCodeFont(fontDp: Float) {
        if (kotlin.math.abs(fontDp - codeFontDp) < 0.01f) return
        codeFontDp = fontDp
        postRenderTask {
            if (!isSurfaceAttached()) {
                // Applied from onSurfaceReady before the first frame.
                return@postRenderTask
            }
            CoreBridge.nativeEditorSetCodeFontSize(surfaceId, fontDp)
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: 0f
            mainHandler.post {
                scrollMaxY = maxOf(newMaxY, 0f)
                val target = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
                invalidateBandGeneration()
                rebaseDisplayScroll = knownScroll
                rebaseOrigin = target
                scheduleBandRender(target, force = true)
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
                refreshLayoutInfo()
                syncHandles()
            }
        }
    }

    /**
     * Pushes the text/code face choice. Like [setEditorFont] it can change the
     * wrap and the scroll extent, so the band is rebased after the core applies
     * it.
     */
    fun setEditorFonts(text: EditorFontFace, code: EditorFontFace) {
        if (text == textFace && code == codeFace) return
        if (faceRequestInFlight) return
        faceRequestInFlight = true
        textFace = text
        codeFace = code
        postRenderTask {
            if (!isSurfaceAttached()) {
                // Keep the cached faces: onSurfaceReady applies them before the
                // first frame after the surface attaches.
                mainHandler.post { faceRequestInFlight = false }
                return@postRenderTask
            }
            CoreBridge.nativeEditorSetFonts(surfaceId, text.nativeValue, code.nativeValue)
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: 0f
            mainHandler.post {
                faceRequestInFlight = false
                scrollMaxY = maxOf(newMaxY, 0f)
                val target = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
                invalidateBandGeneration()
                rebaseDisplayScroll = knownScroll
                rebaseOrigin = target
                scheduleBandRender(target, force = true)
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
                refreshLayoutInfo()
                syncHandles()
            }
        }
    }

    /**
     * Pushes the per-level heading styles. A size change alters the wrap and
     * the scroll extent, so the band is rebased afterwards like a font change.
     */
    fun setEditorHeadings(styles: HeadingsSettings) {
        if (styles == headingStyles) return
        headingStyles = styles
        val json = styles.toNativeJson()
        postRenderTask {
            if (!isSurfaceAttached()) {
                // Keep the cached styles: onSurfaceReady applies them before
                // the first frame after the surface attaches.
                return@postRenderTask
            }
            CoreBridge.nativeEditorSetHeadings(surfaceId, json)
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: 0f
            mainHandler.post {
                scrollMaxY = maxOf(newMaxY, 0f)
                val target = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
                invalidateBandGeneration()
                rebaseDisplayScroll = knownScroll
                rebaseOrigin = target
                scheduleBandRender(target, force = true)
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
                refreshLayoutInfo()
                syncHandles()
            }
        }
    }

    /**
     * Toggles the caret-line wash. It is paint-only state, so the visible band
     * is re-rendered a single time and the wrap is left alone.
     */
    fun setEditorCurrentLineHighlight(enabled: Boolean) {
        if (enabled == highlightCurrentLine) return
        highlightCurrentLine = enabled
        postRenderTask {
            CoreBridge.nativeEditorSetCurrentLineHighlight(surfaceId, enabled)
        }
        requestFullRender()
    }

    /**
     * Chooses between tinting only the caret row in the gutter or every visual
     * row of a wrapped line. Paint-only state, like the caret-line wash.
     */
    fun setEditorGutterWrappedLineHighlight(enabled: Boolean) {
        if (enabled == gutterWrappedLineHighlight) return
        gutterWrappedLineHighlight = enabled
        postRenderTask {
            CoreBridge.nativeEditorSetGutterWrappedLineHighlight(surfaceId, enabled)
        }
        requestFullRender()
    }

    /** Shows or hides the line-number gutter (hidden in compact previews). */
    fun setShowGutter(show: Boolean) {
        if (show == showGutter) return
        showGutter = show
        postRenderTask {
            if (!isSurfaceAttached()) return@postRenderTask
            CoreBridge.nativeEditorSetShowGutter(surfaceId, show)
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: 0f
            mainHandler.post {
                scrollMaxY = maxOf(newMaxY, 0f)
                val target = bandTargetOrigin(knownScroll, maxOf(scrollMaxY, knownScroll))
                invalidateBandGeneration()
                rebaseDisplayScroll = knownScroll
                rebaseOrigin = target
                scheduleBandRender(target, force = true)
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
                refreshLayoutInfo()
                syncHandles()
            }
        }
    }

    /**
     * Pushes a caret visibility change only when it actually flips. The
     * repaint is queued on the render thread, so the blink no longer paints a
     * whole frame on the UI thread (which used to stall an ongoing scroll).
     */
    private fun applyCaretVisible(visible: Boolean) {
        val next = if (readOnly) false else visible
        if (caretVisible == next) return
        caretVisible = next
        caretOverlay.blinkOn = next
        caretOverlay.invalidate()
    }

    private fun startCaretBlink() {
        removeCallbacks(caretBlink)
        if (readOnly) {
            applyCaretVisible(false)
            return
        }
        applyCaretVisible(true)
        if ((isFocused || inPreview) && !selectionNonEmpty()) {
            postDelayed(caretBlink, 500L)
        }
    }

    private fun stopCaretBlink() {
        removeCallbacks(caretBlink)
        applyCaretVisible(!readOnly)
    }

    private fun suspendCaretBlink() {
        removeCallbacks(caretBlink)
        applyCaretVisible(!readOnly)
    }

    private fun resumeCaretBlink() {
        removeCallbacks(caretBlink)
        if (readOnly || (!isFocused && !inPreview) || selectionNonEmpty()) return
        applyCaretVisible(true)
        postDelayed(caretBlink, 500L)
    }

    override fun onFocusChanged(
        gainFocus: Boolean,
        direction: Int,
        previouslyFocusedRect: Rect?,
    ) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect)
        if (gainFocus || inPreview) {
            startCaretBlink()
        } else {
            hideSelectionToolbar()
            // Only the focused field shows a caret: hide the native one while
            // a Compose property cell owns the focus.
            removeCallbacks(caretBlink)
            applyCaretVisible(false)
            applyInsertionHandleVisible(false)
        }
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        if (!hasWindowFocus) {
            saveViewport()
        }
        // Do not restore or repaint when focus returns: Compose popups (the
        // tab list, menus) are separate windows, so closing one re-focuses the
        // activity and a full restore here visibly re-draws/ghosts the editor.
        // Real background/foreground transitions are handled by
        // onWindowVisibilityChanged and the surface callbacks.
    }

    override fun onWindowVisibilityChanged(visibility: Int) {
        super.onWindowVisibilityChanged(visibility)
        if (visibility != View.VISIBLE) {
            wasHidden = true
            saveViewport()
            hideSelectionToolbar()
            removeCallbacks(caretBlink)
            clearFocus()
            hideKeyboard()
        } else if (wasHidden) {
            wasHidden = false
            ensureScrollMaxY()
            restoreViewport()
            if (!inPreview) {
                focusEditor()
                hideKeyboard()
            }
            requestFullRender()
            mainHandler.post {
                applyScrollTranslation()
                textureView.postInvalidateOnAnimation()
            }
        }
    }

    override fun dispatchHoverEvent(event: MotionEvent): Boolean {
        return helper.dispatchHoverEvent(event) || super.dispatchHoverEvent(event)
    }

    private fun refreshLines() {
        val text = mirrorText
        var starts = IntArray(16)
        starts[0] = 0
        var count = 1
        var index = text.indexOf('\n')
        while (index >= 0) {
            if (count == starts.size) starts = starts.copyOf(count * 2)
            starts[count++] = index + 1
            index = text.indexOf('\n', index + 1)
        }
        lineStarts = if (count == starts.size) starts else starts.copyOf(count)
        helper.invalidateRoot()
    }

    /**
     * Applies a compact edit delta from the core to the mirrored text.
     * Offsets and lengths are UTF-16 code units, matching Android's text model.
     */
    private fun codePointOffsetToUtf16(text: String, codePointOffset: Int): Int {
        val codePoints = text.codePointCount(0, text.length)
        return Character.offsetByCodePoints(text, 0, codePointOffset.coerceIn(0, codePoints))
    }

    private fun applyEditorDelta(rawState: String): Boolean {
        val state = runCatching { JSONObject(rawState) }.getOrNull() ?: return false
        if (!state.has("start")) return false
        val old = mirrorText
        val start = state.optInt("start", 0).coerceIn(0, old.length)
        val removed = state.optInt("removed", 0).coerceIn(0, old.length - start)
        val inserted = state.optString("inserted")
        val end = start + removed
        mirrorText = buildString(old.length - removed + inserted.length) {
            append(old, 0, start)
            append(inserted)
            append(old, end, old.length)
        }
        mirrorSelection = state.optInt("selection", 0).coerceIn(0, mirrorText.length)
        mirrorAnchor = state.optInt("anchor", mirrorSelection).coerceIn(0, mirrorText.length)
        updateLineStartsAfterEdit(start, removed, inserted)
        return true
    }

    /** Shifts cached line starts by an edit delta without rescanning the note. */
    private fun updateLineStartsAfterEdit(start: Int, removed: Int, inserted: String) {
        val old = lineStarts
        val delta = inserted.length - removed
        val extra = inserted.count { it == '\n' }
        val out = IntArray(old.size + extra + 1)
        var count = 0
        var index = 0
        while (index < old.size && old[index] <= start) {
            out[count++] = old[index]
            index++
        }
        var newline = inserted.indexOf('\n')
        while (newline >= 0) {
            val lineStart = start + newline + 1
            if (count == 0 || out[count - 1] != lineStart) out[count++] = lineStart
            newline = inserted.indexOf('\n', newline + 1)
        }
        val removedEnd = start + removed
        while (index < old.size && old[index] <= removedEnd) index++
        while (index < old.size) {
            val lineStart = old[index] + delta
            if (count == 0 || out[count - 1] != lineStart) out[count++] = lineStart
            index++
        }
        lineStarts = out.copyOf(count)
        helper.invalidateRoot()
    }

    private fun refreshLayoutInfo() {
        val info = runCatching { JSONObject(CoreBridge.nativeEditorLayoutInfo(surfaceId)) }.getOrNull() ?: return

        layoutRowHeight = info.optDouble(
            "row_height",
            (22.0 * resources.displayMetrics.density).roundToInt().toDouble(),
        ).toFloat()
        layoutTop = info.optDouble("top", 0.0).toFloat()
        val first = info.optJSONArray("first") ?: JSONArray()
        val count = info.optJSONArray("count") ?: JSONArray()
        val tops = info.optJSONArray("tops")
        val heights = info.optJSONArray("heights")
        val size = maxOf(
            tops?.length() ?: 0,
            heights?.length() ?: 0,
            first.length(),
            count.length(),
            lineStarts.size,
        )
        layoutTops = FloatArray(size) { index ->
            if (tops != null && index < tops.length()) {
                tops.optDouble(index, 0.0).toFloat()
            } else {
                first.optInt(index, 0) * layoutRowHeight
            }
        }
        layoutHeights = FloatArray(size) { index ->
            if (heights != null && index < heights.length()) {
                heights.optDouble(index, layoutRowHeight.toDouble()).toFloat()
            } else {
                maxOf(1, count.optInt(index, 1)) * layoutRowHeight
            }
        }
    }

    /** Logical line containing a document-space y, or -1 below the last line. */
    private fun lineAtY(y: Float): Int {
        if (layoutTops.isEmpty() || y < 0f) return -1
        var low = 0
        var high = layoutTops.size - 1
        var result = -1
        while (low <= high) {
            val middle = (low + high) / 2
            if (layoutTops[middle] <= y) {
                result = middle
                low = middle + 1
            } else {
                high = middle - 1
            }
        }
        if (result < 0) return -1
        val bottom = layoutTops[result] + linePixelHeight(result)
        return if (y < bottom + 0.5f) result else -1
    }

    private fun lineTop(index: Int): Float =
        layoutTop + layoutTops.getOrElse(index) { index * layoutRowHeight }

    private fun linePixelHeight(index: Int): Float =
        layoutHeights.getOrElse(index) { layoutRowHeight }

    override fun onRenderFinished(rendered: Float) {
        if (pendingShownReady) {
            pendingShownReady = false
            pendingShownArmed = true
        }
    }

    override fun onSurfaceFrameUpdated() {
        if (!lastPath.isNullOrEmpty() && mirrorText.isNotEmpty()) {
            liveFrameReady = true
        }
        // Keep textureView.translationY synchronized with the latest
        // bandOrigin/knownScroll on the frame that actually latches, before
        // any snapshot overlay is dismissed.
        applyScrollTranslation()
        coldStartPendingCheck = false
        if (!coldStartConsumed) {
            coldStartConsumed = true
            discardColdStartSnapshot()
        }
        if (!pendingShownArmed) return
        val path = pendingShownPath ?: return
        pendingShownReady = false
        pendingShownArmed = false
        pendingShownPath = null
        clearTabSnapshotOverlay(path)
        onTabFrameShown?.invoke(path)
    }

    override fun shouldSkipEmptyInitialRender(): Boolean =
        lastPath.isNullOrEmpty() && mirrorText.isEmpty()

    override fun onSurfaceReady() {
        invalidateBandGeneration()
        // Apply the cached type settings before the first frame: otherwise the
        // editor paints with the default size and visibly reflows afterwards.
        if (editorFontDp != Float.MIN_VALUE) {
            CoreBridge.nativeEditorSetFontSize(surfaceId, editorFontDp, editorLineDp)
        }
        if (codeFontDp != Float.MIN_VALUE) {
            CoreBridge.nativeEditorSetCodeFontSize(surfaceId, codeFontDp)
        }
        val cachedTextFace = textFace
        val cachedCodeFace = codeFace
        if (cachedTextFace != null && cachedCodeFace != null) {
            CoreBridge.nativeEditorSetFonts(
                surfaceId,
                cachedTextFace.nativeValue,
                cachedCodeFace.nativeValue,
            )
        }
        headingStyles?.let {
            CoreBridge.nativeEditorSetHeadings(surfaceId, it.toNativeJson())
        }
        CoreBridge.nativeSurfaceSetEditor(
            surfaceId,
            mirrorText,
            mirrorSelection,
            lastLanguage,
        )
        CoreBridge.nativeEditorSelection(surfaceId, mirrorAnchor, mirrorSelection)
        if (dictationPreview.isNotEmpty()) CoreBridge.nativeEditorSetDictationPreview(surfaceId, dictationPreview)
        CoreBridge.nativeEditorSetBottomInset(
            surfaceId,
            if (bottomInset >= 0f) bottomInset else idleBottomInsetPx,
        )
        if (topInset >= 0f) {
            CoreBridge.nativeEditorSetTopInset(surfaceId, topInset)
        }
        CoreBridge.nativeEditorSetPreview(surfaceId, inPreview)
        CoreBridge.nativeEditorSetCurrentLineHighlight(surfaceId, highlightCurrentLine)
        CoreBridge.nativeEditorSetGutterWrappedLineHighlight(
            surfaceId,
            gutterWrappedLineHighlight,
        )
        CoreBridge.nativeEditorSetShowGutter(surfaceId, showGutter)
        caretVisible = !readOnly
        caretOverlay.blinkOn = caretVisible
        CoreBridge.nativeEditorSetCaretVisible(surfaceId, false)
        CoreBridge.nativeEditorSetInsertionHandleVisible(surfaceId, !inPreview && !readOnly)
        if (!readOnly) {
            lastPath?.let { path ->
                loadViewport(path)?.let { (scroll, scrollX) ->
                    CoreBridge.nativeEditorSetScroll(surfaceId, scroll, scrollX)
                }
            }
        }
        val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
        scrollMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: 0f
        knownScroll = CoreBridge.nativeEditorScroll(surfaceId).roundToInt().toFloat()
        val maxOrigin = maxOf(scrollMaxY, knownScroll)
        bandOrigin = bandTargetOrigin(knownScroll, maxOrigin)
        CoreBridge.nativeEditorSetBand(surfaceId, bandOrigin)
        mainHandler.post {
            applyScrollTranslation()
            scrollbarOverlay.update(knownScroll, scrollMaxY)
            onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
            if (!inPreview) {
                focusEditor()
            } else if (!selectionNonEmpty()) {
                startCaretBlink()
            }
            syncHandles()
            reportHistoryState()
        }
    }

    private fun rememberEmittedText(text: String) {
        if (emittedTexts.lastOrNull()?.get() === text) return
        val iterator = emittedTexts.iterator()
        while (iterator.hasNext()) {
            val value = iterator.next().get()
            if (value == null) iterator.remove() else if (value === text) return
        }
        emittedTexts.addLast(WeakReference(text))
        while (emittedTexts.size > 8) emittedTexts.removeFirst()
    }

    private fun isRecentEmittedText(text: String): Boolean {
        for (ref in emittedTexts) {
            if (ref.get() === text) return true
        }
        return false
    }

    private fun reportTextChanged() {
        rememberEmittedText(mirrorText)
        onTextChanged(mirrorText, mirrorSelection)
    }

    fun setEditor(
        text: String,
        selection: Int,
        language: String?,
        path: String,
        propertiesCollapsed: Boolean? = null,
    ) {
        val nextLanguage = language.orEmpty()
        val pathChanged = lastPath != path
        lastPropertiesCollapsed = propertiesCollapsed
        if (!pathChanged && mirrorText == text && lastLanguage == nextLanguage) return
        // Compose's AndroidView update can run with a tab snapshot from an
        // earlier frame, after a newer keystroke already reached the core.
        // Replacing the document with such an echo resets the caret and the
        // composing range mid-typing, so the next letters land in the wrong
        // place; drop it instead.
        if (!pathChanged && text != mirrorText && isRecentEmittedText(text)) return
        if (pathChanged) {
            liveFrameReady = false
            pendingShownReady = false
            pendingShownArmed = false
            pendingShownPath = path
            emittedTexts.clear()
            if (!readOnly) saveViewport()
            hideSelectionToolbar()
            selecting = false
            draggingHandle = -1
            cancelOverscroll()
            invalidateBandGeneration()
            lastPath = path
            knownScrollX = 0f
            scrollMaxY = 0f
            scrollbarOverlay.update(knownScroll, 0f)
        }
        val previous = mirrorSelection
        val previousText = mirrorText
        mirrorText = text
        rememberEmittedText(text)
        mirrorSelection = selection.coerceIn(0, text.length)
        if (mirrorSelection != previous || previousText != text) {
            mirrorAnchor = mirrorSelection
        }
        composingStart = -1
        composingEnd = -1
        lastLanguage = nextLanguage
        dictationPreview = ""
        refreshLines()
        val viewport = if (pathChanged && !readOnly) loadViewport(path) else null
        if (pathChanged) {
            knownScroll = viewport?.first ?: 0f
            knownScrollX = viewport?.second ?: 0f
            if (height > 0) {
                bandOrigin = bandTargetOrigin(knownScroll, knownScroll)
                applyScrollTranslation()
            }
            if (!coldStartConsumed && !readOnly) {
                coldStartPendingCheck = true
                maybeApplyColdStartSnapshot()
            }
        }
        contentDescription = if (nextLanguage.isEmpty()) {
            "Markdown source editor, ${lineStarts.size} lines"
        } else {
            "Code source editor ($nextLanguage), ${lineStarts.size} lines"
        }
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        if (pathChanged) {
            imm?.restartInput(this)
        }
        notifySelectionChanged()
        postState {
            CoreBridge.nativeSurfaceSetEditor(
                surfaceId,
                text,
                mirrorSelection,
                nextLanguage,
            )
            if (pathChanged) {
                CoreBridge.nativeEditorResetPropertiesCollapsed(surfaceId)
                propertiesCollapsed?.let {
                    CoreBridge.nativeEditorSetPropertiesCollapsed(surfaceId, it)
                }
            } else {
                CoreBridge.nativeEditorSelection(surfaceId, mirrorSelection, mirrorSelection)
            }
            if (pathChanged) {
                CoreBridge.nativeEditorSetScroll(
                    surfaceId,
                    viewport?.first ?: 0f,
                    viewport?.second ?: 0f,
                )
            }
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: 0f
            val newScroll = CoreBridge.nativeEditorScroll(surfaceId).roundToInt().toFloat()
            scrollMaxY = newMaxY
            knownScroll = newScroll
            val maxOrigin = maxOf(scrollMaxY, knownScroll)
            bandOrigin = bandTargetOrigin(knownScroll, maxOrigin)
            CoreBridge.nativeEditorSetBand(surfaceId, bandOrigin)
            if (pathChanged) {
                CoreBridge.nativeEditorSetFastFirstFrame(surfaceId, true)
            }
            if (pathChanged && pendingShownPath == path) {
                pendingShownReady = true
            }
            mainHandler.post {
                applyScrollTranslation()
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
                reportHistoryState()
            }
        }
        if (pathChanged) {
            mainHandler.post {
                if (!selectionNonEmpty()) {
                    startCaretBlink()
                }
                syncHandles()
            }
            // Queued after the state render above, so this runs once the new
            // text has been drawn; two animation frames later that frame is on
            // screen and an open overlay can safely slide away.
            val backfillGen = bandGeneration.get()
            postRenderTask {
                if (!isSurfaceAttached()) return@postRenderTask
                mainHandler.post {
                    textureView.postOnAnimation {
                        // Backfill the full 3x scroll band in the background
                        // after the fast 1x first frame is already submitted.
                        postRenderTask {
                            if (!isSurfaceAttached()) return@postRenderTask
                            if (lastPath != path || bandGeneration.get() != backfillGen) {
                                return@postRenderTask
                            }
                            CoreBridge.nativeSurfaceRender(surfaceId)
                            mainHandler.post {
                                textureView.postInvalidateOnAnimation()
                            }
                        }
                        textureView.postOnAnimation {
                            if (pendingShownPath == path) {
                                pendingShownReady = false
                                pendingShownArmed = false
                                pendingShownPath = null
                                clearTabSnapshotOverlay(path)
                                onTabFrameShown?.invoke(path)
                            }
                        }
                    }
                }
            }
        }
    }

    private fun saveViewport() {
        if (readOnly) return
        val path = lastPath ?: return
        if (path.isEmpty()) return
        val viewport = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }
            .getOrNull()
        val scrollX = viewport?.optDouble("scroll_x", 0.0)?.toFloat() ?: 0f
        prefs.edit()
            .putString("viewport:$path", "$knownScroll,$scrollX")
            .apply()
    }

    /** Reapplies the stored position after the app returns from the background. */
    private fun restoreViewport() {
        if (flinging) return
        val path = lastPath ?: return
        val viewport = loadViewport(path)
        val scroll = viewport?.first ?: knownScroll
        val scrollX = viewport?.second ?: 0f
        knownScroll = scroll.roundToInt().toFloat()
        val maxOrigin = maxOf(ensureScrollMaxY(), knownScroll)
        invalidateBandGeneration()
        bandOrigin = bandTargetOrigin(knownScroll, maxOrigin)
        applyScrollTranslation()
        postRenderTask {
            if (!isSurfaceAttached()) return@postRenderTask
            CoreBridge.nativeEditorSetBand(surfaceId, bandOrigin)
            CoreBridge.nativeEditorSetScroll(surfaceId, scroll, scrollX)
            val rendered = CoreBridge.nativeSurfaceRender(surfaceId)
            onRenderFinished(rendered)
            mainHandler.post {
                applyScrollTranslation()
                textureView.postInvalidateOnAnimation()
            }
        }
    }

    /** Forces a complete viewport and render refresh when an overlay (like settings) is closed. */
    fun onOverlayDismissed() {
        if (!inPreview) {
            focusEditor()
        }
        ensureScrollMaxY()
        restoreViewport()
        requestFullRender()
        syncHandles()
        if (!selectionNonEmpty()) {
            startCaretBlink()
        }
        mainHandler.post {
            applyScrollTranslation()
            textureView.postInvalidateOnAnimation()
        }
    }

    private fun loadViewport(path: String): Pair<Float, Float>? {
        val raw = prefs.getString("viewport:$path", null) ?: return null
        val parts = raw.split(',')
        if (parts.size != 2) return null
        val scroll = parts[0].toFloatOrNull() ?: return null
        val scrollX = parts[1].toFloatOrNull() ?: return null
        return scroll to scrollX
    }

    override fun onCheckIsTextEditor(): Boolean = !readOnly

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        when (keyCode) {
            KeyEvent.KEYCODE_DPAD_LEFT -> { moveCaretBy(-1, event.isShiftPressed); return true }
            KeyEvent.KEYCODE_DPAD_RIGHT -> { moveCaretBy(1, event.isShiftPressed); return true }
            KeyEvent.KEYCODE_DPAD_UP -> { moveCaretVertically(-1, event.isShiftPressed); return true }
            KeyEvent.KEYCODE_DPAD_DOWN -> { moveCaretVertically(1, event.isShiftPressed); return true }
            KeyEvent.KEYCODE_MOVE_HOME -> {
                if (event.isCtrlPressed) moveCaretDocumentEdge(false, event.isShiftPressed)
                else moveCaretLineEdge(false, event.isShiftPressed)
                return true
            }
            KeyEvent.KEYCODE_MOVE_END -> {
                if (event.isCtrlPressed) moveCaretDocumentEdge(true, event.isShiftPressed)
                else moveCaretLineEdge(true, event.isShiftPressed)
                return true
            }
            KeyEvent.KEYCODE_PAGE_UP -> { moveCaretVertically(-10, event.isShiftPressed); return true }
            KeyEvent.KEYCODE_PAGE_DOWN -> { moveCaretVertically(10, event.isShiftPressed); return true }
        }
        if (event.isCtrlPressed) {
            when (keyCode) {
                KeyEvent.KEYCODE_A -> {
                    selectAllText()
                    return true
                }
                KeyEvent.KEYCODE_C, KeyEvent.KEYCODE_X -> {
                    val start = minOf(mirrorAnchor, mirrorSelection)
                    val end = maxOf(mirrorAnchor, mirrorSelection)
                    if (end > start) {
                        val clip = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                        clip?.setPrimaryClip(ClipData.newPlainText("vibecodium", mirrorText.substring(start, end)))
                    }
                    if (keyCode == KeyEvent.KEYCODE_X && end > start) {
                        selectNative(start, end)
                        applyDelete(0, 0)
                    }
                    return true
                }
                KeyEvent.KEYCODE_V -> {
                    val clip = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                    val text = clip?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)
                    if (!text.isNullOrEmpty()) applyInsert(text.toString())
                    return true
                }
            }
        }
        if (keyCode == KeyEvent.KEYCODE_TAB) {
            applyInsert("    ")
            return true
        }
        if (keyCode == KeyEvent.KEYCODE_DEL) {
            if (selectionNonEmpty()) {
                composingStart = -1
                composingEnd = -1
                applyDelete(0, 0)
                return true
            }
            if (event.isCtrlPressed || event.isAltPressed) {
                deleteBackward(previousWordLength(mirrorText, mirrorSelection), 0)
                return true
            }
            deleteBackward(1, 0)
            return true
        }
        if (keyCode == KeyEvent.KEYCODE_ENTER) {
            // Fast typing leaves a word composing; a newline must end it, or
            // the next composition replaces the line break instead of moving
            // to the next line.
            composingStart = -1
            composingEnd = -1
            applyInsert("\n")
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    private fun previousWordLength(text: String, cursor: Int): Int {
        if (cursor <= 0 || text.isEmpty()) return 0
        val clamped = cursor.coerceIn(0, text.length)
        if (clamped <= 0) return 0

        // 1. If cursor is right after a newline, delete only the newline so lines join cleanly.
        val prev = text[clamped - 1]
        if (prev == '\n') {
            return if (clamped >= 2 && text[clamped - 2] == '\r') 2 else 1
        }
        if (prev == '\r') {
            return 1
        }

        var i = clamped

        // 2. Skip horizontal whitespace (spaces, tabs) immediately preceding the cursor.
        while (i > 0 && (text[i - 1] == ' ' || text[i - 1] == '\t')) {
            i--
        }

        // If only whitespace existed on this line before the cursor, delete that whitespace.
        if (i == 0 || text[i - 1] == '\n' || text[i - 1] == '\r') {
            return maxOf(1, clamped - i)
        }

        // 3. Delete the preceding token (word or symbol run).
        val tokenChar = text[i - 1]
        if (Character.isLetterOrDigit(tokenChar)) {
            while (i > 0 && Character.isLetterOrDigit(text[i - 1])) {
                i--
            }
        } else {
            while (i > 0 && !Character.isLetterOrDigit(text[i - 1]) && !Character.isWhitespace(text[i - 1])) {
                i--
            }
        }

        // Avoid splitting a surrogate pair
        if (i in 1 until text.length && Character.isLowSurrogate(text[i]) && Character.isHighSurrogate(text[i - 1])) {
            i--
        }

        // The native delete works in UTF-16 units, so return that length.
        return maxOf(1, clamped - i)
    }

    /**
     * Backspace that keeps an active composition range consistent: the
     * removed UTF-16 units shrink the range, and an empty range ends it.
     */
    private fun deleteBackward(before: Int, after: Int) {
        if (composingStart < 0) {
            applyDelete(before, after)
            return
        }
        val oldStart = composingStart
        val oldEnd = composingEnd
        val oldSelection = mirrorSelection
        applyDelete(before, after, notifySelection = false)
        val deleted = (oldSelection - mirrorSelection).coerceAtLeast(0)
        if (deleted <= 0) {
            composingStart = -1
            composingEnd = -1
            notifySelectionChanged()
            return
        }
        val delStart = oldSelection - deleted
        val delEnd = oldSelection
        val newStart: Int
        val newEnd: Int
        if (delEnd <= oldStart) {
            newStart = oldStart - deleted
            newEnd = oldEnd - deleted
        } else if (delStart >= oldEnd) {
            newStart = oldStart
            newEnd = oldEnd
        } else {
            newStart = if (delStart > oldStart) oldStart else delStart
            val overlap = delEnd - maxOf(delStart, oldStart)
            newEnd = oldEnd - overlap
        }
        if (newEnd <= newStart) {
            composingStart = -1
            composingEnd = -1
        } else {
            composingStart = newStart.coerceIn(0, mirrorText.length)
            composingEnd = newEnd.coerceIn(composingStart, mirrorText.length)
        }
        notifySelectionChanged()
    }

    private var extractedTextToken = 0

    private open inner class EditorInputConnection : BaseInputConnection(this@NativeEditorView, false) {
        private var batchDepth = 0

        override fun beginBatchEdit(): Boolean {
            batchDepth++
            return true
        }

        override fun endBatchEdit(): Boolean {
            if (batchDepth > 0) batchDepth--
            if (batchDepth == 0) {
                notifySelectionChanged()
                requestRender()
            }
            return batchDepth > 0
        }

        override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
            val value = text?.toString().orEmpty()
            val start = if (composingStart >= 0) {
                composingStart
            } else {
                minOf(mirrorAnchor, mirrorSelection)
            }
            if (composingStart >= 0) {
                applyReplace(composingStart, composingEnd, value)
                composingStart = -1
                composingEnd = -1
            } else if (value.isEmpty() && selectionNonEmpty()) {
                applyDelete(0, 0)
            } else {
                applyInsert(value)
            }
            moveCursorAfterCommit(start, value.length, newCursorPosition)
            return true
        }

        /** Honors InputConnection's relative cursor position after commitText. */
        private fun moveCursorAfterCommit(committedStart: Int, committedLength: Int, newCursorPosition: Int) {
            if (newCursorPosition == 1) return
            val end = (committedStart + committedLength).coerceIn(0, mirrorText.length)
            val target = if (newCursorPosition > 0) {
                end + (newCursorPosition - 1)
            } else {
                committedStart + newCursorPosition
            }.coerceIn(0, mirrorText.length)
            if (target == mirrorSelection && mirrorAnchor == target) return
            selectNative(target, target)
        }

        override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
            val start = if (composingStart >= 0) {
                composingStart
            } else {
                minOf(mirrorAnchor, mirrorSelection)
            }
            val value = text?.toString().orEmpty()
            if (value.isEmpty()) {
                if (composingStart >= 0) {
                    applyReplace(composingStart, composingEnd, "", notifySelection = false)
                } else if (selectionNonEmpty()) {
                    applyDelete(0, 0, notifySelection = false)
                }
                composingStart = -1
                composingEnd = -1
                notifySelectionChanged()
                return true
            }
            if (composingStart >= 0) {
                applyReplace(composingStart, composingEnd, value, notifySelection = false)
            } else {
                applyInsert(value, notifySelection = false)
            }
            composingStart = start.coerceIn(0, mirrorText.length)
            composingEnd = mirrorSelection.coerceIn(composingStart, mirrorText.length)
            // One update per composing change, carrying the new range: the
            // edit itself stays silent so the IME never sees a stale range.
            notifySelectionChanged()
            return true
        }

        override fun setComposingRegion(start: Int, end: Int): Boolean {
            val len = mirrorText.length
            val from = minOf(start, end).coerceIn(0, len)
            val to = maxOf(start, end).coerceIn(0, len)
            // An empty region means no composing text; keeping it as an active
            // range would anchor the next setComposingText at a stale offset.
            if (from == to) {
                composingStart = -1
                composingEnd = -1
            } else {
                composingStart = from
                composingEnd = to
            }
            notifySelectionChanged()
            return true
        }

        override fun finishComposingText(): Boolean {
            val changed = composingStart >= 0
            composingStart = -1
            composingEnd = -1
            if (changed) notifySelectionChanged()
            return true
        }

        override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
            composingStart = -1
            composingEnd = -1
            if (selectionNonEmpty()) {
                applyDelete(0, 0)
                return true
            }
            val cursor = mirrorSelection.coerceIn(0, mirrorText.length)
            val actualBefore = minOf(beforeLength, cursor)
            val actualAfter = minOf(afterLength, mirrorText.length - cursor)
            if (actualBefore <= 0 && actualAfter <= 0) return true
            applyDelete(actualBefore, actualAfter)
            return true
        }

        override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean {
            composingStart = -1
            composingEnd = -1
            if (selectionNonEmpty()) {
                applyDelete(0, 0)
                return true
            }
            val cursor = mirrorSelection.coerceIn(0, mirrorText.length)
            // Code points -> UTF-16 lengths by walking only the requested
            // range: counting the whole note on every key repeat is O(n).
            var before = 0
            var remaining = beforeLength
            while (remaining > 0 && cursor - before > 0) {
                val index = cursor - before
                before += if (index >= 2 && Character.isLowSurrogate(mirrorText[index - 1]) &&
                    Character.isHighSurrogate(mirrorText[index - 2])
                ) {
                    2
                } else {
                    1
                }
                remaining--
            }
            val textLength = mirrorText.length
            var after = 0
            remaining = afterLength
            while (remaining > 0 && cursor + after < textLength) {
                val index = cursor + after
                after += if (index + 1 < textLength && Character.isHighSurrogate(mirrorText[index]) &&
                    Character.isLowSurrogate(mirrorText[index + 1])
                ) {
                    2
                } else {
                    1
                }
                remaining--
            }
            if (before <= 0 && after <= 0) return true
            applyDelete(before, after)
            return true
        }

        @Suppress("DEPRECATION")
        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (event.action != KeyEvent.ACTION_DOWN && event.action != KeyEvent.ACTION_MULTIPLE) {
                return true
            }
            val repeat = if (event.action == KeyEvent.ACTION_MULTIPLE) maxOf(1, event.repeatCount) else 1
            val shift = event.isShiftPressed
            when (event.keyCode) {
                KeyEvent.KEYCODE_DPAD_LEFT -> { moveCaretBy(-repeat, shift); return true }
                KeyEvent.KEYCODE_DPAD_RIGHT -> { moveCaretBy(repeat, shift); return true }
                KeyEvent.KEYCODE_DPAD_UP -> { moveCaretVertically(-repeat, shift); return true }
                KeyEvent.KEYCODE_DPAD_DOWN -> { moveCaretVertically(repeat, shift); return true }
                KeyEvent.KEYCODE_MOVE_HOME -> {
                    if (event.isCtrlPressed) moveCaretDocumentEdge(false, shift)
                    else moveCaretLineEdge(false, shift)
                    return true
                }
                KeyEvent.KEYCODE_MOVE_END -> {
                    if (event.isCtrlPressed) moveCaretDocumentEdge(true, shift)
                    else moveCaretLineEdge(true, shift)
                    return true
                }
                KeyEvent.KEYCODE_PAGE_UP -> { moveCaretVertically(-10 * repeat, shift); return true }
                KeyEvent.KEYCODE_PAGE_DOWN -> { moveCaretVertically(10 * repeat, shift); return true }
                KeyEvent.KEYCODE_A -> if (event.isCtrlPressed) { selectAllText(); return true }
                KeyEvent.KEYCODE_C -> if (event.isCtrlPressed) { copySelectionToClipboard(); return true }
                KeyEvent.KEYCODE_X -> if (event.isCtrlPressed) { cutSelectionToClipboard(); return true }
                KeyEvent.KEYCODE_V -> if (event.isCtrlPressed) { pasteFromClipboard(); return true }
            }
            return when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> {
                    if (selectionNonEmpty()) {
                        composingStart = -1
                        composingEnd = -1
                        applyDelete(0, 0)
                        return true
                    }
                    if (event.isCtrlPressed || event.isAltPressed) {
                        deleteBackward(previousWordLength(mirrorText, mirrorSelection), 0)
                        return true
                    }
                    val count = if (event.action == KeyEvent.ACTION_MULTIPLE) {
                        maxOf(1, event.repeatCount)
                    } else {
                        1
                    }
                    val cursor = mirrorSelection.coerceIn(0, mirrorText.length)
                    val toDelete = if (count > 1) {
                        minOf(count, previousWordLength(mirrorText, cursor))
                    } else {
                        minOf(1, cursor)
                    }
                    if (toDelete > 0) {
                        deleteBackward(toDelete, 0)
                    }
                    true
                }
                KeyEvent.KEYCODE_ENTER -> {
                    val count = if (event.action == KeyEvent.ACTION_MULTIPLE) {
                        maxOf(1, event.repeatCount)
                    } else {
                        1
                    }
                    composingStart = -1
                    composingEnd = -1
                    applyInsert("\n".repeat(count))
                    true
                }
                else -> super.sendKeyEvent(event)
            }
        }

        override fun performContextMenuAction(id: Int): Boolean {
            when (id) {
                android.R.id.selectAll -> { selectAllText(); return true }
                android.R.id.copy -> { copySelectionToClipboard(); return true }
                android.R.id.cut -> { cutSelectionToClipboard(); return true }
                android.R.id.paste -> { pasteFromClipboard(); return true }
            }
            return super.performContextMenuAction(id)
        }

        override fun getTextBeforeCursor(n: Int, flags: Int): CharSequence {
            val selStart = minOf(mirrorAnchor, mirrorSelection).coerceIn(0, mirrorText.length)
            return mirrorText.substring((selStart - n).coerceAtLeast(0), selStart)
        }

        override fun getTextAfterCursor(n: Int, flags: Int): CharSequence {
            val selEnd = maxOf(mirrorAnchor, mirrorSelection).coerceIn(0, mirrorText.length)
            return mirrorText.substring(selEnd, (selEnd + n).coerceAtMost(mirrorText.length))
        }

        override fun getSelectedText(flags: Int): CharSequence? {
            val start = mirrorAnchor.coerceIn(0, mirrorText.length)
            val end = mirrorSelection.coerceIn(0, mirrorText.length)
            if (start == end) return null
            return mirrorText.substring(minOf(start, end), maxOf(start, end))
        }

        override fun getCursorCapsMode(reqModes: Int): Int {
            val cursor = mirrorSelection.coerceIn(0, mirrorText.length)
            var mode = TextUtils.getCapsMode(mirrorText, cursor, reqModes)
            if (lastLanguage.isEmpty() &&
                reqModes and TextUtils.CAP_MODE_SENTENCES != 0 &&
                cursorAtMarkdownLineStart(mirrorText, cursor)
            ) {
                mode = mode or TextUtils.CAP_MODE_SENTENCES
            }
            return mode
        }

        override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText {
            if (request != null) {
                extractedTextToken = request.token
            }
            val et = ExtractedText()
            et.startOffset = 0
            et.partialStartOffset = -1
            et.partialEndOffset = -1
            val len = mirrorText.length
            et.selectionStart = mirrorAnchor.coerceIn(0, len)
            et.selectionEnd = mirrorSelection.coerceIn(0, len)
            et.text = mirrorText
            et.flags = 0
            return et
        }

        override fun setSelection(start: Int, end: Int): Boolean {
            composingStart = -1
            composingEnd = -1
            selectNative(start, end)
            val min = minOf(start, end)
            val max = maxOf(start, end)
            if (min == 0 && max == mirrorText.length && mirrorText.isNotEmpty()) {
                showSelectionActions()
            }
            return true
        }
    }

    @RequiresApi(Build.VERSION_CODES.S)
    private inner class EditorInputConnectionApi31 : EditorInputConnection() {
        override fun getSurroundingText(beforeLength: Int, afterLength: Int, flags: Int): SurroundingText? {
            val text = mirrorText
            val length = text.length
            val selStart = mirrorAnchor.coerceIn(0, length)
            val selEnd = mirrorSelection.coerceIn(0, length)
            val minSel = minOf(selStart, selEnd)
            val maxSel = maxOf(selStart, selEnd)
            val startPos = (minSel - maxOf(0, beforeLength)).coerceIn(0, length)
            val endPos = (maxSel + maxOf(0, afterLength)).coerceIn(startPos, length)
            val sub = text.substring(startPos, endPos)
            return SurroundingText(
                sub,
                selStart - startPos,
                selEnd - startPos,
                startPos,
            )
        }
    }

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
        if (inPreview || readOnly) return null
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or
            InputType.TYPE_TEXT_FLAG_MULTI_LINE or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
            InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or
            EditorInfo.IME_FLAG_NO_FULLSCREEN or
            EditorInfo.IME_ACTION_NONE
        outAttrs.initialSelStart = mirrorAnchor
        outAttrs.initialSelEnd = mirrorSelection
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            EditorInputConnectionApi31()
        } else {
            EditorInputConnection()
        }
    }

    private fun selectionNonEmpty(): Boolean = mirrorAnchor != mirrorSelection

    private fun syncHandles() {
        val scrollAtQuery = CoreBridge.nativeEditorScroll(surfaceId)
        val info = runCatching { JSONObject(CoreBridge.nativeEditorSelectionHandles(surfaceId)) }.getOrNull() ?: return
        handlesScrollY = scrollAtQuery

        handleSize = info.optDouble("size", handleSize.toDouble()).toFloat()
        handleRowHeight = info.optDouble("row_height", handleRowHeight.toDouble()).toFloat()

        if (selectionNonEmpty()) {
            val start = info.optJSONObject("start")
            val end = info.optJSONObject("end")
            if (start == null || end == null) {
                startHandle = null
                endHandle = null
                insertionHandle = null
                notifySelectionToolbar()
                return
            }
            startHandle = PointF(
                start.optDouble("x", 0.0).toFloat(),
                start.optDouble("y", 0.0).toFloat(),
            )
            endHandle = PointF(
                end.optDouble("x", 0.0).toFloat(),
                end.optDouble("y", 0.0).toFloat(),
            )
            insertionHandle = null
        } else {
            startHandle = null
            endHandle = null
            val ins = info.optJSONObject("insertion")
            if (ins != null) {
                insertionHandle = PointF(
                    ins.optDouble("x", 0.0).toFloat(),
                    ins.optDouble("y", 0.0).toFloat(),
                )
            } else {
                insertionHandle = null
            }
        }
        if (selectionToolbarVisible) notifySelectionToolbar()
    }

    /** Projects a handle point from [handlesScrollY] to the current on-screen viewport coordinates. */
    private fun currentHandlePoint(point: PointF): PointF {
        val displayScroll = rebaseDisplayScroll ?: knownScroll
        return PointF(point.x, point.y + (handlesScrollY - displayScroll) + overscroll)
    }

    /** Builds the Compose selection-toolbar state from the current handles. */
    private fun selectionToolbarState(): SelectionToolbarState? {
        val location = IntArray(2)
        getLocationInWindow(location)
        val offsetX = location[0].toFloat()
        val offsetY = location[1].toFloat()
        val hasSelection = selectionNonEmpty()
        val anchor: RectF
        val caret: RectF
        if (hasSelection) {
            val start = startHandle?.let(::currentHandlePoint) ?: return null
            val end = endHandle?.let(::currentHandlePoint) ?: return null
            val top = minOf(start.y, end.y) - handleRowHeight + offsetY
            anchor = RectF(
                minOf(start.x, end.x) + offsetX,
                top,
                maxOf(start.x, end.x) + offsetX,
                top + handleRowHeight,
            )
            val bottom = end.y + offsetY
            caret = RectF(end.x + offsetX, bottom - handleRowHeight, end.x + offsetX, bottom)
        } else {
            val cursor = insertionHandle?.let(::currentHandlePoint) ?: return null
            val bottom = cursor.y + offsetY
            anchor = RectF(
                cursor.x + offsetX,
                bottom - handleRowHeight,
                cursor.x + offsetX,
                bottom,
            )
            caret = anchor
        }
        val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        return SelectionToolbarState(
            anchor = anchor,
            caret = caret,
            canCut = hasSelection && !inPreview,
            canCopy = hasSelection,
            canPaste = !inPreview && clipboard?.hasPrimaryClip() == true,
            hasSelection = hasSelection,
            readOnly = inPreview || readOnly,
        )
    }

    private fun notifySelectionToolbar() {
        if (!selectionToolbarVisible) return
        val state = selectionToolbarState()
        if (state == null) {
            selectionToolbarVisible = false
            onSelectionToolbarChange?.invoke(null)
        } else {
            onSelectionToolbarChange?.invoke(state)
        }
    }

    private fun hideSelectionToolbar() {
        if (!selectionToolbarVisible) return
        selectionToolbarVisible = false
        onSelectionToolbarChange?.invoke(null)
    }

    private fun showSelectionActions() {
        if (!selectionNonEmpty()) {
            hideSelectionToolbar()
            return
        }
        stopCaretBlink()
        selectionToolbarVisible = true
        syncHandles()
        notifySelectionToolbar()
    }

    private fun showInsertionActions() {
        if (inPreview) return
        selectionToolbarVisible = true
        syncHandles()
        if (insertionHandle == null) {
            hideSelectionToolbar()
            return
        }
        notifySelectionToolbar()
    }

    /** Selection bar for a word, or the caret bar when the line has no word. */
    private fun showActionsForSelection() {
        if (selectionNonEmpty()) {
            showSelectionActions()
        } else if (!inPreview) {
            requestFocus()
            startCaretBlink()
            applyInsertionHandleVisible(true)
            onCaretPlaced?.invoke()
            showInsertionActions()
        }
    }

    fun applyInsertionHandleVisible(visible: Boolean) {
        val targetVisible = if (inPreview) false else visible
        removeCallbacks(hideInsertionRunnable)
        CoreBridge.nativeEditorSetInsertionHandleVisible(surfaceId, targetVisible)
        requestRender()
        if (targetVisible) {
            syncHandles()
        } else {
            insertionHandle = null
            hideSelectionToolbar()
        }
    }

    private fun copySelection(): Boolean {
        val start = minOf(mirrorAnchor, mirrorSelection)
        val end = maxOf(mirrorAnchor, mirrorSelection)
        if (end <= start) return false
        val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        clipboard?.setPrimaryClip(ClipData.newPlainText("vibecodium", mirrorText.substring(start, end)))
        return true
    }

    private fun pasteClipboard() {
        val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val text = clipboard?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)
        if (!text.isNullOrEmpty()) applyInsert(text.toString(), showHandle = true)
    }

    private fun selectNative(start: Int, end: Int) {
        composingStart = -1
        composingEnd = -1
        CoreBridge.nativeEditorSelection(surfaceId, start, end)
        mirrorAnchor = start.coerceIn(0, mirrorText.length)
        mirrorSelection = end.coerceIn(0, mirrorText.length)
        if (mirrorAnchor != mirrorSelection) {
            stopCaretBlink()
        } else {
            startCaretBlink()
        }
        syncHandles()
        notifySelectionToolbar()
        notifySelectionChanged()
        requestRender()
        helper.invalidateRoot()
    }

    fun setSelectionRange(start: Int, end: Int) {
        selectNative(start, end)
    }

    private fun lineIndexAt(offset: Int): Int {
        if (lineStarts.isEmpty()) return 0
        val index = lineStarts.binarySearch(offset)
        return if (index >= 0) index else (-index - 2).coerceIn(0, lineStarts.lastIndex)
    }

    private fun lineEndOffset(line: Int): Int {
        val start = lineStarts.getOrElse(line) { 0 }.coerceIn(0, mirrorText.length)
        return if (line + 1 < lineStarts.size) {
            (lineStarts[line + 1] - 1).coerceIn(start, mirrorText.length)
        } else {
            mirrorText.length
        }
    }

    private fun moveCaretTo(target: Int, extend: Boolean) {
        val clamped = target.coerceIn(0, mirrorText.length)
        hideSelectionToolbar()
        if (extend) selectNative(mirrorAnchor, clamped) else selectNative(clamped, clamped)
        CoreBridge.nativeEditorScrollToCursor(surfaceId)
        requestRender()
    }

    fun moveCaretBy(delta: Int, extend: Boolean) {
        if (inPreview || delta == 0) return
        val head = mirrorSelection.coerceIn(0, mirrorText.length)
        val target = runCatching { Character.offsetByCodePoints(mirrorText, head, delta) }
            .getOrDefault(head + delta)
        moveCaretTo(target, extend)
    }

    fun moveCaretVertically(lines: Int, extend: Boolean) {
        if (inPreview || lines == 0 || lineStarts.isEmpty()) return
        val head = mirrorSelection.coerceIn(0, mirrorText.length)
        val line = lineIndexAt(head)
        val targetLine = (line + lines).coerceIn(0, lineStarts.lastIndex)
        val column = head - lineStarts[line].coerceIn(0, mirrorText.length)
        val start = lineStarts[targetLine].coerceIn(0, mirrorText.length)
        val target = (start + column).coerceIn(start, lineEndOffset(targetLine))
        moveCaretTo(target, extend)
    }

    fun moveCaretLineEdge(toEnd: Boolean, extend: Boolean) {
        if (inPreview || lineStarts.isEmpty()) return
        val head = mirrorSelection.coerceIn(0, mirrorText.length)
        val line = lineIndexAt(head)
        moveCaretTo(if (toEnd) lineEndOffset(line) else lineStarts[line], extend)
    }

    fun moveCaretDocumentEdge(toEnd: Boolean, extend: Boolean) {
        if (inPreview) return
        moveCaretTo(if (toEnd) mirrorText.length else 0, extend)
    }

    override fun onTouchEvent(event: android.view.MotionEvent): Boolean {
        val slop = 8f * resources.displayMetrics.density
        when (event.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> {
                clearTabSnapshotOverlay()
                activePointerId = event.getPointerId(0)
                flingMomentum.capture(
                    activeFling = flinging,
                    signedVelocity = if (flinging) flingDirection * scroller.currVelocity else 0f,
                    nowMs = event.eventTime,
                )
                stopFling()
                // Catch a spring-back mid-flight: turn the visual stretch back
                // into raw pull only if it matches the edge the scroll is on,
                // so a rebound past zero can never trap the opposite swipe.
                val atTopEdge = knownScroll <= 1f
                val atBottomEdge = knownScroll >= scrollMaxY - 1f
                if ((overscroll > 0f && atTopEdge) || (overscroll < 0f && atBottomEdge)) {
                    val h = safeViewportHeight()
                    val pullLimit = h * OVERSCROLL_PULL_RANGE_VIEWPORTS
                    edgeOverscroll.restore(
                        rubberBandPull(-overscroll, h).coerceIn(-pullLimit, pullLimit)
                    )
                } else {
                    edgeOverscroll.reset()
                    if (overscroll != 0f) {
                        overscroll = 0f
                        applyScrollTranslation()
                    }
                }
                stopSettle()
                overscrollVelocity = 0f
                suspendCaretBlink()
                downX = event.x
                downY = event.y
                lastMotionY = event.y
                dragged = false
                selecting = false
                selectingDrag = false
                longPressWordStart = -1
                longPressWordEnd = -1
                pendingPropertyMenu = -1
                removeCallbacks(longPress)
                dragStartScroll = knownScroll
                val reusingStrip = tablePanReady &&
                    tablePanView.strip?.let { !it.isRecycled } == true &&
                    event.y >= tablePanView.visTop &&
                    event.y <= tablePanView.visTop + tablePanView.stripH
                tablePanSession++
                tablePanHidePending = false
                downScrollX = if (reusingStrip) {
                    tablePanView.scrollX
                } else {
                    runCatching {
                        CoreBridge.nativeEditorTableScrollX(surfaceId, event.y)
                    }.getOrDefault(0f)
                }.roundToInt().toFloat()
                tableScrollX = downScrollX
                tableDragStartX = event.x
                tableDragX = false
                tableScrollMaxX = runCatching {
                    CoreBridge.nativeEditorTableScrollMax(surfaceId, event.y)
                }.getOrDefault(0f)
                val scrollForRust = knownScroll
                if (!reusingStrip) {
                    clearTablePanStrip()
                    if (tableScrollMaxX > 0f) {
                        prepareTablePanStrip(event.y, tablePanSession, scrollForRust)
                    }
                }
                hideSelectionToolbar()
                val handle = handleAt(event.x, event.y)
                if (handle >= 0) {
                    // Sync native scroll and handle positions before grabbing so
                    // dragging immediately after a scroll/fling matches the screen.
                    CoreBridge.nativeEditorSetScroll(surfaceId, scrollForRust, knownScrollX)
                    syncHandles()
                    draggingHandle = handle
                    val point = when (handle) {
                        0 -> startHandle
                        1 -> endHandle
                        else -> insertionHandle
                    }?.let(::currentHandlePoint)
                    dragLastX = event.x
                    if (point != null) {
                        dragOffsetX = event.x - point.x
                        dragOffsetY = event.y - point.y
                        val handleRadius = 11f * resources.displayMetrics.density
                        dragMirrorOffsetX = if (handle != 2) {
                            kotlin.math.abs(dragOffsetX).coerceAtMost(handleRadius)
                        } else {
                            0f
                        }
                        dragRowHeight = if (handleRowHeight > 0f) handleRowHeight else layoutRowHeight
                        dragLockedRowBottom = point.y
                        dragLockedRowTop = point.y - dragRowHeight
                        dragHasLockedRow = true
                        if (handle != 2) {
                            updateMagnifier(point.x, point.y - dragRowHeight / 2f)
                        }
                    } else {
                        dragMirrorOffsetX = 0f
                        dragHasLockedRow = false
                    }
                    hideSelectionToolbar()
                    hideSelectionToolbar()
                    recycleVelocity()
                    return true
                }
                postRenderTask {
                    CoreBridge.nativeEditorSetScroll(surfaceId, scrollForRust, knownScrollX)
                }
                postDelayed(longPress, android.view.ViewConfiguration.getLongPressTimeout().toLong())
                velocityTracker?.recycle()
                velocityTracker = VelocityTracker.obtain().also { it.addMovement(event) }
            }
            android.view.MotionEvent.ACTION_MOVE -> {
                velocityTracker?.addMovement(event)
                val pointerIndex = event.findPointerIndex(activePointerId)
                if (pointerIndex < 0) return true
                val x = event.getX(pointerIndex)
                val y = event.getY(pointerIndex)

                if (draggingHandle >= 0) {
                    val threshold = 8f * resources.displayMetrics.density
                    val totalDy = kotlin.math.abs(y - downY)
                    val totalDx = kotlin.math.abs(x - downX)
                    if (!dragged) {
                        if (totalDx > threshold || totalDy > threshold) {
                            dragged = true
                            pendingPropertyMenu = -1
                            removeCallbacks(longPress)
                        } else {
                            return true
                        }
                    }
                    val dx = x - dragLastX
                    dragLastX = x
                    // After crossing the anchor, the teardrop bulb flips from
                    // +radius (end) to -radius (start) or vice versa. Smoothly
                    // mirror dragOffsetX as the finger continues moving away
                    // from the anchor so the bulb slides back under the finger
                    // without jumping or oscillating across the anchor.
                    if (draggingHandle != 2 && dragMirrorOffsetX > 0f && dx != 0f) {
                        val desiredOffsetX = if (draggingHandle == 0) {
                            -dragMirrorOffsetX
                        } else {
                            dragMirrorOffsetX
                        }
                        val gap = desiredOffsetX - dragOffsetX
                        if (gap * dx > 0f) {
                            val step = 0.5f * dx
                            dragOffsetX = if (gap > 0f) {
                                minOf(desiredOffsetX, dragOffsetX + step)
                            } else {
                                maxOf(desiredOffsetX, dragOffsetX + step)
                            }
                        }
                    }
                    val rawSampleY = y - dragOffsetY - dragRowHeight * 0.5f
                    val targetX = x - dragOffsetX
                    val targetY = computeDraggedHandleSampleY(y)
                    val crossedRow = dragHasLockedRow && (
                        rawSampleY < dragLockedRowTop - dragRowHeight * HANDLE_DRAG_HYSTERESIS_UP_RATIO ||
                            rawSampleY > dragLockedRowBottom + dragRowHeight * HANDLE_DRAG_HYSTERESIS_DOWN_RATIO
                        )
                    // Native editor_drag_handle subtracts 1 px assuming a row
                    // bottom tip; offset by +1 so hit-testing samples the exact
                    // target point inside the row.
                    CoreBridge.nativeEditorDragHandle(
                        surfaceId,
                        draggingHandle,
                        targetX,
                        targetY + 1f,
                    )
                    refreshSelectionFromNative()
                    // When the dragged handle crosses the opposite end, the
                    // native editor swaps start/end in selected_range(); keep
                    // draggingHandle pointed at the moving end so the next
                    // move keeps the original anchor fixed instead of sliding it.
                    if (draggingHandle != 2 && selectionNonEmpty()) {
                        draggingHandle = if (mirrorSelection < mirrorAnchor) 0 else 1
                    }
                    syncScrollFromNative()
                    if (crossedRow) {
                        updateDragLockedRow()
                    }
                    updateMagnifier(targetX, targetY)
                    saveViewport()
                    return true
                }
                if (selecting) {
                    val threshold = 8f * resources.displayMetrics.density
                    val totalDx = kotlin.math.abs(x - downX)
                    val totalDy = kotlin.math.abs(y - downY)
                    if (!selectingDrag) {
                        if (totalDx < threshold && totalDy < threshold) {
                            return true
                        }
                        selectingDrag = true
                    }
                    CoreBridge.nativeEditorSelectAt(surfaceId, x, y, true)
                    refreshSelectionFromNative()
                    syncScrollFromNative()
                    if (longPressWordStart >= 0 && longPressWordEnd >= longPressWordStart) {
                        val currSel = mirrorSelection
                        if (currSel in (longPressWordStart + 1) until longPressWordEnd) {
                            selectNative(longPressWordStart, longPressWordEnd)
                        }
                    }
                    updateMagnifier(x, y - handleRowHeight / 2f)
                    requestRender()
                    return true
                }

                val threshold = 8f * resources.displayMetrics.density
                var deltaY = lastMotionY - y
                if (!dragged) {
                    val totalDy = y - downY
                    val totalDx = x - downX
                    if (kotlin.math.abs(totalDy) > threshold || kotlin.math.abs(totalDx) > threshold) {
                        dragged = true
                        hideSelectionToolbar()
                        pendingPropertyMenu = -1
                        removeCallbacks(longPress)
                        // A wide table pans sideways; a vertical gesture keeps
                        // scrolling the document.
                        tableDragX = tableScrollMaxX > 0f &&
                            kotlin.math.abs(totalDx) > kotlin.math.abs(totalDy)
                        if (tableDragX) {
                            // Anchor the pan after the drag slop so crossing the
                            // threshold never snaps the table by ~22 px.
                            tableDragStartX = x
                        } else {
                            if (deltaY > 0f) {
                                deltaY = (deltaY - threshold).coerceAtLeast(0f)
                            } else {
                                deltaY = (deltaY + threshold).coerceAtMost(0f)
                            }
                        }
                    }
                }
                if (dragged) {
                    lastMotionY = y
                    if (tableDragX) {
                        val nextX = (downScrollX - (x - tableDragStartX))
                            .coerceIn(0f, tableScrollMaxX)
                            .roundToInt()
                            .toFloat()
                        if (kotlin.math.abs(nextX - tableScrollX) >= 1f) {
                            tableScrollX = nextX
                            if (tablePanReady) {
                                tablePanView.scrollX = nextX
                                if (tablePanView.visibility != View.VISIBLE) {
                                    tablePanView.visibility = View.VISIBLE
                                }
                                tablePanView.invalidate()
                            } else {
                                scheduleTablePanRender(downY, nextX)
                            }
                        }
                    } else {
                        if (tablePanReady || tablePanView.visibility == View.VISIBLE) {
                            clearTablePanStrip()
                        }
                        val maxScroll = maxOf(scrollMaxY, knownScroll)
                        val h = safeViewportHeight()
                        val pullLimit = h * OVERSCROLL_PULL_RANGE_VIEWPORTS
                        val currentPull = edgeOverscroll.pull
                        val nextScroll = if (
                            currentPull != 0f &&
                            overscroll != 0f &&
                            deltaY != 0f &&
                            (currentPull < 0f) != (deltaY < 0f)
                        ) {
                            // Returning from an edge stretch: track the finger 1:1
                            // back to the edge so catching a deep bounce never traps
                            // the gesture behind a huge accumulated rubber-band pull.
                            val remaining = overscroll - deltaY
                            if (remaining == 0f || (remaining < 0f) != (overscroll < 0f)) {
                                edgeOverscroll.reset()
                                overscroll = 0f
                                applyScrollTranslation()
                                (knownScroll - remaining).roundToInt().toFloat().coerceIn(0f, maxScroll)
                            } else {
                                edgeOverscroll.restore(
                                    rubberBandPull(-remaining, h).coerceIn(-pullLimit, pullLimit)
                                )
                                knownScroll
                            }
                        } else {
                            edgeOverscroll
                                .drag(deltaY, knownScroll, maxScroll, pullLimit)
                                .roundToInt()
                                .toFloat()
                                .coerceIn(0f, maxScroll)
                        }
                        if (nextScroll != knownScroll) {
                            // A queued caret-reveal band must not fight the user's
                            // scroll; the regular band scheduling takes over.
                            if (rebaseOrigin != null) invalidateBandGeneration()
                            rebaseDisplayScroll = null
                            knownScroll = nextScroll
                            applyScrollTranslation()
                            onScrollChanged?.invoke(knownScroll, scrollMaxY, true)
                            scrollbarOverlay.update(knownScroll, scrollMaxY)
                            checkBandRender(knownScroll)
                        }
                        if (edgeOverscroll.pull != 0f || overscroll != 0f) {
                            // Past the first or last line: stretch the texture
                            // with the rubber-band curve instead of scrolling.
                            overscroll = -rubberBandOffset(edgeOverscroll.pull, h)
                            applyScrollTranslation()
                        }
                    }
                }
            }
            android.view.MotionEvent.ACTION_POINTER_DOWN -> {
                val index = event.actionIndex
                activePointerId = event.getPointerId(index)
                lastMotionY = event.getY(index)
                downX = event.getX(index)
                downY = lastMotionY
            }
            android.view.MotionEvent.ACTION_POINTER_UP -> {
                val actionIndex = event.actionIndex
                if (event.getPointerId(actionIndex) == activePointerId) {
                    val newIndex = if (actionIndex == 0) 1 else 0
                    activePointerId = event.getPointerId(newIndex)
                    lastMotionY = event.getY(newIndex)
                    downX = event.getX(newIndex)
                    downY = lastMotionY
                }
            }
            android.view.MotionEvent.ACTION_UP -> {
                dismissMagnifier()
                removeCallbacks(longPress)
                if (pendingPropertyMenu >= 0) {
                    val index = pendingPropertyMenu
                    pendingPropertyMenu = -1
                    propertyTypeMenu(index)?.let { menu ->
                        settleCaughtOverscroll()
                        onPropertyTypeMenu?.invoke(menu)
                        return true
                    }
                }
                velocityTracker?.addMovement(event)
                activePointerId = android.view.MotionEvent.INVALID_POINTER_ID
                if (tableDragX) {
                    tableDragX = false
                    settleCaughtOverscroll()
                    recycleVelocity()
                    val finalX = tableScrollX.roundToInt().toFloat()
                    if (tablePanView.visibility == View.VISIBLE) {
                        tablePanHideGeneration = bandGeneration.get()
                        tablePanHidePending = true
                    }
                    scheduleTablePanRender(downY, finalX)
                    saveViewport()
                    return true
                }
                if (draggingHandle >= 0) {
                    val releasedHandle = draggingHandle
                    val wasDragged = dragged
                    if (wasDragged) {
                        CoreBridge.nativeEditorDragHandle(
                            surfaceId,
                            draggingHandle,
                            event.x - dragOffsetX,
                            computeDraggedHandleSampleY(event.y) + 1f,
                        )
                    }
                    draggingHandle = -1
                    dragHasLockedRow = false
                    settleCaughtOverscroll()
                    recycleVelocity()
                    syncFromNative(notify = true)
                    syncScrollFromNative()
                    saveViewport()
                    requestRender()
                    if (selectionNonEmpty()) {
                        showSelectionActions()
                    } else {
                        // A tap on the droplet must not cover it with a toolbar;
                        // the caret toolbar is available via long-press.
                        applyInsertionHandleVisible(true)
                        post { syncHandles() }
                    }
                    return true
                }
                if (selecting) {
                    dismissMagnifier()
                    val wasDragging = selectingDrag
                    val wordStart = longPressWordStart
                    val wordEnd = longPressWordEnd
                    selecting = false
                    selectingDrag = false
                    longPressWordStart = -1
                    longPressWordEnd = -1
                    settleCaughtOverscroll()
                    recycleVelocity()
                    if (!wasDragging) {
                        if (wordStart in 0..wordEnd && wordEnd <= mirrorText.length) {
                            selectNative(wordStart, wordEnd)
                        }
                    } else {
                        syncFromNative(notify = true)
                    }
                    saveViewport()
                    requestRender()
                    showActionsForSelection()
                    return true
                }
                if (!dragged) {
                    if (tablePanReady || tablePanView.visibility == View.VISIBLE) {
                        clearTablePanStrip()
                    }
                    if (overscroll != 0f) {
                        // A tap caught the spring: let it finish bouncing.
                        edgeOverscroll.reset()
                        startSettle(0f)
                    }
                    CoreBridge.nativeEditorSetScroll(surfaceId, knownScroll, knownScrollX)
                    onEditorTap?.invoke()
                    val now = SystemClock.uptimeMillis()
                    val doubleTap = now - lastTapTime < 320L &&
                        kotlin.math.abs(event.x - lastTapX) < slop &&
                        kotlin.math.abs(event.y - lastTapY) < slop
                    lastTapTime = now
                    lastTapX = event.x
                    lastTapY = event.y
                    if (doubleTap) {
                        CoreBridge.nativeEditorSelectWord(surfaceId, event.x, event.y)
                        syncSelectionFromNative()
                        syncScrollFromNative()
                        requestFocus()
                        requestRender()
                        helper.invalidateRoot()
                        showActionsForSelection()
                        return true
                    } else {
                        if (handleCodeTap(event.x, event.y)) {
                            return true
                        }
                        val t0 = SystemClock.uptimeMillis()
                        composingStart = -1
                        composingEnd = -1
                        CoreBridge.nativeEditorSelectAt(surfaceId, event.x, event.y, false)
                        val t1 = SystemClock.uptimeMillis()
                        syncSelectionFromNative()
                        syncScrollFromNative()
                        val t2 = SystemClock.uptimeMillis()
                        if (selectionNonEmpty()) {
                            showSelectionActions()
                        } else {
                            hideSelectionToolbar()
                            hideSelectionToolbar()
                            if (!inPreview && !readOnly) {
                                requestFocus()
                                startCaretBlink()
                                applyInsertionHandleVisible(true)
                                post { syncHandles() }
                                reportTextChanged()
                                onCaretPlaced?.invoke()
                            } else if (!readOnly) {
                                startCaretBlink()
                            }
                        }
                        val t3 = SystemClock.uptimeMillis()
                        requestRender()
                        val t4 = SystemClock.uptimeMillis()
                        helper.invalidateRoot()
                        android.util.Log.d("VibecodiumTap", "Tap timing: selectAt=${t1-t0}ms, syncSel=${t2-t1}ms, actions=${t3-t2}ms, reqRender=${t4-t3}ms, total=${t4-t0}ms")
                        return true
                    }
                } else {
                    val tracker = velocityTracker
                    tracker?.computeCurrentVelocity(1000)
                    val vy = tracker?.yVelocity ?: 0f
                    recycleVelocity()
                    val minimum = ViewConfiguration.get(context).scaledMinimumFlingVelocity.toFloat()
                    if (edgeOverscroll.pull != 0f || overscroll != 0f) {
                        // Released while the first/last line was stretched:
                        // spring back with the finger speed instead of flinging.
                        flingMomentum.reset()
                        edgeOverscroll.reset()
                        resumeCaretBlink()
                        startSettle(vy * OVERSCROLL_RELEASE_VELOCITY)
                        val scrollForRust = knownScroll
                        postRenderTask {
                            CoreBridge.nativeEditorSetScroll(surfaceId, scrollForRust, knownScrollX)
                        }
                        checkBandRender(knownScroll)
                        saveViewport()
                        helper.invalidateRoot()
                    } else if (kotlin.math.abs(vy) > minimum) {
                        val baseVy = (vy * FLING_VELOCITY_SCALE)
                            .coerceIn(-FLING_STACK_MAX_VELOCITY, FLING_STACK_MAX_VELOCITY)
                        startFling(flingMomentum.combine(baseVy, event.eventTime, minimum))
                    } else {
                        flingMomentum.reset()
                        resumeCaretBlink()
                        val scrollForRust = knownScroll
                        postRenderTask {
                            CoreBridge.nativeEditorSetScroll(surfaceId, scrollForRust, knownScrollX)
                        }
                        checkBandRender(knownScroll)
                        saveViewport()
                        helper.invalidateRoot()
                    }
                }
            }
            android.view.MotionEvent.ACTION_CANCEL -> {
                flingMomentum.reset()
                activePointerId = android.view.MotionEvent.INVALID_POINTER_ID
                dismissMagnifier()
                removeCallbacks(longPress)
                selecting = false
                selectingDrag = false
                longPressWordStart = -1
                longPressWordEnd = -1
                draggingHandle = -1
                dragHasLockedRow = false
                recycleVelocity()
                if (edgeOverscroll.pull != 0f || overscroll != 0f) {
                    edgeOverscroll.reset()
                    startSettle(0f)
                }
                if (tableDragX) {
                    tableDragX = false
                    val finalX = tableScrollX.roundToInt().toFloat()
                    if (tablePanView.visibility == View.VISIBLE) {
                        tablePanHideGeneration = bandGeneration.get()
                        tablePanHidePending = true
                    }
                    scheduleTablePanRender(downY, finalX)
                    saveViewport()
                    return true
                }
                if (dragged) {
                    resumeCaretBlink()
                    val scrollForRust = knownScroll
                    postRenderTask {
                        CoreBridge.nativeEditorSetScroll(surfaceId, scrollForRust, knownScrollX)
                    }
                    checkBandRender(knownScroll)
                    saveViewport()
                }
            }
        }
        return true
    }

    private fun handleAt(x: Float, y: Float): Int {
        val reach = 16f * resources.displayMetrics.density
        if (selectionNonEmpty()) {
            val currentStart = startHandle?.let(::currentHandlePoint)
            val currentEnd = endHandle?.let(::currentHandlePoint)
            fun contains(handle: PointF?, isEnd: Boolean): Boolean {
                if (handle == null) return false
                val left = if (isEnd) handle.x - reach else handle.x - handleSize - reach
                val right = if (isEnd) handle.x + handleSize + reach else handle.x + reach
                return x in left..right &&
                    y in (handle.y - reach)..(handle.y + handleSize + reach)
            }
            val startHit = contains(currentStart, isEnd = false)
            val endHit = contains(currentEnd, isEnd = true)
            return when {
                startHit && endHit -> if (kotlin.math.abs(x - (currentStart?.x ?: 0f)) <
                    kotlin.math.abs(x - (currentEnd?.x ?: 0f))
                ) 0 else 1
                startHit -> 0
                endHit -> 1
                else -> -1
            }
        } else {
            val ins = insertionHandle?.let(::currentHandlePoint) ?: return -1
            val density = resources.displayMetrics.density
            // The teardrop hangs below the caret row. Keep the grab zone below
            // the caret line and as tall as one full text row, so the drop is
            // easy to catch without stealing taps in the line above it.
            val halfWidth = 26f * density
            val top = ins.y - 1f * density
            val bottom = ins.y + maxOf(handleRowHeight * 1.6f, 44f * density)
            return if (
                x in (ins.x - halfWidth)..(ins.x + halfWidth) &&
                y in top..bottom
            ) 2 else -1
        }
    }

    /**
     * Computes the vertical hit-test coordinate while dragging a handle with
     * row hysteresis, so moving up or down switches lines later and never
     * flickers near a row boundary.
     */
    private fun computeDraggedHandleSampleY(eventY: Float): Float {
        val rawSampleY = eventY - dragOffsetY - dragRowHeight * 0.5f
        if (!dragHasLockedRow || dragRowHeight <= 0f) return rawSampleY
        val upHysteresis = dragRowHeight * HANDLE_DRAG_HYSTERESIS_UP_RATIO
        val downHysteresis = dragRowHeight * HANDLE_DRAG_HYSTERESIS_DOWN_RATIO
        return if (rawSampleY in (dragLockedRowTop - upHysteresis)..(dragLockedRowBottom + downHysteresis)) {
            rawSampleY.coerceIn(dragLockedRowTop + 1f, dragLockedRowBottom - 1f)
        } else {
            rawSampleY
        }
    }

    /** Updates the hysteresis row bounds to follow the moving selection head. */
    private fun updateDragLockedRow() {
        val movingPoint = if (selectionNonEmpty()) {
            if (mirrorSelection < mirrorAnchor) startHandle else endHandle
        } else {
            insertionHandle
        }?.let(::currentHandlePoint) ?: return
        dragLockedRowBottom = movingPoint.y
        dragLockedRowTop = movingPoint.y - dragRowHeight
    }

    private companion object {
        // Extra fraction of a row height required past the top or bottom edge
        // before a handle drag switches to the adjacent line.
        const val HANDLE_DRAG_HYSTERESIS_UP_RATIO = 0.40f
        const val HANDLE_DRAG_HYSTERESIS_DOWN_RATIO = 0.25f
    }

    private fun refreshSelectionFromNative() {
        val state = runCatching { JSONObject(CoreBridge.nativeEditorSelectionState(surfaceId)) }.getOrNull() ?: return

        mirrorSelection = state.optInt("selection", mirrorSelection).coerceIn(0, mirrorText.length)
        mirrorAnchor = state.optInt("anchor", mirrorAnchor).coerceIn(0, mirrorText.length)
        syncHandles()
        notifySelectionToolbar()
        notifySelectionChanged()
        requestRender()
        helper.invalidateRoot()
    }

    private fun findActivity(): Activity? {
        var ctx: Context? = context
        while (ctx is ContextWrapper) {
            if (ctx is Activity) return ctx
            ctx = ctx.baseContext
        }
        return null
    }

    /**
     * Selects a search hit and centers its line in the viewport. Called after
     * the target tab's first frame, so the native layout already belongs to
     * the new note.
     */
    fun revealOffset(offset: Int, length: Int, focusEditor: Boolean = true) {
        mainHandler.post {
            if (!isSurfaceAttached()) return@post
            val max = mirrorText.length
            val start = offset.coerceIn(0, max)
            val end = (offset + length).coerceIn(start, max)
            if (focusEditor) {
                this.focusEditor()
            }
            selectNative(start, end)
            CoreBridge.nativeEditorScrollToCursorCentered(surfaceId)
            mainHandler.post { syncScrollFromNative() }
        }
    }

    /** Paints the in-page find ranges; `active` is -1 when none is selected. */
    fun setFindHighlights(ranges: List<IntRange>, active: Int) {
        val array = JSONArray()
        ranges.forEach { range ->
            if (range.last >= range.first) {
                array.put(JSONArray().put(range.first).put(range.last + 1))
            }
        }
        CoreBridge.nativeEditorSetFindHighlights(surfaceId, array.toString(), active)
    }

    fun clearFindHighlights() {
        CoreBridge.nativeEditorClearFindHighlights(surfaceId)
    }

    /** Applies one inline edit; returns the written index or -1. */
    fun applyProperty(index: Int, key: String, value: String): Int {
        if (readOnly) return -1
        val written = CoreBridge.nativeEditorApplyProperty(surfaceId, index, key, value)
        afterPropertyMutation()
        return written
    }

    /** Type menu payload for one property, used by the context menu. */
    fun propertyTypeMenu(index: Int): PropertyTypeMenuUi? {
        val raw = CoreBridge.nativeEditorPropertyTypeMenu(surfaceId, index) ?: return null
        if (raw.isEmpty()) return null
        return runCatching { parsePropertyTypeMenu(JSONObject(raw)) }.getOrNull()
    }

    /** Moves a property up/down; the core preserves the YAML spelling. */
    fun moveProperty(index: Int, delta: Int): Boolean {
        if (readOnly) return false
        if (!CoreBridge.nativeEditorMoveProperty(surfaceId, index, delta)) return false
        afterPropertyMutation()
        return true
    }

    /**
     * Scrolls a view-space rect into the editor viewport. The add-property
     * field must open on its row inside the block, never floating at the edge
     * when the note is scrolled elsewhere.
     */
    private fun bringViewRectIntoView(top: Float, rectHeight: Float): Boolean {
        val viewport = (if (height > 0) height else measuredHeight).toFloat()
        val margin = 12f * resources.displayMetrics.density
        val upper = (if (topInset >= 0f) topInset else 0f) + margin
        val lower = viewport - (if (bottomInset >= 0f) bottomInset else 0f) - margin
        val delta = when {
            top < upper -> top - upper
            top + rectHeight > lower -> top + rectHeight - lower
            else -> return false
        }
        val target = (knownScroll + delta).coerceIn(0f, ensureScrollMaxY())
        if (kotlin.math.abs(target - knownScroll) < 0.5f) return false
        CoreBridge.nativeEditorSetScroll(surfaceId, target, knownScrollX)
        syncScrollFromNative()
        saveViewport()
        requestRender()
        return true
    }

    /** Scrolls the note by [dy] pixels; used to keep an open field visible. */
    fun scrollByPixels(dy: Float) {
        if (dy == 0f || !isSurfaceAttached()) return
        val target = (knownScroll + dy).coerceIn(0f, ensureScrollMaxY())
        if (kotlin.math.abs(target - knownScroll) < 0.5f) return
        CoreBridge.nativeEditorSetScroll(surfaceId, target, knownScrollX)
        syncScrollFromNative()
        saveViewport()
        requestRender()
    }

    /** Type icon painted on the add row while its field is open. */
    fun setAddPropertyType(type: String) {
        CoreBridge.nativeEditorSetAddPropertyType(surfaceId, type)
    }

    /** Tells the core that a Compose property field owns the caret. */
    fun setPropertyEditingActive(active: Boolean) {
        propertyEditingActive = active
        CoreBridge.nativeEditorSetPropertyEditingActive(surfaceId, active)
    }

    /** Marks the add row as an active input so its button label is hidden. */
    fun setPropertiesAddActive(active: Boolean) {
        if (readOnly) return
        CoreBridge.nativeEditorSetPropertiesAddActive(surfaceId, active)
        requestRender()
    }

    /** Adds frontmatter if needed and returns the add-row field payload. */
    fun beginAddProperty(): PropertyInlineUi? {
        if (readOnly) return null
        if (!CoreBridge.nativeEditorEnsureFrontmatter(surfaceId)) return null
        afterPropertyMutation()
        refreshLayoutInfo()
        requestRender()
        var payload = propertyInline(-1, "key") ?: return null
        if (bringViewRectIntoView(payload.y, payload.height)) {
            refreshLayoutInfo()
            payload = propertyInline(-1, "key") ?: payload
        }
        return payload
    }

    /** Shows raw YAML so the user can edit the frontmatter source. */
    fun showPropertiesSource(): Boolean {
        if (readOnly) return false
        if (!CoreBridge.nativeEditorShowPropertiesSource(surfaceId)) return false
        syncSelectionFromNative()
        refreshLayoutInfo()
        syncHandles()
        requestFocus()
        startCaretBlink()
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        imm?.showSoftInput(this, InputMethodManager.SHOW_IMPLICIT)
        requestRender()
        return true
    }

    /** Frontmatter tags for tag autocomplete. */
    fun propertyTags(): List<String> {
        val raw = CoreBridge.nativeEditorPropertyTags(surfaceId) ?: return emptyList()
        if (raw.isEmpty()) return emptyList()
        val array = runCatching { JSONArray(raw) }.getOrNull() ?: return emptyList()
        return List(array.length()) { index -> array.optString(index) }
    }

    /** Existing property names for key autocomplete. */
    fun propertyKeys(): List<String> {
        val raw = CoreBridge.nativeEditorPropertyKeys(surfaceId) ?: return emptyList()
        if (raw.isEmpty()) return emptyList()
        val array = runCatching { JSONArray(raw) }.getOrNull() ?: return emptyList()
        return List(array.length()) { index -> array.optString(index) }
    }

    /** 0 = usable, 1 = empty, 2 = duplicate. */
    fun propertyKeyState(key: String, exclude: Int): Int =
        CoreBridge.nativeEditorPropertyKeyState(surfaceId, key, exclude)

    /** Renames a property preserving its value spelling. */
    fun renameProperty(index: Int, key: String): Boolean {
        if (readOnly) return false
        val renamed = CoreBridge.nativeEditorRenameProperty(surfaceId, index, key)
        if (renamed) afterPropertyMutation()
        return renamed
    }

    fun setPropertiesCollapsed(collapsed: Boolean) {
        CoreBridge.nativeEditorSetPropertiesCollapsed(surfaceId, collapsed)
    }

    /** Applies the type picked in the menu; returns false when rejected. */
    fun setPropertyType(index: Int, type: String, defaultDate: String): Boolean {
        if (readOnly) return false
        val applied = CoreBridge.nativeEditorSetPropertyType(surfaceId, index, type, defaultDate)
        if (applied) afterPropertyMutation()
        return applied
    }

    /** Removes one property from the type menu. */
    fun deleteProperty(index: Int) {
        if (readOnly) return
        CoreBridge.nativeEditorDeleteProperty(surfaceId, index)
        afterPropertyMutation()
    }

    /** Re-reads one field's rect after the panel scrolled or resized. */
    fun propertyInline(index: Int, field: String): PropertyInlineUi? {
        // The core returns a null jstring when the row is no longer painted,
        // for example while the document is momentarily re-wrapped.
        val raw = CoreBridge.nativeEditorPropertyInline(surfaceId, index, field) ?: return null
        if (raw.isEmpty()) return null
        return runCatching { parsePropertyInline(JSONObject(raw)) }.getOrNull()
    }

    private fun parsePropertyInline(action: JSONObject): PropertyInlineUi? {
        if (action.optString("kind") != "properties_inline") return null
        val items = action.optJSONArray("items")
        return PropertyInlineUi(
            index = action.optInt("index", -1),
            isNew = action.optBoolean("isNew", false),
            field = action.optString("field", "key"),
            type = action.optString("type", "text"),
            items = if (items == null) {
                emptyList()
            } else {
                List(items.length()) { items.optString(it) }
            },
            tag = action.optBoolean("tag", false),
            reserved = action.optBoolean("reserved", false),
            assigned = action.optBoolean("assigned", false),
            warning = action.optBoolean("warning", false),
            key = action.optString("key"),
            value = action.optString("value"),
            text = action.optString("text"),
            x = action.optDouble("x", 0.0).toFloat(),
            y = action.optDouble("y", 0.0).toFloat(),
            width = action.optDouble("width", 0.0).toFloat(),
            height = action.optDouble("height", 0.0).toFloat(),
            fontPx = action.optDouble("font", 0.0).toFloat(),
            cardRgb = action.optInt("card", 0),
        )
    }

    private fun parsePropertyContext(action: JSONObject): PropertyContextUi? {
        if (action.optString("kind") != "properties_context") return null
        return PropertyContextUi(
            index = action.optInt("index", -1),
            key = action.optString("key"),
            value = action.optString("value"),
            type = action.optString("type", "text"),
            assigned = action.optBoolean("assigned", false),
            warning = action.optBoolean("warning", false),
            checked = action.optBoolean("checked", false),
            reserved = action.optBoolean("reserved", false),
            x = action.optDouble("x", 0.0).toFloat(),
            y = action.optDouble("y", 0.0).toFloat(),
            width = action.optDouble("width", 0.0).toFloat(),
            height = action.optDouble("height", 0.0).toFloat(),
            fontPx = action.optDouble("font", 0.0).toFloat(),
            cardRgb = action.optInt("card", 0),
        )
    }

    private fun parsePropertyTypeMenu(action: JSONObject): PropertyTypeMenuUi? {
        if (action.optString("kind") != "properties_type_menu") return null
        return PropertyTypeMenuUi(
            index = action.optInt("index", -1),
            type = action.optString("type", "text"),
            inferred = action.optString("inferred", "text"),
            reserved = action.optBoolean("reserved", false),
            assigned = action.optBoolean("assigned", false),
            warning = action.optBoolean("warning", false),
            checked = action.optBoolean("checked", false),
            value = action.optString("value"),
            key = action.optString("key"),
            x = action.optDouble("x", 0.0).toFloat(),
            y = action.optDouble("y", 0.0).toFloat(),
            height = action.optDouble("height", 0.0).toFloat(),
            fontPx = action.optDouble("font", 0.0).toFloat(),
            cardRgb = action.optInt("card", 0),
        )
    }

    private fun afterPropertyMutation() {
        syncFromNative(notify = true)
        syncAfterEdit()
        notifySelectionChanged()
        requestRender()
    }

    /** Current selection range `(start, end)` in UTF-16 offsets inside [mirrorText]. */
    fun selectionRange(): Pair<Int, Int> {
        val max = mirrorText.length
        val start = minOf(mirrorAnchor, mirrorSelection).coerceIn(0, max)
        val end = maxOf(mirrorAnchor, mirrorSelection).coerceIn(start, max)
        return start to end
    }

    /** Inserts [text] at the caret (or replaces the active selection) through the native undo stack. */
    fun insertText(text: String) {
        if (readOnly || inPreview || text.isEmpty()) return
        applyInsert(text)
    }

    /** Replaces one range through the native undo stack. */
    fun replaceRange(start: Int, end: Int, text: String) {
        val max = mirrorText.length
        val from = start.coerceIn(0, max)
        val to = end.coerceIn(from, max)
        applyReplace(from, to, text)
    }

    /** Hides the native caret while a Compose property cell has focus. */
    fun suspendPropertyEditing() {
        setPropertyEditingActive(true)
        removeCallbacks(caretBlink)
        applyCaretVisible(false)
        applyInsertionHandleVisible(false)
        hideSelectionToolbar()
    }

    /** Restores the caret once the property overlay is gone. */
    fun resumePropertyEditing() {
        setPropertyEditingActive(false)
        if (readOnly || inPreview) return
        if (hasFocus()) startCaretBlink()
    }

    fun focusEditor() {
        if (inPreview) return
        requestFocus()
        applyCaretVisible(true)
        startCaretBlink()
        applyInsertionHandleVisible(true)
        syncHandles()
        requestRender()
        post {
            if (inPreview) return@post
            requestFocus()
            applyCaretVisible(true)
            startCaretBlink()
            applyInsertionHandleVisible(true)
            syncHandles()
            requestRender()
        }
    }

    fun showKeyboard() {
        if (inPreview) return
        focusEditor()
        // Floating keyboards may not report IME visibility at all, so reveal
        // the caret from the explicit "show keyboard" action itself.
        onKeyboardShown()
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        val window = findActivity()?.window
        if (window != null) {
            WindowCompat.getInsetsController(window, this).show(WindowInsetsCompat.Type.ime())
        }
        imm?.showSoftInput(this, 0)
        post {
            if (inPreview) return@post
            if (window != null) {
                WindowCompat.getInsetsController(window, this).show(WindowInsetsCompat.Type.ime())
            }
            imm?.showSoftInput(this, 0)
        }
    }

    fun hideKeyboard() {
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        windowToken?.let { imm?.hideSoftInputFromWindow(it, 0) }
        val window = findActivity()?.window
        if (window != null) {
            WindowCompat.getInsetsController(window, this).hide(WindowInsetsCompat.Type.ime())
        }
        post {
            windowToken?.let { imm?.hideSoftInputFromWindow(it, 0) }
            if (window != null) {
                WindowCompat.getInsetsController(window, this).hide(WindowInsetsCompat.Type.ime())
            }
        }
    }

    fun recalculateScrollMetrics() {
        postRenderTask {
            if (!isSurfaceAttached()) return@postRenderTask
            val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
            val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: scrollMaxY
            val rustScroll = info?.optDouble("scroll", knownScroll.toDouble())?.toFloat() ?: knownScroll
            val targetScroll = rustScroll.coerceIn(0f, newMaxY)
            mainHandler.post {
                knownScroll = targetScroll
                scrollMaxY = newMaxY
                applyScrollTranslation()
                scrollbarOverlay.update(knownScroll, scrollMaxY)
                onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
            }
        }
    }

    fun onKeyboardDismissed() {
        if (inPreview) return
        applyCaretVisible(true)
        startCaretBlink()
        applyInsertionHandleVisible(true)
        requestRender()
        recalculateScrollMetrics()
    }

    /**
     * Reveals the caret when the IME becomes visible. A docked keyboard also
     * does this through the bottom inset, but floating keyboards report no
     * inset at all, so this path is required for them.
     */
    fun onKeyboardShown() {
        // A property cell owns the input: revealing the native caret would
        // scroll the note away from that property row.
        if (inPreview || propertyEditingActive) return
        postRenderTask {
            if (!isSurfaceAttached()) return@postRenderTask
            CoreBridge.nativeEditorScrollToCursor(surfaceId)
            mainHandler.post { syncScrollFromNative() }
        }
    }

    fun setOnCaretPlaced(listener: (() -> Unit)?) {
        if (onCaretPlaced === listener) return
        onCaretPlaced = listener
    }

    /** Notifies the host on a tap so it can confirm an open property cell. */
    fun setOnEditorTap(listener: (() -> Unit)?) {
        onEditorTap = listener
    }

    private fun recycleVelocity() {
        velocityTracker?.recycle()
        velocityTracker = null
    }

    private fun stopFling() {
        flinging = false
        scroller.abortAnimation()
        cancelFrame(flingRunnable)
    }

    private fun stopSettle() {
        if (!settling && settleLastNanos == 0L) return
        settling = false
        settleLastNanos = 0L
        cancelFrame(settleFrame)
    }

    /**
     * Springs the stretched edge back to the content bounds. [initialVelocity]
     * carries the finger speed into the bounce; zero makes it a pure release.
     */
    private fun startSettle(initialVelocity: Float) {
        stopSettle()
        if (overscroll == 0f && kotlin.math.abs(initialVelocity) < 1f) {
            overscroll = 0f
            applyScrollTranslation()
            saveViewport()
            return
        }
        overscrollVelocity = initialVelocity.coerceIn(-4000f, 4000f)
        settling = true
        settleLastNanos = 0L
        postFrame(settleFrame)
    }

    /** Releases a caught stretch back to the resting edge on early-return gestures. */
    private fun settleCaughtOverscroll() {
        if (edgeOverscroll.pull != 0f || overscroll != 0f) {
            edgeOverscroll.reset()
            startSettle(0f)
        }
    }

    /** Drops an in-flight edge stretch, e.g. when a native scroll takes over. */
    private fun cancelOverscroll() {
        if (!settling && edgeOverscroll.pull == 0f && overscroll == 0f) return
        stopSettle()
        edgeOverscroll.reset()
        overscroll = 0f
        overscrollVelocity = 0f
        applyScrollTranslation()
    }

    private fun startFling(vy: Float) {
        val viewport = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
        val maxY = viewport?.optDouble("max_y", scrollMaxY.toDouble())?.toFloat() ?: scrollMaxY
        if (maxY <= 0f) return
        cancelOverscroll()
        scrollMaxY = maxY
        removeCallbacks(saveAfterFling)
        suspendCaretBlink()
        scroller.abortAnimation()
        // Allow the fling itself to overhang the first/last line; flingRunnable
        // folds that overhang into the rubber-band translation and then settles.
        flingDirection = if (vy >= 0f) 1f else -1f
        scroller.fling(knownScroll, -vy)
        flinging = true
        checkBandRender(knownScroll)
        postFrame(flingRunnable)
    }

    override fun onDetachedFromWindow() {
        saveViewport()
        recycleAllTabSnapshots()
        flingMomentum.reset()
        stopFling()
        stopSettle()
        edgeOverscroll.reset()
        overscroll = 0f
        overscrollVelocity = 0f
        recycleVelocity()
        dismissMagnifier()
        hideSelectionToolbar()
        hideSelectionToolbar()
        removeCallbacks(longPress)
        removeCallbacks(caretBlink)
        removeCallbacks(saveAfterFling)
        removeCallbacks(hideInsertionRunnable)
        removeCallbacks(resetCopiedCode)
        super.onDetachedFromWindow()
    }

    private fun notifySelectionChanged() {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            imm?.updateSelection(this, mirrorAnchor, mirrorSelection, composingStart, composingEnd)
            if (extractedTextToken != 0) {
                val et = ExtractedText()
                et.startOffset = 0
                et.partialStartOffset = -1
                et.partialEndOffset = -1
                val len = mirrorText.length
                et.selectionStart = mirrorAnchor.coerceIn(0, len)
                et.selectionEnd = mirrorSelection.coerceIn(0, len)
                et.text = mirrorText
                imm?.updateExtractedText(this, extractedTextToken, et)
            }
        } else {
            mainHandler.post { notifySelectionChanged() }
        }
    }

    private fun syncSelectionFromNative() {
        val packed = CoreBridge.nativeEditorGetSelection(surfaceId)
        val selection = (packed ushr 32).toInt().coerceIn(0, mirrorText.length)
        val anchor = (packed.toInt()).coerceIn(0, mirrorText.length)
        mirrorSelection = selection
        mirrorAnchor = anchor
        syncHandles()
        notifySelectionToolbar()
        notifySelectionChanged()
    }

    private fun syncFromNative(notify: Boolean) {
        val state = runCatching { JSONObject(CoreBridge.nativeEditorState(surfaceId)) }.getOrNull() ?: return
        val text = state.optString("text")
        val selection = state.optInt("selection", 0).coerceIn(0, text.length)
        mirrorText = text
        mirrorSelection = selection
        mirrorAnchor = state.optInt("anchor", selection).coerceIn(0, text.length)
        refreshLines()
        syncHandles()
        notifySelectionToolbar()
        notifySelectionChanged()
        if (notify) {
            rememberEmittedText(text)
            onTextChanged(text, selection)
        }
    }

    /** After typing the native editor may scroll to the caret; rebase the band. */
    /**
     * Pulls the scroll the core settled on after a native call that can move
     * the caret, and rebases the band to it. The band origin and [knownScroll]
     * must describe the same frame: a band queued for a stale scroll paints
     * against new content and makes the text jump or expose blank strips.
     */
    private fun syncScrollFromNative(): Boolean {
        cancelOverscroll()
        val info = runCatching { JSONObject(CoreBridge.nativeEditorViewport(surfaceId)) }.getOrNull()
        val newMaxY = info?.optDouble("max_y", 0.0)?.toFloat()?.coerceAtLeast(0f) ?: scrollMaxY
        val coreScroll = if (info != null && info.has("scroll")) {
            info.optDouble("scroll", 0.0).toFloat()
        } else {
            CoreBridge.nativeEditorScroll(surfaceId)
        }
        val newScroll = coreScroll.roundToInt().toFloat().coerceIn(0f, newMaxY)
        if (kotlin.math.abs(newScroll - coreScroll) > 0.5f) {
            // The core scroll is past the new content height (a line removal,
            // a font/inset change). Write the clamped value back so the next
            // paint and the band agree.
            CoreBridge.nativeEditorSetScroll(surfaceId, newScroll, 0f)
        }
        val previousScroll = knownScroll
        val previousMaxY = scrollMaxY
        knownScroll = newScroll
        scrollMaxY = newMaxY
        scrollbarOverlay.update(knownScroll, scrollMaxY)
        onScrollChanged?.invoke(knownScroll, scrollMaxY, false)
        if (insertionHandle != null && !selectionNonEmpty()) {
            syncHandles()
        }
        val scrollChanged = kotlin.math.abs(newScroll - previousScroll) > 0.5f ||
            kotlin.math.abs(newMaxY - previousMaxY) > 0.5f
        if (!scrollChanged) return false
        val maxOrigin = maxOf(scrollMaxY, knownScroll)
        val keepBand = kotlin.math.abs(newScroll - previousScroll) <= 0.5f &&
            bandOrigin <= maxOrigin + 0.5f &&
            bandCoversScroll(bandOrigin, knownScroll)
        noteBandDirection(newScroll)
        val target = if (keepBand) {
            bandOrigin.coerceIn(0f, maxOrigin).roundToInt().toFloat()
        } else {
            bandTargetOrigin(knownScroll, maxOrigin)
        }
        invalidateBandGeneration()
        if (!keepBand) {
            rebaseDisplayScroll = previousScroll
            rebaseOrigin = target
        }
        scheduleBandRender(target, force = true)
        return true
    }

    private fun syncAfterEdit(): Boolean {
        val scheduled = syncScrollFromNative()
        reportHistoryState()
        return scheduled
    }

    fun setOnHistoryChanged(listener: ((Boolean, Boolean) -> Unit)?) {
        onHistoryChanged = listener
        reportHistoryState()
    }

    /**
     * Compose owns the floating selection toolbar: this listener receives its
     * anchor and clipboard state, or null when the bar should disappear.
     */
    fun setOnSelectionToolbarChange(listener: ((SelectionToolbarState?) -> Unit)?) {
        onSelectionToolbarChange = listener
        if (selectionToolbarVisible) notifySelectionToolbar()
    }

    fun dismissSelectionToolbar() {
        hideSelectionToolbar()
    }

    fun cutSelectionToClipboard() {
        if (copySelection()) applyDelete(0, 0)
    }

    fun copySelectionToClipboard() {
        copySelection()
    }

    fun pasteFromClipboard() {
        pasteClipboard()
    }

    fun selectAllText() {
        composingStart = -1
        composingEnd = -1
        selectNative(0, mirrorText.length)
        showSelectionActions()
    }

    fun undo() = applyHistory(undo = true)

    fun redo() = applyHistory(undo = false)

    fun canUndo(): Boolean = runCatching { CoreBridge.nativeEditorCanUndo(surfaceId) }.getOrDefault(false)

    fun canRedo(): Boolean = runCatching { CoreBridge.nativeEditorCanRedo(surfaceId) }.getOrDefault(false)

    /** Applies one core undo/redo step and mirrors the result like an edit. */
    private fun applyHistory(undo: Boolean) {
        if (undo) {
            if (!canUndo()) return
        } else if (!canRedo()) return
        applyInsertionHandleVisible(false)
        val state = runCatching {
            JSONObject(
                if (undo) CoreBridge.nativeEditorUndo(surfaceId)
                else CoreBridge.nativeEditorRedo(surfaceId),
            )
        }.getOrNull() ?: return
        dictationPreview = ""
        mirrorText = state.optString("text")
        mirrorSelection = state.optInt("selection", 0).coerceIn(0, mirrorText.length)
        mirrorAnchor = state.optInt("anchor", mirrorSelection).coerceIn(0, mirrorText.length)
        refreshLines()
        val scrollScheduled = syncAfterEdit()
        syncHandles()
        hideSelectionToolbar()
        startCaretBlink()
        reportTextChanged()
        notifySelectionChanged()
        if (!scrollScheduled) requestRender()
        reportHistoryState()
    }

    private fun reportHistoryState() {
        val canUndo = canUndo()
        val canRedo = canRedo()
        mainHandler.post {
            if (canUndo == reportedCanUndo && canRedo == reportedCanRedo) return@post
            reportedCanUndo = canUndo
            reportedCanRedo = canRedo
            onHistoryChanged?.invoke(canUndo, canRedo)
        }
    }

    private fun applyInsert(
        text: String,
        showHandle: Boolean = false,
        notifySelection: Boolean = true,
    ) {
        if (text.isEmpty()) {
            if (selectionNonEmpty()) applyDelete(0, 0, notifySelection = notifySelection)
            return
        }
        val rawState = runCatching { CoreBridge.nativeEditorInsert(surfaceId, text) }.getOrNull() ?: return
        if (!applyEditorDelta(rawState)) return
        dictationPreview = ""
        // Publish the scroll the core settled on before anything repaints, so
        // the first frame after the edit already shows the final position and
        // the text cannot jump for a frame at the old scroll.
        val scrollScheduled = syncAfterEdit()
        syncHandles()
        if (!showHandle) applyInsertionHandleVisible(false)
        hideSelectionToolbar()
        startCaretBlink()
        reportTextChanged()
        if (showHandle) applyInsertionHandleVisible(true)
        if (notifySelection) notifySelectionChanged()
        if (!scrollScheduled) requestRender()
    }

    private fun dictationJoined(text: String): String {
        val clean = text.trim().replace('\n', ' ').replace('\r', ' ')
        if (clean.isEmpty()) return ""
        val needsSpace = !selectionNonEmpty() &&
            mirrorSelection > 0 &&
            !mirrorText[mirrorSelection - 1].isWhitespace()
        return if (needsSpace) " $clean" else clean
    }

    /** Shows or clears the ephemeral underlined streaming dictation draft. */
    fun setDictationPreview(text: String) {
        if (inPreview) return
        val next = if (text.isBlank()) "" else dictationJoined(text)
        if (next == dictationPreview) return
        dictationPreview = next
        CoreBridge.nativeEditorSetDictationPreview(surfaceId, next)
        syncScrollFromNative()
        if (next.isNotEmpty()) {
            applyInsertionHandleVisible(false)
            hideSelectionToolbar()
        }
        startCaretBlink()
        requestRender()
    }

    /** Inserts one finalized dictation phrase as a normal editor edit. */
    fun insertDictation(text: String) {
        if (inPreview || text.isEmpty()) return
        dictationPreview = ""


        dictationPreview = ""
        val joined = dictationJoined(text)
        if (joined.isNotEmpty()) applyInsert(joined)
    }

    /** Inserts a newline at the caret when the IME is hidden. */
    fun insertNewline() {
        if (readOnly || inPreview) return
        composingStart = -1
        composingEnd = -1
        applyInsert("\n")
    }

    /** Deletes the selection or the character before the caret when the IME is hidden. */
    fun backspace() {
        if (readOnly || inPreview) return
        if (selectionNonEmpty()) {
            composingStart = -1
            composingEnd = -1
            applyDelete(0, 0)
        } else {
            deleteBackward(1, 0)
        }
    }

    /**
     * Applies a formatting command to the current selection or caret and keeps
     * the touched text selected, so markers can be removed or extended without
     * selecting the range again.
     */
    fun applyFormatting(action: FormattingAction) {
        if (inPreview) return
        // MarkdownFormatting counts Unicode code points; the mirror uses UTF-16.
        val textLength = mirrorText.length
        var anchor = mirrorText.codePointCount(0, mirrorAnchor.coerceIn(0, textLength))
        var selection = mirrorText.codePointCount(0, mirrorSelection.coerceIn(0, textLength))
        if (action.isGrammar && anchor == selection) {
            MarkdownFormatting.wordRangeAt(mirrorText, anchor)?.let { (start, end) ->
                anchor = start
                selection = end
            }
        }
        val edit = MarkdownFormatting.apply(mirrorText, anchor, selection, action)
        if (edit.start == edit.end && edit.replacement.isEmpty()) return
        val editStart = codePointOffsetToUtf16(mirrorText, edit.start)
        val editEnd = codePointOffsetToUtf16(mirrorText, edit.end)
        applyReplace(editStart, editEnd, edit.replacement)
        val start = codePointOffsetToUtf16(mirrorText, edit.start + edit.selectStart)
            .coerceIn(0, mirrorText.length)
        val end = codePointOffsetToUtf16(mirrorText, edit.start + edit.selectEnd)
            .coerceIn(0, mirrorText.length)
        selectNative(start, end)
        if (start == end) {
            applyInsertionHandleVisible(true)
        } else {
            showSelectionActions()
        }
        // Keep the tab's stored selection in sync with the range kept after
        // formatting; applyReplace reported the plain end-of-edit caret.
        reportTextChanged()
    }

    private fun applyReplace(
        start: Int,
        end: Int,
        text: String,
        notifySelection: Boolean = true,
    ) {
        val rawState = runCatching {
            CoreBridge.nativeEditorReplace(surfaceId, start, end, text)
        }.getOrNull() ?: return
        if (!applyEditorDelta(rawState)) return
        dictationPreview = ""
        val scrollScheduled = syncAfterEdit()
        syncHandles()
        applyInsertionHandleVisible(false)
        hideSelectionToolbar()
        startCaretBlink()
        reportTextChanged()
        if (notifySelection) notifySelectionChanged()
        if (!scrollScheduled) requestRender()
    }

    private fun applyDelete(
        before: Int,
        after: Int,
        notifySelection: Boolean = true,
    ) {
        val rawState = runCatching {
            CoreBridge.nativeEditorDelete(surfaceId, before, after)
        }.getOrNull() ?: return
        if (!applyEditorDelta(rawState)) return
        dictationPreview = ""
        val scrollScheduled = syncAfterEdit()
        syncHandles()
        applyInsertionHandleVisible(false)
        hideSelectionToolbar()
        startCaretBlink()
        reportTextChanged()
        if (notifySelection) notifySelectionChanged()
        if (!scrollScheduled) requestRender()
    }
}

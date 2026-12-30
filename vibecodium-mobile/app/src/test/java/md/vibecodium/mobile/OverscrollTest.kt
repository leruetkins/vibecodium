package md.vibecodium.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Unit tests for the editor's browser-style edge overscroll: the rubber-band
 * curve, its inverse, and the raw-pull bookkeeping that lets a reversed drag
 * un-stretch before the document scrolls again.
 */
class OverscrollTest {

    private val viewport = 2400
    private val limit = viewport * 0.30f // 720f

    @Test
    fun rubberBandIsZeroAndOddSymmetric() {
        assertEquals(0f, rubberBandOffset(0f, viewport), 0f)
        for (pull in listOf(10f, 120f, 640f, 2500f)) {
            val down = rubberBandOffset(pull, viewport)
            val up = rubberBandOffset(-pull, viewport)
            assertEquals("Positive pull stretches down", down, -up, 0.001f)
        }
    }

    @Test
    fun rubberBandStartsSoftAndSaturates() {
        // Small pulls move less than the finger, like a rubber band.
        val small = rubberBandOffset(100f, viewport)
        assertTrue("Small pull must be damped", small > 0f && small < 100f)

        // Large pulls approach, but never exceed, the viewport fraction.
        val huge = rubberBandOffset(100_000f, viewport)
        assertTrue("Stretch must stay under the limit", huge < limit)
        assertTrue("Stretch must approach the limit", huge > limit * 0.98f)

        // Monotonic in the pull distance.
        var previous = 0f
        for (pull in listOf(20f, 80f, 300f, 900f, 2400f)) {
            val offset = rubberBandOffset(pull, viewport)
            assertTrue("Offset must grow with the pull", offset > previous)
            previous = offset
        }
    }

    @Test
    fun pullInvertsOffset() {
        for (offset in listOf(-500f, -120f, -20f, 0f, 20f, 120f, 500f, 719f)) {
            val pull = rubberBandPull(offset, viewport)
            val roundTrip = rubberBandOffset(pull, viewport)
            assertEquals("Pull must invert the offset", offset, roundTrip, 0.5f)
        }
    }

    @Test
    fun dragInsideBoundsScrollsWithoutPull() {
        val edge = EdgeOverscroll()
        assertEquals(140f, edge.drag(140f, scroll = 0f, maxScroll = 5000f, pullLimit = 7200f), 0f)
        assertEquals(0f, edge.pull, 0f)

        assertEquals(4900f, edge.drag(-160f, scroll = 5060f, maxScroll = 5000f, pullLimit = 7200f), 0f)
        assertEquals(0f, edge.pull, 0f)
    }

    @Test
    fun topEdgeAccumulatesPullAndKeepsScrollAtZero() {
        val edge = EdgeOverscroll()
        assertEquals(0f, edge.drag(-60f, scroll = 0f, maxScroll = 5000f, pullLimit = 7200f), 0f)
        assertEquals(-60f, edge.pull, 0f)

        assertEquals(0f, edge.drag(-90f, scroll = 0f, maxScroll = 5000f, pullLimit = 7200f), 0f)
        assertEquals(-150f, edge.pull, 0f)
    }

    @Test
    fun reversingAtTopSpendsPullBeforeScrolling() {
        val edge = EdgeOverscroll()
        edge.drag(-150f, scroll = 0f, maxScroll = 5000f, pullLimit = 7200f)

        // Finger returns 100 px: the stretch shrinks, the document stays put.
        assertEquals(0f, edge.drag(100f, scroll = 0f, maxScroll = 5000f, pullLimit = 7200f), 0f)
        assertEquals(-50f, edge.pull, 0f)

        // Crossing the edge starts scrolling past the released stretch.
        assertEquals(30f, edge.drag(80f, scroll = 0f, maxScroll = 5000f, pullLimit = 7200f), 0f)
        assertEquals(0f, edge.pull, 0f)
    }

    @Test
    fun bottomEdgeMirrorsTheTop() {
        val edge = EdgeOverscroll()
        val max = 5000f
        assertEquals(max, edge.drag(70f, scroll = max, maxScroll = max, pullLimit = 7200f), 0f)
        assertEquals(70f, edge.pull, 0f)

        // Reversing consumes the pull first.
        assertEquals(max, edge.drag(-40f, scroll = max, maxScroll = max, pullLimit = 7200f), 0f)
        assertEquals(30f, edge.pull, 0f)

        assertEquals(max - 10f, edge.drag(-40f, scroll = max, maxScroll = max, pullLimit = 7200f), 0f)
        assertEquals(0f, edge.pull, 0f)
    }

    @Test
    fun rawPullIsBounded() {
        val edge = EdgeOverscroll()
        edge.drag(-10_000f, scroll = 0f, maxScroll = 5000f, pullLimit = 600f)
        assertEquals(-600f, edge.pull, 0f)

        // A restored pull continues the same way as an accumulating drag.
        val caught = EdgeOverscroll()
        caught.restore(rubberBandPull(300f, viewport))
        assertEquals(5000f, caught.drag(-20f, scroll = 5000f, maxScroll = 5000f, pullLimit = 7200f), 0f)
        assertTrue("Restored pull must shrink", caught.pull < rubberBandPull(300f, viewport))
    }

    @Test
    fun oppositeEdgePullIsDroppedInsteadOfTrappingScroll() {
        val edge = EdgeOverscroll()
        val max = 5000f

        // Top-edge pull caught at the bottom (rebound past zero) must not block scrolling up.
        edge.restore(-3f)
        assertEquals(max - 40f, edge.drag(-40f, scroll = max, maxScroll = max, pullLimit = 7200f), 0f)
        assertEquals(0f, edge.pull, 0f)

        // Bottom-edge pull caught at the top must not block scrolling down.
        edge.restore(3f)
        assertEquals(40f, edge.drag(40f, scroll = 0f, maxScroll = max, pullLimit = 7200f), 0f)
        assertEquals(0f, edge.pull, 0f)

        // Stale pull inside the document bounds must clear immediately.
        edge.restore(-50f)
        assertEquals(960f, edge.drag(-40f, scroll = 1000f, maxScroll = max, pullLimit = 7200f), 0f)
        assertEquals(0f, edge.pull, 0f)
    }
}

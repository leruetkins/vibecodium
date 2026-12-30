package md.vibecodium.mobile

/**
 * Line-based three-way merge, ported from the desktop engine's `sync/merge.rs`.
 *
 * Non-overlapping edits on both sides are combined cleanly. Two independent
 * insertions at the same line boundary are both kept instead of displacing one.
 * Only truly conflicting replacements keep `external` and return the displaced
 * local lines so the caller can preserve them in a conflict copy.
 */
object SyncMerge {
    const val COARSE_MERGE_THRESHOLD = 1000
    const val MERGE_LIMIT_BYTES = 1024 * 1024

    data class LineHunk(
        val from: Int,
        val to: Int,
        val lines: List<String>,
    )

    data class LineDiff(
        val hunks: List<LineHunk>,
        val coarse: Boolean,
    )

    data class MergeResult(
        val text: String,
        val changed: Boolean,
        val displaced: List<String>,
        val coarse: Boolean,
    )

    private data class SidedHunk(
        val hunk: LineHunk,
        val external: Boolean,
    )

    private class OpenHunk(val from: Int) {
        var to: Int = from
        val lines: MutableList<String> = mutableListOf()
        fun build(): LineHunk = LineHunk(from, to, lines)
    }

    fun splitLines(text: String): List<String> = text.split('\n')

    fun isMergeableNote(path: String): Boolean {
        val ext = path.substringAfterLast('/').substringAfterLast('.', "").lowercase()
        return ext == "md" || ext == "markdown" || ext == "txt"
    }

    fun lineDiff(base: List<String>, next: List<String>): LineDiff {
        val limit = minOf(base.size, next.size)
        var head = 0
        while (head < limit && base[head] == next[head]) head += 1
        var tail = 0
        while (tail < limit - head && base[base.size - 1 - tail] == next[next.size - 1 - tail]) {
            tail += 1
        }

        val baseMiddle = base.subList(head, base.size - tail)
        val nextMiddle = next.subList(head, next.size - tail)
        if (baseMiddle.isEmpty() && nextMiddle.isEmpty()) {
            return LineDiff(emptyList(), coarse = false)
        }
        if (baseMiddle.size > COARSE_MERGE_THRESHOLD || nextMiddle.size > COARSE_MERGE_THRESHOLD) {
            return LineDiff(
                hunks = listOf(LineHunk(head, base.size - tail, nextMiddle.toList())),
                coarse = true,
            )
        }
        return LineDiff(alignedHunks(baseMiddle, nextMiddle, head), coarse = false)
    }

    private fun alignedHunks(base: List<String>, next: List<String>, offset: Int): List<LineHunk> {
        val cols = next.size + 1
        val table = IntArray((base.size + 1) * cols)
        for (row in base.size - 1 downTo 0) {
            val rowOff = row * cols
            val nextRowOff = (row + 1) * cols
            for (col in next.size - 1 downTo 0) {
                table[rowOff + col] = if (base[row] == next[col]) {
                    table[nextRowOff + col + 1] + 1
                } else {
                    maxOf(table[nextRowOff + col], table[rowOff + col + 1])
                }
            }
        }

        val hunks = mutableListOf<LineHunk>()
        var open: OpenHunk? = null
        var baseIndex = 0
        var nextIndex = 0

        while (baseIndex < base.size && nextIndex < next.size) {
            if (base[baseIndex] == next[nextIndex]) {
                open?.let { hunks.add(it.build()); open = null }
                baseIndex += 1
                nextIndex += 1
            } else if (table[(baseIndex + 1) * cols + nextIndex] >= table[baseIndex * cols + nextIndex + 1]) {
                val target = open ?: OpenHunk(offset + baseIndex).also { open = it }
                target.to = offset + baseIndex + 1
                baseIndex += 1
            } else {
                val target = open ?: OpenHunk(offset + baseIndex).also { open = it }
                target.lines.add(next[nextIndex])
                nextIndex += 1
            }
        }
        if (baseIndex < base.size) {
            val target = open ?: OpenHunk(offset + baseIndex).also { open = it }
            target.to = offset + base.size
        }
        if (nextIndex < next.size) {
            val target = open ?: OpenHunk(offset + baseIndex).also { open = it }
            target.lines.addAll(next.subList(nextIndex, next.size))
        }
        open?.let { hunks.add(it.build()) }
        return hunks
    }

    private fun applyHunks(base: List<String>, hunks: List<LineHunk>, from: Int, to: Int): List<String> {
        val result = mutableListOf<String>()
        var cursor = from
        for (hunk in hunks) {
            if (hunk.from > cursor) {
                result.addAll(base.subList(cursor, hunk.from))
            }
            result.addAll(hunk.lines)
            cursor = hunk.to
        }
        if (cursor < to) {
            result.addAll(base.subList(cursor, to))
        }
        return result
    }

    private fun overlaps(left: LineHunk, right: LineHunk): Boolean =
        (left.from < right.to && right.from < left.to) ||
            (left.from == left.to && right.from == right.to && left.from == right.from)

    private val byPosition = Comparator<LineHunk> { left, right ->
        val cmp = left.from.compareTo(right.from)
        if (cmp != 0) cmp else left.to.compareTo(right.to)
    }

    private fun regions(hunks: List<SidedHunk>): List<List<SidedHunk>> {
        val sorted = hunks.sortedWith { a, b -> byPosition.compare(a.hunk, b.hunk) }
        val grouped = mutableListOf<MutableList<SidedHunk>>()
        var reach = 0
        for (sided in sorted) {
            val last = grouped.lastOrNull()
            if (last != null && (sided.hunk.from < reach || (sided.hunk.from == reach && sided.hunk.from == sided.hunk.to))) {
                reach = maxOf(reach, sided.hunk.to)
                last.add(sided)
            } else {
                reach = sided.hunk.to
                grouped.add(mutableListOf(sided))
            }
        }
        return grouped
    }

    private fun side(region: List<SidedHunk>, external: Boolean): List<LineHunk> =
        region.filter { it.external == external }.map { it.hunk }

    fun mergeExternalChange(base: String, external: String, current: String): MergeResult {
        if (external == current) {
            return MergeResult(current, changed = false, displaced = emptyList(), coarse = false)
        }
        val baseLines = splitLines(base)
        val externalDiff = lineDiff(baseLines, splitLines(external))
        if (externalDiff.hunks.isEmpty()) {
            return MergeResult(current, changed = false, displaced = emptyList(), coarse = false)
        }
        val currentLines = splitLines(current)
        val localDiff = lineDiff(baseLines, currentLines)

        val sided = ArrayList<SidedHunk>(externalDiff.hunks.size + localDiff.hunks.size)
        for (hunk in externalDiff.hunks) sided.add(SidedHunk(hunk, external = true))
        for (hunk in localDiff.hunks) sided.add(SidedHunk(hunk, external = false))

        val displaced = mutableListOf<String>()
        val resolved = mutableListOf<LineHunk>()
        for (region in regions(sided)) {
            val extHunks = side(region, external = true)
            if (extHunks.isEmpty()) continue
            val from = region.minOf { it.hunk.from }
            val to = region.maxOf { it.hunk.to }
            val externalLines = applyHunks(baseLines, extHunks, from, to)
            val localHunks = side(region, external = false)
            if (localHunks.isNotEmpty()) {
                val localLines = applyHunks(baseLines, localHunks, from, to)
                val insertions = region.all { it.hunk.from == it.hunk.to }
                if (insertions && startsWithList(localLines, externalLines)) {
                    // The local side already contains the external insertion.
                    resolved.add(LineHunk(from, to, localLines))
                    continue
                }
                if (insertions && startsWithList(externalLines, localLines)) {
                    // The external side already contains the local insertion.
                } else if (insertions && localLines.isNotEmpty() && externalLines.isNotEmpty()) {
                    // Two independent insertions at the same point: keep both
                    // instead of displacing one of them.
                    resolved.add(LineHunk(from, to, externalLines + localLines))
                    continue
                } else if (localLines != externalLines) {
                    if (to - from == 1 && externalLines.size == 1 && localLines.size == 1) {
                        val inline = tryMergeInline(baseLines[from], externalLines[0], localLines[0])
                        if (inline != null) {
                            resolved.add(LineHunk(from, to, listOf(inline)))
                            continue
                        }
                    }
                    displaced.addAll(localLines)
                }
            }
            resolved.add(LineHunk(from, to, externalLines))
        }

        val untouchedLocal = localDiff.hunks.filter { hunk ->
            resolved.none { region -> overlaps(region, hunk) }
        }
        val kept = (resolved + untouchedLocal).sortedWith(byPosition)
        val mergedText = applyHunks(baseLines, kept, 0, baseLines.size).joinToString("\n")

        return MergeResult(
            text = mergedText,
            changed = mergedText != current,
            displaced = displaced.filter { it.isNotBlank() },
            coarse = externalDiff.coarse || localDiff.coarse,
        )
    }

    /** Losslessly splits a line into word, whitespace, and punctuation tokens. */
    private fun tokenizeInline(line: String): List<String> {
        val tokens = mutableListOf<String>()
        var index = 0
        while (index < line.length) {
            val ch = line[index]
            val kind = tokenKind(ch)
            var end = index + 1
            if (kind != 0) {
                while (end < line.length && tokenKind(line[end]) == kind) {
                    end += 1
                }
            }
            tokens.add(line.substring(index, end))
            index = end
        }
        return tokens
    }

    private fun tokenKind(ch: Char): Int = when {
        ch.isLetterOrDigit() || ch == '_' -> 1
        ch.isWhitespace() -> 2
        else -> 0
    }

    /**
     * Merges two edits to the same single line when they touch strictly disjoint
     * token positions. Returns null if any edit overlaps or inserts at the same
     * position, letting the line-level merge keep the whole displaced line intact.
     */
    private fun tryMergeInline(base: String, external: String, current: String): String? {
        val baseTokens = tokenizeInline(base)
        val externalTokens = tokenizeInline(external)
        val currentTokens = tokenizeInline(current)

        val externalDiff = lineDiff(baseTokens, externalTokens)
        val localDiff = lineDiff(baseTokens, currentTokens)
        if (externalDiff.coarse || localDiff.coarse) return null

        val sided = ArrayList<SidedHunk>(externalDiff.hunks.size + localDiff.hunks.size)
        for (hunk in externalDiff.hunks) sided.add(SidedHunk(hunk, external = true))
        for (hunk in localDiff.hunks) sided.add(SidedHunk(hunk, external = false))

        val kept = mutableListOf<LineHunk>()
        for (region in regions(sided)) {
            val extHunks = side(region, external = true)
            val locHunks = side(region, external = false)
            if (extHunks.isNotEmpty() && locHunks.isNotEmpty()) {
                val from = region.minOf { it.hunk.from }
                val to = region.maxOf { it.hunk.to }
                val extTokens = applyHunks(baseTokens, extHunks, from, to)
                val locTokens = applyHunks(baseTokens, locHunks, from, to)
                if (extTokens != locTokens) return null
                kept.add(LineHunk(from, to, extTokens))
            } else {
                kept.addAll(region.map { it.hunk })
            }
        }
        kept.sortWith(byPosition)
        return applyHunks(baseTokens, kept, 0, baseTokens.size).joinToString("")
    }

    private fun startsWithList(list: List<String>, prefix: List<String>): Boolean =
        list.size >= prefix.size && prefix.indices.all { list[it] == prefix[it] }
}

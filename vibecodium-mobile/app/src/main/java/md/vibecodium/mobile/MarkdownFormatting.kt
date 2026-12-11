package md.vibecodium.mobile

/**
 * Formatting commands offered by the selection toolbar menu.
 *
 * These mirror the desktop editor's right-click menu, which wraps the selection
 * in Markdown markers, prefixes the selected lines, or replaces the selection
 * with a template. Offsets follow the Rust editor's convention: one unit is one
 * Unicode code point, so emoji and other surrogate pairs count as one.
 */
enum class FormattingAction {
    Bold,
    Italic,
    Strikethrough,
    Highlight,
    InlineCode,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    BulletList,
    NumberedList,
    TaskList,
    Quote,
    Link,
    ExternalLink,
    Callout,
    CodeBlock,
    Table,
    Math,
    Footnote,
    GrammarSubject,
    GrammarPredicate,
    GrammarDefinition,
    GrammarObject,
    GrammarAdverbial,
    GrammarAddress,
    GrammarIntroductory,
}

/** True for the seven school-parsing members. */
internal val FormattingAction.isGrammar: Boolean
    get() = when (this) {
        FormattingAction.GrammarSubject,
        FormattingAction.GrammarPredicate,
        FormattingAction.GrammarDefinition,
        FormattingAction.GrammarObject,
        FormattingAction.GrammarAdverbial,
        FormattingAction.GrammarAddress,
        FormattingAction.GrammarIntroductory,
        -> true
        else -> false
    }

/**
 * A document replacement produced by [MarkdownFormatting].
 *
 * [start] and [end] are code-point offsets in the old text. The replacement is
 * written at that range and [selectStart]/[selectEnd] are code-point offsets
 * inside [replacement] for the caret or selection that should follow.
 */
data class FormatEdit(
    val start: Int,
    val end: Int,
    val replacement: String,
    val selectStart: Int,
    val selectEnd: Int,
)

object MarkdownFormatting {
    private const val TABLE_TEMPLATE =
        "\n| Column 1 | Column 2 | Column 3 |\n" +
            "| -------- | -------- | -------- |\n" +
            "| Item 1   | Item 2   | Item 3   |\n" +
            "| Item 4   | Item 5   | Item 6   |\n"

    fun apply(text: String, anchor: Int, selection: Int, action: FormattingAction): FormatEdit {
        val codePoints = toCodePoints(text)
        val length = codePoints.size
        val start = minOf(anchor, selection).coerceIn(0, length)
        val end = maxOf(anchor, selection).coerceIn(0, length)

        return when (action) {
            FormattingAction.Bold -> wrap(codePoints, start, end, "**", "**")
            FormattingAction.Italic -> wrap(codePoints, start, end, "*", "*")
            FormattingAction.Strikethrough -> wrap(codePoints, start, end, "~~", "~~")
            FormattingAction.Highlight -> wrap(codePoints, start, end, "==", "==")
            FormattingAction.InlineCode -> wrap(codePoints, start, end, "`", "`")
            FormattingAction.Heading1 -> setHeading(codePoints, start, end, 1)
            FormattingAction.Heading2 -> setHeading(codePoints, start, end, 2)
            FormattingAction.Heading3 -> setHeading(codePoints, start, end, 3)
            FormattingAction.Heading4 -> setHeading(codePoints, start, end, 4)
            FormattingAction.Heading5 -> setHeading(codePoints, start, end, 5)
            FormattingAction.Heading6 -> setHeading(codePoints, start, end, 6)
            FormattingAction.BulletList -> prefixLines(codePoints, start, end, "- ")
            FormattingAction.NumberedList -> prefixLines(codePoints, start, end, "1. ")
            FormattingAction.TaskList -> prefixLines(codePoints, start, end, "- [ ] ")
            FormattingAction.Quote -> prefixLines(codePoints, start, end, "> ")
            FormattingAction.Link -> wrapLink(codePoints, start, end)
            FormattingAction.ExternalLink -> externalLink(codePoints, start, end)
            FormattingAction.Callout -> callout(codePoints, start, end)
            FormattingAction.CodeBlock -> codeBlock(codePoints, start, end)
            FormattingAction.Table -> replaceWith(codePoints, start, end, TABLE_TEMPLATE)
            FormattingAction.Math -> wrap(codePoints, start, end, "$$", "$$")
            FormattingAction.Footnote -> replaceWith(codePoints, start, end, "[^1]")
            FormattingAction.GrammarSubject -> toggleGrammar(codePoints, start, end, "s")
            FormattingAction.GrammarPredicate -> toggleGrammar(codePoints, start, end, "p")
            FormattingAction.GrammarDefinition -> toggleGrammar(codePoints, start, end, "d")
            FormattingAction.GrammarObject -> toggleGrammar(codePoints, start, end, "o")
            FormattingAction.GrammarAdverbial -> toggleGrammar(codePoints, start, end, "a")
            FormattingAction.GrammarAddress -> toggleGrammar(codePoints, start, end, "v")
            FormattingAction.GrammarIntroductory -> toggleGrammar(codePoints, start, end, "i")
        }
    }

    private const val GRAMMAR_DEFAULT_COLOR = "black"

    /**
     * Word under [offset] in code points, or null when the caret sits outside a
     * word. The context menu marks the word as a whole when nothing is selected.
     */
    internal fun wordRangeAt(text: String, offset: Int): Pair<Int, Int>? {
        val codePoints = toCodePoints(text)
        val caret = offset.coerceIn(0, codePoints.size)
        val isWord = { codePoint: Int ->
            Character.isLetterOrDigit(codePoint) || codePoint == '_'.code
        }
        var start = caret
        while (start > 0 && isWord(codePoints[start - 1])) {
            start -= 1
        }
        var end = caret
        while (end < codePoints.size && isWord(codePoints[end])) {
            end += 1
        }
        return if (start < end) start to end else null
    }

    private data class GrammarTag(val latin: String, val russian: String)

    private val GRAMMAR_TAGS = listOf(
        GrammarTag("s", "под"),
        GrammarTag("p", "ска"),
        GrammarTag("d", "опр"),
        GrammarTag("o", "доп"),
        GrammarTag("a", "обс"),
        GrammarTag("v", "обр"),
        GrammarTag("i", "вв"),
    )

    private fun grammarTag(tag: String): GrammarTag? =
        GRAMMAR_TAGS.firstOrNull { it.latin == tag || it.russian == tag }

    private data class GrammarOpen(
        val tokenStart: Int,
        val contentStart: Int,
        val tagStart: Int,
        val tagEnd: Int,
    )

    /**
     * Toggles one sentence member of the Russian school parsing.
     *
     * The same kind removes the member, another kind switches its tag while
     * keeping the tag script (Latin or Russian) and any existing colours, and
     * anything else wraps the selection in `::tag{black}[...]`.
     */
    private fun toggleGrammar(
        codePoints: IntArray,
        start: Int,
        end: Int,
        tag: String,
    ): FormatEdit {
        val target = grammarTag(tag)

        // A. The whole member is selected: `::x[content]`.
        if (end > start && codePoints[end - 1] == ']'.code) {
            val open = grammarOpenAt(codePoints, start)
            if (open != null && open.contentStart < end) {
                val existingTag = slice(codePoints, open.tagStart, open.tagEnd)
                val existing = grammarTag(existingTag)
                if (existing != null && existing == target) {
                    val content = slice(codePoints, open.contentStart, end - 1)
                    return FormatEdit(start, end, content, 0, codePointCount(content))
                }
                val newTag = grammarSwitchTag(existingTag, target, tag)
                if (codePoints.getOrNull(open.tagEnd) == '{'.code) {
                    val relStart = codePointCount(newTag) + (open.contentStart - open.tagEnd)
                    val relEnd = codePointCount(newTag) + (end - 1 - open.tagEnd)
                    return FormatEdit(open.tagStart, open.tagEnd, newTag, relStart, relEnd)
                }
                val prefix = "::${newTag}{$GRAMMAR_DEFAULT_COLOR}["
                val relStart = codePointCount(prefix)
                val relEnd = codePointCount(prefix) + (end - 1 - open.contentStart)
                return FormatEdit(open.tokenStart, open.contentStart, prefix, relStart, relEnd)
            }
        }

        // B. The selection sits inside `::x[content]`.
        val open = grammarOpenBefore(codePoints, start)
        if (open != null && codePoints.getOrNull(end) == ']'.code) {
            val existingTag = slice(codePoints, open.tagStart, open.tagEnd)
            val existing = grammarTag(existingTag)
            if (existing != null && existing == target) {
                val content = slice(codePoints, start, end)
                return FormatEdit(open.tokenStart, end + 1, content, 0, codePointCount(content))
            }
            val newTag = grammarSwitchTag(existingTag, target, tag)
            if (codePoints.getOrNull(open.tagEnd) == '{'.code) {
                val relStart = codePointCount(newTag) + (start - open.tagEnd)
                val relEnd = codePointCount(newTag) + (end - open.tagEnd)
                return FormatEdit(open.tagStart, open.tagEnd, newTag, relStart, relEnd)
            }
            val prefix = "::${newTag}{$GRAMMAR_DEFAULT_COLOR}["
            val relStart = codePointCount(prefix) + (start - open.contentStart)
            val relEnd = codePointCount(prefix) + (end - open.contentStart)
            return FormatEdit(open.tokenStart, open.contentStart, prefix, relStart, relEnd)
        }

        // C. Wrap the selection and keep it selected inside the member.
        val prefix = "::${tag}{$GRAMMAR_DEFAULT_COLOR}["
        val selected = slice(codePoints, start, end)
        return FormatEdit(
            start = start,
            end = end,
            replacement = prefix + selected + "]",
            selectStart = codePointCount(prefix),
            selectEnd = codePointCount(prefix) + codePointCount(selected),
        )
    }

    /** Parses an opening `::tag{colors}[` token at [start]. */
    private fun grammarOpenAt(codePoints: IntArray, start: Int): GrammarOpen? {
        if (start + 3 > codePoints.size) return null
        if (codePoints[start] != ':'.code || codePoints[start + 1] != ':'.code) return null
        var tagEnd = start + 2
        while (tagEnd < codePoints.size && codePoints[tagEnd].toChar().isLetter()) {
            tagEnd += 1
        }
        if (tagEnd == start + 2) return null
        grammarTag(slice(codePoints, start + 2, tagEnd)) ?: return null
        var cursor = tagEnd
        if (codePoints.getOrNull(cursor) == '{'.code) {
            cursor += 1
            while (cursor < codePoints.size && codePoints[cursor] != '}'.code) {
                if (codePoints[cursor] == '['.code || codePoints[cursor] == '\n'.code) {
                    return null
                }
                cursor += 1
            }
            if (cursor >= codePoints.size) return null
            cursor += 1
        }
        if (codePoints.getOrNull(cursor) != '['.code) return null
        return GrammarOpen(start, cursor + 1, start + 2, tagEnd)
    }

    /** Finds an opening token that ends exactly at [end], just before the selection. */
    private fun grammarOpenBefore(codePoints: IntArray, end: Int): GrammarOpen? {
        if (end < 4 || codePoints.getOrNull(end - 1) != '['.code) return null
        var cursor = end - 2
        val tagEnd = if (codePoints[cursor] == '}'.code) {
            while (cursor > 0 && codePoints[cursor] != '{'.code) {
                cursor -= 1
            }
            if (codePoints[cursor] != '{'.code || cursor == 0) return null
            cursor
        } else {
            cursor + 1
        }
        var tagStart = tagEnd
        while (tagStart > 0 && codePoints[tagStart - 1].toChar().isLetter()) {
            tagStart -= 1
        }
        if (tagStart == tagEnd || tagStart < 2) return null
        if (codePoints[tagStart - 1] != ':'.code || codePoints[tagStart - 2] != ':'.code) {
            return null
        }
        grammarTag(slice(codePoints, tagStart, tagEnd)) ?: return null
        return GrammarOpen(tagStart - 2, tagStart, tagStart, tagEnd)
    }

    /** Keeps the existing tag script when the member changes kind. */
    private fun grammarSwitchTag(
        existingTag: String,
        target: GrammarTag?,
        requestedTag: String,
    ): String {
        if (target == null) return requestedTag
        val cyrillic = existingTag.any { it.isLetter() && it.code > 127 }
        return if (cyrillic) target.russian else target.latin
    }

    private fun wrap(codePoints: IntArray, start: Int, end: Int, open: String, close: String): FormatEdit {
        val inner = slice(codePoints, start, end)
        val replacement = open + inner + close
        val innerStart = codePointCount(open)
        return FormatEdit(
            start = start,
            end = end,
            replacement = replacement,
            selectStart = innerStart,
            selectEnd = innerStart + codePointCount(inner),
        )
    }

    private fun wrapLink(codePoints: IntArray, start: Int, end: Int): FormatEdit {
        val inner = slice(codePoints, start, end)
        val replacement = if (inner.isEmpty()) "[[]]" else "[[${inner}]]"
        return FormatEdit(
            start = start,
            end = end,
            replacement = replacement,
            selectStart = 2,
            selectEnd = 2 + codePointCount(inner),
        )
    }

    private fun externalLink(codePoints: IntArray, start: Int, end: Int): FormatEdit {
        val inner = slice(codePoints, start, end)
        val replacement = if (inner.isEmpty()) "[](url)" else "[$inner](url)"
        return FormatEdit(
            start = start,
            end = end,
            replacement = replacement,
            // Empty selection puts the caret between the brackets; a selection
            // keeps the link text selected so it can be edited.
            selectStart = 1,
            selectEnd = 1 + codePointCount(inner),
        )
    }

    private fun setHeading(codePoints: IntArray, start: Int, end: Int, level: Int): FormatEdit {
        var lineStart = start
        while (lineStart > 0 && codePoints[lineStart - 1] != '\n'.code) {
            lineStart -= 1
        }
        var lineEnd = end
        while (lineEnd < codePoints.size && codePoints[lineEnd] != '\n'.code) {
            lineEnd += 1
        }

        val targetPrefix = headingPrefix(level)
        val replacement = splitLines(codePoints, lineStart, lineEnd).joinToString("\n") { line ->
            val trimmed = line.trimStart()
            val indent = line.substring(0, line.length - trimmed.length)
            val current = detectHeadingLevel(trimmed)
            when {
                // Same level toggles the heading off.
                current == level -> indent + trimmed.substring(targetPrefix.length)
                // Another level replaces the old marker instead of stacking.
                current != null -> indent + targetPrefix + trimmed.substring(headingPrefix(current).length)
                else -> indent + targetPrefix + trimmed
            }
        }
        val cursor = codePointCount(replacement)
        return FormatEdit(
            start = lineStart,
            end = lineEnd,
            replacement = replacement,
            selectStart = cursor,
            selectEnd = cursor,
        )
    }

    private fun detectHeadingLevel(line: String): Int? {
        for (level in 6 downTo 1) {
            if (line.startsWith(headingPrefix(level))) return level
        }
        return null
    }

    private fun headingPrefix(level: Int): String = "#".repeat(level) + " "

    private fun prefixLines(codePoints: IntArray, start: Int, end: Int, prefix: String): FormatEdit {
        var lineStart = start
        while (lineStart > 0 && codePoints[lineStart - 1] != '\n'.code) {
            lineStart -= 1
        }
        var lineEnd = end
        while (lineEnd < codePoints.size && codePoints[lineEnd] != '\n'.code) {
            lineEnd += 1
        }

        val replacement = splitLines(codePoints, lineStart, lineEnd)
            .joinToString("\n") { prefix + it }
        val cursor = codePointCount(replacement)
        return FormatEdit(
            start = lineStart,
            end = lineEnd,
            replacement = replacement,
            selectStart = cursor,
            selectEnd = cursor,
        )
    }

    private fun callout(codePoints: IntArray, start: Int, end: Int): FormatEdit {
        val inner = slice(codePoints, start, end)
        if (inner.isEmpty()) {
            val prefix = "> [!NOTE]\n> "
            return FormatEdit(
                start = start,
                end = end,
                replacement = prefix + "\n",
                selectStart = codePointCount(prefix),
                selectEnd = codePointCount(prefix),
            )
        }
        val content = inner.split('\n').joinToString("\n") { "> $it" }
        val replacement = "> [!NOTE]\n$content\n"
        val cursor = codePointCount(replacement)
        return FormatEdit(
            start = start,
            end = end,
            replacement = replacement,
            selectStart = cursor,
            selectEnd = cursor,
        )
    }

    private fun codeBlock(codePoints: IntArray, start: Int, end: Int): FormatEdit {
        val inner = slice(codePoints, start, end)
        val atLineStart = start == 0 || codePoints[start - 1] == '\n'.code
        val atLineEnd = end == codePoints.size || codePoints[end] == '\n'.code
        // Mid-line selections get their own blank line around the fence, the
        // same spacing the desktop editor produces.
        val prefix = if (atLineStart) "" else "\n\n"
        val suffix = if (atLineEnd) "\n" else "\n\n"
        val replacement = prefix + "```\n" + inner + "\n```" + suffix
        val innerStart = codePointCount(prefix) + 4
        return FormatEdit(
            start = start,
            end = end,
            replacement = replacement,
            selectStart = innerStart,
            selectEnd = innerStart + codePointCount(inner),
        )
    }

    private fun replaceWith(codePoints: IntArray, start: Int, end: Int, template: String): FormatEdit {
        val cursor = codePointCount(template)
        return FormatEdit(
            start = start,
            end = end,
            replacement = template,
            selectStart = cursor,
            selectEnd = cursor,
        )
    }

    private fun splitLines(codePoints: IntArray, from: Int, to: Int): List<String> {
        val lines = ArrayList<String>()
        var lineStart = from
        var index = from
        while (index < to) {
            if (codePoints[index] == '\n'.code) {
                lines.add(slice(codePoints, lineStart, index))
                lineStart = index + 1
            }
            index += 1
        }
        lines.add(slice(codePoints, lineStart, to))
        return lines
    }

    private fun toCodePoints(text: String): IntArray {
        val result = ArrayList<Int>(text.length)
        var index = 0
        while (index < text.length) {
            val codePoint = text.codePointAt(index)
            result.add(codePoint)
            index += Character.charCount(codePoint)
        }
        return result.toIntArray()
    }

    private fun slice(codePoints: IntArray, from: Int, to: Int): String {
        val builder = StringBuilder(to - from)
        var index = from
        while (index < to) {
            builder.appendCodePoint(codePoints[index])
            index += 1
        }
        return builder.toString()
    }

    private fun codePointCount(text: String): Int = text.codePointCount(0, text.length)
}

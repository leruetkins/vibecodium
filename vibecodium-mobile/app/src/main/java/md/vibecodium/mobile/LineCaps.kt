package md.vibecodium.mobile

/**
 * Prefix of a line that still counts as its start: indentation plus an optional
 * markdown block marker (list item, task checkbox, quote or heading).
 */
private val LINE_START_MARKER = Regex(
    """^[ \t]*(?:(?:[-*+][ \t]|\d+\.[ \t])(?:\[[ xX]\][ \t]?)?|#{1,6}[ \t]|(?:>[ \t]?)+)"""
)

/**
 * Whether [cursor] sits at the beginning of a line in [text]: only whitespace
 * or a markdown block marker precedes it. The IME is asked for uppercase there,
 * so typing on a fresh line starts with a capital like in Obsidian's mobile
 * editor. A caret anywhere inside the line's text is not a line start.
 */
internal fun cursorAtMarkdownLineStart(text: String, cursor: Int): Boolean {
    val bounded = cursor.coerceIn(0, text.length)
    val lineStart = if (bounded == 0) 0 else text.lastIndexOf('\n', bounded - 1) + 1
    val prefix = text.substring(lineStart, bounded)
    return prefix.all { it == ' ' || it == '\t' } || LINE_START_MARKER.matches(prefix)
}

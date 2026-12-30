package md.vibecodium.mobile

import java.util.Locale

/** One Markdown template discovered inside the configured templates folder. */
data class TemplateItem(
    val title: String,
    val subtitle: String?,
    val path: String,
)

/**
 * Collects `.md` / `.markdown` templates from [templatesFolder] recursively,
 * skipping hidden dot-segments and sorting case-insensitively by title then path,
 * mirroring `aquilum-gpui/src/views/template_picker.rs::collect_templates_in_dir`.
 */
fun collectTemplates(
    notes: List<NoteItem>,
    templatesFolder: String,
): List<TemplateItem> {
    val normFolder = normalizeDailyNoteFolder(templatesFolder)
    val folderPrefixLower = if (normFolder.isEmpty()) "" else "${normFolder.lowercase(Locale.ROOT)}/"
    val out = ArrayList<TemplateItem>()

    for (note in notes) {
        val normPath = note.path.replace('\\', '/')
        val fileName = normPath.substringAfterLast('/')
        if (!isMarkdownName(fileName)) continue
        if (normPath.split('/').any { it.startsWith('.') }) continue

        val relInsideFolder = if (folderPrefixLower.isEmpty()) {
            normPath
        } else if (normPath.lowercase(Locale.ROOT).startsWith(folderPrefixLower)) {
            normPath.substring(folderPrefixLower.length)
        } else {
            continue
        }

        val stem = fileName.substringBeforeLast('.', fileName)
        val relParent = relInsideFolder.substringBeforeLast('/', "").ifEmpty { null }
        out.add(TemplateItem(title = stem, subtitle = relParent, path = note.path))
    }

    out.sortWith(
        compareBy<TemplateItem> { it.title.lowercase(Locale.ROOT) }
            .thenBy { it.path },
    )
    return out
}

/** Case-insensitive substring filter over template title, subfolder, and path. */
fun filterTemplates(templates: List<TemplateItem>, query: String): List<TemplateItem> {
    val needle = query.trim().lowercase(Locale.ROOT)
    if (needle.isEmpty()) return templates
    return templates.filter { item ->
        item.title.lowercase(Locale.ROOT).contains(needle) ||
            (item.subtitle?.lowercase(Locale.ROOT)?.contains(needle) == true) ||
            item.path.lowercase(Locale.ROOT).contains(needle)
    }
}

/** One top-level YAML property entry captured verbatim for lossless merging. */
data class FrontmatterProperty(
    val key: String,
    val rawLines: List<String>,
    val isEmptyValue: Boolean,
)

/** Parsed frontmatter block with UTF-16 offsets inside its source text. */
data class ParsedFrontmatter(
    val endOffset: Int,
    val bodyStartOffset: Int,
    val properties: List<FrontmatterProperty>,
    val lineEnding: String,
)

/** One UTF-16 range replacement edit. */
data class TemplateRangeEdit(
    val start: Int,
    val end: Int,
    val replacement: String,
)

/**
 * Planned edits for inserting an expanded template into a document.
 * [frontmatterEdit], when present, must be applied before [bodyEdit].
 */
data class TemplateInsertPlan(
    val frontmatterEdit: TemplateRangeEdit? = null,
    val bodyEdit: TemplateRangeEdit? = null,
)

private fun splitLinesWithOffsets(text: String): List<Triple<Int, Int, String>> {
    val lines = ArrayList<Triple<Int, Int, String>>()
    var start = 0
    while (start <= text.length) {
        val nl = text.indexOf('\n', start)
        if (nl < 0) {
            lines.add(Triple(start, text.length, text.substring(start)))
            break
        }
        lines.add(Triple(start, nl + 1, text.substring(start, nl)))
        start = nl + 1
    }
    return lines
}

private fun parsePropertyLines(rawLines: List<String>): List<FrontmatterProperty> {
    val props = ArrayList<FrontmatterProperty>()
    var i = 0
    while (i < rawLines.size) {
        val line = rawLines[i]
        val trimmed = line.trim()
        if (trimmed.isEmpty() || trimmed.startsWith("#")) {
            i++
            continue
        }
        val startsWithIndent = line.firstOrNull()?.let { it == ' ' || it == '\t' } == true
        val colonIdx = if (!startsWithIndent) line.indexOf(':') else -1
        if (colonIdx > 0) {
            val key = line.substring(0, colonIdx).trim()
            val inlineVal = line.substring(colonIdx + 1).trim()
            val block = ArrayList<String>()
            block.add(line)
            var j = i + 1
            while (j < rawLines.size) {
                val next = rawLines[j]
                val nextTrim = next.trim()
                if (nextTrim.isEmpty()) {
                    // Keep blank lines only if more indented/list continuation follows.
                    var k = j + 1
                    while (k < rawLines.size && rawLines[k].trim().isEmpty()) k++
                    val continues = k < rawLines.size && (
                        rawLines[k].startsWith(' ') ||
                            rawLines[k].startsWith('\t') ||
                            rawLines[k].trimStart().startsWith("- ") ||
                            rawLines[k].trim() == "-"
                        )
                    if (continues) {
                        block.add(next)
                        j++
                        continue
                    }
                    break
                }
                val isContinuation = next.startsWith(' ') ||
                    next.startsWith('\t') ||
                    nextTrim.startsWith("- ") ||
                    nextTrim == "-"
                if (!isContinuation) break
                block.add(next)
                j++
            }
            val hasContinuationContent = block.drop(1).any { it.trim().isNotEmpty() && !it.trim().startsWith("#") }
            val isEmpty = !hasContinuationContent && (
                inlineVal.isEmpty() ||
                    inlineVal == "[]" ||
                    inlineVal.equals("null", ignoreCase = true) ||
                    inlineVal == "~"
                )
            props.add(FrontmatterProperty(key = key, rawLines = block, isEmptyValue = isEmpty))
            i = j
        } else {
            // Preserve unparsed lines as-is under a synthetic non-matching entry.
            props.add(FrontmatterProperty(key = "", rawLines = listOf(line), isEmptyValue = false))
            i++
        }
    }
    return props
}

/** Parses a leading YAML frontmatter block (`---` ... `---`/`...`). */
fun parseFrontmatterBlock(text: String): ParsedFrontmatter? {
    if (text.isEmpty()) return null
    val lines = splitLinesWithOffsets(text)
    if (lines.isEmpty()) return null
    val firstLineNoCr = lines[0].third.trimEnd('\r')
    if (firstLineNoCr != "---") return null
    val lineEnding = if (lines[0].third.endsWith('\r')) "\r\n" else "\n"

    var closeIdx = -1
    for (i in 1 until lines.size) {
        val trimmed = lines[i].third.trimEnd('\r').trim()
        if (trimmed == "---" || trimmed == "...") {
            closeIdx = i
            break
        }
    }
    if (closeIdx < 0) return null

    val contentLines = lines.subList(1, closeIdx).map { it.third.trimEnd('\r') }
    val properties = parsePropertyLines(contentLines)
    val closeLine = lines[closeIdx]
    val endOffset = closeLine.first + closeLine.third.length
    val bodyStartOffset = closeLine.second
    return ParsedFrontmatter(
        endOffset = endOffset,
        bodyStartOffset = bodyStartOffset,
        properties = properties,
        lineEnding = lineEnding,
    )
}

private fun formatFrontmatterBlock(
    properties: List<FrontmatterProperty>,
    lineEnding: String,
    ensureTrailingNewline: Boolean,
): String {
    val sb = StringBuilder()
    sb.append("---").append(lineEnding)
    for (prop in properties) {
        for (line in prop.rawLines) {
            sb.append(line).append(lineEnding)
        }
    }
    sb.append("---")
    if (ensureTrailingNewline) {
        sb.append(lineEnding)
    }
    return sb.toString()
}

/**
 * Computes the minimal edits to insert [expandedTemplate] into [docText] at
 * `[selectionStart, selectionEnd)`, merging YAML frontmatter properties when
 * the template defines frontmatter and the document already has frontmatter or
 * the caret is past offset 0 — matching desktop `template_picker.rs`.
 */
fun computeTemplateInsertEdits(
    docText: String,
    selectionStart: Int,
    selectionEnd: Int,
    expandedTemplate: String,
): TemplateInsertPlan {
    if (expandedTemplate.isEmpty()) return TemplateInsertPlan()
    val selStart = selectionStart.coerceIn(0, docText.length)
    val selEnd = selectionEnd.coerceIn(selStart, docText.length)

    val tplFm = parseFrontmatterBlock(expandedTemplate)
    val docFm = parseFrontmatterBlock(docText)

    if (tplFm != null && (docFm != null || selStart > 0)) {
        val merged = (docFm?.properties ?: emptyList()).toMutableList()
        for (prop in tplFm.properties) {
            if (prop.key.isEmpty()) {
                merged.add(prop)
                continue
            }
            val existingIdx = merged.indexOfFirst {
                it.key.isNotEmpty() && it.key.equals(prop.key, ignoreCase = true)
            }
            if (existingIdx >= 0) {
                if (merged[existingIdx].isEmptyValue) {
                    merged[existingIdx] = prop
                }
            } else {
                merged.add(prop)
            }
        }
        val lineEnding = docFm?.lineEnding ?: tplFm.lineEnding
        val fmRangeEnd = docFm?.bodyStartOffset ?: 0
        val hasTrailingContent = fmRangeEnd < docText.length || selStart > 0
        val fmReplacement = formatFrontmatterBlock(
            properties = merged,
            lineEnding = lineEnding,
            ensureTrailingNewline = hasTrailingContent,
        )
        val fmEdit = TemplateRangeEdit(start = 0, end = fmRangeEnd, replacement = fmReplacement)

        val delta = fmReplacement.length - fmRangeEnd
        val adjStart = if (selStart >= fmRangeEnd) selStart + delta else fmReplacement.length
        val adjEnd = if (selEnd >= fmRangeEnd) selEnd + delta else fmReplacement.length
        val body = expandedTemplate.substring(tplFm.bodyStartOffset)
        val bodyEdit = if (body.isNotEmpty()) {
            TemplateRangeEdit(start = adjStart, end = adjEnd, replacement = body)
        } else {
            null
        }
        return TemplateInsertPlan(frontmatterEdit = fmEdit, bodyEdit = bodyEdit)
    }

    return TemplateInsertPlan(
        bodyEdit = TemplateRangeEdit(start = selStart, end = selEnd, replacement = expandedTemplate),
    )
}

/** Applies a [TemplateInsertPlan] to [docText], returning updated text and new caret offset. */
fun applyTemplateInsertPlan(
    docText: String,
    selectionStart: Int,
    selectionEnd: Int,
    plan: TemplateInsertPlan,
): Pair<String, Int> {
    var text = docText
    var cursor = selectionEnd.coerceIn(0, docText.length)
    plan.frontmatterEdit?.let { fm ->
        val start = fm.start.coerceIn(0, text.length)
        val end = fm.end.coerceIn(start, text.length)
        text = text.substring(0, start) + fm.replacement + text.substring(end)
        val oldLen = end - start
        cursor = if (selectionStart >= end) {
            (selectionStart - oldLen + fm.replacement.length).coerceIn(0, text.length)
        } else {
            (start + fm.replacement.length).coerceIn(0, text.length)
        }
    }
    plan.bodyEdit?.let { body ->
        val start = body.start.coerceIn(0, text.length)
        val end = body.end.coerceIn(start, text.length)
        text = text.substring(0, start) + body.replacement + text.substring(end)
        cursor = (start + body.replacement.length).coerceIn(0, text.length)
    }
    return text to cursor
}

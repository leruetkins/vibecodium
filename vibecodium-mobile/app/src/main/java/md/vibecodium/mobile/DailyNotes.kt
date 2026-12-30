package md.vibecodium.mobile

import java.time.DayOfWeek
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.TextStyle
import java.time.temporal.WeekFields
import java.util.Locale

/**
 * Expands `{{TOKEN}}` date/time placeholders in the daily-note name format.
 *
 * This mirrors `aquilum-gpui/src/settings.rs::expand_daily_note_format`:
 * unknown placeholders and an unclosed `{{` are kept verbatim.
 */
fun expandDailyNoteFormat(
    format: String,
    now: LocalDateTime,
    locale: Locale = Locale.ENGLISH,
): String {
    val out = StringBuilder(format.length)
    var rest = format
    while (true) {
        val start = rest.indexOf("{{")
        if (start < 0) {
            out.append(rest)
            break
        }
        out.append(rest, 0, start)
        val after = rest.substring(start + 2)
        val end = after.indexOf("}}")
        if (end < 0) {
            out.append(rest, start, rest.length)
            break
        }
        val token = after.substring(0, end)
        val value = dailyNoteTokenValue(token, now, locale)
        if (value == null) {
            out.append("{{").append(token).append("}}")
        } else {
            out.append(value)
        }
        rest = after.substring(end + 2)
    }
    return out.toString()
}

private fun dailyNoteTokenValue(
    token: String,
    now: LocalDateTime,
    locale: Locale = Locale.ENGLISH,
): String? {
    val hour12 = when (val h = now.hour % 12) {
        0 -> 12
        else -> h
    }
    val weekdaySunday0 = now.dayOfWeek.value % 7
    val isoWeek = now.get(WeekFields.ISO.weekOfWeekBasedYear())
    return when (token) {
        "YYYY" -> String.format(Locale.ROOT, "%04d", now.year)
        "YY" -> String.format(Locale.ROOT, "%02d", Math.floorMod(now.year, 100))
        "MM" -> String.format(Locale.ROOT, "%02d", now.monthValue)
        "M" -> now.monthValue.toString()
        "MMMM" -> now.month.getDisplayName(TextStyle.FULL, locale)
        "MMM" -> now.month.getDisplayName(TextStyle.SHORT, locale)
        "DD" -> String.format(Locale.ROOT, "%02d", now.dayOfMonth)
        "D" -> now.dayOfMonth.toString()
        "Do" -> {
            val d = now.dayOfMonth
            val suffix = if (d % 100 in 11..13) {
                "th"
            } else {
                when (d % 10) {
                    1 -> "st"
                    2 -> "nd"
                    3 -> "rd"
                    else -> "th"
                }
            }
            "$d$suffix"
        }
        "dddd" -> now.dayOfWeek.getDisplayName(TextStyle.FULL, locale)
        "ddd" -> now.dayOfWeek.getDisplayName(TextStyle.SHORT, locale)
        "dd" -> localizedWeekdayShort(now.dayOfWeek, locale)
        "d" -> weekdaySunday0.toString()
        "WW" -> String.format(Locale.ROOT, "%02d", isoWeek)
        "W" -> isoWeek.toString()
        "HH" -> String.format(Locale.ROOT, "%02d", now.hour)
        "H" -> now.hour.toString()
        "hh" -> String.format(Locale.ROOT, "%02d", hour12)
        "h" -> hour12.toString()
        "mm" -> String.format(Locale.ROOT, "%02d", now.minute)
        "m" -> now.minute.toString()
        "ss" -> String.format(Locale.ROOT, "%02d", now.second)
        "s" -> now.second.toString()
        "A" -> if (now.hour < 12) "AM" else "PM"
        "a" -> if (now.hour < 12) "am" else "pm"
        "X" -> now.atZone(ZoneId.systemDefault()).toEpochSecond().toString()
        "x" -> now.atZone(ZoneId.systemDefault()).toInstant().toEpochMilli().toString()
        else -> null
    }
}

private val MOMENT_TOKENS = listOf(
    "YYYY", "MMMM", "dddd", "MMM", "ddd", "YY", "MM", "DD", "Do", "dd", "WW", "HH", "hh",
    "mm", "ss", "M", "D", "d", "W", "H", "h", "m", "s", "A", "a", "X", "x",
)

/**
 * Formats [dt] using Moment.js-style format tokens (used by Obsidian template
 * placeholders like `{{date:DD.MM.YYYY}}` and `{{time:hh:mm A}}`), supporting
 * `[...]` bracket-escaped literals.
 */
fun formatMomentDateTime(
    format: String,
    dt: LocalDateTime,
    locale: Locale = Locale.ENGLISH,
): String {
    if ("{{" in format) return expandDailyNoteFormat(format, dt, locale)
    val out = StringBuilder(format.length)
    var rest = format
    while (rest.isNotEmpty()) {
        if (rest.startsWith("[")) {
            val close = rest.indexOf(']', startIndex = 1)
            if (close > 0) {
                out.append(rest, 1, close)
                rest = rest.substring(close + 1)
                continue
            }
        }
        val tok = MOMENT_TOKENS.firstOrNull { rest.startsWith(it) }
        if (tok != null) {
            val value = dailyNoteTokenValue(tok, dt, locale)
            if (value != null) {
                out.append(value)
                rest = rest.substring(tok.length)
                continue
            }
        }
        out.append(rest[0])
        rest = rest.substring(1)
    }
    return out.toString()
}

/** Formats the current time using [timeFormat] (defaulting to `"HH:mm"` when blank). */
fun formatDailyTimeText(
    timeFormat: String,
    now: LocalDateTime,
    locale: Locale = Locale.ENGLISH,
): String {
    val fmt = timeFormat.trim().ifEmpty { "HH:mm" }
    return formatMomentDateTime(fmt, now, locale)
}

/** Formats a Markdown heading (`## <time>`) for an entry in today's daily note. */
fun formatDailyTimeHeading(
    timeFormat: String,
    now: LocalDateTime,
    locale: Locale = Locale.ENGLISH,
): String = "## ${formatDailyTimeText(timeFormat, now, locale)}"

private fun shiftTemplateDateTime(dt: LocalDateTime, amount: Long, unit: Char): LocalDateTime? =
    when (unit) {
        'd', 'D' -> dt.plusDays(amount)
        'w', 'W' -> dt.plusWeeks(amount)
        'h', 'H' -> dt.plusHours(amount)
        'm' -> dt.plusMinutes(amount)
        's', 'S' -> dt.plusSeconds(amount)
        'M' -> dt.plusMonths(amount)
        'y', 'Y' -> dt.plusYears(amount)
        else -> null
    }

private fun parseRelativeDateExpr(key: String, base: String): Pair<Long, Char>? {
    if (key.length <= base.length || !key.startsWith(base, ignoreCase = true)) return null
    val expr = key.substring(base.length).trim()
    if (!expr.startsWith('+') && !expr.startsWith('-')) return null
    val unit = expr.lastOrNull() ?: return null
    val amount = expr.dropLast(1).trim().toLongOrNull() ?: return null
    return amount to unit
}

/**
 * Expands Obsidian-style template variables in [raw] in a single pass,
 * mirroring `aquilum-gpui/src/settings.rs::expand_template_content`.
 */
fun expandTemplateContent(
    raw: String,
    title: String,
    folder: String,
    now: LocalDateTime,
    dateFormat: String = "YYYY-MM-DD",
    timeFormat: String = "HH:mm",
    locale: Locale = Locale.ENGLISH,
): String {
    val defaultDateFmt = dateFormat.trim().ifEmpty { "YYYY-MM-DD" }
    val defaultTimeFmt = timeFormat.trim().ifEmpty { "HH:mm" }
    val out = StringBuilder(raw.length)
    var rest = raw
    while (true) {
        val start = rest.indexOf("{{")
        if (start < 0) {
            out.append(rest)
            break
        }
        out.append(rest, 0, start)
        val after = rest.substring(start + 2)
        val end = after.indexOf("}}")
        if (end < 0) {
            out.append(rest, start, rest.length)
            break
        }
        val rawToken = after.substring(0, end)
        val inner = rawToken.trim()
        val replacement: String? = when {
            inner.equals("title", ignoreCase = true) -> title
            inner.equals("folder", ignoreCase = true) -> folder
            else -> {
                val colon = inner.indexOf(':')
                val key = if (colon >= 0) inner.substring(0, colon).trim() else inner
                val customFmt = if (colon >= 0) inner.substring(colon + 1).trim().ifEmpty { null } else null
                val fmtDate = customFmt ?: defaultDateFmt
                val fmtTime = customFmt ?: defaultTimeFmt
                when {
                    key.equals("date", ignoreCase = true) -> formatMomentDateTime(fmtDate, now, locale)
                    key.equals("time", ignoreCase = true) -> formatMomentDateTime(fmtTime, now, locale)
                    key.equals("yesterday", ignoreCase = true) ->
                        shiftTemplateDateTime(now, -1, 'd')?.let { formatMomentDateTime(fmtDate, it, locale) }
                    key.equals("tomorrow", ignoreCase = true) ->
                        shiftTemplateDateTime(now, 1, 'd')?.let { formatMomentDateTime(fmtDate, it, locale) }
                    else -> {
                        val dateRel = parseRelativeDateExpr(key, "date")
                        val timeRel = if (dateRel == null) parseRelativeDateExpr(key, "time") else null
                        when {
                            dateRel != null -> shiftTemplateDateTime(now, dateRel.first, dateRel.second)
                                ?.let { formatMomentDateTime(fmtDate, it, locale) }
                            timeRel != null -> shiftTemplateDateTime(now, timeRel.first, timeRel.second)
                                ?.let { formatMomentDateTime(fmtTime, it, locale) }
                            else -> dailyNoteTokenValue(rawToken, now, locale)
                        }
                    }
                }
            }
        }
        if (replacement != null) {
            out.append(replacement)
        } else {
            out.append("{{").append(rawToken).append("}}")
        }
        rest = after.substring(end + 2)
    }
    return out.toString()
}

data class DailyEntryEdit(
    val rangeStart: Int,
    val rangeEnd: Int,
    val insertion: String,
    val text: String,
    val cursor: Int,
    val changed: Boolean,
)

private fun frontmatterEndLine(lines: List<String>): Int? {
    if (lines.isEmpty()) return null
    val first = lines[0].trimEnd('\r')
    if (first != "---") return null
    for (i in 1 until lines.size) {
        val trimmed = lines[i].trimEnd('\r').trim()
        if (trimmed == "---" || trimmed == "...") return i
    }
    return null
}

/**
 * Computes the edit needed to append a timestamp heading (`## HH:mm`) at the
 * bottom of today's daily note, matching `compute_daily_entry_edit` on desktop.
 */
fun computeDailyEntryEdit(text: String, heading: String): DailyEntryEdit {
    val lines = text.split('\n')
    val lineStarts = IntArray(lines.size)
    var offset = 0
    for (i in lines.indices) {
        lineStarts[i] = offset
        offset += lines[i].length + 1
    }
    val fmEnd = frontmatterEndLine(lines)
    val bodyStartLine = if (fmEnd != null) fmEnd + 1 else 0

    val lastNonEmptyLine = (bodyStartLine until lines.size)
        .lastOrNull { lines[it].trim().isNotEmpty() }

    val lastH2Matches = (bodyStartLine until lines.size)
        .lastOrNull { lines[it].trim().startsWith("## ") }
        ?.let { lines[it].trim() == heading }
        ?: false

    val (replaceStart, newText) = if (lastNonEmptyLine != null) {
        val start = lineStarts[lastNonEmptyLine] + lines[lastNonEmptyLine].trimEnd('\r').length
        if (lastH2Matches) {
            start to "\n"
        } else {
            start to "\n\n\n$heading\n"
        }
    } else {
        when {
            fmEnd != null && fmEnd + 1 < lines.size -> lineStarts[fmEnd + 1] to "$heading\n"
            fmEnd != null -> text.length to "\n$heading\n"
            else -> 0 to "$heading\n"
        }
    }
    val existingTail = text.substring(replaceStart)
    val changed = existingTail != newText
    val updated = if (changed) text.substring(0, replaceStart) + newText else text
    val cursor = replaceStart + newText.length
    return DailyEntryEdit(
        rangeStart = replaceStart,
        rangeEnd = text.length,
        insertion = newText,
        text = updated,
        cursor = cursor,
        changed = changed,
    )
}

/**
 * Resolves the daily-note file stem for [now], matching the desktop rules:
 * characters that are not allowed in file names become `-`, a trailing `.md`
 * is dropped, and an empty result falls back to the ISO date.
 */
fun dailyNoteFileStem(
    format: String,
    now: LocalDateTime,
    locale: Locale = Locale.ENGLISH,
): String {
    val expanded = expandDailyNoteFormat(format, now, locale)
    val sanitized = buildString(expanded.length) {
        for (character in expanded) {
            append(
                when {
                    character in "<>:\"/\\|?*" -> '-'
                    character.isISOControl() -> '-'
                    else -> character
                },
            )
        }
    }
    val trimmed = sanitized.trim()
    val withoutExtension = if (trimmed.lowercase(Locale.ROOT).endsWith(".md")) {
        trimmed.dropLast(3)
    } else {
        trimmed
    }
    val stem = withoutExtension.trim().trimEnd('.').trim()
    if (stem.isEmpty()) {
        return String.format(
            Locale.ROOT,
            "%04d-%02d-%02d",
            now.year,
            now.monthValue,
            now.dayOfMonth,
        )
    }
    return stem
}

/**
 * Normalizes a vault-relative daily-note folder the same way the desktop does:
 * `.`/`..` and empty segments are skipped, so the note cannot leave the vault.
 */
fun normalizeDailyNoteFolder(folder: String): String =
    folder
        .split('/', '\\')
        .map { it.trim() }
        .filter { it.isNotEmpty() && it != "." && it != ".." }
        .joinToString("/")

/** Vault-relative path of today's note, e.g. `Daily/2026-11-12.md`. */
fun dailyNotePath(
    settings: DailyNoteSettings,
    now: LocalDateTime,
    locale: Locale = Locale.ENGLISH,
): String {
    val folder = normalizeDailyNoteFolder(settings.folder)
    val fileName = "${dailyNoteFileStem(settings.format, now, locale)}.md"
    return if (folder.isEmpty()) fileName else "$folder/$fileName"
}

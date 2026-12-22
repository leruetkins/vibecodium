package md.vibecodium.mobile

import java.time.DayOfWeek
import java.time.LocalDate
import java.util.Locale

private const val MIN_YEAR = 1900
private const val MAX_YEAR = 2100

private sealed interface DateToken {
    data class Num(val value: Int, val digits: Int) : DateToken
    data class Word(val text: String) : DateToken
    data class Sep(val ch: Char) : DateToken
}

/**
 * Indexes vault markdown notes by calendar [LocalDate] for the Calendar panel.
 *
 * When [dailyFolder] is non-empty, only notes inside that folder (and its
 * subfolders) are indexed, matching desktop `build_daily_notes_index`. When
 * [dailyFolder] is empty (mobile's "Vault root" setting), notes across the
 * vault whose relative paths parse as dates are indexed.
 */
fun buildDailyNotesIndex(
    notes: List<NoteItem>,
    dailyFolder: String,
    dailyFormat: String,
): Map<LocalDate, List<NoteItem>> {
    val normFolder = normalizeDailyNoteFolder(dailyFolder)
    val folderPrefix = if (normFolder.isEmpty()) "" else "$normFolder/"
    val preferMdy = formatPrefersMdy(dailyFormat)
    val index = LinkedHashMap<LocalDate, MutableList<NoteItem>>()

    for (note in notes) {
        if (!note.path.endsWith(".md", ignoreCase = true)) continue
        val normPath = note.path.replace('\\', '/')
        val relInsideDaily = if (folderPrefix.isEmpty()) {
            normPath
        } else if (normPath.startsWith(folderPrefix)) {
            normPath.substring(folderPrefix.length)
        } else {
            continue
        }
        val date = parseDateFromRelativePathWithPref(relInsideDaily, dailyFormat, preferMdy)
            ?: continue
        index.getOrPut(date) { mutableListOf() }.add(note)
    }

    // Prioritize the file whose stem matches the active configured format for that date.
    for ((date, items) in index) {
        if (items.size > 1) {
            val canonicalStem = dailyNoteFileStem(dailyFormat, date.atStartOfDay())
            items.sortWith { a, b ->
                val aMatch = a.basename.equals(canonicalStem, ignoreCase = true)
                val bMatch = b.basename.equals(canonicalStem, ignoreCase = true)
                when {
                    aMatch != bMatch -> if (aMatch) -1 else 1
                    else -> a.path.compareTo(b.path)
                }
            }
        }
    }

    return index
}

/**
 * Parses a [LocalDate] from a markdown path relative to the daily-notes folder
 * (e.g. `"2026/2026-05-12.md"`, `"2025/05/12.md"`, `"12.05.2026 - Note.md"`).
 */
fun parseDateFromRelativePath(relPath: String, configuredFormat: String): LocalDate? =
    parseDateFromRelativePathWithPref(
        relPath = relPath,
        configuredFormat = configuredFormat,
        preferMdy = formatPrefersMdy(configuredFormat),
    )

private fun parseDateFromRelativePathWithPref(
    relPath: String,
    configuredFormat: String,
    preferMdy: Boolean,
): LocalDate? {
    val norm = relPath.replace('\\', '/')
    val parts = norm.split('/').filter { it.isNotEmpty() }
    val filename = parts.lastOrNull() ?: return null
    val stem = when {
        filename.endsWith(".md", ignoreCase = true) -> filename.dropLast(3)
        else -> filename
    }.trim()
    if (stem.isEmpty()) return null
    val parentDirs = if (parts.size > 1) parts.dropLast(1) else emptyList()

    // 1. Exact match against the user's configured daily-note format.
    if (configuredFormat.isNotBlank()) {
        matchConfiguredFormat(stem, configuredFormat, parentDirs)?.let { return it }
    }

    // 2. Full date in the filename stem (any common separator or month name).
    parseFullDateFromText(stem, preferMdy)?.let { return it }

    // 3. Full YYYY/MM/DD path across subfolders + filename (e.g. `2026/05/12.md`).
    parseDateWithSubfolders(parentDirs, stem, preferMdy)?.let { return it }

    return null
}

private fun formatPrefersMdy(format: String): Boolean {
    val yPos = listOf("{{YYYY}}", "{{YY}}").mapNotNull {
        format.indexOf(it).takeIf { idx -> idx >= 0 }
    }.minOrNull()
    val mPos = listOf("{{MM}}", "{{M}}", "{{MMM}}", "{{MMMM}}").mapNotNull {
        format.indexOf(it).takeIf { idx -> idx >= 0 }
    }.minOrNull()
    val dPos = listOf("{{DD}}", "{{D}}", "{{Do}}").mapNotNull {
        format.indexOf(it).takeIf { idx -> idx >= 0 }
    }.minOrNull()
    return mPos != null && dPos != null && mPos < dPos && (yPos == null || mPos < yPos)
}

private fun matchConfiguredFormat(
    stem: String,
    format: String,
    parentDirs: List<String>,
): LocalDate? {
    var fmtRest = format.trim()
    if (fmtRest.endsWith(".md", ignoreCase = true)) {
        fmtRest = fmtRest.dropLast(3)
    }

    var sRest = stem
    var year: Int? = null
    var month: Int? = null
    var day: Int? = null

    while (true) {
        val open = fmtRest.indexOf("{{")
        if (open < 0) break
        val lit = sanitizeFormatLiteral(fmtRest.substring(0, open))
        if (!sRest.startsWith(lit)) return null
        sRest = sRest.substring(lit.length)
        val after = fmtRest.substring(open + 2)
        val close = after.indexOf("}}")
        if (close < 0) return null
        val token = after.substring(0, close)
        fmtRest = after.substring(close + 2)

        when (token) {
            "YYYY" -> {
                val (valNum, rem) = takeExactDigits(sRest, 4) ?: return null
                year = valNum
                sRest = rem
            }
            "YY" -> {
                val (valNum, rem) = takeExactDigits(sRest, 2) ?: return null
                year = if (valNum <= 79) 2000 + valNum else 1900 + valNum
                sRest = rem
            }
            "MM" -> {
                val (valNum, rem) = takeExactDigits(sRest, 2) ?: return null
                month = valNum
                sRest = rem
            }
            "M" -> {
                val (valNum, rem) = take1Or2Digits(sRest) ?: return null
                month = valNum
                sRest = rem
            }
            "DD" -> {
                val (valNum, rem) = takeExactDigits(sRest, 2) ?: return null
                day = valNum
                sRest = rem
            }
            "D" -> {
                val (valNum, rem) = take1Or2Digits(sRest) ?: return null
                day = valNum
                sRest = rem
            }
            "Do" -> {
                val (valNum, rem) = take1Or2Digits(sRest) ?: return null
                day = valNum
                val afterSuffix = when {
                    rem.startsWith("st") -> rem.substring(2)
                    rem.startsWith("nd") -> rem.substring(2)
                    rem.startsWith("rd") -> rem.substring(2)
                    rem.startsWith("th") -> rem.substring(2)
                    else -> return null
                }
                sRest = afterSuffix
            }
            "MMMM", "MMM" -> {
                val (m, rem) = takeMonthNamePrefix(sRest) ?: return null
                month = m
                sRest = rem
            }
            "HH", "hh", "mm", "ss", "WW", "dd" -> {
                val (_, rem) = takeAlphaOrDigits(sRest, 2) ?: return null
                sRest = rem
            }
            "H", "h", "m", "s", "W", "d" -> {
                val (_, rem) = take1Or2Digits(sRest) ?: return null
                sRest = rem
            }
            "dddd", "ddd" -> {
                val (_, rem) = takeWordPrefix(sRest) ?: return null
                sRest = rem
            }
            "A", "a" -> {
                if (sRest.length >= 2 &&
                    (sRest.substring(0, 2).equals("am", ignoreCase = true) ||
                        sRest.substring(0, 2).equals("pm", ignoreCase = true))
                ) {
                    sRest = sRest.substring(2)
                } else {
                    return null
                }
            }
            else -> return null
        }
    }

    val tailLit = sanitizeFormatLiteral(fmtRest)
    if (sRest != tailLit) return null

    val y = year ?: extractYearFromFolders(parentDirs) ?: return null
    val m = month ?: extractMonthFromFolders(parentDirs) ?: return null
    val d = day ?: return null
    return makeValidDate(y, m, d)
}

private fun sanitizeFormatLiteral(lit: String): String = buildString(lit.length) {
    for (ch in lit) {
        append(
            when {
                ch in "<>:\"/\\|?*" -> '-'
                ch.isISOControl() -> '-'
                else -> ch
            },
        )
    }
}

private fun takeExactDigits(s: String, count: Int): Pair<Int, String>? {
    if (s.length < count) return null
    for (i in 0 until count) {
        if (s[i] !in '0'..'9') return null
    }
    val value = s.substring(0, count).toIntOrNull() ?: return null
    return value to s.substring(count)
}

private fun take1Or2Digits(s: String): Pair<Int, String>? {
    if (s.isEmpty() || s[0] !in '0'..'9') return null
    val len = if (s.length >= 2 && s[1] in '0'..'9') 2 else 1
    val value = s.substring(0, len).toIntOrNull() ?: return null
    return value to s.substring(len)
}

private fun takeAlphaOrDigits(s: String, count: Int): Pair<String, String>? {
    if (s.length < count) return null
    for (i in 0 until count) {
        if (!s[i].isLetterOrDigit()) return null
    }
    return s.substring(0, count) to s.substring(count)
}

private fun takeWordPrefix(s: String): Pair<String, String>? {
    var end = 0
    while (end < s.length && s[end].isLetter()) end++
    return if (end == 0) null else s.substring(0, end) to s.substring(end)
}

private fun takeMonthNamePrefix(s: String): Pair<Int, String>? {
    val (word, rem) = takeWordPrefix(s) ?: return null
    val month = parseMonthName(word) ?: return null
    return month to rem
}

private fun tokenizeDateText(text: String): List<DateToken> {
    val tokens = mutableListOf<DateToken>()
    var i = 0
    while (i < text.length) {
        val ch = text[i]
        if (ch in '0'..'9') {
            val start = i
            var value = 0L
            var overflow = false
            while (i < text.length && text[i] in '0'..'9') {
                val next = value * 10 + (text[i] - '0')
                if (next > Int.MAX_VALUE) {
                    overflow = true
                } else {
                    value = next
                }
                i++
            }
            if (!overflow) {
                tokens.add(DateToken.Num(value.toInt(), i - start))
            }
        } else if (ch.isLetter()) {
            val start = i
            while (i < text.length && text[i].isLetter()) i++
            tokens.add(DateToken.Word(text.substring(start, i)))
        } else {
            tokens.add(DateToken.Sep(ch))
            i++
        }
    }
    return tokens
}

private fun isDateSep(token: DateToken?): Boolean =
    token is DateToken.Sep && (token.ch == '-' || token.ch == '.' || token.ch == '_' || token.ch == '/' || token.ch == ' ')

private fun parseFullDateFromText(text: String, preferMdy: Boolean): LocalDate? {
    val tokens = tokenizeDateText(text)

    // A. `YYYY <sep> M <sep> D`
    for (i in tokens.indices) {
        val y = tokens.getOrNull(i) as? DateToken.Num ?: continue
        val s1 = tokens.getOrNull(i + 1)
        val m = tokens.getOrNull(i + 2) as? DateToken.Num ?: continue
        val s2 = tokens.getOrNull(i + 3)
        val d = tokens.getOrNull(i + 4) as? DateToken.Num ?: continue
        if (y.digits == 4 && m.digits in 1..2 && d.digits in 1..2 && isDateSep(s1) && isDateSep(s2)) {
            makeValidDate(y.value, m.value, d.value)?.let { return it }
        }
    }

    // B. `A <sep> B <sep> YYYY`
    for (i in tokens.indices) {
        val a = tokens.getOrNull(i) as? DateToken.Num ?: continue
        val s1 = tokens.getOrNull(i + 1)
        val b = tokens.getOrNull(i + 2) as? DateToken.Num ?: continue
        val s2 = tokens.getOrNull(i + 3)
        val y = tokens.getOrNull(i + 4) as? DateToken.Num ?: continue
        if (a.digits in 1..2 && b.digits in 1..2 && y.digits == 4 && isDateSep(s1) && isDateSep(s2)) {
            resolveTwoNumbersWithYear(y.value, a.value, b.value, preferMdy)?.let { return it }
        }
    }

    // C. Month-name formats (`12 May 2026`, `May 12, 2026`, `2026 May 12`, `12 мая 2026`)
    parseMonthNameFullDate(tokens)?.let { return it }

    // D. Compact 8-digit `YYYYMMDD`
    for (token in tokens) {
        if (token is DateToken.Num && token.digits == 8) {
            val y = token.value / 10_000
            val m = (token.value / 100) % 100
            val d = token.value % 100
            makeValidDate(y, m, d)?.let { return it }
        }
    }

    return null
}

private fun parseMonthNameFullDate(tokens: List<DateToken>): LocalDate? {
    val compact = tokens.filterNot {
        it is DateToken.Sep && (it.ch == ' ' || it.ch == '-' || it.ch == '.' || it.ch == '_' || it.ch == ',' || it.ch == '/')
    }
    for (i in compact.indices) {
        val t0 = compact.getOrNull(i)
        val t1 = compact.getOrNull(i + 1)
        val t2 = compact.getOrNull(i + 2)

        // `D Month YYYY`
        if (t0 is DateToken.Num && t0.digits in 1..2 && t1 is DateToken.Word && t2 is DateToken.Num && t2.digits == 4) {
            val m = parseMonthName(t1.text)
            if (m != null) makeValidDate(t2.value, m, t0.value)?.let { return it }
        }
        // `Month D YYYY`
        if (t0 is DateToken.Word && t1 is DateToken.Num && t1.digits in 1..2 && t2 is DateToken.Num && t2.digits == 4) {
            val m = parseMonthName(t0.text)
            if (m != null) makeValidDate(t2.value, m, t1.value)?.let { return it }
        }
        // `YYYY Month D`
        if (t0 is DateToken.Num && t0.digits == 4 && t1 is DateToken.Word && t2 is DateToken.Num && t2.digits in 1..2) {
            val m = parseMonthName(t1.text)
            if (m != null) makeValidDate(t0.value, m, t2.value)?.let { return it }
        }
    }
    return null
}

private fun parseDateWithSubfolders(
    parentDirs: List<String>,
    stem: String,
    preferMdy: Boolean,
): LocalDate? {
    val year = extractYearFromFolders(parentDirs) ?: return null
    val stemTokens = tokenizeDateText(stem)

    // 1. Subfolder supplies Year; filename supplies Month + Day (`05-12`, `12.05`, `12 мая`, `May 12`).
    for (i in stemTokens.indices) {
        val a = stemTokens.getOrNull(i) as? DateToken.Num ?: continue
        val sep = stemTokens.getOrNull(i + 1)
        val b = stemTokens.getOrNull(i + 2) as? DateToken.Num ?: continue
        if (a.digits in 1..2 && b.digits in 1..2 && isDateSep(sep)) {
            resolveTwoNumbersWithYear(year, a.value, b.value, preferMdy)?.let { return it }
        }
    }

    val compact = stemTokens.filterNot {
        it is DateToken.Sep && (it.ch == ' ' || it.ch == '-' || it.ch == '.' || it.ch == '_' || it.ch == ',')
    }
    for (i in compact.indices) {
        val t0 = compact.getOrNull(i)
        val t1 = compact.getOrNull(i + 1)
        if (t0 is DateToken.Num && t0.digits in 1..2 && t1 is DateToken.Word) {
            val m = parseMonthName(t1.text)
            if (m != null) makeValidDate(year, m, t0.value)?.let { return it }
        }
        if (t0 is DateToken.Word && t1 is DateToken.Num && t1.digits in 1..2) {
            val m = parseMonthName(t0.text)
            if (m != null) makeValidDate(year, m, t1.value)?.let { return it }
        }
    }

    // 2. Subfolders supply Year and Month (e.g. `2026/05/12.md`); filename supplies Day.
    val month = extractMonthFromFolders(parentDirs)
    if (month != null) {
        val first = stemTokens.firstOrNull() as? DateToken.Num
        if (first != null && first.digits in 1..2) {
            makeValidDate(year, month, first.value)?.let { return it }
        }
    }

    return null
}

private fun extractYearFromFolders(parentDirs: List<String>): Int? {
    for (dir in parentDirs.asReversed()) {
        for (token in tokenizeDateText(dir)) {
            if (token is DateToken.Num && token.digits == 4 && token.value in MIN_YEAR..MAX_YEAR) {
                return token.value
            }
        }
    }
    return null
}

private fun extractMonthFromFolders(parentDirs: List<String>): Int? {
    for (dir in parentDirs.asReversed()) {
        val tokens = tokenizeDateText(dir)
        for (token in tokens) {
            if (token is DateToken.Word) {
                parseMonthName(token.text)?.let { return it }
            }
        }
        for (token in tokens) {
            if (token is DateToken.Num && token.digits in 1..2 && token.value in 1..12) {
                return token.value
            }
        }
    }
    return null
}

private fun resolveTwoNumbersWithYear(year: Int, a: Int, b: Int, preferMdy: Boolean): LocalDate? =
    if (preferMdy) {
        makeValidDate(year, a, b) ?: makeValidDate(year, b, a)
    } else {
        makeValidDate(year, b, a) ?: makeValidDate(year, a, b)
    }

private fun makeValidDate(year: Int, month: Int, day: Int): LocalDate? {
    if (year !in MIN_YEAR..MAX_YEAR || month !in 1..12 || day !in 1..31) return null
    return runCatching { LocalDate.of(year, month, day) }.getOrNull()
}

private fun parseMonthName(word: String): Int? = when (word.lowercase(Locale.ROOT)) {
    "january", "jan", "январь", "января", "янв" -> 1
    "february", "feb", "февраль", "февраля", "фев" -> 2
    "march", "mar", "март", "марта", "мар" -> 3
    "april", "apr", "апрель", "апреля", "апр" -> 4
    "may", "май", "мая" -> 5
    "june", "jun", "июнь", "июня", "июн" -> 6
    "july", "jul", "июль", "июля", "июл" -> 7
    "august", "aug", "август", "августа", "авг" -> 8
    "september", "sep", "sept", "сентябрь", "сентября", "сен", "сент" -> 9
    "october", "oct", "октябрь", "октября", "окт" -> 10
    "november", "nov", "ноябрь", "ноября", "ноя" -> 11
    "december", "dec", "декабрь", "декабря", "дек" -> 12
    else -> null
}

/** Builds the week rows for [year]/[month], starting each row on [firstDayOfWeek]. */
fun daysInMonthGrid(
    year: Int,
    month: Int,
    firstDayOfWeek: FirstDayOfWeek,
): List<List<LocalDate>> {
    val first = LocalDate.of(year, month.coerceIn(1, 12), 1)
    val nextMonthFirst = first.plusMonths(1)
    val firstSundayOffset = firstDayOfWeek.javaDayOfWeek().value % 7
    val startSundayOffset = first.dayOfWeek.value % 7
    val leading = (startSundayOffset + 7 - firstSundayOffset) % 7
    val start = first.minusDays(leading.toLong())
    val totalDays = java.time.temporal.ChronoUnit.DAYS.between(start, nextMonthFirst).toInt().coerceAtLeast(1)
    val count = ((totalDays + 6) / 7) * 7
    return (0 until count)
        .map { start.plusDays(it.toLong()) }
        .chunked(7)
}

fun buildYearPages(centerYear: Int): List<List<Int>> =
    ((centerYear - 50) until (centerYear + 50)).toList().chunked(20)

fun findYearPage(pages: List<List<Int>>, year: Int): Int =
    pages.indexOfFirst { year in it }.coerceAtLeast(0)

/** Sunday = 0 .. Saturday = 6, matching [DayOfWeek.value % 7]. */
fun weekdayHeaderOrder(firstDayOfWeek: FirstDayOfWeek): List<DayOfWeek> {
    val start = firstDayOfWeek.javaDayOfWeek()
    return List(7) { offset -> start.plus(offset.toLong()) }
}

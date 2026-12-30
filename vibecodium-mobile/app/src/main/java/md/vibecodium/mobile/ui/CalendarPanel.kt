package md.vibecodium.mobile.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import md.vibecodium.mobile.AppSettings
import md.vibecodium.mobile.AppSettingsJson
import md.vibecodium.mobile.CalendarUiState
import md.vibecodium.mobile.CalendarViewMode
import md.vibecodium.mobile.FirstDayOfWeek
import md.vibecodium.mobile.LocalAppLocale
import md.vibecodium.mobile.LocalAppStrings
import md.vibecodium.mobile.LocalAppZoneId
import md.vibecodium.mobile.NoteItem
import md.vibecodium.mobile.UiState
import md.vibecodium.mobile.VibecodiumController
import md.vibecodium.mobile.buildDailyNotesIndex
import md.vibecodium.mobile.daysInMonthGrid
import md.vibecodium.mobile.formatDailyTimeText
import md.vibecodium.mobile.localizedDateHeading
import md.vibecodium.mobile.localizedMonthName
import md.vibecodium.mobile.localizedWeekdayShort
import md.vibecodium.mobile.weekdayHeaderOrder
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.Month
import java.time.format.TextStyle
import java.util.Locale

internal val FileTextIcon: ImageVector = ImageVector.Builder(
    name = "file-text",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(15f, 2f)
        lineTo(6f, 2f)
        curveTo(4.9f, 2f, 4f, 2.9f, 4f, 4f)
        lineTo(4f, 20f)
        curveTo(4f, 21.1f, 4.9f, 22f, 6f, 22f)
        lineTo(18f, 22f)
        curveTo(19.1f, 22f, 20f, 21.1f, 20f, 20f)
        lineTo(20f, 7f)
        close()
        moveTo(14f, 2f)
        lineTo(14f, 8f)
        lineTo(20f, 8f)
        moveTo(16f, 13f)
        lineTo(8f, 13f)
        moveTo(16f, 17f)
        lineTo(8f, 17f)
        moveTo(10f, 9f)
        lineTo(8f, 9f)
    }
}.build()

private val ExternalLinkIcon: ImageVector = ImageVector.Builder(
    name = "external-link",
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
).apply {
    path(fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f) {
        moveTo(15f, 3f)
        lineTo(21f, 3f)
        lineTo(21f, 9f)
        moveTo(10f, 14f)
        lineTo(21f, 3f)
        moveTo(18f, 13f)
        lineTo(18f, 19f)
        curveTo(18f, 20.1f, 17.1f, 21f, 16f, 21f)
        lineTo(5f, 21f)
        curveTo(3.9f, 21f, 3f, 20.1f, 3f, 19f)
        lineTo(3f, 8f)
        curveTo(3f, 6.9f, 3.9f, 6f, 5f, 6f)
        lineTo(11f, 6f)
    }
}.build()

@Composable
internal fun CalendarPanel(state: UiState, controller: VibecodiumController) {
    val palette = LocalVibecodiumPalette.current
    val locale = LocalAppLocale.current
    val zoneId = LocalAppZoneId.current
    val strings = LocalAppStrings.current
    val cal = state.calendar
    val daily = state.settings.dailyNotes
    val firstDayOfWeek = state.settings.calendar.firstDayOfWeek
    val today = LocalDate.now(zoneId)

    val notesByDate = remember(state.notes, daily.folder, daily.format) {
        buildDailyNotesIndex(state.notes, daily.folder, daily.format)
    }
    val monthsWithNotes = remember(notesByDate) {
        notesByDate.keys.mapTo(HashSet()) { it.year to it.monthValue }
    }
    val yearsWithNotes = remember(notesByDate) {
        notesByDate.keys.mapTo(HashSet()) { it.year }
    }

    LaunchedEffect(state.notes, daily.folder, daily.format) {
        controller.syncCalendarPreview()
    }

    val selectedDate = if (cal.view == CalendarViewMode.Day) cal.selectedDate else null
    val selectedNotes = remember(selectedDate, notesByDate) {
        selectedDate?.let { notesByDate[it] }.orEmpty()
    }
    val isSelectedToday = selectedDate == today

    var clockLabel by remember(daily.timeFormat, locale, zoneId) {
        mutableStateOf(formatDailyTimeText(daily.timeFormat, LocalDateTime.now(zoneId), locale))
    }
    LaunchedEffect(isSelectedToday, daily.timeFormat, locale, zoneId) {
        if (!isSelectedToday) return@LaunchedEffect
        while (true) {
            clockLabel = formatDailyTimeText(daily.timeFormat, LocalDateTime.now(zoneId), locale)
            delay(15_000L)
        }
    }

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(40.dp)
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                strings.calendarTitle,
                modifier = Modifier.weight(1f),
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            TextButton(onClick = { controller.calendarGoToToday() }) {
                Text(strings.calendarToday, fontSize = 12.sp)
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))

        BoxWithConstraints(
            Modifier
                .weight(1f)
                .fillMaxWidth(),
        ) {
            val compactHeight = maxHeight < 440.dp
            val containerModifier = if (compactHeight) {
                Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(10.dp)
            } else {
                Modifier
                    .fillMaxSize()
                    .padding(10.dp)
            }
            Column(
                modifier = containerModifier,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                CalendarCard(
                    cal = cal,
                    today = today,
                    firstDayOfWeek = firstDayOfWeek,
                    notesByDate = notesByDate,
                    monthsWithNotes = monthsWithNotes,
                    yearsWithNotes = yearsWithNotes,
                    controller = controller,
                )
                if (selectedDate != null) {
                    if (selectedNotes.isNotEmpty()) {
                        val previewModifier = if (compactHeight) {
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = 180.dp, max = 280.dp)
                        } else {
                            Modifier
                                .fillMaxWidth()
                                .weight(1f)
                        }
                        CalendarNotePreviewCard(
                            cal = cal,
                            notes = selectedNotes,
                            isToday = isSelectedToday,
                            timeLabel = clockLabel,
                            settings = state.settings,
                            controller = controller,
                            modifier = previewModifier,
                        )
                    } else {
                        CalendarEmptyDateCard(
                            date = selectedDate,
                            onCreateOrOpen = { controller.openOrCreateDailyNoteForDate(selectedDate) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CalendarCard(
    cal: CalendarUiState,
    today: LocalDate,
    firstDayOfWeek: FirstDayOfWeek,
    notesByDate: Map<LocalDate, List<NoteItem>>,
    monthsWithNotes: Set<Pair<Int, Int>>,
    yearsWithNotes: Set<Int>,
    controller: VibecodiumController,
) {
    val palette = LocalVibecodiumPalette.current
    val view = cal.view
    val prevDisabled = view == CalendarViewMode.Month ||
        (view == CalendarViewMode.Year && !cal.hasPrevYearPage)
    val nextDisabled = view == CalendarViewMode.Month ||
        (view == CalendarViewMode.Year && !cal.hasNextYearPage)

    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(palette.surface)
            .border(1.dp, palette.outline.copy(alpha = 0.5f), RoundedCornerShape(10.dp))
            .padding(8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            IconButton(
                onClick = {
                    when (view) {
                        CalendarViewMode.Day -> controller.calendarPrevMonth()
                        CalendarViewMode.Year -> controller.calendarPrevYearPage()
                        CalendarViewMode.Month -> Unit
                    }
                },
                enabled = !prevDisabled,
                modifier = Modifier
                    .size(32.dp)
                    .alpha(if (prevDisabled) 0.35f else 1f),
            ) {
                Icon(
                    Icons.AutoMirrored.Filled.KeyboardArrowLeft,
                    contentDescription = LocalAppStrings.current.calPrev,
                    modifier = Modifier.size(18.dp),
                    tint = palette.textMuted,
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                val monthActive = view == CalendarViewMode.Month
                val monthLabel = localizedMonthName(cal.currentMonth, LocalAppLocale.current)
                Box(
                    Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .background(if (monthActive) palette.accent else Color.Transparent)
                        .clickable { controller.calendarToggleView(CalendarViewMode.Month) }
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                ) {
                    Text(
                        monthLabel,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = if (monthActive) palette.onAccent else palette.text,
                    )
                }

                val yearActive = view == CalendarViewMode.Year
                Box(
                    Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .background(if (yearActive) palette.accent else Color.Transparent)
                        .clickable { controller.calendarToggleView(CalendarViewMode.Year) }
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                ) {
                    Text(
                        cal.currentYear.toString(),
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = if (yearActive) palette.onAccent else palette.text,
                    )
                }
            }

            IconButton(
                onClick = {
                    when (view) {
                        CalendarViewMode.Day -> controller.calendarNextMonth()
                        CalendarViewMode.Year -> controller.calendarNextYearPage()
                        CalendarViewMode.Month -> Unit
                    }
                },
                enabled = !nextDisabled,
                modifier = Modifier
                    .size(32.dp)
                    .alpha(if (nextDisabled) 0.35f else 1f),
            ) {
                Icon(
                    Icons.AutoMirrored.Filled.KeyboardArrowRight,
                    contentDescription = LocalAppStrings.current.calNext,
                    modifier = Modifier.size(18.dp),
                    tint = palette.textMuted,
                )
            }
        }

        when (view) {
            CalendarViewMode.Day -> CalendarDayGrid(
                cal = cal,
                today = today,
                firstDayOfWeek = firstDayOfWeek,
                notesByDate = notesByDate,
                onSelectDate = controller::calendarSelectDate,
                onActivateDate = controller::openOrCreateDailyNoteForDate,
            )

            CalendarViewMode.Month -> CalendarMonthGrid(
                cal = cal,
                monthsWithNotes = monthsWithNotes,
                onSelectMonth = controller::calendarSelectMonth,
            )

            CalendarViewMode.Year -> CalendarYearGrid(
                cal = cal,
                yearsWithNotes = yearsWithNotes,
                onSelectYear = controller::calendarSelectYear,
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun CalendarDayGrid(
    cal: CalendarUiState,
    today: LocalDate,
    firstDayOfWeek: FirstDayOfWeek,
    notesByDate: Map<LocalDate, List<NoteItem>>,
    onSelectDate: (LocalDate) -> Unit,
    onActivateDate: (LocalDate) -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val weekdays = remember(firstDayOfWeek) { weekdayHeaderOrder(firstDayOfWeek) }
    val weeks = remember(cal.currentYear, cal.currentMonth, firstDayOfWeek) {
        daysInMonthGrid(cal.currentYear, cal.currentMonth, firstDayOfWeek)
    }

    Column(
        Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Row(Modifier.fillMaxWidth()) {
            val locale = LocalAppLocale.current
            for (day in weekdays) {
                Text(
                    localizedWeekdayShort(day, locale),
                    modifier = Modifier
                        .weight(1f)
                        .padding(vertical = 3.dp),
                    textAlign = TextAlign.Center,
                    fontSize = 11.sp,
                    color = palette.textMuted,
                )
            }
        }

        for (week in weeks) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                for (date in week) {
                    val isActive = cal.selectedDate == date
                    val isToday = date == today
                    val isOtherMonth = date.monthValue != cal.currentMonth
                    val hasNote = date in notesByDate
                    val shape = RoundedCornerShape(7.dp)
                    val cellModifier = Modifier
                        .weight(1f)
                        .height(34.dp)
                        .clip(shape)
                        .then(
                            when {
                                isActive -> Modifier.background(palette.accent)
                                isToday -> Modifier.border(1.dp, palette.accent, shape)
                                else -> Modifier
                            },
                        )
                        .combinedClickable(
                            onClick = { onSelectDate(date) },
                            onDoubleClick = { onActivateDate(date) },
                        )

                    Column(
                        modifier = cellModifier,
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        val textColor = when {
                            isActive -> palette.onAccent
                            isToday -> palette.accent
                            isOtherMonth -> palette.textMuted.copy(alpha = 0.5f)
                            else -> palette.text
                        }
                        Text(
                            date.dayOfMonth.toString(),
                            fontSize = 12.sp,
                            lineHeight = 14.sp,
                            fontWeight = if (isActive || isToday || hasNote) {
                                FontWeight.Medium
                            } else {
                                FontWeight.Normal
                            },
                            color = textColor,
                        )
                        CalendarDotSlot(hasNote = hasNote, isActive = isActive)
                    }
                }
            }
        }
    }
}

@Composable
private fun CalendarMonthGrid(
    cal: CalendarUiState,
    monthsWithNotes: Set<Pair<Int, Int>>,
    onSelectMonth: (Int) -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val locale = LocalAppLocale.current
    val rows = remember { (1..12).toList().chunked(3) }
    Column(
        Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        for (row in rows) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (month in row) {
                    val isActive = month == cal.currentMonth
                    val hasNote = (cal.currentYear to month) in monthsWithNotes
                    val label = localizedMonthName(month, locale)
                    Column(
                        Modifier
                            .weight(1f)
                            .height(38.dp)
                            .clip(RoundedCornerShape(7.dp))
                            .background(if (isActive) palette.accent else Color.Transparent)
                            .clickable { onSelectMonth(month) }
                            .padding(horizontal = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Text(
                            label,
                            fontSize = 11.sp,
                            lineHeight = 14.sp,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            fontWeight = when {
                                isActive -> FontWeight.SemiBold
                                hasNote -> FontWeight.Medium
                                else -> FontWeight.Normal
                            },
                            color = if (isActive) palette.onAccent else palette.text,
                        )
                        CalendarDotSlot(hasNote = hasNote, isActive = isActive)
                    }
                }
            }
        }
    }
}

@Composable
private fun CalendarYearGrid(
    cal: CalendarUiState,
    yearsWithNotes: Set<Int>,
    onSelectYear: (Int) -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val years = remember(cal.yearPages, cal.yearPage) {
        cal.yearsOnPage().chunked(4)
    }
    Column(
        Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        for (row in years) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (year in row) {
                    val isActive = year == cal.currentYear
                    val hasNote = year in yearsWithNotes
                    Column(
                        Modifier
                            .weight(1f)
                            .height(34.dp)
                            .clip(RoundedCornerShape(7.dp))
                            .background(if (isActive) palette.accent else Color.Transparent)
                            .clickable { onSelectYear(year) },
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Text(
                            year.toString(),
                            fontSize = 12.sp,
                            lineHeight = 14.sp,
                            fontWeight = when {
                                isActive -> FontWeight.SemiBold
                                hasNote -> FontWeight.Medium
                                else -> FontWeight.Normal
                            },
                            color = if (isActive) palette.onAccent else palette.text,
                        )
                        CalendarDotSlot(hasNote = hasNote, isActive = isActive)
                    }
                }
            }
        }
    }
}

@Composable
private fun CalendarDotSlot(hasNote: Boolean, isActive: Boolean) {
    val palette = LocalVibecodiumPalette.current
    Box(
        Modifier.height(5.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (hasNote) {
            Box(
                Modifier
                    .size(4.dp)
                    .clip(CircleShape)
                    .background(if (isActive) palette.onAccent else palette.accent),
            )
        }
    }
}

@Composable
private fun CalendarEmptyDateCard(
    date: LocalDate,
    onCreateOrOpen: () -> Unit,
) {
    val palette = LocalVibecodiumPalette.current
    val locale = LocalAppLocale.current
    val strings = LocalAppStrings.current
    val label = remember(date, locale) {
        localizedDateHeading(date, locale)
    }
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(palette.surface)
            .border(1.dp, palette.outline.copy(alpha = 0.5f), RoundedCornerShape(10.dp))
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                label,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                color = palette.text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                strings.calendarNoDailyNote,
                fontSize = 11.sp,
                color = palette.textMuted,
            )
        }
        TextButton(onClick = onCreateOrOpen) {
            Icon(
                Icons.Default.Add,
                contentDescription = null,
                modifier = Modifier.size(16.dp),
            )
            Spacer(Modifier.width(4.dp))
            Text(strings.calendarCreate, fontSize = 12.sp)
        }
    }
}

private const val CALENDAR_PREVIEW_FONT_SCALE = 0.78f

@Composable
private fun CalendarNotePreviewCard(
    cal: CalendarUiState,
    notes: List<NoteItem>,
    isToday: Boolean,
    timeLabel: String,
    settings: AppSettings,
    controller: VibecodiumController,
    modifier: Modifier = Modifier,
) {
    val palette = LocalVibecodiumPalette.current
    val idx = cal.previewNoteIndex.coerceIn(0, notes.lastIndex)
    val note = notes[idx]
    val total = notes.size
    val previewFontDp = (settings.editorFontDp * CALENDAR_PREVIEW_FONT_SCALE).coerceIn(8f, 24f)
    val previewLineDp = AppSettingsJson.editorLineDp(previewFontDp)
    val previewCodeDp = (settings.codeFontDp * CALENDAR_PREVIEW_FONT_SCALE).coerceIn(7f, 24f)

    Column(
        modifier
            .clip(RoundedCornerShape(10.dp))
            .background(palette.background)
            .border(1.dp, palette.outline.copy(alpha = 0.5f), RoundedCornerShape(10.dp)),
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(38.dp)
                .background(palette.backgroundAlt)
                .padding(start = 10.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(6.dp))
                    .clickable { controller.openNote(note.path) }
                    .padding(vertical = 4.dp, horizontal = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    FileTextIcon,
                    contentDescription = null,
                    modifier = Modifier.size(14.dp),
                    tint = palette.textMuted,
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    note.basename,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = palette.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            if (isToday) {
                Spacer(Modifier.width(4.dp))
                Row(
                    Modifier
                        .padding(vertical = 5.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(palette.accent.copy(alpha = 0.14f))
                        .clickable { controller.openExistingDailyNoteWithEntry(note.path) }
                        .padding(horizontal = 7.dp, vertical = 3.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        Icons.Default.Add,
                        contentDescription = LocalAppStrings.current.calendarAddEntry,
                        modifier = Modifier.size(12.dp),
                        tint = palette.accent,
                    )
                    Spacer(Modifier.width(3.dp))
                    Text(
                        timeLabel,
                        fontSize = 11.sp,
                        lineHeight = 13.sp,
                        fontWeight = FontWeight.Medium,
                        color = palette.accent,
                    )
                }
                Spacer(Modifier.width(2.dp))
            }

            if (total > 1) {
                IconButton(
                    onClick = { controller.calendarPrevPreviewNote(total) },
                    modifier = Modifier.size(28.dp),
                ) {
                    Icon(
                        Icons.AutoMirrored.Filled.KeyboardArrowLeft,
                        contentDescription = LocalAppStrings.current.calPrevNote,
                        modifier = Modifier.size(16.dp),
                        tint = palette.textMuted,
                    )
                }
                Text(
                    "${idx + 1}/$total",
                    fontSize = 10.sp,
                    color = palette.textMuted,
                )
                IconButton(
                    onClick = { controller.calendarNextPreviewNote(total) },
                    modifier = Modifier.size(28.dp),
                ) {
                    Icon(
                        Icons.AutoMirrored.Filled.KeyboardArrowRight,
                        contentDescription = LocalAppStrings.current.calNextNote,
                        modifier = Modifier.size(16.dp),
                        tint = palette.textMuted,
                    )
                }
            }

            IconButton(
                onClick = { controller.openNote(note.path) },
                modifier = Modifier.size(28.dp),
            ) {
                Icon(
                    ExternalLinkIcon,
                    contentDescription = LocalAppStrings.current.calendarOpenNote,
                    modifier = Modifier.size(14.dp),
                    tint = palette.textMuted,
                )
            }
        }
        HorizontalDivider(color = palette.outline.copy(alpha = 0.35f))

        NotePreviewBody(
            text = if (cal.previewPath == note.path) cal.previewText else "",
            path = note.path,
            loading = cal.previewLoading || cal.previewPath != note.path,
            fontDp = previewFontDp,
            lineDp = previewLineDp,
            codeDp = previewCodeDp,
            settings = settings,
            controller = controller,
            modifier = Modifier.weight(1f).fillMaxWidth(),
        )
    }
}

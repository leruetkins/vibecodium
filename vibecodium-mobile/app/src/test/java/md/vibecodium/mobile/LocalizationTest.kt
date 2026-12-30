package md.vibecodium.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.util.Locale

class LocalizationTest {

    @Test
    fun settingsRoundTripLocalization() {
        val original = AppSettings(
            localization = LocalizationSettings(
                appLanguage = AppLanguage.Russian,
                timeFormatMode = TimeFormatMode.Hour12,
                timeZoneId = "Europe/Moscow",
            ),
        )
        val encoded = AppSettingsJson.encode(original)
        val decoded = AppSettingsJson.decode(encoded)
        assertEquals(AppLanguage.Russian, decoded.localization.appLanguage)
        assertEquals(TimeFormatMode.Hour12, decoded.localization.timeFormatMode)
        assertEquals("Europe/Moscow", decoded.localization.timeZoneId)
    }

    @Test
    fun invalidTimeZoneFallsBackToSystem() {
        val raw = """{"localization":{"appLanguage":"ru","timeFormatMode":"24h","timeZoneId":"Mars/Olympus"}}"""
        val decoded = AppSettingsJson.decode(raw)
        assertEquals(AppLanguage.Russian, decoded.localization.appLanguage)
        assertEquals(TimeFormatMode.Hour24, decoded.localization.timeFormatMode)
        assertEquals("", decoded.localization.timeZoneId)
    }

    @Test
    fun dailyFormatAndCalendarRespectLocale() {
        val dt = LocalDateTime.of(2026, 11, 12, 14, 5)
        val ru = Locale("ru", "RU")
        assertEquals("November", expandDailyNoteFormat("{{MMMM}}", dt, Locale.ENGLISH))
        assertTrue(expandDailyNoteFormat("{{MMMM}}", dt, ru).isNotEmpty())
        assertEquals("Mo", localizedWeekdayShort(DayOfWeek.MONDAY, Locale.ENGLISH))
        assertEquals("Пн", localizedWeekdayShort(DayOfWeek.MONDAY, ru))
        assertEquals("November 12, 2026", localizedDateHeading(LocalDate.of(2026, 11, 12), Locale.ENGLISH))
        assertTrue(localizedDateHeading(LocalDate.of(2026, 11, 12), ru).startsWith("12 "))
        assertTrue(localizedDateHeading(LocalDate.of(2026, 11, 12), ru).endsWith(" 2026"))
    }

    @Test
    fun timeAndDateTimeHonorZoneAndClockPattern() {
        val instant = Instant.parse("2026-12-25T15:30:00Z")
        val millis = instant.toEpochMilli()
        val moscow = ZoneId.of("Europe/Moscow") // UTC+3
        val ny = ZoneId.of("America/New_York") // UTC-5 in winter
        assertEquals("18:30", formatLocalizedTime(millis, "HH:mm", Locale.ENGLISH, moscow))
        assertEquals("06:30 PM", formatLocalizedTime(millis, "hh:mm A", Locale.ENGLISH, moscow))
        assertEquals("10:30", formatLocalizedTime(millis, "HH:mm", Locale.ENGLISH, ny))
        assertEquals(
            "2026-12-25 18:30",
            formatLocalizedDateTime(millis, "{{YYYY}}-{{MM}}-{{DD}}", "HH:mm", Locale.ENGLISH, moscow),
        )
    }

    @Test
    fun syncStampShowsTimeTodayYesterdayOrDate() {
        val moscow = ZoneId.of("Europe/Moscow")
        val today = LocalDate.of(2026, 12, 25)
        val sameDay = Instant.parse("2026-12-25T15:30:00Z").toEpochMilli() // 18:30 MSK
        val yesterday = Instant.parse("2026-12-24T19:32:00Z").toEpochMilli() // 22:32 MSK
        val older = Instant.parse("2026-12-20T09:00:00Z").toEpochMilli() // 2026-12-20 MSK
        assertEquals(
            "18:30",
            formatLocalizedSyncStamp(sameDay, "{{DD}}-{{MM}}-{{YYYY}}", "HH:mm", Locale("ru", "RU"), moscow, "вчера", today),
        )
        assertEquals(
            "вчера",
            formatLocalizedSyncStamp(yesterday, "{{DD}}-{{MM}}-{{YYYY}}", "HH:mm", Locale("ru", "RU"), moscow, "вчера", today),
        )
        assertEquals(
            "20-12-2026",
            formatLocalizedSyncStamp(older, "{{DD}}-{{MM}}-{{YYYY}}", "HH:mm", Locale("ru", "RU"), moscow, "вчера", today),
        )
    }
}

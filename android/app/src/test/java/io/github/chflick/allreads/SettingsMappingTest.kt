package io.github.chflick.allreads

import io.github.chflick.allreads.data.AppSettings
import io.github.chflick.allreads.data.BookSort
import io.github.chflick.allreads.data.ButtonPlace
import io.github.chflick.allreads.data.ReaderPage
import io.github.chflick.allreads.data.ReadingFont
import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.data.ThemeMode
import io.github.chflick.allreads.data.WordSort
import io.github.chflick.allreads.data.toAppSettings
import io.github.chflick.allreads.data.toPreferences
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Settings go into the core's database and come back the same. */
class SettingsMappingTest {
    @get:Rule
    val temp = TemporaryFolder()

    @Test
    fun everySettingSurvivesTheDatabase() {
        val repository = Repository(temp.newFolder("data"))
        assertFalse(repository.hasStoredPreferencesNow())
        val settings = AppSettings(
            nativeLanguage = "de",
            fontScale = 1.2f,
            lineSpacing = 1.6f,
            theme = ThemeMode.Dark,
            readingFont = ReadingFont.Serif,
            readerPage = ReaderPage.Sepia,
            wallpaperColors = true,
            ankiWordCard = true,
            speechRate = 0.8f,
            speakOnTap = true,
            hideTranslations = true,
            phraseHintSeen = true,
            doubleTapRaises = false,
            speakButton = ButtonPlace.Off,
            translateButton = ButtonPlace.Left,
            voices = mapOf("fr" to "fr-fr-x-vlf"),
            librarySort = BookSort.Author,
            wordSort = WordSort.Level,
            vocabCheckDismissed = true,
            setupDismissed = true,
            formsFollowWord = false,
            vocabChecked = setOf("fr"),
        )
        repository.setPreferencesNow(settings.toPreferences())
        assertTrue(repository.hasStoredPreferencesNow())
        assertEquals(settings, repository.preferencesNow().toAppSettings())
    }
}

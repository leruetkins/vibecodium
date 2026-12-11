package md.vibecodium.mobile.baselineprofile

import androidx.benchmark.macro.MacrobenchmarkScope
import androidx.benchmark.macro.junit4.BaselineProfileRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Until
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

private const val PACKAGE_NAME = "md.vibecodium.mobile"

/**
 * Generates `app/src/release/generated/baselineProfiles/baseline-prof.txt`.
 *
 * [startup] captures the cold-start path. The other tests add the Compose and
 * navigation code used after the first frame: creating a note, find-in-note,
 * tabs, the search panel, settings, and theme switching.
 *
 * The editor and file tree are native surfaces backed by the Rust core, so
 * their rendering is not covered by ART rules. Only the Kotlin/Compose
 * wrappers around them are.
 */
@RunWith(AndroidJUnit4::class)
class BaselineProfileGenerator {
    @get:Rule
    val baselineProfileRule = BaselineProfileRule()

    @Test
    fun startup() = baselineProfileRule.collect(
        packageName = PACKAGE_NAME,
        includeInStartupProfile = true,
    ) {
        pressHome()
        startActivityAndWait()
        device.waitForIdle()
    }

    @Test
    fun editorAndTabs() = baselineProfileRule.collect(packageName = PACKAGE_NAME) {
        launchApp()
        ensureVaultOpen()

        // Create a note from the drawer rail: the file tree itself is a native
        // surface and has no text nodes to click.
        openExplorer()
        device.wait(Until.findObject(By.desc("New note")), 5_000)?.click()
        // openNote() closes the drawer once the editor has drawn the tab.
        device.wait(Until.gone(By.desc("Close explorer")), 5_000)
        device.waitForIdle()

        // Find bar, opened from the header menu because the bottom navbar is
        // disabled by default.
        device.wait(Until.findObject(By.desc("More options")), 5_000)?.click()
        device.waitForIdle()
        device.findObject(By.text("Find and replace"))?.click()
        device.waitForIdle()
        typeIntoFocusedField("vibecodium")
        device.findObject(By.desc("Next match"))?.click()
        device.findObject(By.desc("Previous match"))?.click()
        device.findObject(By.desc("Close find"))?.click()
        device.waitForIdle()

        // Editor scrolling: enters through the Compose scroll callback; the
        // drawing itself happens in the native view.
        swipeUp()
        swipeDown()

        // Reading/edit mode and the tab switcher.
        device.wait(Until.findObject(By.desc("Reading view")), 5_000)?.click()
        device.waitForIdle()
        device.wait(Until.findObject(By.desc("Edit view")), 5_000)?.click()
        device.waitForIdle()
        device.wait(Until.findObject(By.desc("Open tabs")), 5_000)?.click()
        device.waitForIdle()
        device.pressBack()
        device.waitForIdle()
    }

    @Test
    fun searchSettingsAndTheme() = baselineProfileRule.collect(packageName = PACKAGE_NAME) {
        launchApp()
        ensureVaultOpen()

        openExplorer()
        device.wait(Until.findObject(By.desc("Search")), 5_000)?.click()
        device.waitForIdle()
        typeIntoFocusedField("vibecodium")
        device.waitForIdle()
        device.findObject(By.desc("Clear search"))?.click()
        // Leave the search panel to drop focus and hide the keyboard before
        // reaching the rail button at the bottom of the drawer.
        device.wait(Until.findObject(By.desc("Files")), 5_000)?.click()
        device.waitForIdle()

        // Settings open from the drawer rail and close the drawer.
        device.wait(Until.findObject(By.desc("Settings")), 5_000)?.click()
        device.wait(Until.hasObject(By.desc("Close settings")), 5_000)
        device.waitForIdle()
        swipeUp()
        swipeDown()
        device.findObject(By.desc("Close settings"))?.click()
        device.waitForIdle()

        // Toggle the theme both ways: full palette + Compose recomposition.
        openExplorer()
        device.wait(Until.findObject(By.descContains("Switch to")), 5_000)?.click()
        device.waitForIdle()
        device.wait(Until.findObject(By.descContains("Switch to")), 5_000)?.click()
        device.waitForIdle()
        closeExplorer()
    }
}

private fun MacrobenchmarkScope.launchApp() {
    pressHome()
    startActivityAndWait()
    device.waitForIdle()
}

/**
 * The profile may be generated on a fresh install (welcome screen) or on a
 * device that already has a vault (last note restored). Handle both.
 */
private fun MacrobenchmarkScope.ensureVaultOpen() {
    val createDemo = device.wait(Until.findObject(By.text("Create demo vault")), 5_000)
    if (createDemo != null) {
        createDemo.click()
        device.wait(Until.hasObject(By.desc("Open explorer")), 20_000)
    }
    device.waitForIdle()
}

private fun MacrobenchmarkScope.openExplorer() {
    device.wait(Until.findObject(By.desc("Open explorer")), 10_000)?.click()
    device.waitForIdle()
}

private fun MacrobenchmarkScope.closeExplorer() {
    device.wait(Until.findObject(By.desc("Close explorer")), 5_000)?.click()
    device.waitForIdle()
}

private fun MacrobenchmarkScope.typeIntoFocusedField(text: String) {
    val field = device.wait(Until.findObject(By.clazz("android.widget.EditText")), 5_000)
        ?: device.wait(Until.findObject(By.focused(true)), 5_000)
    field ?: return
    field.click()
    field.text = text
    device.waitForIdle()
}

private fun MacrobenchmarkScope.swipeUp() {
    val x = device.displayWidth / 2
    val height = device.displayHeight
    device.swipe(x, (height * 0.75f).toInt(), x, (height * 0.3f).toInt(), 20)
}

private fun MacrobenchmarkScope.swipeDown() {
    val x = device.displayWidth / 2
    val height = device.displayHeight
    device.swipe(x, (height * 0.3f).toInt(), x, (height * 0.75f).toInt(), 20)
}

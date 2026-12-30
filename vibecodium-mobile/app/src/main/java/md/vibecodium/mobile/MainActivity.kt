package md.vibecodium.mobile

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import md.vibecodium.mobile.ui.VibecodiumApp

class MainActivity : ComponentActivity() {
    private lateinit var controller: VibecodiumController

    private val playbackLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        controller.onPlaybackPermissionResult(result.resultCode, result.data)
    }

    private val notificationPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { _ -> }

    companion object {
        private const val ACTION_NOTE = "md.vibecodium.mobile.NOTE"
        private const val ACTION_DAILY = "md.vibecodium.mobile.DAILY"
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            window.setBackgroundDrawable(ColorDrawable(Color.BLACK))
        }
        window.setSoftInputMode(
            WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN or
            WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
        )
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
            // The system navigation bar follows the OS light/dark setting, not
            // the app's Obsidian theme, so switching themes never recolors it.
            navigationBarStyle = SystemBarStyle.dark(Color.BLACK),
        )
        controller = VibecodiumController(applicationContext)
        controller.playbackRequester = {
            runOnUiThread {
                val manager = getSystemService(MediaProjectionManager::class.java)
                if (manager != null) {
                    playbackLauncher.launch(manager.createScreenCaptureIntent())
                } else {
                    controller.onPlaybackPermissionResult(RESULT_CANCELED, null)
                }
            }
        }
        controller.notificationPermissionRequester = {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
                PackageManager.PERMISSION_GRANTED
            ) {
                runOnUiThread {
                    notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                }
            }
        }
        setContent {
            VibecodiumApp(controller)
        }
        deliver(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        deliver(intent)
    }

    private fun deliver(intent: Intent?) {
        if (intent == null) return
        if ((intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return
        when (intent.action) {
            ACTION_NOTE -> controller.handleQuickAction(QuickAction.NewNote)
            ACTION_DAILY -> controller.handleQuickAction(QuickAction.DailyNote)
        }
    }

    override fun onResume() {
        super.onResume()
        window.setSoftInputMode(
            WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN or
            WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
        )
    }

    override fun onPause() {
        // Capture while the window and TextureView buffer are still live;
        // on Android 12+/MIUI, TextureView.bitmap can return zeros in onStop().
        controller.saveColdStartSnapshot()
        super.onPause()
    }

    override fun onStop() {
        controller.flushBlocking()
        super.onStop()
    }

    override fun onDestroy() {
        controller.playbackRequester = null
        controller.notificationPermissionRequester = null
        controller.dispose()
        super.onDestroy()
    }
}

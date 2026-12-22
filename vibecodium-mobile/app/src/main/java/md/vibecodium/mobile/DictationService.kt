package md.vibecodium.mobile

import android.Manifest
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat

/**
 * Foreground service keeping voice dictation alive while the screen is off or
 * the user switches apps, and hosting the `MediaProjection` token when phone
 * playback capture is enabled on Android 10+.
 */
class DictationService : Service() {
    companion object {
        private const val CHANNEL_ID = "dictation"
        private const val NOTIFICATION_ID = 41

        const val ACTION_START = "md.vibecodium.mobile.dictation.START"
        const val ACTION_START_PLAYBACK = "md.vibecodium.mobile.dictation.START_PLAYBACK"
        const val ACTION_UPDATE = "md.vibecodium.mobile.dictation.UPDATE"
        const val ACTION_STOP_PLAYBACK = "md.vibecodium.mobile.dictation.STOP_PLAYBACK"
        const val ACTION_STOP = "md.vibecodium.mobile.dictation.STOP"
        private const val ACTION_PAUSE_RESUME = "md.vibecodium.mobile.dictation.PAUSE_RESUME"
        private const val ACTION_NOTIFICATION_STOP = "md.vibecodium.mobile.dictation.NOTIFICATION_STOP"

        const val EXTRA_TITLE = "title"
        const val EXTRA_PHASE = "phase"
        const val EXTRA_STOPPING = "stopping"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_GRANT_DATA = "grant_data"

        @Volatile
        var controlListener: ((pauseResume: Boolean) -> Unit)? = null

        fun startForegroundSession(context: Context, title: String?, phase: DictationPhase) {
            val intent = Intent(context, DictationService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_TITLE, title)
                putExtra(EXTRA_PHASE, phase.name)
                putExtra(EXTRA_STOPPING, false)
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun updateNotification(
            context: Context,
            title: String?,
            phase: DictationPhase,
            stopping: Boolean = false,
        ) {
            val intent = Intent(context, DictationService::class.java).apply {
                action = ACTION_UPDATE
                putExtra(EXTRA_TITLE, title)
                putExtra(EXTRA_PHASE, phase.name)
                putExtra(EXTRA_STOPPING, stopping)
            }
            runCatching { context.startService(intent) }
        }

        fun startPlayback(context: Context, resultCode: Int, grantData: Intent) {
            val intent = Intent(context, DictationService::class.java).apply {
                action = ACTION_START_PLAYBACK
                putExtra(EXTRA_RESULT_CODE, resultCode)
                putExtra(EXTRA_GRANT_DATA, grantData)
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun stopPlayback(context: Context) {
            val intent = Intent(context, DictationService::class.java).apply {
                action = ACTION_STOP_PLAYBACK
            }
            runCatching { context.startService(intent) }
        }

        fun stop(context: Context) {
            runCatching { context.stopService(Intent(context, DictationService::class.java)) }
        }
    }

    private var projection: MediaProjection? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var micForeground = false
    private var currentTitle: String? = null
    private var currentPhase: DictationPhase = DictationPhase.Loading
    private var currentStopping: Boolean = false

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_START -> {
                currentTitle = intent.getStringExtra(EXTRA_TITLE)
                currentPhase = parsePhase(intent.getStringExtra(EXTRA_PHASE))
                currentStopping = intent.getBooleanExtra(EXTRA_STOPPING, false)
                micForeground = true
                promoteForeground()
                acquireWakeLock()
            }
            ACTION_UPDATE -> {
                currentTitle = intent.getStringExtra(EXTRA_TITLE)
                currentPhase = parsePhase(intent.getStringExtra(EXTRA_PHASE))
                currentStopping = intent.getBooleanExtra(EXTRA_STOPPING, false)
                promoteForeground()
            }
            ACTION_START_PLAYBACK -> {
                promoteForeground(withPlayback = true)
                var rate = 0
                try {
                    val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, 0)
                    val grantData = IntentCompat.getParcelableExtra(intent, EXTRA_GRANT_DATA, Intent::class.java)
                    if (grantData != null &&
                        ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
                        PackageManager.PERMISSION_GRANTED
                    ) {
                        projection?.stop()
                        val manager = getSystemService(MediaProjectionManager::class.java)
                        val mediaProjection = manager?.getMediaProjection(resultCode, grantData)
                        projection = mediaProjection
                        if (mediaProjection != null) {
                            rate = Recording.start(mediaProjection)
                        }
                    }
                } catch (_: RuntimeException) {
                    rate = 0
                }
                CoreBridge.nativeDictationPlaybackRate(rate)
                if (rate == 0 && !micForeground) {
                    stopSelf()
                }
            }
            ACTION_STOP_PLAYBACK -> {
                Recording.stop(Recording.PLAYBACK)
                projection?.stop()
                projection = null
                if (!micForeground) {
                    stopSelf()
                } else {
                    promoteForeground()
                }
            }
            ACTION_PAUSE_RESUME -> {
                controlListener?.invoke(true)
            }
            ACTION_NOTIFICATION_STOP -> {
                controlListener?.invoke(false)
            }
            ACTION_STOP -> {
                stopSelf()
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        Recording.stop(Recording.PLAYBACK)
        projection?.stop()
        projection = null
        releaseWakeLock()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun parsePhase(raw: String?): DictationPhase =
        runCatching { DictationPhase.valueOf(raw ?: "") }.getOrDefault(DictationPhase.Listening)

    private fun ensureChannel() {
        val manager = NotificationManagerCompat.from(this)
        val channel = NotificationChannelCompat.Builder(CHANNEL_ID, NotificationManagerCompat.IMPORTANCE_LOW)
            .setName("Voice dictation")
            .build()
        manager.createNotificationChannel(channel)
    }

    private fun promoteForeground(withPlayback: Boolean = projection != null) {
        ensureChannel()
        val hasMicPermission = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.RECORD_AUDIO,
        ) == PackageManager.PERMISSION_GRANTED
        val type = when {
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.R -> {
                var flags = 0
                if (hasMicPermission && micForeground) {
                    flags = flags or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
                }
                if (withPlayback) {
                    flags = flags or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
                }
                if (flags == 0) ServiceInfo.FOREGROUND_SERVICE_TYPE_MANIFEST else flags
            }
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && withPlayback -> {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
            }
            else -> 0
        }
        ServiceCompat.startForeground(this, NOTIFICATION_ID, buildNotification(), type)
    }

    private fun buildNotification(): android.app.Notification {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val contentPending = PendingIntent.getActivity(
            this,
            0,
            openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val pauseResumeIntent = Intent(this, DictationService::class.java).apply {
            action = ACTION_PAUSE_RESUME
        }
        val pauseResumePending = PendingIntent.getService(
            this,
            1,
            pauseResumeIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val stopIntent = Intent(this, DictationService::class.java).apply {
            action = ACTION_NOTIFICATION_STOP
        }
        val stopPending = PendingIntent.getService(
            this,
            2,
            stopIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val title = when {
            currentStopping -> "Finishing dictation…"
            currentPhase == DictationPhase.Loading -> "Preparing dictation…"
            currentPhase == DictationPhase.Paused -> "Dictation paused"
            else -> "Dictating…"
        }
        val pauseLabel = if (currentPhase == DictationPhase.Paused) "Resume" else "Pause"
        val builder = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setContentTitle(title)
            .setContentIntent(contentPending)
            .setOngoing(true)
            .setSilent(true)
        if (!currentStopping) {
            builder
                .addAction(0, pauseLabel, pauseResumePending)
                .addAction(0, "Stop", stopPending)
        }
        currentTitle?.takeIf { it.isNotBlank() }?.let { note ->
            builder.setContentText("Writing to “$note”")
        }
        return builder.build()
    }

    private fun acquireWakeLock() {
        if (wakeLock?.isHeld == true) return
        val pm = getSystemService(PowerManager::class.java) ?: return
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "vibecodium:dictation").apply {
            setReferenceCounted(false)
            acquire(60 * 60 * 1000L)
        }
    }

    private fun releaseWakeLock() {
        wakeLock?.let { lock ->
            if (lock.isHeld) runCatching { lock.release() }
        }
        wakeLock = null
    }
}

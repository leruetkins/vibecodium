package md.vibecodium.mobile

import android.util.Log
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Append-only diagnostic sink for sync passes.
 *
 * Android's main logcat ring buffer on some devices is only 256 KiB and gets
 * evicted within minutes, so production sync passes write to both logcat and
 * a rotating file (`files/sync.log`).
 */
interface SyncLog {
    fun info(message: String)
    fun debug(message: String) = Unit
    fun error(message: String, throwable: Throwable? = null) = info(
        if (throwable == null) message else "$message: ${throwable.javaClass.simpleName}: ${throwable.message}",
    )

    companion object {
        const val TAG = "VibecodiumSync"

        val Noop: SyncLog = object : SyncLog {
            override fun info(message: String) = Unit
        }

        val Logcat: SyncLog = object : SyncLog {
            override fun info(message: String) {
                runCatching { Log.i(TAG, message) }
            }

            override fun debug(message: String) {
                runCatching { Log.d(TAG, message) }
            }

            override fun error(message: String, throwable: Throwable?) {
                runCatching {
                    if (throwable == null) Log.e(TAG, message)
                    else Log.e(TAG, message, throwable)
                }
            }
        }
    }
}

class FileSyncLog(
    private val file: File,
    private val maxBytes: Long = DEFAULT_LIMIT_BYTES,
    private val mirrorLogcat: Boolean = true,
) : SyncLog {
    private val lock = Any()
    private val format = SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS", Locale.US)

    override fun info(message: String) {
        if (mirrorLogcat) runCatching { Log.i(SyncLog.TAG, message) }
        append("I", message)
    }

    override fun debug(message: String) {
        if (mirrorLogcat) runCatching { Log.d(SyncLog.TAG, message) }
        append("D", message)
    }

    override fun error(message: String, throwable: Throwable?) {
        val full = if (throwable == null) {
            message
        } else {
            "$message: ${throwable.javaClass.simpleName}: ${throwable.message}"
        }
        if (mirrorLogcat) {
            runCatching {
                if (throwable == null) Log.e(SyncLog.TAG, message)
                else Log.e(SyncLog.TAG, message, throwable)
            }
        }
        append("E", full)
    }

    private fun append(level: String, message: String) {
        synchronized(lock) {
            runCatching {
                file.parentFile?.mkdirs()
                if (file.exists() && file.length() > maxBytes) {
                    val backup = File(file.parentFile, "${file.name}.1")
                    if (backup.exists()) backup.delete()
                    if (!file.renameTo(backup)) file.delete()
                }
                val stamp = synchronized(format) { format.format(Date()) }
                file.appendText("$stamp $level $message\n", Charsets.UTF_8)
            }
        }
    }

    private companion object {
        const val DEFAULT_LIMIT_BYTES = 4L * 1024 * 1024
    }
}

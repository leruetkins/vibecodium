package md.vibecodium.mobile

/** State of one dictation session, parsed from `nativeDictationTake`. */
enum class DictationPhase { Off, Loading, Listening, Paused }

data class DictationLevel(
    val source: String = "microphone",
    val value: Int = 0,
    val lost: Boolean = false,
)

data class DictationUiState(
    val phase: DictationPhase = DictationPhase.Off,
    val preview: String = "",
    val levels: List<DictationLevel> = emptyList(),
    val error: String? = null,
    val targetPath: String? = null,
    val targetTitle: String? = null,
    val stopping: Boolean = false,
) {
    val active: Boolean get() = phase != DictationPhase.Off
}

sealed interface DictationProgress {
    data object Idle : DictationProgress
    data class Running(val done: Long, val total: Long) : DictationProgress
    data class Failed(val message: String) : DictationProgress
}

/** Installed tier and download state for the settings screen. */
data class DictationStatus(
    val supported: Boolean = true,
    val playbackSupported: Boolean = false,
    val ready: Boolean = false,
    val installed: String? = null,
    val progress: DictationProgress = DictationProgress.Idle,
    val disk: Long = 0,
    val target: Long = 0,
    val missing: Long = 0,
)

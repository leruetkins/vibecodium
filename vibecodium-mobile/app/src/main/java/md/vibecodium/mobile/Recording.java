package md.vibecodium.mobile;

import android.Manifest;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioPlaybackCaptureConfiguration;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.media.projection.MediaProjection;
import android.os.Build;

import androidx.annotation.RequiresPermission;

/**
 * Low-level PCM16 mono capture for microphone (`VOICE_RECOGNITION`) and phone
 * playback (`AudioPlaybackCapture` on Android 10+). Prefers 16 kHz to avoid
 * software resampling when the hardware supports it.
 */
final class Recording {
    static final int MICROPHONE = 0;
    static final int PLAYBACK = 1;
    private static final int[] RATES = {16000, 48000, 44100};
    private static final Thread[] workers = new Thread[2];

    @RequiresPermission(Manifest.permission.RECORD_AUDIO)
    static synchronized int start(MediaProjection projection) {
        int lane = projection == null ? MICROPHONE : PLAYBACK;
        stop(lane);
        for (int rate : RATES) {
            int size = AudioRecord.getMinBufferSize(
                    rate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT);
            if (size <= 0) continue;
            AudioRecord record;
            try {
                record = open(projection, rate, Math.max(size, rate / 5 * 2));
            } catch (RuntimeException refused) {
                continue;
            }
            if (record.getState() != AudioRecord.STATE_INITIALIZED) {
                record.release();
                continue;
            }
            try {
                record.startRecording();
            } catch (IllegalStateException refused) {
                record.release();
                continue;
            }
            Thread thread = new Thread(
                    () -> listen(lane, record, rate / 50),
                    lane == MICROPHONE ? "dictation-mic" : "dictation-playback");
            workers[lane] = thread;
            thread.start();
            return rate;
        }
        return 0;
    }

    @RequiresPermission(Manifest.permission.RECORD_AUDIO)
    private static AudioRecord open(MediaProjection projection, int rate, int size) {
        if (projection == null) {
            return new AudioRecord(
                    MediaRecorder.AudioSource.VOICE_RECOGNITION,
                    rate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    size);
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            throw new UnsupportedOperationException("AudioPlaybackCapture requires Android 10+");
        }
        AudioPlaybackCaptureConfiguration played = new AudioPlaybackCaptureConfiguration.Builder(projection)
                .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                .addMatchingUsage(AudioAttributes.USAGE_GAME)
                .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                .build();
        AudioFormat format = new AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .setSampleRate(rate)
                .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                .build();
        return new AudioRecord.Builder()
                .setAudioPlaybackCaptureConfig(played)
                .setAudioFormat(format)
                .setBufferSizeInBytes(size)
                .build();
    }

    static synchronized void stop(int lane) {
        Thread thread = workers[lane];
        workers[lane] = null;
        if (thread == null) return;
        thread.interrupt();
        try {
            thread.join();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    private static void listen(int lane, AudioRecord record, int chunk) {
        short[] buffer = new short[chunk];
        try {
            while (!Thread.currentThread().isInterrupted()) {
                int count = record.read(buffer, 0, chunk);
                if (count != 0) {
                    CoreBridge.nativeDictationAudio(lane, buffer, count);
                }
                if (count < 0) return;
            }
        } finally {
            try {
                record.stop();
            } catch (IllegalStateException ignored) {
            }
            record.release();
        }
    }
}

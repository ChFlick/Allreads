package io.github.chflick.allreads.ui.reader

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat

/** The tint of the sentence being read: the amber of the level colours. */
val ListeningTint = Color(0xFFFFB84D)

/**
 * While listening plays: asks Android for audio focus and pauses when it is
 * lost, resuming after a short loss (a notification, a call that ends);
 * quieter sounds ("ducking") are left to the system. Also pauses when the
 * headphones are unplugged or a Bluetooth speaker disconnects, so the book
 * does not suddenly play out loud.
 */
@Composable
fun ListeningAudioFocus(active: Boolean, onPause: () -> Unit, onResume: () -> Unit) {
    val context = LocalContext.current.applicationContext
    val pause by rememberUpdatedState(onPause)
    val resume by rememberUpdatedState(onResume)
    DisposableEffect(active) {
        if (!active) return@DisposableEffect onDispose {}
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        // Paused by a short loss of focus, so it goes on when the focus comes back.
        var pausedForFocus = false
        lateinit var request: AudioFocusRequest
        request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                    .build(),
            )
            // A notification sound only makes the voice quieter for a moment (the system ducks it).
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener { change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS -> pause()
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                        pausedForFocus = true
                        pause()
                    }
                    AudioManager.AUDIOFOCUS_GAIN -> if (pausedForFocus) {
                        pausedForFocus = false
                        // Resuming asks for focus again with a new request; this one is done.
                        audio.abandonAudioFocusRequest(request)
                        resume()
                    }
                }
            }
            .build()
        val noisy = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) pause()
            }
        }
        audio.requestAudioFocus(request)
        ContextCompat.registerReceiver(
            context,
            noisy,
            IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        onDispose {
            context.unregisterReceiver(noisy)
            // A short loss keeps the request, so the focus can come back and resume.
            if (!pausedForFocus) audio.abandonAudioFocusRequest(request)
        }
    }
}

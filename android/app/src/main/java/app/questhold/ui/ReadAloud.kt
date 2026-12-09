// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui

import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import app.questhold.R

/** Reads a story aloud with the device's text-to-speech, in the app's language (ADR 0018). */
@Composable
fun ReadAloud(text: String) {
    val context = LocalContext.current
    val locale = appLocale()
    var ready by remember { mutableStateOf(false) }
    var speaking by remember { mutableStateOf(false) }
    val tts =
        remember {
            var engine: TextToSpeech? = null
            engine =
                TextToSpeech(context.applicationContext) { status ->
                    if (status == TextToSpeech.SUCCESS) {
                        engine?.language = locale
                        ready = true
                    }
                }
            engine.setOnUtteranceProgressListener(
                object : UtteranceProgressListener() {
                    override fun onStart(id: String?) = Unit

                    override fun onDone(id: String?) {
                        speaking = false
                    }

                    @Deprecated("Deprecated in Java")
                    override fun onError(id: String?) {
                        speaking = false
                    }
                },
            )
            engine
        }
    DisposableEffect(tts) { onDispose { tts.shutdown() } }
    if (!ready) return
    TextButton(onClick = {
        if (speaking) {
            tts.stop()
            speaking = false
        } else {
            speaking = tts.speak(text, TextToSpeech.QUEUE_FLUSH, null, "story") == TextToSpeech.SUCCESS
        }
    }) { Text(stringResource(if (speaking) R.string.read_aloud_stop else R.string.read_aloud)) }
}

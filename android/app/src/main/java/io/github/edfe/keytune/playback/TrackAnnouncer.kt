package io.github.edfe.keytune.playback

import android.content.Context
import android.media.AudioAttributes
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.speech.tts.Voice
import android.util.Log
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnouncedTrack
import io.github.edfe.keytune.core.AnnouncerPhrases
import io.github.edfe.keytune.core.DuckCurve
import io.github.edfe.keytune.data.Settings
import java.util.Locale

/**
 * O modo locutor, como o do KeyTune para Windows: no começo de cada faixa, uma voz diz o
 * nome dela por cima da música, como numa rádio ("Você está ouvindo..., na KeyTune FM").
 *
 * A voz é a síntese de fala do sistema. Como no Windows, a música desce aos poucos
 * ([DuckCurve.LOWER_MS]), a voz fala por cima e, quando ela acaba, a música volta aos poucos
 * ([DuckCurve.RESTORE_MS]). O abaixamento é do próprio app ([MusicDuck]) e vale para os dois
 * players do crossfade; o foco de áudio não é pedido, porque com ele o sistema baixava só o
 * player com o foco de áudio, de uma vez. Tudo roda na linha principal. As Preferências usam outro
 * objeto destes só para listar as vozes e tocar o exemplo.
 */
class TrackAnnouncer(context: Context, private val settings: Settings) {
    private val context = context.applicationContext
    private val handler = Handler(Looper.getMainLooper())
    private var tts: TextToSpeech? = null
    private var ready = false
    private var queued: String? = null
    private var whenReady: (() -> Unit)? = null
    /** Se este locutor está com a música abaixada. */
    private var ducked = false
    private var currentUtterance: String? = null
    private var utterances = 0
    private var variant = 0
    private var scheduled: Runnable? = null
    /** As vozes da síntese aberta, lidas uma vez: cada faixa só procura a escolhida nesta lista. */
    private var voiceCache: List<Voice>? = null

    /**
     * Uma faixa começou: com o modo locutor ligado, a voz fala o nome dela um pouco depois
     * do começo, se [stillPlaying] ainda disser que ela está tocando. Como no Windows, a
     * música desce primeiro e a voz entra quando ela já está baixa.
     */
    fun announce(track: AnnouncedTrack, stillPlaying: () -> Boolean) {
        stop()
        if (!settings.announcerEnabled) return
        later(AnnouncerPhrases.START_DELAY_MS) {
            if (!settings.announcerEnabled || !stillPlaying()) return@later
            val text = AnnouncerPhrases.text(track, variant, templates(WITH_ARTIST), templates(TITLE_ONLY))
            if (text.isEmpty()) return@later
            variant++
            lowerMusic()
            later(DuckCurve.LOWER_MS) {
                if (settings.announcerEnabled && stillPlaying()) speak(text) else restoreMusic()
            }
        }
    }

    /**
     * "Ouvir um exemplo agora": a frase de exemplo, com a voz, a velocidade e o volume de
     * agora. Ela começa na hora; uma música tocando desce junto.
     */
    fun preview() {
        stop()
        lowerMusic()
        speak(context.getString(R.string.announcer_preview_text))
    }

    /**
     * Cala a voz e devolve o volume da música: aos poucos (uma pausa, a troca no crossfade,
     * em que a faixa que sai ainda toca) ou, com [immediate], de uma vez (uma faixa nova que
     * já começa no volume cheio, como no Windows).
     */
    fun stop(immediate: Boolean = false) {
        scheduled?.let { handler.removeCallbacks(it) }
        scheduled = null
        queued = null
        currentUtterance = null
        if (ready) tts?.stop()
        restoreMusic(immediate)
    }

    fun release() {
        stop()
        whenReady = null
        tts?.shutdown()
        tts = null
        ready = false
        voiceCache = null
    }

    /** As vozes do sistema, por nome, para a escolha das Preferências; [onReady] vem depois que a síntese abre. */
    fun loadVoices(onReady: (List<Voice>) -> Unit) {
        // A tela das Preferências lê de novo, para mostrar vozes instaladas há pouco.
        voiceCache = null
        if (ready) {
            onReady(voices())
        } else {
            whenReady = { onReady(voices()) }
            engine()
        }
    }

    private fun voices(): List<Voice> {
        voiceCache?.let { return it }
        val all = try {
            tts?.voices.orEmpty()
        } catch (exc: Exception) {
            Log.w(TAG, "Could not list the voices", exc)
            emptySet()
        }
        val usable = all.filter { !it.isNetworkConnectionRequired && it.features?.contains(TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED) != true }
            .sortedWith(compareBy<Voice>({ it.locale.displayName }, { it.name }))
        // Uma lista vazia pode ser a síntese ainda carregando as vozes: tenta de novo na próxima.
        if (usable.isNotEmpty()) voiceCache = usable
        return usable
    }

    private fun engine(): TextToSpeech = tts ?: TextToSpeech(context) { status -> handler.post { onInit(status) } }.also {
        tts = it
        ready = false
    }

    private fun onInit(status: Int) {
        val engine = tts ?: return
        if (status != TextToSpeech.SUCCESS) {
            Log.w(TAG, "Text to speech is not available: $status")
            engine.shutdown()
            tts = null
            queued = null
            // Sem voz, a música não fica abaixada à espera dela.
            restoreMusic()
            // Sem síntese, a lista das vozes chega vazia: fica só a automática.
            val waiting = whenReady
            whenReady = null
            waiting?.invoke()
            return
        }
        ready = true
        // Síntese nova (a primeira, ou outra depois de o sistema trocar o motor): vozes novas.
        voiceCache = null
        engine.setAudioAttributes(SPEECH_ATTRIBUTES)
        engine.setOnUtteranceProgressListener(progress)
        val waiting = whenReady
        whenReady = null
        waiting?.invoke()
        queued?.let {
            queued = null
            say(engine, it)
        }
    }

    private fun speak(text: String) {
        val engine = engine()
        if (!ready) {
            queued = text
            return
        }
        say(engine, text)
    }

    private fun say(engine: TextToSpeech, text: String) {
        applyVoice(engine)
        engine.setSpeechRate(AnnouncerPhrases.speechRate(settings.announcerRate))
        val params = Bundle().apply {
            putFloat(TextToSpeech.Engine.KEY_PARAM_VOLUME, AnnouncerPhrases.speechVolume(settings.announcerVolume))
        }
        val id = "keytune-announcer-${++utterances}"
        currentUtterance = id
        if (engine.speak(text, TextToSpeech.QUEUE_FLUSH, params, id) != TextToSpeech.SUCCESS) {
            currentUtterance = null
            restoreMusic()
        }
    }

    /** A voz escolhida, se ela ainda existe; senão, a do idioma do app. */
    private fun applyVoice(engine: TextToSpeech) {
        val wanted = settings.announcerVoice
        val voice = if (wanted.isEmpty()) null else voices().firstOrNull { it.name == wanted }
        if (voice != null) {
            engine.setVoice(voice)
        } else {
            engine.setLanguage(appLocale())
        }
    }

    private fun appLocale(): Locale {
        val locales = context.resources.configuration.locales
        return if (locales.isEmpty) Locale.getDefault() else locales[0]
    }

    private fun templates(ids: List<Int>): List<String> = ids.map { context.getString(it) }

    private val progress = object : UtteranceProgressListener() {
        override fun onStart(utteranceId: String?) = Unit

        override fun onDone(utteranceId: String?) = finished(utteranceId)

        @Deprecated("Deprecated in Java")
        override fun onError(utteranceId: String?) = finished(utteranceId)

        override fun onError(utteranceId: String?, errorCode: Int) = finished(utteranceId)

        override fun onStop(utteranceId: String?, interrupted: Boolean) = finished(utteranceId)
    }

    /** Vem da linha da síntese: a música volta aos poucos quando a fala de agora termina. */
    private fun finished(utteranceId: String?) {
        handler.post {
            if (utteranceId != null && utteranceId == currentUtterance) {
                currentUtterance = null
                restoreMusic()
            }
        }
    }

    /** Faz [action] daqui a [delayMs], no lugar do que estava agendado. */
    private fun later(delayMs: Long, action: () -> Unit) {
        scheduled?.let { handler.removeCallbacks(it) }
        val step = Runnable {
            scheduled = null
            action()
        }
        scheduled = step
        handler.postDelayed(step, delayMs)
    }

    private fun lowerMusic() {
        ducked = true
        MusicDuck.lower(this)
        handler.removeCallbacks(watchdog)
        handler.postDelayed(watchdog, MAX_DUCK_MS)
    }

    private fun restoreMusic(immediate: Boolean = false) {
        // Uma troca de faixa no meio da volta gradual também a termina de uma vez.
        if (!ducked && !immediate) return
        ducked = false
        handler.removeCallbacks(watchdog)
        MusicDuck.restore(this, immediate)
    }

    /** Se a síntese travar e nunca avisar o fim da fala, a música não fica abaixada para sempre. */
    private val watchdog = Runnable {
        Log.w(TAG, "The announcer never finished speaking; restoring the music")
        currentUtterance = null
        restoreMusic()
    }

    private companion object {
        const val TAG = "KeyTuneAnnouncer"

        /** O máximo que a música fica abaixada por uma fala: o nome de uma faixa cabe com folga. */
        const val MAX_DUCK_MS = 30_000L

        /** Uma voz que fala por cima da música, como as instruções de um GPS. */
        val SPEECH_ATTRIBUTES: AudioAttributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_ASSISTANCE_NAVIGATION_GUIDANCE)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
            .build()

        val WITH_ARTIST = listOf(
            R.string.announcer_with_artist_1,
            R.string.announcer_with_artist_2,
            R.string.announcer_with_artist_3,
            R.string.announcer_with_artist_4,
        )
        val TITLE_ONLY = listOf(
            R.string.announcer_title_only_1,
            R.string.announcer_title_only_2,
            R.string.announcer_title_only_3,
            R.string.announcer_title_only_4,
        )
    }
}

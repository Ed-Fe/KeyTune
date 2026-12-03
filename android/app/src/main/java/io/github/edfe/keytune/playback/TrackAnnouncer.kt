package io.github.edfe.keytune.playback

import android.content.Context
import android.media.AudioAttributes
import android.media.MediaPlayer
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
import io.github.edfe.keytune.core.SpeechCue
import io.github.edfe.keytune.data.Settings
import java.io.File
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger

/**
 * O modo locutor, como o do KeyTune para Windows: no começo de cada faixa, uma voz diz o
 * nome dela por cima da música, como numa rádio ("Você está ouvindo..., na KeyTune FM").
 *
 * A voz é a síntese de fala do sistema. Como no Windows, a fala é preparada antes (gravada
 * num arquivo pela síntese) e tocada pelo próprio app, como música: ela sai onde a música
 * sai (o fone Bluetooth, a caixa de som escolhida), e não pelo caminho próprio da síntese,
 * que ficava no alto-falante do celular. A música desce aos poucos ([DuckCurve.LOWER_MS]),
 * a voz fala por cima e, quando ela acaba, a música volta aos poucos ([DuckCurve.RESTORE_MS]).
 * O abaixamento é do próprio app ([MusicDuck]) e vale para os dois players do crossfade; o
 * foco de áudio não é pedido, porque com ele o sistema baixava só o player com o foco de
 * áudio, de uma vez. Tudo roda na linha principal. As Preferências usam outro objeto destes
 * só para listar as vozes e tocar o exemplo.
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
    /** A fala de agora: o nome dela na síntese, enquanto ela é preparada ou toca. */
    private var currentUtterance: String? = null
    private var utterances = 0
    /** O arquivo com o som da fala de agora, gravado pela síntese. */
    private var soundFile: File? = null
    /** Quem toca o som da fala, como música. */
    private var sound: MediaPlayer? = null
    /** O texto da fala de agora, para falar direto se a gravação dele falhar. */
    private var currentText: String? = null
    /** A síntese não grava em arquivo: a fala vai direto por ela, com este texto. */
    private var directText: String? = null
    /** Se a fala de agora já toca direto pela síntese. */
    private var speakingDirect = false
    private val cue = SpeechCue()
    /** Os arquivos deste objeto começam com isto: o das Preferências não apaga os do serviço. */
    private val filePrefix = "speech-${instances.incrementAndGet()}-"

    init {
        // O que sobrou de um processo encerrado sem fechar o locutor.
        val stale = System.currentTimeMillis() - STALE_FILE_MS
        File(this.context.cacheDir, SPEECH_FOLDER).listFiles { file -> file.lastModified() < stale }?.forEach { it.delete() }
    }
    private var variant = 0
    private var scheduled: Runnable? = null
    /** As vozes da síntese aberta, lidas uma vez: cada faixa só procura a escolhida nesta lista. */
    private var voiceCache: List<Voice>? = null

    /**
     * Uma faixa começou: com o modo locutor ligado, a voz fala o nome dela um pouco depois
     * do começo, se [stillPlaying] ainda disser que ela está tocando. Como no Windows, a
     * música desce primeiro e a voz entra quando ela já está baixa. A fala é preparada já,
     * enquanto a música ainda está cheia.
     */
    fun announce(track: AnnouncedTrack, stillPlaying: () -> Boolean) {
        stop()
        if (!settings.announcerEnabled) return
        val text = AnnouncerPhrases.text(track, variant, templates(WITH_ARTIST), templates(TITLE_ONLY))
        if (text.isEmpty()) return
        variant++
        prepare(text)
        later(AnnouncerPhrases.START_DELAY_MS) {
            if (!settings.announcerEnabled || !stillPlaying()) return@later stop()
            lowerMusic()
            later(DuckCurve.LOWER_MS) {
                if (settings.announcerEnabled && stillPlaying()) musicLowered() else stop()
            }
        }
    }

    /**
     * "Ouvir um exemplo agora": a frase de exemplo, com a voz, a velocidade e o volume de
     * agora. Ela começa assim que fica pronta; uma música tocando desce junto.
     */
    fun preview() {
        stop()
        lowerMusic()
        prepare(context.getString(R.string.announcer_preview_text))
        musicLowered()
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
        currentText = null
        directText = null
        speakingDirect = false
        cue.reset()
        if (ready) tts?.stop()
        releaseSound()
        restoreMusic(immediate)
    }

    fun release() {
        stop()
        speechDir().listFiles { file -> file.name.startsWith(filePrefix) }?.forEach { it.delete() }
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
            // Sem voz, a música não desce nem fica abaixada à espera dela.
            stop()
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
            synthesize(engine, it)
        }
    }

    /** Começa a preparar a fala de [text]; ela toca quando a música estiver baixa ([musicLowered]). */
    private fun prepare(text: String) {
        val engine = engine()
        if (!ready) {
            queued = text
            return
        }
        synthesize(engine, text)
    }

    /** Grava a fala num arquivo, para o app tocá-la como música (onde a música sai). */
    private fun synthesize(engine: TextToSpeech, text: String) {
        applyVoice(engine)
        engine.setSpeechRate(AnnouncerPhrases.speechRate(settings.announcerRate))
        val id = "keytune-announcer-${++utterances}"
        currentUtterance = id
        currentText = text
        val dir = speechDir()
        // O que sobrou de uma fala cortada no meio da gravação.
        dir.listFiles { file -> file.name.startsWith(filePrefix) }?.forEach { it.delete() }
        val file = File(dir, "$filePrefix$utterances.wav")
        soundFile = file
        val result = try {
            engine.synthesizeToFile(text, Bundle(), file, id)
        } catch (exc: Exception) {
            Log.w(TAG, "Could not record the speech", exc)
            TextToSpeech.ERROR
        }
        if (result != TextToSpeech.SUCCESS) recordingFailed()
    }

    /** A síntese não gravou a fala: ela vai direto pela síntese, quando a música descer. */
    private fun recordingFailed() {
        val text = currentText ?: return done()
        soundFile?.delete()
        soundFile = null
        directText = text
        soundReady()
    }

    /** O som da fala ficou pronto: ela toca se a música já desceu. */
    private fun soundReady() {
        if (cue.soundReady()) play()
    }

    /** A música terminou de descer: a fala toca se o som dela já está pronto. */
    private fun musicLowered() {
        // Nada para falar (a síntese não abriu, ou a fala falhou): a música volta já.
        if (currentUtterance == null && queued == null) return done()
        if (cue.musicLowered()) play()
    }

    private fun play() {
        directText?.let { return speakDirect(it) }
        val file = soundFile ?: return done()
        val player = MediaPlayer()
        sound = player
        try {
            player.setAudioAttributes(SPEECH_ATTRIBUTES)
            player.setDataSource(file.path)
            val volume = AnnouncerPhrases.speechVolume(settings.announcerVolume)
            player.setVolume(volume, volume)
            player.setOnPreparedListener { if (sound === it) it.start() }
            player.setOnCompletionListener { if (sound === it) done() }
            player.setOnErrorListener { failed, what, extra ->
                Log.w(TAG, "Could not play the speech: $what/$extra")
                if (sound === failed) done()
                true
            }
            player.prepareAsync()
        } catch (exc: Exception) {
            Log.w(TAG, "Could not play the speech", exc)
            done()
        }
    }

    /** Sem arquivo, a voz vai pela síntese, com o volume escolhido e o mesmo tipo de som da música. */
    private fun speakDirect(text: String) {
        val engine = tts
        if (engine == null || !ready || currentUtterance == null) return done()
        // Um nome novo: um aviso atrasado da gravação que falhou não encerra esta fala.
        val id = "keytune-announcer-${++utterances}"
        currentUtterance = id
        speakingDirect = true
        val params = Bundle().apply {
            putFloat(TextToSpeech.Engine.KEY_PARAM_VOLUME, AnnouncerPhrases.speechVolume(settings.announcerVolume))
        }
        if (engine.speak(text, TextToSpeech.QUEUE_FLUSH, params, id) != TextToSpeech.SUCCESS) done()
    }

    /** A fala de agora acabou (ou não deu para tocá-la): a música volta aos poucos. */
    private fun done() {
        currentUtterance = null
        currentText = null
        directText = null
        speakingDirect = false
        releaseSound()
        restoreMusic()
    }

    private fun releaseSound() {
        sound?.let { player ->
            sound = null
            try {
                player.reset()
            } catch (exc: IllegalStateException) {
                Log.w(TAG, "Could not stop the speech", exc)
            }
            player.release()
        }
        soundFile?.delete()
        soundFile = null
    }

    private fun speechDir(): File = File(context.cacheDir, SPEECH_FOLDER).apply { mkdirs() }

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

        override fun onDone(utteranceId: String?) = finished(utteranceId, ok = true)

        @Deprecated("Deprecated in Java")
        override fun onError(utteranceId: String?) = finished(utteranceId, ok = false)

        override fun onError(utteranceId: String?, errorCode: Int) = finished(utteranceId, ok = false)

        override fun onStop(utteranceId: String?, interrupted: Boolean) = finished(utteranceId, ok = false)
    }

    /**
     * Vem da linha da síntese. Com o arquivo gravado, a fala pode tocar; falando direto, ela
     * acabou e a música volta aos poucos; com um erro, a música volta sem a fala.
     */
    private fun finished(utteranceId: String?, ok: Boolean) {
        handler.post {
            if (utteranceId == null || utteranceId != currentUtterance) return@post
            when {
                speakingDirect -> done()
                // A gravação falhou: a fala tenta ir direto pela síntese.
                !ok -> if (directText == null && sound == null) recordingFailed() else done()
                directText == null && sound == null -> soundReady()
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
        stop()
    }

    private companion object {
        const val TAG = "KeyTuneAnnouncer"

        /** O máximo que a música fica abaixada por uma fala: o nome de uma faixa cabe com folga. */
        const val MAX_DUCK_MS = 30_000L

        /** A pasta, no cache do app, dos arquivos com o som das falas. */
        const val SPEECH_FOLDER = "announcer"

        /** Um arquivo de fala mais velho que isto não é de nenhuma fala em andamento. */
        const val STALE_FILE_MS = 10 * 60_000L

        /** Numera os locutores do processo, para cada um ter os seus arquivos. */
        val instances = AtomicInteger()

        /**
         * A voz é som de mídia, como a música: assim ela sai onde a música sai. Como uma
         * instrução de GPS, o sistema a mandava para outra saída (o alto-falante do celular).
         */
        val SPEECH_ATTRIBUTES: AudioAttributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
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

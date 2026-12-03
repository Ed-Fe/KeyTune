package io.github.edfe.keytune.playback

import android.content.Context
import android.media.AudioAttributes
import android.media.SoundPool
import android.util.Log
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.CueRules

/**
 * Os sons de aviso, como os `interface_sounds` do KeyTune para Windows: sons curtos para o
 * que acontece sem a pessoa olhar (item posto na fila, download concluído, aviso do
 * temporizador, curtida, mensagem do chat ao vivo). Qualquer parte do app toca um com
 * `Cues.play(Cue.X)`; as Preferências, Acessibilidade ligam, desligam e acertam o volume.
 *
 * Tocam pelo [SoundPool] como mídia, sem pedir o foco do áudio: a música não abaixa nem
 * para. Os arquivos já vêm nivelados entre si (veja `android/CUES_LICENSE.md`).
 */
object Cues {
    private const val TAG = "KeyTuneCues"
    private const val MAX_STREAMS = 4

    private var app: KeyTuneApp? = null
    private var pool: SoundPool? = null
    private val samples = mutableMapOf<Cue, Int>()
    private val loaded = mutableSetOf<Int>()
    private val pending = mutableMapOf<Int, Float>()

    /** Liga os sons ao app. A janela e o player chamam ao abrir; sem isso, [play] não toca nada. */
    @Synchronized
    fun attach(context: Context) {
        if (app == null) app = context.applicationContext as? KeyTuneApp
    }

    /** Toca [cue], se os sons de aviso estão ligados e ele não foi desligado. */
    fun play(cue: Cue) {
        val settings = app?.settings ?: return
        if (!CueRules.shouldPlay(cue, settings.soundsEnabled, settings.disabledSounds)) return
        start(cue, settings.soundVolume)
    }

    /** O mesmo [play], para quem ainda não sabe se [attach] já foi chamado. */
    fun play(context: Context, cue: Cue) {
        attach(context)
        play(cue)
    }

    /** Toca [cue] mesmo desligado, no volume escolhido: o exemplo das Preferências. */
    fun preview(context: Context, cue: Cue) {
        attach(context)
        val settings = app?.settings ?: return
        start(cue, settings.soundVolume)
    }

    @Synchronized
    private fun start(cue: Cue, volume: Int) {
        val context = app ?: return
        val gain = CueRules.gain(volume)
        if (gain <= 0f) return
        val sounds = pool ?: build(context).also { pool = it }
        val sample = samples[cue] ?: return
        if (sample in loaded) {
            sounds.play(sample, gain, gain, 1, 0, 1f)
        } else {
            pending[sample] = gain
        }
    }

    /** Carrega todos de uma vez (são poucos e curtos): depois do primeiro, tocam na hora. */
    private fun build(context: Context): SoundPool {
        val attributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        val sounds = SoundPool.Builder().setMaxStreams(MAX_STREAMS).setAudioAttributes(attributes).build()
        sounds.setOnLoadCompleteListener { pool, sample, status -> onLoaded(pool, sample, status) }
        val settings = (context as? KeyTuneApp)?.settings
        for (cue in Cue.entries) {
            val custom = settings?.customSound(cue)?.takeIf { java.io.File(it).isFile }
            val sample = if (custom != null) {
                sounds.load(custom, 1).takeIf { it != 0 } ?: sounds.load(context, resourceOf(cue), 1)
            } else {
                sounds.load(context, resourceOf(cue), 1)
            }
            if (sample != 0) samples[cue] = sample
        }
        return sounds
    }

    /** Esquece os sons carregados: o próximo [play] carrega de novo, com o arquivo escolhido de agora. */
    @Synchronized
    fun invalidate() {
        pool?.release()
        pool = null
        samples.clear()
        loaded.clear()
        pending.clear()
    }

    @Synchronized
    private fun onLoaded(sounds: SoundPool, sample: Int, status: Int) {
        if (sounds !== pool) return
        val gain = pending.remove(sample)
        if (status != 0) {
            Log.w(TAG, "Could not load an interface sound: $status")
            return
        }
        loaded += sample
        if (gain != null) sounds.play(sample, gain, gain, 1, 0, 1f)
    }

    private fun resourceOf(cue: Cue): Int = when (cue) {
        Cue.APP_OPENED -> R.raw.cue_app_opened
        Cue.CHAT_MESSAGE -> R.raw.cue_chat_message
        Cue.CHAT_MENTION -> R.raw.cue_chat_mention
        Cue.CHAT_PAID -> R.raw.cue_chat_paid
        Cue.CHAT_SENT -> R.raw.cue_chat_sent
        Cue.CHAT_ENDED -> R.raw.cue_chat_ended
        Cue.NOTIFICATION -> R.raw.cue_notification
        Cue.LIKE -> R.raw.cue_like
        Cue.UNLIKE -> R.raw.cue_unlike
        Cue.SUCCESS -> R.raw.cue_success
        Cue.FAILURE -> R.raw.cue_failure
        Cue.LIST_EDGE -> R.raw.cue_list_edge
        Cue.OPEN -> R.raw.cue_open
        Cue.BACK -> R.raw.cue_back
        Cue.LOADING -> R.raw.cue_loading
        Cue.QUEUE_ADDED -> R.raw.cue_queue_added
        Cue.QUEUE_REMOVED -> R.raw.cue_queue_removed
        Cue.SEGMENT_SKIPPED -> R.raw.cue_segment_skipped
        Cue.DOWNLOAD_DONE -> R.raw.cue_download_done
        Cue.TIMER_WARNING -> R.raw.cue_timer_warning
        Cue.QUESTION -> R.raw.cue_question
        Cue.UPDATE_AVAILABLE -> R.raw.cue_update_available
    }
}

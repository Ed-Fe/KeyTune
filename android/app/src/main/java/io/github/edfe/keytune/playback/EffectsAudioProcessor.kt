package io.github.edfe.keytune.playback

import android.content.Context
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import io.github.edfe.keytune.core.EffectChain
import io.github.edfe.keytune.core.EffectsSetup
import io.github.edfe.keytune.core.GainRamp
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Os ajustes dos efeitos, divididos entre o equalizador (que os lê das preferências) e os
 * processadores de áudio dos players, que rodam na linha de áudio de cada um.
 */
object AudioEffectsState {
    @Volatile
    var setup: EffectsSetup = EffectsSetup()
}

/**
 * Passa o som do player pelos efeitos especiais, pelo som mono e eco dos presets, pela
 * normalização ([EffectChain]) e pelo abaixamento da música enquanto o locutor fala
 * ([MusicDuck]). Fica antes do pulo de silêncio e da velocidade, e o
 * equalizador e o compressor do sistema vêm depois, na sessão de áudio.
 *
 * Sai sempre em estéreo, com ou sem efeito, para que ligar ou desligar um efeito não mude o
 * formato no meio da música: o player teria de recomeçar o som.
 */
@OptIn(UnstableApi::class)
class EffectsAudioProcessor : BaseAudioProcessor() {
    private var chain: EffectChain? = null
    private var chainRate = 0
    private var chainChannels = 0
    private var inputBuffer = FloatArray(0)
    private var outputBuffer = FloatArray(0)
    /** O abaixamento do locutor neste player, e a última ordem dele já seguida (-1: nenhuma). */
    private val duck = GainRamp()
    private var duckSerial = -1L

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        val encoding = inputAudioFormat.encoding
        if (encoding != C.ENCODING_PCM_16BIT && encoding != C.ENCODING_PCM_FLOAT) return AudioProcessor.AudioFormat.NOT_SET
        if (inputAudioFormat.channelCount < 1 || inputAudioFormat.channelCount > MAX_CHANNELS) return AudioProcessor.AudioFormat.NOT_SET
        // Um som em estéreo sem nada ligado passa sem conta nenhuma (veja queueInput).
        return AudioProcessor.AudioFormat(inputAudioFormat.sampleRate, 2, encoding)
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val format = this.inputAudioFormat
        val channels = format.channelCount
        val float = format.encoding == C.ENCODING_PCM_FLOAT
        val bytesPerSample = if (float) 4 else 2
        val frames = inputBuffer.remaining() / (bytesPerSample * channels)
        if (frames == 0) return
        val setup = AudioEffectsState.setup
        followDuck(format.sampleRate)
        val passThrough = setup.isIdentity && channels == 2 && chain == null
        if (passThrough && duck.isUnity) {
            // Nada ligado e a música no volume cheio: copia como está.
            val out = replaceOutputBuffer(frames * 2 * bytesPerSample)
            val limit = inputBuffer.limit()
            inputBuffer.limit(inputBuffer.position() + frames * 2 * bytesPerSample)
            out.put(inputBuffer)
            inputBuffer.limit(limit)
            out.flip()
            return
        }
        val samples = frames * channels
        if (this.inputBuffer.size < samples) this.inputBuffer = FloatArray(samples)
        if (outputBuffer.size < frames * 2) outputBuffer = FloatArray(frames * 2)
        val input = this.inputBuffer
        val source = inputBuffer.order(ByteOrder.nativeOrder())
        if (float) {
            for (i in 0 until samples) input[i] = source.getFloat()
        } else {
            for (i in 0 until samples) input[i] = source.getShort() / 32768f
        }
        if (passThrough) {
            // Só o locutor abaixando a música: o estéreo passa sem a cadeia dos efeitos.
            System.arraycopy(input, 0, outputBuffer, 0, samples)
        } else {
            // Um formato novo (outra faixa, outra taxa) pede uma cadeia nova.
            if (chainRate != format.sampleRate || chainChannels != channels) chain = null
            val current = chain?.also { if (it.setup != setup) it.configure(setup) }
                ?: EffectChain(format.sampleRate, channels, setup).also {
                    chain = it
                    chainRate = format.sampleRate
                    chainChannels = channels
                }
            current.process(input, frames, outputBuffer)
        }
        if (!duck.isUnity) duck.apply(outputBuffer, frames, 2)
        val out = replaceOutputBuffer(frames * 2 * bytesPerSample).order(ByteOrder.nativeOrder())
        if (float) {
            for (i in 0 until frames * 2) out.putFloat(outputBuffer[i])
        } else {
            for (i in 0 until frames * 2) {
                out.putShort((outputBuffer[i] * 32767f).toInt().coerceIn(-32768, 32767).toShort())
            }
        }
        out.flip()
        // Tudo desligado de novo: a cadeia sai, e o estéreo volta a passar direto.
        if (setup.isIdentity && channels == 2) chain = null
    }

    /**
     * Segue a ordem do locutor ([MusicDuck]) no tempo do próprio som: a rampa anda quadro a
     * quadro, então a descida e a volta saem lisas mesmo com o player enchendo o buffer aos
     * saltos. Um player que começa no meio de uma rampa (o do crossfade) entra no ponto
     * em que ela está, para os dois soarem no mesmo nível.
     */
    private fun followDuck(sampleRate: Int) {
        val order = MusicDuck.command
        if (order.serial == duckSerial) return
        val now = System.nanoTime()
        if (duckSerial < 0) {
            duck.jumpTo(order.levelAt(now))
            duck.retarget(order.target, order.remainingMs(now), sampleRate)
        } else {
            // A rampa vai até onde o relógio diz que ela termina: um player que estava parado
            // (uma pausa no meio da fala) não refaz a volta inteira ao tocar de novo. Uma volta
            // curta ainda passa por [MIN_DUCK_RAMP_MS], sem degrau.
            val remaining = order.remainingMs(now)
            val length = if (order.durationMs == 0L) 0L else remaining.coerceAtLeast(MIN_DUCK_RAMP_MS)
            duck.retarget(order.target, length, sampleRate)
        }
        duckSerial = order.serial
    }

    @Suppress("OVERRIDE_DEPRECATION")
    override fun onFlush() {
        chain?.reset()
    }

    override fun onReset() {
        chain = null
        // Um player que volta a tocar retoma o abaixamento pelo relógio, no ponto em que ele está.
        duckSerial = -1L
        inputBuffer = FloatArray(0)
        outputBuffer = FloatArray(0)
    }

    private companion object {
        const val MAX_CHANNELS = 8
        const val MIN_DUCK_RAMP_MS = 150L
    }
}

/** Os renderizadores padrão, com o [EffectsAudioProcessor] na saída de som. */
@OptIn(UnstableApi::class)
class EffectsRenderersFactory(context: Context) : DefaultRenderersFactory(context) {
    override fun buildAudioSink(context: Context, enableFloatOutput: Boolean, enableAudioTrackPlaybackParams: Boolean): AudioSink =
        DefaultAudioSink.Builder(context)
            .setEnableFloatOutput(enableFloatOutput)
            .setAudioProcessors(arrayOf(EffectsAudioProcessor()))
            .build()
}

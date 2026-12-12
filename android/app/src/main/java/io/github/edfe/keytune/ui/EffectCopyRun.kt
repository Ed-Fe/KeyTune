package io.github.edfe.keytune.ui

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.widget.Toast
import io.github.edfe.keytune.R
import io.github.edfe.keytune.convert.EffectCopy
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.EffectCopyPlan
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import java.io.IOException

/**
 * A cópia com os efeitos atuais que está sendo gravada: uma por vez, como uma conversão, mas
 * fora da vida das telas, para o player seguir livre enquanto ela anda. O andamento aparece na
 * linha "Salvar cópia com os efeitos atuais" das opções do player; tocar nela de novo, ou
 * repetir o atalho, diz quanto falta e oferece cancelar ([EffectCopyFlow]).
 *
 * O fim e os erros são falados pela janela aberta ([announcer]); sem janela, num aviso.
 */
object EffectCopyRun {
    /**
     * O que gravar, decidido na caixa "Salvar cópia". O sufixo do nome e o título saem dos
     * efeitos que entram de fato, depois de ler o arquivo ([EffectCopy.save]).
     */
    data class Request(
        val source: Uri,
        val sourceName: String,
        val effects: EffectCopyPlan.Effects,
        val selected: Set<String>,
        val sourceTitle: String?,
        val destination: Uri,
    )

    /**
     * O arquivo que está sendo gravado e quanto já foi, quando se sabe: [percent] anda de 5 em
     * 5, para a linha das opções do player não mudar (e o TalkBack não a reler) a cada ponto.
     */
    data class Progress(val name: String, val percent: Int?)

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val mainHandler = Handler(Looper.getMainLooper())
    private val listeners = mutableListOf<() -> Unit>()
    private var job: Job? = null
    /** Muda a cada cópia, para um progresso atrasado da anterior não voltar à linha. */
    private var run = 0

    /** A cópia de agora, ou null. Só na linha principal. */
    var progress: Progress? = null
        private set

    val isRunning: Boolean get() = job?.isActive == true

    /** Quem fala na janela aberta; ela põe ao aparecer e tira ao sair. Só na linha principal. */
    var announcer: ((String, AnnounceKind) -> Unit)? = null

    /** Avisa quem mostra o andamento (as opções do player) quando ele muda. */
    fun addListener(listener: () -> Unit) {
        listeners += listener
    }

    fun removeListener(listener: () -> Unit) {
        listeners -= listener
    }

    /** Começa a gravar; devolve false se já há uma cópia andando. Só na linha principal. */
    fun start(context: Context, request: Request): Boolean {
        if (isRunning) return false
        val app = context.applicationContext
        val id = ++run
        progress = Progress(request.sourceName, null)
        changed()
        job = scope.launch {
            try {
                val saved = EffectCopy.save(
                    app, request.source, request.sourceName, request.effects, request.selected, request.sourceTitle,
                    suffixOf = { applied -> EffectCopyLabels.suffix(app, request.effects, applied) },
                    destinationTree = request.destination,
                ) { percent ->
                    val step = percent?.let { it / PROGRESS_STEP * PROGRESS_STEP }
                    mainHandler.post {
                        val current = progress
                        if (id == run && current != null && current.percent != step) {
                            progress = current.copy(percent = step)
                            changed()
                        }
                    }
                }
                say(app, app.getString(R.string.effect_copy_done, saved), AnnounceKind.CONFIRMATIONS)
            } catch (cancelled: CancellationException) {
                say(app, app.getString(R.string.effect_copy_cancelled), AnnounceKind.CONFIRMATIONS)
                throw cancelled
            } catch (failed: Exception) {
                Log.w(TAG, "Could not save the copy with effects", failed)
                say(app, failureText(app, failed), AnnounceKind.ERRORS)
            } finally {
                if (id == run) {
                    progress = null
                    job = null
                    changed()
                }
            }
        }
        return true
    }

    fun cancel() {
        job?.cancel()
    }

    /** O andamento em palavras: o arquivo e, quando se sabe, a porcentagem. */
    fun progressText(context: Context, state: Progress): String = listOfNotNull(
        context.getString(R.string.effect_copy_progress, state.name),
        state.percent?.let { context.getString(R.string.conversion_percent, it) },
    ).joinToString(". ")

    /**
     * A frase de um erro. O núcleo diz por [IOException] quando falta o "rubberband" (tom e
     * velocidade) ou o formato não serve; o resto vira o aviso geral.
     */
    internal fun failureText(context: Context, error: Exception): String {
        val message = (error as? IOException)?.message.orEmpty()
        return context.getString(
            when {
                "rubberband" in message -> R.string.effect_copy_no_rubberband
                message.startsWith("Unsupported source format") -> R.string.effect_copy_unsupported
                message.startsWith("Output folder") -> R.string.effect_copy_folder_denied
                else -> R.string.effect_copy_failed
            },
        )
    }

    private fun changed() {
        listeners.toList().forEach { it() }
    }

    private fun say(context: Context, text: String, kind: AnnounceKind) {
        val speaker = announcer
        if (speaker != null) speaker(text, kind) else Toast.makeText(context, text, Toast.LENGTH_LONG).show()
    }

    private const val TAG = "KeyTuneEffectCopy"
    /** De quanto em quanto o andamento muda na linha das opções do player. */
    private const val PROGRESS_STEP = 5
}

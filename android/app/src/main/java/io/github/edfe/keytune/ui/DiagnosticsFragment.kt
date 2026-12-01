package io.github.edfe.keytune.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.Log
import android.view.View
import androidx.core.content.getSystemService
import androidx.lifecycle.lifecycleScope
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Diagnostics
import io.github.edfe.keytune.core.Diagnostics.Status
import io.github.edfe.keytune.core.UpdateChannels
import io.github.edfe.keytune.keytube.InnerTubePlayer
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.net.Http
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import java.io.IOException
import java.util.concurrent.TimeUnit

/**
 * O Diagnóstico, como Ajuda > Diagnóstico no KeyTune para Windows, aberto do Sobre: uma linha
 * por verificação, que começa em "Verificando…" e troca pelo resultado sem mexer no foco do
 * TalkBack. O YouTube é testado com um vídeo público e sem a conta, então nenhum cookie é
 * enviado. **Copiar relatório** e **Compartilhar relatório** levam o texto com o resumo, cada
 * resultado e as últimas linhas do registro do próprio app, sem sessão, token nem e-mail.
 */
class DiagnosticsFragment : ListScreen() {
    private class Check(val id: String, val title: String)

    private var checks: List<Check> = emptyList()
    private val results = linkedMapOf<String, Diagnostics.Result>()
    private var finished = false

    override val screenTitle: String get() = getString(R.string.about_diagnostics)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(screenTitle)
        setActions(
            listOf(
                ScreenAction(getString(R.string.diag_copy)) { withReport(::copyReport) },
                ScreenAction(getString(R.string.diag_share)) { withReport(::shareReport) },
            ),
        )
        checks = listOf(
            Check(APP, getString(R.string.diag_app)),
            Check(DEVICE, getString(R.string.diag_device)),
            Check(NETWORK, getString(R.string.diag_network)),
            Check(YOUTUBE_FAST, getString(R.string.diag_youtube_fast)),
            Check(YOUTUBE_NEWPIPE, getString(R.string.diag_youtube_newpipe)),
            Check(RADIO, getString(R.string.diag_radio)),
            Check(PODCASTS, getString(R.string.diag_podcasts)),
            Check(LYRICS, getString(R.string.diag_lyrics)),
        )
        results.clear()
        finished = false
        showRows(checks.map { Row(id = it.id, title = it.title, detail = getString(R.string.diag_checking)) }, "")
        runChecks()
    }

    /** As verificações, uma depois da outra; cada linha troca assim que a sua termina. */
    private fun runChecks() {
        val context = requireContext().applicationContext
        val keyTuneApp = app
        viewLifecycleOwner.lifecycleScope.launch {
            post(APP, Diagnostics.Result(title(APP), Status.OK, getString(R.string.diag_app_detail, BuildConfig.VERSION_NAME, channelLabel())))
            post(
                DEVICE,
                Diagnostics.Result(
                    title(DEVICE),
                    Status.OK,
                    getString(R.string.diag_device_detail, Build.VERSION.RELEASE, Build.VERSION.SDK_INT, deviceName()),
                ),
            )
            post(NETWORK, networkResult(context))

            val fast = timed { InnerTubePlayer.resolve(TEST_VIDEO_ID) ?: throw NoAudio() }
            val newPipe = timed { KeyTubeExtractor.resolveAudio(TEST_VIDEO_ID) }
            post(YOUTUBE_FAST, youtubeResult(YOUTUBE_FAST, fast, newPipe))
            post(YOUTUBE_NEWPIPE, youtubeResult(YOUTUBE_NEWPIPE, newPipe, fast))

            post(RADIO, serviceResult(RADIO, timed { keyTuneApp.radioBrowser.search(SAMPLE_QUERY, limit = 1) }))
            post(PODCASTS, serviceResult(PODCASTS, timed { keyTuneApp.podcasts.search(SAMPLE_QUERY) }))
            post(
                LYRICS,
                serviceResult(
                    LYRICS,
                    timed { JSONArray(String(Http.get(LRCLIB_SEARCH + Http.encode(SAMPLE_QUERY), "application/json"), Charsets.UTF_8)) },
                ),
            )
            finished = true
            announce(Diagnostics.summary(checks.mapNotNull { results[it.id] }, labels()))
        }
    }

    /** Quanto [work] levou e o erro, se houve; roda fora da thread principal. */
    private class Outcome(val millis: Long, val error: Throwable?)

    /** O caminho rápido não trouxe o áudio (ele devolve nulo em vez de dizer o motivo). */
    private class NoAudio : IOException()

    private suspend fun timed(work: () -> Any?): Outcome = withContext(Dispatchers.IO) {
        val started = SystemClock.elapsedRealtime()
        val error = try {
            work()
            null
        } catch (exc: CancellationException) {
            throw exc
        } catch (exc: Exception) {
            exc
        }
        Outcome(SystemClock.elapsedRealtime() - started, error)
    }

    private fun post(id: String, result: Diagnostics.Result) {
        results[id] = result
        if (!isViewReady) return
        val labels = labels()
        val detail = buildString {
            append(getString(R.string.diag_row_detail, Diagnostics.statusLabel(result.status, labels), result.detail))
            if (result.advice.isNotEmpty()) append(' ').append(getString(R.string.diag_advice, result.advice))
        }
        replaceRow(Row(id = id, title = result.title, detail = detail))
    }

    private fun title(id: String): String = checks.firstOrNull { it.id == id }?.title.orEmpty()

    private fun channelLabel(): String = getString(
        if (app.settings.updateChannel == UpdateChannels.ALPHA) R.string.update_channel_alpha else R.string.update_channel_stable,
    )

    /** O fabricante e o modelo ("samsung SM-S911B"), sem repetir o fabricante que já está no modelo. */
    private fun deviceName(): String {
        val maker = Build.MANUFACTURER.orEmpty().trim()
        val model = Build.MODEL.orEmpty().trim()
        return if (maker.isEmpty() || model.startsWith(maker, ignoreCase = true)) model else "$maker $model"
    }

    // --- Verificações ------------------------------------------------------------

    /** Se há uma rede com internet, por onde, e se o Android confirmou que ela chega à internet. */
    private fun networkResult(context: Context): Diagnostics.Result {
        val title = title(NETWORK)
        val capabilities = try {
            val manager = context.getSystemService<ConnectivityManager>()
            manager?.activeNetwork?.let { manager.getNetworkCapabilities(it) }
        } catch (exc: SecurityException) {
            Log.w(TAG, "No access to the network state", exc)
            null
        }
        if (capabilities == null || !capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
            return Diagnostics.Result(title, Status.PROBLEM, getString(R.string.diag_network_none), getString(R.string.diag_network_none_advice))
        }
        val transport = getString(
            when {
                capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> R.string.diag_transport_wifi
                capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> R.string.diag_transport_cellular
                capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> R.string.diag_transport_ethernet
                else -> R.string.diag_transport_other
            },
        )
        if (!capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)) {
            return Diagnostics.Result(
                title,
                Status.WARNING,
                getString(R.string.diag_network_unconfirmed, transport),
                getString(R.string.diag_network_unconfirmed_advice),
            )
        }
        return Diagnostics.Result(title, Status.OK, getString(R.string.diag_network_ok, transport))
    }

    /**
     * Um dos dois caminhos do áudio do YouTube, como os dois resolvedores do Windows: o que
     * falhou é só um aviso quando o outro funcionou, porque o YouTube toca mesmo assim.
     */
    private fun youtubeResult(id: String, outcome: Outcome, other: Outcome): Diagnostics.Result {
        val status = Diagnostics.youtubeStatus(outcome.error == null, other.error == null)
        return when (status) {
            Status.OK -> Diagnostics.Result(title(id), status, getString(R.string.diag_youtube_ok, seconds(outcome.millis)))
            Status.WARNING -> Diagnostics.Result(title(id), status, errorText(outcome.error), getString(R.string.diag_youtube_other_works))
            Status.PROBLEM -> Diagnostics.Result(title(id), status, errorText(outcome.error), getString(R.string.diag_youtube_advice))
        }
    }

    /** Um serviço da internet: respondeu, e em quanto tempo, ou o erro e o que fazer. */
    private fun serviceResult(id: String, outcome: Outcome): Diagnostics.Result =
        if (outcome.error == null) {
            Diagnostics.Result(title(id), Status.OK, getString(R.string.diag_service_ok, seconds(outcome.millis)))
        } else {
            Diagnostics.Result(title(id), Status.PROBLEM, errorText(outcome.error), getString(R.string.diag_service_advice))
        }

    private fun errorText(error: Throwable?): String = when (error) {
        is KeyTubeException -> KeyTubeException.message(requireContext(), error)
        is NoAudio -> getString(R.string.diag_youtube_no_audio)
        null -> ""
        else -> getString(R.string.diag_failed, Diagnostics.redact(error.message?.takeIf { it.isNotBlank() } ?: error.javaClass.simpleName))
    }

    private fun seconds(millis: Long): String = Diagnostics.seconds(millis, resources.configuration.locales[0])

    // --- Relatório -----------------------------------------------------------------

    private fun labels() = Diagnostics.Labels(
        ok = getString(R.string.diag_status_ok),
        warning = getString(R.string.diag_status_warning),
        problem = getString(R.string.diag_status_problem),
        noProblems = getString(R.string.diag_no_problems),
        counts = { problems, warnings -> getString(R.string.diag_counts, problems, warnings) },
        advice = { getString(R.string.diag_advice, it) },
        logHeading = getString(R.string.diag_log_heading),
    )

    /** Monta o relatório, com o registro lido fora da thread principal, e o entrega a [use]. */
    private fun withReport(use: (String) -> Unit) {
        if (!finished) {
            announce(getString(R.string.diag_running))
            return
        }
        val ordered = checks.mapNotNull { results[it.id] }
        background(work = { readLog() }, onError = { use(report(ordered, emptyList())) }) { log -> use(report(ordered, log)) }
    }

    private fun report(ordered: List<Diagnostics.Result>, log: List<String>): String =
        Diagnostics.report(getString(R.string.diag_title), ordered, labels(), log)

    private fun copyReport(text: String) {
        val clipboard = requireContext().getSystemService<ClipboardManager>() ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText(getString(R.string.diag_title), text))
        announce(getString(R.string.diag_copied), AnnounceKind.CONFIRMATIONS)
    }

    private fun shareReport(text: String) {
        val send = Intent(Intent.ACTION_SEND)
            .setType("text/plain")
            .putExtra(Intent.EXTRA_SUBJECT, getString(R.string.diag_title))
            .putExtra(Intent.EXTRA_TEXT, text)
        startActivity(Intent.createChooser(send, getString(R.string.diag_share)))
    }

    companion object {
        private const val TAG = "KeyTuneDiagnostics"
        private const val APP = "app"
        private const val DEVICE = "device"
        private const val NETWORK = "network"
        private const val YOUTUBE_FAST = "youtube_fast"
        private const val YOUTUBE_NEWPIPE = "youtube_newpipe"
        private const val RADIO = "radio"
        private const val PODCASTS = "podcasts"
        private const val LYRICS = "lyrics"

        /** O mesmo vídeo público que o diagnóstico do Windows resolve ("Me at the zoo"). */
        private const val TEST_VIDEO_ID = "jNQXAC9IVRw"
        private const val SAMPLE_QUERY = "jazz"
        private const val LRCLIB_SEARCH = "https://lrclib.net/api/search?q="
        private const val LOG_LINES = 200
        private const val LOG_TIMEOUT_SECONDS = 5L

        /**
         * As últimas linhas do registro do próprio app (o Android só mostra a cada app o que
         * ele mesmo escreveu). Qualquer falha devolve a lista vazia: o relatório sai sem elas.
         */
        private fun readLog(): List<String> = try {
            val process = ProcessBuilder("logcat", "-d", "--pid=${android.os.Process.myPid()}", "-t", LOG_LINES.toString())
                .redirectErrorStream(true)
                .start()
            try {
                val lines = process.inputStream.bufferedReader().use { it.readLines() }
                val ended = process.waitFor(LOG_TIMEOUT_SECONDS, TimeUnit.SECONDS)
                if (ended && process.exitValue() == 0) lines.takeLast(LOG_LINES) else emptyList()
            } finally {
                process.destroy()
            }
        } catch (exc: Exception) {
            Log.d(TAG, "Could not read the app log", exc)
            emptyList()
        }
    }
}

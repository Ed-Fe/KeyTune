package io.github.edfe.keytune.ui

import android.content.ActivityNotFoundException
import android.text.format.Formatter
import android.util.Log
import android.view.LayoutInflater
import android.widget.TextView
import androidx.appcompat.app.AlertDialog
import androidx.lifecycle.lifecycleScope
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AboutDocs
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.databinding.DialogUpdateAvailableBinding
import io.github.edfe.keytune.databinding.DialogUpdateDownloadBinding
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.update.UpdateInstaller
import io.github.edfe.keytune.update.Updates
import io.github.edfe.keytune.update.Updates.Reason
import io.github.edfe.keytune.update.Updates.UpdateInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/**
 * O caminho de uma atualização, como `frames/update.py` no Windows: a verificação sozinha
 * logo depois de abrir (que só fala quando há versão nova), a verificação pelos ajustes (que
 * sempre responde), a caixa com as mudanças, o download com o SHA-256 conferido e a
 * instalação pelo instalador do Android.
 */
class UpdateFlow(private val activity: MainActivity) {
    private val app: KeyTuneApp get() = activity.applicationContext as KeyTuneApp
    private var checkJob: Job? = null
    /** O APK baixado que espera a liberação de "Instalar apps desconhecidos". */
    private var waitingApk: File? = null

    /** A verificação de quando o app abre; uma vez por processo, como no Windows. */
    fun scheduleStartupCheck() {
        if (startupChecked) return
        startupChecked = true
        activity.lifecycleScope.launch {
            delay(Updates.STARTUP_CHECK_DELAY_MS)
            check(manual = false)
        }
    }

    fun check(manual: Boolean) {
        if (checkJob?.isActive == true) {
            if (manual) message(activity.getString(R.string.update_check_running))
            return
        }
        if (manual) activity.announce(activity.getString(R.string.update_checking), AnnounceKind.PROGRESS)
        val channel = app.settings.updateChannel
        val language = activity.resources.configuration.locales[0].language
        checkJob = activity.lifecycleScope.launch {
            val result = try {
                withContext(Dispatchers.IO) { Updates.check(channel, language) }
            } catch (exc: CancellationException) {
                throw exc
            } catch (exc: Updates.UpdateException) {
                // Sozinha, a verificação não incomoda com erros; pelos ajustes, explica.
                if (manual) message(reasonText(exc))
                return@launch
            }
            when {
                result != null -> showAvailable(result)
                manual -> message(activity.getString(R.string.update_latest))
            }
        }
    }

    /** Volta dos ajustes do Android: instala se a pessoa liberou o KeyTune. */
    fun onResume() {
        val apk = waitingApk ?: return
        waitingApk = null
        if (UpdateInstaller.canInstall(activity)) {
            install(apk)
        } else {
            message(activity.getString(R.string.update_permission_denied))
        }
    }

    /** A resposta do instalador do Android, entregue pelo [UpdateInstaller]. */
    fun onInstallStatus(status: UpdateInstaller.Status) {
        when (status) {
            is UpdateInstaller.Status.NeedsConfirmation -> try {
                activity.startActivity(status.intent)
            } catch (exc: ActivityNotFoundException) {
                Log.w(TAG, "No installer confirmation screen", exc)
                message(activity.getString(R.string.update_install_failed))
            }
            UpdateInstaller.Status.Success -> Unit
            UpdateInstaller.Status.Cancelled -> activity.announce(activity.getString(R.string.update_install_cancelled))
            UpdateInstaller.Status.Conflict -> message(activity.getString(R.string.update_other_key))
            UpdateInstaller.Status.NoSpace -> message(activity.getString(R.string.update_install_no_space))
            UpdateInstaller.Status.Failed -> message(activity.getString(R.string.update_install_failed))
        }
    }

    private fun showAvailable(info: UpdateInfo) {
        // O som de atualização nova, como no Windows, junto com a caixa que a mostra.
        Cues.play(activity, Cue.UPDATE_AVAILABLE)
        val binding = DialogUpdateAvailableBinding.inflate(LayoutInflater.from(activity))
        val size = if (info.apkSizeBytes > 0) {
            Formatter.formatShortFileSize(activity, info.apkSizeBytes)
        } else {
            activity.getString(R.string.update_size_unknown)
        }
        // Cada informação numa linha própria, para o TalkBack ler uma por vez, e não tudo
        // junto da esquerda para a direita.
        val lines = mutableListOf(
            activity.getString(R.string.update_latest_version, info.latestVersion),
            activity.getString(R.string.update_installed_version, info.currentVersion),
            activity.getString(R.string.update_file, info.apkName),
            activity.getString(R.string.update_size, size),
        )
        if (info.prerelease) lines += activity.getString(R.string.update_alpha_warning)
        // O APK de testes do GitHub tem outra chave que o das versões publicadas, e o Android
        // não instala um por cima do outro: avisa antes de baixar, e não depois.
        val testBuild = BuildConfig.DEBUG && info.pageUrl.startsWith("https://")
        if (testBuild) lines += activity.getString(R.string.update_test_build_warning)
        for (line in lines) {
            binding.details.addView(
                TextView(binding.root.context).apply {
                    text = line
                    setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
                    val gap = (resources.displayMetrics.density * 4).toInt()
                    setPadding(0, gap, 0, gap)
                },
            )
        }
        // O histórico fica atrás do botão, como pede a caixa enxuta; a caixa de atualização
        // continua aberta embaixo e volta quando o histórico fecha.
        binding.notesButton.setOnClickListener { showNotes(info) }
        val builder = MaterialAlertDialogBuilder(activity)
            .setTitle(R.string.update_available)
            .setView(binding.root)
            .setNegativeButton(R.string.update_not_now, null)
        if (testBuild) {
            builder.setPositiveButton(R.string.update_open_page) { _, _ -> ExternalLinks.open(activity, info.pageUrl, activity.getString(R.string.update_release_page)) }
        } else {
            builder.setPositiveButton(R.string.update_download_install) { _, _ -> download(info) }
        }
        builder.show()
    }

    /** O que mudou na versão nova: os grupos são cabeçalhos, cada item uma linha, e os links abrem. */
    private fun showNotes(info: UpdateInfo) {
        val lines = AboutDocs.changelogLines(info.notes, keepLinks = true)
            .map { ReadingDialog.Line(it.text, it.heading) }
            .ifEmpty { listOf(ReadingDialog.Line(activity.getString(R.string.update_notes_missing))) }
        ReadingDialog.show(activity, activity.getString(R.string.update_notes_title, info.latestVersion), lines)
    }

    private fun download(info: UpdateInfo) {
        val binding = DialogUpdateDownloadBinding.inflate(LayoutInflater.from(activity))
        binding.status.text = activity.getString(R.string.update_preparing, info.latestVersion)
        binding.detail.text = activity.getString(R.string.update_waiting)
        val cancelled = java.util.concurrent.atomic.AtomicBoolean(false)
        val dialog: AlertDialog = MaterialAlertDialogBuilder(activity)
            .setTitle(R.string.update_downloading)
            .setView(binding.root)
            .setCancelable(false)
            .setNegativeButton(R.string.cancel) { _, _ -> cancelled.set(true) }
            .show()
        var lastStep = -1
        activity.lifecycleScope.launch {
            val apk = try {
                withContext(Dispatchers.IO) {
                    Updates.download(
                        info,
                        File(activity.cacheDir, "updates"),
                        onProgress = { done, total ->
                            // Um texto novo a cada 5%, para o TalkBack não falar sem parar.
                            val step = if (total > 0) (done * 20 / total).toInt() else (done / (1024 * 1024)).toInt()
                            if (step != lastStep) {
                                lastStep = step
                                activity.runOnUiThread { showProgress(binding, done, total) }
                            }
                        },
                        isCancelled = { cancelled.get() || !isActive },
                    )
                }
            } catch (exc: CancellationException) {
                cancelled.set(true)
                throw exc
            } catch (exc: Updates.UpdateException) {
                if (dialog.isShowing) dialog.dismiss()
                if (exc.reason == Reason.CANCELLED) {
                    activity.announce(activity.getString(R.string.update_download_cancelled))
                } else {
                    message(reasonText(exc))
                }
                return@launch
            }
            if (dialog.isShowing) dialog.dismiss()
            activity.announce(activity.getString(R.string.update_download_done))
            afterDownload(info, apk)
        }
    }

    private fun showProgress(binding: DialogUpdateDownloadBinding, done: Long, total: Long) {
        val downloaded = Formatter.formatShortFileSize(activity, done)
        if (total > 0) {
            val percent = (done * 100 / total).toInt().coerceIn(0, 100)
            binding.progress.setProgressCompat(percent, true)
            binding.detail.text = activity.getString(
                R.string.update_progress,
                downloaded,
                Formatter.formatShortFileSize(activity, total),
                percent.toString(),
            )
        } else {
            binding.detail.text = activity.getString(R.string.update_progress_unknown, downloaded)
        }
    }

    private fun afterDownload(info: UpdateInfo, apk: File) {
        if (!UpdateInstaller.sameSigner(activity, apk)) {
            apk.delete()
            val builder = MaterialAlertDialogBuilder(activity)
                .setTitle(R.string.update_other_key_title)
                .setMessage(R.string.update_other_key)
                .setNegativeButton(R.string.close, null)
            if (info.pageUrl.startsWith("https://")) {
                builder.setPositiveButton(R.string.update_open_page) { _, _ -> ExternalLinks.open(activity, info.pageUrl, activity.getString(R.string.update_release_page)) }
            }
            builder.show()
            return
        }
        if (UpdateInstaller.canInstall(activity)) {
            install(apk)
            return
        }
        MaterialAlertDialogBuilder(activity)
            .setTitle(R.string.update_permission_title)
            .setMessage(R.string.update_permission_message)
            .setPositiveButton(R.string.update_open_settings) { _, _ ->
                try {
                    activity.startActivity(UpdateInstaller.unknownSourcesIntent(activity))
                    waitingApk = apk
                } catch (exc: ActivityNotFoundException) {
                    Log.w(TAG, "No unknown sources settings screen", exc)
                    message(activity.getString(R.string.update_permission_denied))
                }
            }
            .setNegativeButton(R.string.update_not_now, null)
            .show()
    }

    private fun install(apk: File) {
        activity.announce(activity.getString(R.string.update_installing))
        activity.lifecycleScope.launch {
            try {
                withContext(Dispatchers.IO) { UpdateInstaller.install(activity, apk) }
            } catch (exc: CancellationException) {
                throw exc
            } catch (exc: Exception) {
                Log.w(TAG, "Could not start the installation", exc)
                message(activity.getString(R.string.update_install_failed))
            }
        }
    }

    private fun reasonText(exc: Updates.UpdateException): String = when (exc.reason) {
        Reason.CHECK_FAILED -> activity.getString(R.string.update_check_failed)
        Reason.NO_APK -> activity.getString(R.string.update_no_apk, exc.version)
        Reason.DOWNLOAD_FAILED -> activity.getString(R.string.update_download_failed)
        Reason.CHECKSUM_FAILED -> activity.getString(R.string.update_checksum_failed)
        Reason.CANCELLED -> activity.getString(R.string.update_download_cancelled)
    }

    private fun message(text: String) {
        if (activity.isFinishing || activity.isDestroyed) return
        MaterialAlertDialogBuilder(activity)
            .setTitle(R.string.update_group)
            .setMessage(text)
            .setPositiveButton(R.string.ok, null)
            .show()
    }

    private companion object {
        const val TAG = "KeyTuneUpdates"
        /** A verificação sozinha já rodou neste processo (girar a tela não repete). */
        var startupChecked = false
    }
}

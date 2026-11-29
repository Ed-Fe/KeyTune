package io.github.edfe.keytune.update

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import java.io.File

/**
 * Instala o APK baixado pelo instalador de pacotes do Android. O Android pede duas coisas:
 * a permissão REQUEST_INSTALL_PACKAGES no manifesto e, do Android 8 em diante, que a pessoa
 * libere o KeyTune em "Instalar apps desconhecidos" ([unknownSourcesIntent]). Mesmo assim, o
 * sistema mostra a confirmação de instalar, que é da pessoa.
 */
object UpdateInstaller {
    /** A ação da intenção que o instalador manda de volta para a [statusTarget]. */
    const val ACTION_STATUS = "io.github.edfe.keytune.UPDATE_INSTALL_STATUS"
    private const val TAG = "KeyTuneUpdates"

    sealed interface Status {
        /** O sistema quer a confirmação da pessoa: abrir [intent]. */
        data class NeedsConfirmation(val intent: Intent) : Status
        data object Success : Status
        data object Cancelled : Status
        /** Assinado com outra chave, ou uma versão mais velha que a instalada. */
        data object Conflict : Status
        data object NoSpace : Status
        data object Failed : Status
    }

    /** O KeyTune já pode instalar apps (no Android 7, a liberação é a geral, do sistema). */
    fun canInstall(context: Context): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.O || context.packageManager.canRequestPackageInstalls()

    /** A tela de ajustes que libera o KeyTune em "Instalar apps desconhecidos". */
    fun unknownSourcesIntent(context: Context): Intent =
        Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))

    /**
     * O APK foi assinado com a mesma chave do app instalado. Com outra chave (o APK de testes
     * do GitHub contra o da release, por exemplo), o Android recusa instalar por cima.
     * Quando não dá para ler a assinatura, deixa o instalador decidir.
     */
    fun sameSigner(context: Context, apk: File): Boolean {
        return try {
            val installed = signatures(context.packageManager.getPackageInfo(context.packageName, signatureFlags()))
            val archive = archiveInfo(context.packageManager, apk)?.let(::signatures)
            if (installed.isEmpty() || archive.isNullOrEmpty()) true else installed == archive
        } catch (exc: Exception) {
            Log.w(TAG, "Could not compare the signatures", exc)
            true
        }
    }

    /** Entrega [apk] ao instalador; a resposta chega como [ACTION_STATUS] em [statusTarget]. */
    fun install(context: Context, apk: File, statusTarget: Class<*>) {
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setSize(apk.length())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            // Na segunda atualização em diante o KeyTune já é quem instalou o app, e o Android
            // pode dispensar a confirmação; na primeira, ele pede de qualquer jeito.
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val sessionId = installer.createSession(params)
        installer.openSession(sessionId).use { session ->
            try {
                apk.inputStream().use { input ->
                    session.openWrite("KeyTune.apk", 0, apk.length()).use { output ->
                        input.copyTo(output, 64 * 1024)
                        session.fsync(output)
                    }
                }
                val intent = Intent(context, statusTarget).setAction(ACTION_STATUS).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                session.commit(PendingIntent.getActivity(context, sessionId, intent, flags).intentSender)
            } catch (exc: Exception) {
                session.abandon()
                throw exc
            }
        }
    }

    /** Lê a resposta do instalador. */
    fun status(intent: Intent): Status {
        return when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirm = androidx.core.content.IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
                if (confirm != null) Status.NeedsConfirmation(confirm) else Status.Failed
            }
            PackageInstaller.STATUS_SUCCESS -> Status.Success
            PackageInstaller.STATUS_FAILURE_ABORTED -> Status.Cancelled
            PackageInstaller.STATUS_FAILURE_CONFLICT, PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> Status.Conflict
            PackageInstaller.STATUS_FAILURE_STORAGE -> Status.NoSpace
            else -> {
                Log.w(TAG, "Install failed: ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
                Status.Failed
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun signatureFlags(): Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES

    @Suppress("DEPRECATION")
    private fun archiveInfo(manager: PackageManager, apk: File): PackageInfo? =
        manager.getPackageArchiveInfo(apk.absolutePath, signatureFlags())

    @Suppress("DEPRECATION")
    private fun signatures(info: PackageInfo): Set<String> {
        val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            info.signingInfo?.apkContentsSigners
        } else {
            info.signatures
        }
        return list.orEmpty().map { it.toCharsString() }.toSet()
    }
}

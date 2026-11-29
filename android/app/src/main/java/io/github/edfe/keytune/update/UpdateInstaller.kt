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
    /** A ação da resposta que o instalador manda para o [UpdateInstallReceiver]. */
    const val ACTION_STATUS = "io.github.edfe.keytune.UPDATE_INSTALL_STATUS"
    private const val TAG = "KeyTuneUpdates"
    /** As permissões de arquivo que uma intenção pode repassar; a confirmação nunca as leva. */
    private const val GRANT_FLAGS = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
        Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or Intent.FLAG_GRANT_PREFIX_URI_PERMISSION

    /** A sessão de instalação que o app abriu por último; respostas de outras são ignoradas. */
    @Volatile
    private var activeSession = -1

    /** Uma resposta que chegou com a janela fechada, entregue quando ela volta. */
    private var pending: Status? = null

    /** Quem mostra as respostas (a janela aberta); chamado na thread principal. */
    var listener: ((Status) -> Unit)? = null
        set(value) {
            field = value
            val waiting = pending
            if (value != null && waiting != null) {
                pending = null
                value(waiting)
            }
        }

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

    /** Entrega [apk] ao instalador; a resposta chega ao [UpdateInstallReceiver] e dele ao [listener]. */
    fun install(context: Context, apk: File) {
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setSize(apk.length())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            // Na segunda atualização em diante o KeyTune já é quem instalou o app, e o Android
            // pode dispensar a confirmação; na primeira, ele pede de qualquer jeito.
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val sessionId = installer.createSession(params)
        activeSession = sessionId
        installer.openSession(sessionId).use { session ->
            try {
                apk.inputStream().use { input ->
                    session.openWrite("KeyTune.apk", 0, apk.length()).use { output ->
                        input.copyTo(output, 64 * 1024)
                        session.fsync(output)
                    }
                }
                // Um receptor fechado para outros apps: ninguém além do sistema entrega uma resposta.
                val intent = Intent(context, UpdateInstallReceiver::class.java).setAction(ACTION_STATUS)
                // MUTABLE: o instalador precisa pôr a resposta na intenção.
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                session.commit(PendingIntent.getBroadcast(context, sessionId, intent, flags).intentSender)
            } catch (exc: Exception) {
                session.abandon()
                throw exc
            }
        }
    }

    /** Uma resposta do instalador, vinda do [UpdateInstallReceiver]. */
    fun deliver(context: Context, intent: Intent) {
        val session = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1)
        if (session == -1 || session != activeSession) {
            Log.w(TAG, "Ignoring the status of another install session")
            return
        }
        val status = status(intent)
        val target = listener
        when {
            target != null -> target(status)
            // Sem a janela aberta, a confirmação do sistema abre sozinha; o resto espera a janela.
            status is Status.NeedsConfirmation -> try {
                context.startActivity(status.intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } catch (exc: Exception) {
                Log.w(TAG, "Could not open the install confirmation", exc)
                pending = Status.Failed
            }
            else -> pending = status
        }
    }

    /** Lê a resposta do instalador. */
    fun status(intent: Intent): Status {
        return when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirm = androidx.core.content.IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
                // A tela de confirmação abre sem nenhuma permissão de arquivo do KeyTune.
                confirm?.removeFlags(GRANT_FLAGS)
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

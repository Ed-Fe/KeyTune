package io.github.edfe.keytune.download

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.ui.MainActivity

/**
 * Mantém os downloads andando com o app fechado: enquanto há algo na fila, o Android vê um
 * serviço em primeiro plano, com uma notificação que mostra o que está baixando, quanto
 * falta e um botão para cancelar. Quando a fila esvazia, o serviço sai sozinho.
 */
class DownloadService : Service() {
    private val downloads: MediaDownloads
        get() = (application as KeyTuneApp).downloads

    /** O último início recebido: [finish] para só com ele, para não derrubar um início que ainda vem. */
    private var lastStartId = 0

    private val listener: (MediaDownloads.Status?) -> Unit = { status ->
        if (status == null) finish() else show(status)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        createChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        if (intent?.action == ACTION_CANCEL) {
            downloads.cancelAll()
            // Um serviço que subiu só para cancelar (sem acompanhar a fila) não fica vivo à toa.
            if (downloads.listener !== listener) stopSelf(startId)
            return START_NOT_STICKY
        }
        val status = downloads.status
        try {
            ServiceCompat.startForeground(
                this,
                NOTIFICATION_ID,
                notification(status),
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0,
            )
        } catch (exc: Exception) {
            // O Android pode recusar o primeiro plano (por exemplo, com o app já em segundo
            // plano). O download segue enquanto o app estiver vivo.
            Log.w(TAG, "Could not go to the foreground", exc)
            stopSelf(startId)
            return START_NOT_STICKY
        }
        downloads.listener = listener
        if (!downloads.isBusy) finish()
        return START_NOT_STICKY
    }

    /** No Android 15, o tempo de serviço de sincronização acabou: a fila para, sem perder o que já baixou. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        downloads.cancelAll()
        finish()
    }

    override fun onDestroy() {
        if (downloads.listener === listener) downloads.listener = null
        super.onDestroy()
    }

    /**
     * Para só se nenhum início chegou depois: um startForegroundService pedido agora mesmo (um
     * download novo) precisa do seu onStartCommand com o serviço vivo.
     */
    private fun finish() {
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf(lastStartId)
    }

    private fun show(status: MediaDownloads.Status) {
        val manager = getSystemService(NotificationManager::class.java) ?: return
        try {
            manager.notify(NOTIFICATION_ID, notification(status))
        } catch (_: SecurityException) {
            // Sem permissão de notificação: o download continua sem ela.
        }
    }

    private fun notification(status: MediaDownloads.Status?): Notification {
        val open = PendingIntent.getActivity(
            this,
            REQUEST_OPEN,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val cancel = PendingIntent.getService(
            this,
            REQUEST_CANCEL,
            Intent(this, DownloadService::class.java).setAction(ACTION_CANCEL),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle(status?.title ?: getString(R.string.download_channel))
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .addAction(0, getString(R.string.download_cancel_all), cancel)
        if (status != null) {
            val total = status.totalBytes
            val percent = if (total != null && total > 0) ((status.doneBytes * 100) / total).toInt().coerceIn(0, 100) else null
            val text = buildString {
                append(if (percent != null) getString(R.string.download_progress_percent, percent) else getString(R.string.download_progress_unknown))
                if (status.waiting > 0) append(" ").append(getString(R.string.download_progress_waiting, status.waiting))
            }
            builder.setContentText(text)
            if (percent != null) builder.setProgress(100, percent, false) else builder.setProgress(0, 0, true)
        }
        return builder.build()
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        getSystemService(NotificationManager::class.java)?.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, getString(R.string.download_channel), NotificationManager.IMPORTANCE_LOW),
        )
    }

    companion object {
        private const val TAG = "KeyTuneDownloadService"
        private const val CHANNEL_ID = "downloads"
        private const val NOTIFICATION_ID = 4301
        private const val REQUEST_OPEN = 4301
        private const val REQUEST_CANCEL = 4302
        private const val ACTION_CANCEL = "io.github.edfe.keytune.download.CANCEL"

        /** Liga o serviço quando um download entra na fila. Se o Android recusar, o download segue sem ele. */
        fun start(context: Context) {
            try {
                ContextCompat.startForegroundService(context, Intent(context, DownloadService::class.java))
            } catch (exc: Exception) {
                Log.w(TAG, "Could not start the download service", exc)
            }
        }
    }
}

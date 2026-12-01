package io.github.edfe.keytune.playback

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import io.github.edfe.keytune.keytube.YouTubeNotification
import io.github.edfe.keytune.keytube.YouTubeWeb
import io.github.edfe.keytune.ui.MainActivity
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Olha as notificações da conta do YouTube de tempos em tempos, como o "Avisar das
 * notificações novas" do Windows, enquanto o player está de pé. As novas não lidas viram
 * um aviso falado (com o app aberto) e uma notificação do Android, que abre a tela de
 * notificações do KeyTube.
 *
 * O que já foi avisado fica guardado por conta: a primeira consulta de uma conta só toma
 * nota do que há, para não avisar de novo o que já estava lá.
 */
internal class YouTubeNotificationWatcher(
    private val context: Context,
    private val handler: Handler,
    private val settings: Settings,
    private val account: YouTubeMusicAccount,
    private val web: YouTubeWeb,
    private val notice: (String) -> Unit,
) {
    private val prefs = context.getSharedPreferences("keytube_notifications", Context.MODE_PRIVATE)
    private val executor: ExecutorService = Executors.newSingleThreadExecutor()
    @Volatile
    private var released = false

    private val tick = Runnable { check() }

    /** Recomeça a contagem com o intervalo das Preferências. */
    fun refresh() {
        handler.removeCallbacks(tick)
        val minutes = settings.keyTubeNotificationMinutes
        if (minutes > 0 && !released) handler.postDelayed(tick, FIRST_CHECK_MS.coerceAtMost(minutes * 60_000L))
    }

    fun release() {
        released = true
        handler.removeCallbacks(tick)
        executor.shutdownNow()
    }

    private fun scheduleNext() {
        val minutes = settings.keyTubeNotificationMinutes
        if (minutes > 0 && !released) handler.postDelayed(tick, minutes * 60_000L)
    }

    private fun check() {
        val scope = account.activeAccountId
        if (scope == null || settings.keyTubeNotificationMinutes <= 0) {
            scheduleNext()
            return
        }
        executor.execute {
            val found = runCatching { web.notifications().notifications }.getOrNull()
            handler.post {
                if (released) return@post
                if (found != null && account.activeAccountId == scope) handle(scope, found)
                scheduleNext()
            }
        }
    }

    private fun handle(scope: String, notifications: List<YouTubeNotification>) {
        val key = KEY_SEEN_PREFIX + scope
        val hasBaseline = prefs.contains(key)
        val seen = prefs.getStringSet(key, emptySet()).orEmpty()
        val fresh = notifications.filter { !it.read && it.id !in seen }
        val remembered = (notifications.map { it.id } + seen).distinct().take(MAX_SEEN)
        prefs.edit { putStringSet(key, remembered.toSet()) }
        if (!hasBaseline || fresh.isEmpty()) return
        val message = if (fresh.size == 1) {
            context.getString(R.string.yt_notify_new_one, fresh[0].message)
        } else {
            context.getString(R.string.yt_notify_new_many, fresh.size, fresh[0].message)
        }
        Cues.play(Cue.NOTIFICATION)
        notice(message)
        post(message)
    }

    /** A notificação do Android; sem a permissão (Android 13 ou mais novo), fica só o aviso falado. */
    private fun post(message: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return
        val manager = NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            context.getSystemService(NotificationManager::class.java)?.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, context.getString(R.string.yt_notify_channel), NotificationManager.IMPORTANCE_DEFAULT),
            )
        }
        val open = Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            .putExtra(MainActivity.EXTRA_OPEN_YOUTUBE_NOTIFICATIONS, true)
        val pending = PendingIntent.getActivity(context, REQUEST_CODE, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_keytube)
            .setContentTitle(context.getString(R.string.yt_notify_channel))
            .setContentText(message)
            .setStyle(NotificationCompat.BigTextStyle().bigText(message))
            .setContentIntent(pending)
            .setAutoCancel(true)
            .build()
        try {
            manager.notify(NOTIFICATION_ID, notification)
        } catch (_: SecurityException) {
            // A permissão foi tirada entre a consulta e o aviso: fica o aviso falado.
        }
    }

    private companion object {
        const val CHANNEL_ID = "youtube_notifications"
        const val NOTIFICATION_ID = 4201
        const val REQUEST_CODE = 4201
        const val KEY_SEEN_PREFIX = "seen_"
        const val MAX_SEEN = 500
        /** A primeira olhada vem logo, para a base da conta ficar pronta. */
        const val FIRST_CHECK_MS = 60_000L
    }
}

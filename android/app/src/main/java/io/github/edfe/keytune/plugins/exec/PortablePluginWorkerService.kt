package io.github.edfe.keytune.plugins.exec

import android.app.Service
import android.content.Intent
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.Process
import android.os.RemoteException
import java.io.File

/**
 * An isolated UID service with a fixed probe. Binder messages carry two ints and a reply
 * endpoint: no Bundle, file descriptors, paths, source text, or host credentials are read.
 * Android's non-exported manifest boundary controls service binding; Messenger adds the kernel
 * caller UID so a forwarded binder does not let another app send a valid request.
 */
class PortablePluginWorkerService : Service() {
    private val endpoint = Messenger(Handler(Looper.getMainLooper(), ::handleMessage))

    override fun onBind(intent: Intent): IBinder? =
        endpoint.binder.takeIf { intent.action == PortablePluginWorkerProtocol.ACTION_PROBE }

    private fun handleMessage(message: Message): Boolean = with(PortablePluginWorkerProtocol) {
        val hostUid = applicationInfo.uid
        val workerUid = Process.myUid()
        if (message.what != PROBE || message.arg1 == 0 || message.arg2 != VERSION ||
            message.sendingUid != hostUid || workerUid == hostUid
        ) return@with true
        val recipient = message.replyTo ?: return@with true
        val sentinel = File(applicationInfo.dataDir, "files/$SENTINEL")
        var flags = DIFFERENT_UID
        if (!hasHostPermissions(this@PortablePluginWorkerService)) flags = flags or NETWORK_DENIED
        if (!sentinel.canRead()) flags = flags or APP_FILE_DENIED
        try {
            recipient.send(Message.obtain(null, REPORT, message.arg1, flags))
        } catch (_: RemoteException) {
            // The host may have timed out or closed the request.
        }
        true
    }
}

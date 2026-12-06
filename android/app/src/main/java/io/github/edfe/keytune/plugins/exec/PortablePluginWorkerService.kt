package io.github.edfe.keytune.plugins.exec

import android.app.Service
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.Process
import android.os.RemoteException
import java.io.File

/**
 * An isolated UID service with a fixed probe and a built-in demo. Requests carry two ints and a reply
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
        if ((message.what != PROBE && message.what != DEMO) || message.arg1 == 0 || message.arg2 != VERSION ||
            message.sendingUid != hostUid || workerUid == hostUid
        ) return@with true
        val recipient = message.replyTo ?: return@with true
        val appFiles = File(applicationInfo.dataDir, "files")
        val sentinel = File(appFiles, SENTINEL)
        var flags = DIFFERENT_UID
        if (!hasHostPermissions(this@PortablePluginWorkerService)) flags = flags or NETWORK_DENIED
        if (!appFiles.canRead() && !sentinel.canRead()) flags = flags or APP_FILE_DENIED
        val report = Message.obtain(
            null,
            if (message.what == DEMO) DEMO_REPORT else REPORT,
            message.arg1,
            flags,
        )
        if (message.what == DEMO && flags == SAFE_FLAGS) {
            runBoundedDemo()?.takeIf { it.size in 1..MAX_DEMO_JSON_BYTES }?.let { json ->
                report.data = Bundle().apply { putByteArray(KEY_VIEW, json) }
            }
        }
        try {
            recipient.send(report)
        } catch (_: RemoteException) {
            // The host may have timed out or closed the request.
        }
        true
    }

    private fun runBoundedDemo(): ByteArray? {
        // A native interruption budget protects normal execution; this independent
        // thread kills only the isolated worker if JNI fails to return in time.
        val watchdog = Thread({
            try {
                Thread.sleep(3_000)
                Process.killProcess(Process.myPid())
            } catch (_: InterruptedException) {
                // Normal completion.
            }
        }, "portable-demo-watchdog").apply {
            isDaemon = true
            start()
        }
        return try {
            PortablePluginDemoNative.evaluateFixture()
        } catch (_: LinkageError) {
            null
        } finally {
            watchdog.interrupt()
        }
    }
}

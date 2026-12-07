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
import io.github.edfe.keytune.plugins.install.PortablePluginPackage
import java.io.File

/**
 * Android's non-exported service and Messenger sender UID gate bound requests. Only bounded
 * source/input bytes enter the isolated UID; no paths, descriptors, host credentials or callbacks.
 */
class PortablePluginWorkerService : Service() {
    private val endpoint = Messenger(Handler(Looper.getMainLooper(), ::handleMessage))

    override fun onBind(intent: Intent): IBinder? =
        endpoint.binder.takeIf { intent.action == PortablePluginWorkerProtocol.ACTION_PROBE }

    private fun handleMessage(message: Message): Boolean = with(PortablePluginWorkerProtocol) {
        val hostUid = applicationInfo.uid
        val workerUid = Process.myUid()
        if ((message.what != PROBE && message.what != VIEW) || message.arg1 == 0 || message.arg2 != VERSION ||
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
            when (message.what) {
                VIEW -> VIEW_REPORT
                else -> REPORT
            },
            message.arg1,
            flags,
        )
        if (flags == SAFE_FLAGS) {
            val view = when (message.what) {
                VIEW -> {
                    val data = message.peekData()
                    val source = data?.getByteArray(KEY_SOURCE)
                    val input = data?.getByteArray(KEY_INPUT)
                    if (source != null && source.size in 1..PortablePluginPackage.MAX_ENTRYPOINT_BYTES &&
                        input != null && input.size in 1..MAX_INPUT_BYTES
                    ) runBounded { PortablePluginViewNative.evaluateView(source, input) }
                        ?.takeIf { it.size in 1..MAX_VIEW_JSON_BYTES }
                    else null
                }
                else -> null
            }
            if (view != null) report.data = Bundle().apply { putByteArray(KEY_VIEW, view) }
        }
        try {
            recipient.send(report)
        } catch (_: RemoteException) {
            // The host may have timed out or closed the request.
        }
        true
    }

    private fun runBounded(evaluate: () -> ByteArray?): ByteArray? {
        // A native interruption budget protects normal execution; this independent
        // thread kills only the isolated worker if JNI fails to return in time.
        val watchdog = Thread({
            try {
                Thread.sleep(3_000)
                Process.killProcess(Process.myPid())
            } catch (_: InterruptedException) {
                // Normal completion.
            }
        }, "portable-view-watchdog").apply {
            isDaemon = true
            start()
        }
        return try {
            evaluate()
        } catch (_: LinkageError) {
            null
        } finally {
            watchdog.interrupt()
        }
    }
}

package io.github.edfe.keytune.plugins.exec

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.Process
import android.os.RemoteException
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.plugins.install.PortablePluginStore
import io.github.edfe.keytune.plugins.install.StrictManifestJson
import java.security.SecureRandom
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONObject

/** Host endpoint for deterministic, explicitly opened installed plugin views. */
internal object PortablePluginWorkerClient {
    data class Probe(val workerUid: Int, val networkPermissionDenied: Boolean, val appFileDenied: Boolean)

    private data class Reply(val probe: Probe, val viewJson: String?)

    private const val DEADLINE_MS = 5_000L
    private val random = SecureRandom()

    suspend fun runFixtureProbe(context: Context): Probe = request(context, PortablePluginWorkerProtocol.PROBE).probe

    suspend fun runInstalledView(
        context: Context,
        store: PortablePluginStore,
        id: String,
        sha256: String,
        inputJson: String = "{\"event\":null,\"values\":{}}",
        playback: PortablePlaybackSnapshot? = null,
    ): String {
        require(inputJson.length <= PortablePluginWorkerProtocol.MAX_INPUT_BYTES)
        StrictManifestJson.validate(inputJson)
        val selected = withContext(Dispatchers.IO) { store.sourceForView(id, sha256, BuildConfig.VERSION_NAME) }
        val input = JSONObject(inputJson)
            .put("playback", if (selected.canReadPlayback) playback?.toJson() ?: JSONObject.NULL else JSONObject.NULL)
            .toString().encodeToByteArray(throwOnInvalidSequence = true)
        require(input.size in 1..PortablePluginWorkerProtocol.MAX_INPUT_BYTES)
        return checkNotNull(request(context, PortablePluginWorkerProtocol.VIEW, selected.source, input).viewJson)
    }

    /** Binds only the explicit private service, performs a single request, and always unbinds. */
    private suspend fun request(
        context: Context,
        operation: Int,
        source: ByteArray? = null,
        input: ByteArray? = null,
    ): Reply = withContext(Dispatchers.Main.immediate) {
        with(PortablePluginWorkerProtocol) {
            val app = context.applicationContext
            // Make the worker's app-private directory check meaningful on fresh installs.
            check(app.filesDir.canRead()) { "Host files directory is unavailable" }
            val intent = Intent(app, PortablePluginWorkerService::class.java).setAction(ACTION_PROBE)
            val hostUid = Process.myUid()
            val expectedReply = when (operation) {
                PROBE -> REPORT
                VIEW -> VIEW_REPORT
                else -> error("Unknown worker request")
            }
            val nonce = generateSequence { random.nextInt() }.first { it != 0 }
            var connection: ServiceConnection? = null
            var bindAttempted = false
            try {
                withTimeout(DEADLINE_MS) {
                    suspendCancellableCoroutine { continuation ->
                        var finished = false
                        fun fail(reason: String, cause: Throwable? = null) {
                            if (finished) return
                            finished = true
                            continuation.resumeWithException(IllegalStateException(reason, cause))
                        }
                        val replies = Messenger(Handler(Looper.getMainLooper()) { response ->
                            if (!finished && continuation.isActive &&
                                response.what == expectedReply && response.arg1 == nonce
                            ) {
                                if (response.sendingUid <= 0 || response.sendingUid == hostUid ||
                                    response.arg2 != SAFE_FLAGS
                                ) {
                                    fail("Portable plugin worker is not isolated")
                                } else {
                                    val json = if (operation == PROBE) null else decodeView(response)
                                    if (operation != PROBE && json == null) {
                                        fail("Portable plugin did not return a view")
                                    } else {
                                        finished = true
                                        continuation.resume(Reply(
                                            Probe(
                                                workerUid = response.sendingUid,
                                                networkPermissionDenied = response.arg2 and NETWORK_DENIED != 0,
                                                appFileDenied = response.arg2 and APP_FILE_DENIED != 0,
                                            ),
                                            viewJson = json,
                                        ))
                                    }
                                }
                            }
                            true
                        })
                        val current = object : ServiceConnection {
                            override fun onServiceConnected(name: ComponentName, binder: IBinder) {
                                if (finished || !continuation.isActive) return
                                try {
                                    val message = Message.obtain(null, operation, nonce, VERSION)
                                    if (operation == VIEW) message.data = Bundle().apply {
                                        putByteArray(KEY_SOURCE, checkNotNull(source))
                                        putByteArray(KEY_INPUT, checkNotNull(input))
                                    }
                                    message.replyTo = replies
                                    Messenger(binder).send(message)
                                } catch (e: RemoteException) {
                                    fail("Portable plugin worker is unavailable", e)
                                }
                            }

                            override fun onServiceDisconnected(name: ComponentName) {
                                fail("Portable plugin worker disconnected")
                            }

                            override fun onBindingDied(name: ComponentName) {
                                fail("Portable plugin worker binding died")
                            }

                            override fun onNullBinding(name: ComponentName) {
                                fail("Portable plugin worker rejected binding")
                            }
                        }
                        connection = current
                        bindAttempted = true
                        try {
                            if (!app.bindService(intent, current, Context.BIND_AUTO_CREATE)) {
                                fail("Could not bind portable plugin worker")
                            }
                        } catch (e: SecurityException) {
                            fail("Could not bind portable plugin worker", e)
                        }
                    }
                }
            } finally {
                if (bindAttempted) connection?.let {
                    // On bind failure some Android versions don't retain the connection.
                    try {
                        app.unbindService(it)
                    } catch (_: IllegalArgumentException) {
                        // The binding was never recorded.
                    }
                }
            }
        }
    }

    private fun decodeView(response: Message): String? = with(PortablePluginWorkerProtocol) {
        try {
            val bytes = response.peekData()?.getByteArray(KEY_VIEW) ?: return@with null
            if (bytes.size !in 1..MAX_VIEW_JSON_BYTES) return@with null
            val json = bytes.decodeToString(throwOnInvalidSequence = true)
            StrictManifestJson.validate(json)
            val view = JSONObject(json)
            json.takeIf { view.opt("version") == 1 }
        } catch (_: Exception) {
            null
        }
    }
}

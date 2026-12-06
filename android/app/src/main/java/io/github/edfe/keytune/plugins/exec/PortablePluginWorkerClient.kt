package io.github.edfe.keytune.plugins.exec

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.Process
import android.os.RemoteException
import java.security.SecureRandom
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout

/** Host endpoint for the fixture-only service. Not used by the production plugin UI. */
internal object PortablePluginWorkerClient {
    data class Probe(val workerUid: Int, val networkPermissionDenied: Boolean, val appFileDenied: Boolean)

    private const val DEADLINE_MS = 5_000L
    private val random = SecureRandom()

    /** Binds only the explicit private service, performs a single request, and always unbinds. */
    suspend fun runFixtureProbe(context: Context): Probe = withContext(Dispatchers.Main.immediate) {
        with(PortablePluginWorkerProtocol) {
            val app = context.applicationContext
            val intent = Intent(app, PortablePluginWorkerService::class.java).setAction(ACTION_PROBE)
            val hostUid = Process.myUid()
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
                                response.what == REPORT && response.arg1 == nonce
                            ) {
                                if (response.sendingUid <= 0 || response.sendingUid == hostUid ||
                                    response.arg2 != SAFE_FLAGS
                                ) {
                                    fail("Portable plugin worker is not isolated")
                                } else {
                                    finished = true
                                    continuation.resume(
                                        Probe(
                                            workerUid = response.sendingUid,
                                            networkPermissionDenied = response.arg2 and NETWORK_DENIED != 0,
                                            appFileDenied = response.arg2 and APP_FILE_DENIED != 0,
                                        ),
                                    )
                                }
                            }
                            true
                        })
                        val current = object : ServiceConnection {
                            override fun onServiceConnected(name: ComponentName, binder: IBinder) {
                                if (finished || !continuation.isActive) return
                                try {
                                    val message = Message.obtain(null, PROBE, nonce, VERSION)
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
}

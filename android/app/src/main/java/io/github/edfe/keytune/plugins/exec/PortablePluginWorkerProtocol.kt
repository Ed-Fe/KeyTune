package io.github.edfe.keytune.plugins.exec

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Process

/** Bounded isolated-view evaluation; there are no host capability requests. */
internal object PortablePluginWorkerProtocol {
    const val ACTION_PROBE = "io.github.edfe.keytune.plugins.exec.PROBE_ISOLATION"
    const val PROBE = 1
    const val REPORT = 2
    const val VIEW = 5
    const val VIEW_REPORT = 6
    const val KEY_VIEW = "portable_view"
    const val KEY_SOURCE = "portable_source"
    const val KEY_INPUT = "portable_input"
    const val MAX_INPUT_BYTES = 32 * 1024
    const val MAX_VIEW_JSON_BYTES = 32 * 1024
    const val VERSION = 2
    const val DIFFERENT_UID = 1
    const val NETWORK_DENIED = 2
    const val APP_FILE_DENIED = 4
    const val SAFE_FLAGS = DIFFERENT_UID or NETWORK_DENIED or APP_FILE_DENIED
    // The worker only probes this fixed test sentinel, never a client-provided path or file.
    const val SENTINEL = "portable-worker-isolation-probe"

    // INTERNET is always declared by the designated host APK. Android gives isolated UIDs no
    // permissions of their own, so they must not start the host's settings/playback setup.
    fun hasHostPermissions(context: Context): Boolean =
        context.checkPermission(Manifest.permission.INTERNET, Process.myPid(), Process.myUid()) ==
            PackageManager.PERMISSION_GRANTED
}

package io.github.edfe.keytune.plugins.exec

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Process

/** Probe and fixed-demo IPC only. No installed-package or arbitrary program execution. */
internal object PortablePluginWorkerProtocol {
    const val ACTION_PROBE = "io.github.edfe.keytune.plugins.exec.PROBE_ISOLATION"
    const val PROBE = 1
    const val REPORT = 2
    const val DEMO = 3
    const val DEMO_REPORT = 4
    const val KEY_VIEW = "portable_demo_view"
    const val MAX_DEMO_JSON_BYTES = 4096
    const val VERSION = 1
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

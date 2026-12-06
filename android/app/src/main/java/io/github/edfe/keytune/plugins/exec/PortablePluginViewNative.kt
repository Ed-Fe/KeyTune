package io.github.edfe.keytune.plugins.exec

/** QuickJS entry points only invoked inside the isolated service. */
internal object PortablePluginViewNative {
    init {
        System.loadLibrary("keytune_portable_demo")
    }

    @JvmStatic
    external fun evaluateView(source: ByteArray, input: ByteArray): ByteArray?
}

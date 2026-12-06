package io.github.edfe.keytune.plugins.exec

/** Fixed compiled-in JS only; never invoked from the host app process. */
internal object PortablePluginDemoNative {
    init {
        System.loadLibrary("keytune_portable_demo")
    }

    @JvmStatic
    external fun evaluateFixture(): ByteArray?
}

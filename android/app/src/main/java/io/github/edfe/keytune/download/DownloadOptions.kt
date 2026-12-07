package io.github.edfe.keytune.download

enum class DownloadKind { AUDIO, VIDEO }

enum class DownloadAudioQuality(val extension: String?, val bitrateKbps: Int = 192) {
    ORIGINAL(null), M4A("m4a"),
    MP3_128("mp3", 128), MP3_192("mp3", 192), MP3_256("mp3", 256), MP3_320("mp3", 320),
    FLAC("flac"),
}

/** As escolhas do download (Android): 0 preserva a taxa ou procura a melhor resolução. */
data class DownloadOptions(
    val kind: DownloadKind = DownloadKind.AUDIO,
    val audioQuality: DownloadAudioQuality = DownloadAudioQuality.ORIGINAL,
    val videoHeight: Int = 0,
    val sampleRate: Int = 0,
    /** Árvore escolhida pelo seletor de pastas; null usa Music/KeyTune ou Download/KeyTune. */
    val folderUri: String? = null,
    val numberPlaylist: Boolean = true,
    val filenameTemplate: String? = null,
) {
    val effectiveSampleRate: Int
        get() = if (audioQuality in setOf(DownloadAudioQuality.ORIGINAL, DownloadAudioQuality.M4A)) 0 else sampleRate
}

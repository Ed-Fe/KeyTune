package io.github.edfe.keytune.keytube

/** The requested resolution is a cap, as on Windows, unless no known stream fits it. */
internal object DownloadVideoChoice {
    data class Candidate<T>(
        val stream: T,
        val height: Int,
        val videoOnly: Boolean,
        val extension: String?,
        val fps: Int,
        val bitrate: Int,
    )

    fun <T> select(candidates: List<Candidate<T>>, height: Int): Candidate<T>? {
        val eligible = if (height > 0) candidates.filter { it.height in 1..height }.ifEmpty { candidates }
            else candidates
        // Same height: prefer a ready-to-save stream. Otherwise prefer MP4 for broad playback.
        return eligible.maxWithOrNull(compareBy({ it.height }, { !it.videoOnly }, { it.extension == "mp4" }, { it.fps }, { it.bitrate }))
    }
}

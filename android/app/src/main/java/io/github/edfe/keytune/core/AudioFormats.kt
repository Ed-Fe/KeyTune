package io.github.edfe.keytune.core

/**
 * A escolha do áudio de um vídeo do YouTube entre os formatos que o InnerTube devolve, como no
 * Windows: só áudio, com link direto, a faixa original do vídeo (não uma dublagem) e a maior
 * taxa. O volume "estável" (DRC) só entra se não houver outro.
 */
object AudioFormats {
    data class Candidate(
        val itag: Int,
        val mimeType: String,
        val bitrate: Int,
        val url: String?,
        /** Se o formato é da faixa principal do vídeo; `null` quando o vídeo tem uma faixa só. */
        val isDefaultTrack: Boolean? = null,
        val isDrc: Boolean = false,
        val contentLength: Long? = null,
    )

    fun pick(formats: List<Candidate>): Candidate? {
        val audio = formats.filter { it.mimeType.startsWith("audio/") && !it.url.isNullOrEmpty() }
        if (audio.isEmpty()) return null
        val main = audio.filter { it.isDefaultTrack == true }.ifEmpty { audio.filter { it.isDefaultTrack != false } }
            .ifEmpty { audio }
        val plain = main.filter { !it.isDrc }.ifEmpty { main }
        return plain.maxByOrNull { it.bitrate }
    }
}

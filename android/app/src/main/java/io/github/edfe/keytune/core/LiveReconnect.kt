package io.github.edfe.keytune.core

/**
 * A reconexão de uma transmissão ao vivo (rádio ou live do YouTube) que caiu, como o
 * `LIVE_RECONNECT_DELAYS_MS` do KeyTune para Windows: três tentativas, depois de 2, 5 e
 * 10 segundos. A primeira espera curta resolve um soluço; as outras dão tempo a uma queda
 * de verdade antes de desistir.
 */
object LiveReconnect {
    val DELAYS_MS: List<Long> = listOf(2_000L, 5_000L, 10_000L)

    /** A espera antes da tentativa de número [attempt] (a partir de 0), ou null: acabaram as tentativas. */
    fun delayFor(attempt: Int): Long? = if (attempt < 0) null else DELAYS_MS.getOrNull(attempt)

    /**
     * Se o erro do player é de rede ou de leitura (a faixa 2000 dos códigos do Media3), ou a
     * live que ficou para trás da janela ao vivo: os que uma nova tentativa pode resolver.
     * Arquivo inexistente, sem permissão e HTTP sem criptografia não se resolvem tentando de novo.
     */
    fun isRecoverable(errorCode: Int): Boolean =
        errorCode == BEHIND_LIVE_WINDOW || (errorCode in IO_FIRST..IO_LAST && errorCode !in PERMANENT)

    // Os mesmos números de androidx.media3.common.PlaybackException (o núcleo não depende do Media3).
    private const val BEHIND_LIVE_WINDOW = 1002
    private const val IO_FIRST = 2000
    private const val IO_LAST = 2999
    /** ERROR_CODE_IO_FILE_NOT_FOUND, IO_NO_PERMISSION e IO_CLEARTEXT_NOT_PERMITTED. */
    private val PERMANENT = setOf(2005, 2006, 2007)
}

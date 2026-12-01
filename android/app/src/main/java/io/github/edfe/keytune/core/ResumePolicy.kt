package io.github.edfe.keytune.core

/**
 * Quando lembrar onde a mídia parou: só mídias longas (podcasts, audiolivros,
 * aulas), e não no comecinho nem no finalzinho, que é onde a pessoa quer recomeçar.
 */
object ResumePolicy {
    const val MIN_DURATION_MS = 10 * 60 * 1000L
    const val EDGE_MS = 30 * 1000L

    const val MIN_MINUTES = 1
    const val MAX_MINUTES = 240
    const val DEFAULT_MINUTES = 10
    const val MIN_EDGE_SECONDS = 5
    const val MAX_EDGE_SECONDS = 300
    const val DEFAULT_EDGE_SECONDS = 30

    fun shouldRemember(positionMs: Long, durationMs: Long): Boolean =
        shouldRemember(positionMs, durationMs, MIN_DURATION_MS, EDGE_MS)

    /** Com a duração mínima e a margem das Preferências, como no Windows. */
    fun shouldRemember(positionMs: Long, durationMs: Long, minDurationMs: Long, edgeMs: Long): Boolean {
        if (durationMs < minDurationMs) return false
        return positionMs >= edgeMs && durationMs - positionMs > edgeMs
    }

    /** Ao abrir de novo, volta uns segundos para a pessoa se situar. */
    fun resumePosition(savedMs: Long): Long = (savedMs - 3_000L).coerceAtLeast(0L)
}

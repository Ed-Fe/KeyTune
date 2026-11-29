package io.github.edfe.keytune.core

/**
 * Quando lembrar onde a mídia parou: só mídias longas (podcasts, audiolivros,
 * aulas), e não no comecinho nem no finalzinho, que é onde a pessoa quer recomeçar.
 */
object ResumePolicy {
    const val MIN_DURATION_MS = 10 * 60 * 1000L
    const val EDGE_MS = 30 * 1000L

    fun shouldRemember(positionMs: Long, durationMs: Long): Boolean {
        if (durationMs < MIN_DURATION_MS) return false
        return positionMs >= EDGE_MS && durationMs - positionMs > EDGE_MS
    }

    /** Ao abrir de novo, volta uns segundos para a pessoa se situar. */
    fun resumePosition(savedMs: Long): Long = (savedMs - 3_000L).coerceAtLeast(0L)
}

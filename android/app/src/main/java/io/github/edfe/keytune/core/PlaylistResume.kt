package io.github.edfe.keytune.core

/**
 * Onde uma playlist parou: a faixa ([mediaId], o mesmo id do item no player, e [index], a
 * posição dela na fila quando tocava) e o ponto dentro dela. Como cada aba do Windows
 * (current_index e last_position_ms), cada playlist guarda a faixa e a posição em que parou.
 */
data class PlaylistResumePoint(val mediaId: String, val index: Int, val positionMs: Long)

object PlaylistResume {
    /**
     * Quanto a posição precisa andar para valer gravar de novo enquanto toca. O arquivo é
     * regravado na thread principal, então não vale a cada 10 s; pausa, parada e troca de faixa
     * gravam na hora.
     */
    const val MIN_STEP_MS = 30_000L

    /**
     * Em que faixa de [mediaIds] (os ids dos itens da playlist, na ordem dela) recomeçar: a da
     * posição guardada, se ainda é a mesma mídia; senão a primeira com o mesmo id (a playlist
     * mudou de ordem); null quando a faixa saiu da playlist.
     */
    fun startIndex(point: PlaylistResumePoint, mediaIds: List<String>): Int? {
        if (mediaIds.getOrNull(point.index) == point.mediaId) return point.index
        return mediaIds.indexOf(point.mediaId).takeIf { it >= 0 }
    }

    /**
     * Se [next] merece ser gravado no lugar de [previous]: outra faixa sempre; a mesma, só
     * depois de andar [MIN_STEP_MS], a não ser que [force] (pausa, parada, fim do serviço).
     */
    fun shouldSave(previous: PlaylistResumePoint?, next: PlaylistResumePoint, force: Boolean): Boolean {
        if (previous == null) return true
        if (previous == next) return false
        if (previous.mediaId != next.mediaId || previous.index != next.index) return true
        return force || kotlin.math.abs(next.positionMs - previous.positionMs) >= MIN_STEP_MS
    }
}

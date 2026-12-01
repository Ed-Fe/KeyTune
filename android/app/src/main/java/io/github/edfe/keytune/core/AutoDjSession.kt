package io.github.edfe.keytune.core

/**
 * A conta da sessão AutoDJ de uma playlist ("Tocar com AutoDJ"), como no KeyTune para
 * Windows: a playlist não muda; a fila recebe a faixa de onde a sessão começa e até
 * [PREPARED_AHEAD] seguintes, e o AutoDJ escolhe entre elas a melhor próxima. A cada troca
 * de faixa, a fila ganha as que faltam para ter [PREPARED_AHEAD] de novo, até a playlist
 * acabar. O player fica no serviço; aqui só a ordem do que ainda não foi para a fila.
 */
class AutoDjSessionPool<T>(source: List<T>, seedIndex: Int) {
    /** A faixa de onde a sessão começa: a escolhida, ou a primeira da playlist. */
    val seed: T
    private val remaining = ArrayDeque<T>()

    /** Com a preparação pausada, a fila não ganha faixas novas. */
    var paused = false

    init {
        require(source.isNotEmpty()) { "source" }
        val start = if (seedIndex in source.indices) seedIndex else 0
        seed = source[start]
        // Depois da escolhida vêm as seguintes e, no fim, as que estavam antes dela.
        remaining.addAll(source.subList(start + 1, source.size))
        remaining.addAll(source.subList(0, start))
    }

    /** Quantas da playlist ainda não foram para a fila. */
    val remainingCount: Int get() = remaining.size

    /** As que ainda não foram para a fila, na ordem em que vão. */
    fun remaining(): List<T> = remaining.toList()

    /** As que a fila deve ganhar, tendo [ahead] depois da atual; nada com a preparação pausada. */
    fun topUp(ahead: Int): List<T> {
        if (paused) return emptyList()
        val wanted = (PREPARED_AHEAD - ahead).coerceAtLeast(0)
        return buildList { repeat(minOf(wanted, remaining.size)) { add(remaining.removeFirst()) } }
    }

    /**
     * Trocar a próxima, como no Windows: [next] sai da fila e volta para o fim da
     * playlist, e outra entra no lugar. `false` quando não há outra para pôr.
     */
    fun replaceNext(next: T): Boolean {
        val alternatives = remaining.filter { it != next }
        if (alternatives.isEmpty()) return false
        remaining.clear()
        remaining.addAll(alternatives)
        remaining.addLast(next)
        return true
    }

    /**
     * Recalcular a sequência: as [prepared] (as que estavam depois da atual na fila) voltam
     * para a playlist, depois das que faltavam, sem repetir. `false` quando não sobra nada.
     */
    fun recalculate(prepared: List<T>): Boolean {
        if (prepared.isEmpty() && remaining.isEmpty()) return false
        val combined = LinkedHashSet<T>(remaining).apply { addAll(prepared) }
        remaining.clear()
        remaining.addAll(combined)
        return true
    }

    companion object {
        /** Quantas faixas ficam preparadas depois da atual, como no Windows. */
        const val PREPARED_AHEAD = 5
    }
}

/** Como cada faixa da fila aparece na tela da sessão. */
enum class AutoDjSessionMark { PLAYED, PLAYING, NEXT, PREPARED }

/** Por que a próxima transição é um crossfade comum, nas palavras do Windows. */
enum class AutoDjFallbackReason { LOW_CONFIDENCE, TEMPO, SHORT_BEAT_GRID, NO_ENTRY, TRUNCATED, INCOMPATIBLE }

object AutoDjSessionView {
    fun mark(index: Int, currentIndex: Int): AutoDjSessionMark = when {
        index < currentIndex -> AutoDjSessionMark.PLAYED
        index == currentIndex -> AutoDjSessionMark.PLAYING
        index == currentIndex + 1 -> AutoDjSessionMark.NEXT
        else -> AutoDjSessionMark.PREPARED
    }

    /** O motivo do [AutoDjPlanner] (o texto de [TransitionPlan.reason]). */
    fun fallbackReason(reason: String): AutoDjFallbackReason = when (reason) {
        "confiança insuficiente" -> AutoDjFallbackReason.LOW_CONFIDENCE
        "ajuste de tempo excederia o limite" -> AutoDjFallbackReason.TEMPO
        "grade de batidas insuficiente" -> AutoDjFallbackReason.SHORT_BEAT_GRID
        "ponto de entrada indisponível" -> AutoDjFallbackReason.NO_ENTRY
        "análise limitada pela duração" -> AutoDjFallbackReason.TRUNCATED
        else -> AutoDjFallbackReason.INCOMPATIBLE
    }

    /** O ajuste de tempo da transição em pontos percentuais (1,02 vira +2,0). */
    fun tempoPercent(tempoRatio: Double): Double = Math.round((tempoRatio - 1.0) * 1000) / 10.0
}

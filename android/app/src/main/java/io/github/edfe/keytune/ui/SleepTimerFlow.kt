package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.text.InputType
import io.github.edfe.keytune.R
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SleepTimer

/**
 * A escolha do temporizador, a mesma pela tecla e pelas opções do player: os minutos prontos,
 * ao fim da faixa, um tempo digitado e, com ele contando, cancelar. Quem chama manda o
 * comando ao serviço e decide como a resposta é falada.
 */
object SleepTimerFlow {
    private val MINUTES = listOf(5, 10, 15, 30, 45, 60, 90, 120)

    /**
     * Abre a lista. [set] recebe os minutos (0 pausa ao fim da faixa atual); [cancel] desliga o
     * temporizador; [announce] fala o aviso de um tempo digitado que não vale.
     */
    fun choose(
        context: Context,
        state: Bundle,
        announce: (String) -> Unit,
        cancel: () -> Unit,
        set: (minutes: Int) -> Unit,
    ) {
        val active = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1) > 0 ||
            state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)
        val labels = MINUTES.map { context.getString(R.string.sleep_minutes, it) }.toMutableList()
        labels += context.getString(R.string.sleep_option_end_of_item)
        labels += context.getString(R.string.sleep_option_custom)
        if (active) labels += context.getString(R.string.sleep_option_cancel)
        Dialogs.choose(context, context.getString(R.string.sleep_title), labels) { which ->
            when {
                which < MINUTES.size -> set(MINUTES[which])
                which == MINUTES.size -> set(0)
                which == MINUTES.size + 1 -> askMinutes(context, announce, set)
                else -> cancel()
            }
        }
    }

    private fun askMinutes(context: Context, announce: (String) -> Unit, set: (minutes: Int) -> Unit) {
        Dialogs.askText(
            context,
            context.getString(R.string.sleep_title),
            context.getString(R.string.sleep_custom_label),
            inputType = InputType.TYPE_CLASS_NUMBER,
        ) { text ->
            val minutes = text.toIntOrNull()
            if (minutes == null || minutes !in 1..SleepTimer.MAX_MINUTES) {
                announce(context.getString(R.string.sleep_custom_invalid))
            } else {
                set(minutes)
            }
        }
    }
}

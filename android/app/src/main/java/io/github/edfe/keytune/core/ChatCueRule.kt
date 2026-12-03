package io.github.edfe.keytune.core

/**
 * O som das mensagens que chegaram ao chat ao vivo, como o `messages_sound` do KeyTune para
 * Windows: o da mais importante entre elas. Uma que cita o nome de quem assiste vence; depois,
 * uma paga (Super Chat); senão, o som de mensagem comum.
 */
object ChatCueRule {
    /** O que a regra precisa de cada mensagem: quem escreveu, o texto e se foi paga. */
    data class Message(val author: String, val text: String, val paid: Boolean)

    /** Se [message], escrita por outra pessoa, cita o nome de [viewer] (sem o @ e sem diferença de maiúsculas). */
    fun mentionsViewer(message: Message, viewer: String?): Boolean {
        val name = fold(viewer)
        if (name.isEmpty() || fold(message.author) == name) return false
        return name in message.text.lowercase()
    }

    /** O som de [messages]: menção > paga > mensagem comum. */
    fun cueFor(messages: List<Message>, viewer: String?): Cue = when {
        messages.any { mentionsViewer(it, viewer) } -> Cue.CHAT_MENTION
        messages.any { it.paid } -> Cue.CHAT_PAID
        else -> Cue.CHAT_MESSAGE
    }

    private fun fold(name: String?): String = name.orEmpty().trim().trimStart('@').lowercase()
}

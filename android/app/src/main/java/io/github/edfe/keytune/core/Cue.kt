package io.github.edfe.keytune.core

/**
 * Os sons de aviso, com as chaves dos sons do Windows (`interface_sounds`). A ordem é a da
 * lista "Sons que tocam" das Preferências.
 */
enum class Cue(val key: String) {
    APP_OPENED("app_opened"),
    CHAT_MESSAGE("chat_message"),
    CHAT_MENTION("chat_mention"),
    CHAT_PAID("chat_paid"),
    CHAT_SENT("chat_sent"),
    CHAT_ENDED("chat_ended"),
    NOTIFICATION("notification"),
    LIKE("like"),
    UNLIKE("unlike"),
    SUCCESS("success"),
    FAILURE("failure"),
    LIST_EDGE("list_edge"),
    OPEN("open"),
    BACK("back"),
    LOADING("loading"),
    QUEUE_ADDED("queue_added"),
    QUEUE_REMOVED("queue_removed"),
    SEGMENT_SKIPPED("segment_skipped"),
    DOWNLOAD_DONE("download_done"),
    TIMER_WARNING("timer_warning"),
    QUESTION("question"),
    UPDATE_AVAILABLE("update_available"),
    ;

    companion object {
        const val DEFAULT_VOLUME = 60

        fun fromKey(key: String?): Cue? = entries.firstOrNull { it.key == key }
    }
}

object CueRules {
    /** Se [cue] toca: os sons ligados e ele fora da lista dos desligados. */
    fun shouldPlay(cue: Cue, enabled: Boolean, disabled: Set<String>): Boolean = enabled && cue.key !in disabled

    /** Quanto o volume (0 a 100) multiplica o som: ao quadrado, como o ouvido percebe, igual ao Windows. */
    fun gain(volume: Int): Float {
        val fraction = volume.coerceIn(0, 100) / 100f
        return fraction * fraction
    }

    /** Só as chaves de sons que existem, sem repetir. */
    fun normalizeDisabled(keys: Collection<String>?): Set<String> {
        if (keys == null) return emptySet()
        val known = Cue.entries.map { it.key }.toSet()
        return keys.filter { it in known }.toSet()
    }
}

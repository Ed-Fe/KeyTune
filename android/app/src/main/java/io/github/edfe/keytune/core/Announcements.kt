package io.github.edfe.keytune.core

/**
 * De que tipo é um aviso falado, como as categorias de `announcements.py` no Windows. Cada
 * uma pode ser calada em Preferências, Acessibilidade; [GENERAL] (a resposta direta a um
 * pedido) segue só a chave geral dos anúncios.
 */
enum class AnnounceKind(val key: String) {
    GENERAL(""),
    PLAYBACK("playback"),
    TRACK("track_change"),
    SPEED("speed_pitch"),
    MODES("state"),
    PROGRESS("progress"),
    CONFIRMATIONS("confirmations"),
    ERRORS("errors"),
    CHAPTER("chapters"),
    CHAT_MESSAGES("chat_messages"),
    CHAT_STATUS("chat_status"),
    YT_NOTIFICATIONS("notifications"),
    DOWNLOAD("downloads"),
    /** As etapas e a porcentagem de um download; só no Android. */
    DOWNLOAD_STEPS("download_steps"),
    TIMER("timer"),
    ;

    companion object {
        /** As categorias que aparecem na lista "Avisos que falam", na ordem do Windows. */
        val CATEGORIES: List<AnnounceKind> = entries.filter { it != GENERAL }

        /** O tipo de uma chave salva ou enviada pelo player; uma desconhecida vira [GENERAL]. */
        fun fromKey(key: String?): AnnounceKind = entries.firstOrNull { it != GENERAL && it.key == key } ?: GENERAL
    }
}

object Announcements {
    /** Se o aviso de [kind] fala: com a chave geral ligada e a categoria fora de [disabled]. */
    fun shouldSpeak(kind: AnnounceKind, enabled: Boolean, disabled: Set<String>): Boolean =
        enabled && (kind == AnnounceKind.GENERAL || kind.key !in disabled)

    /** Só as chaves de categorias que existem, sem repetir. */
    fun normalizeDisabled(keys: Collection<String>?): Set<String> {
        if (keys == null) return emptySet()
        val known = AnnounceKind.CATEGORIES.map { it.key }.toSet()
        return keys.filter { it in known }.toSet()
    }
}

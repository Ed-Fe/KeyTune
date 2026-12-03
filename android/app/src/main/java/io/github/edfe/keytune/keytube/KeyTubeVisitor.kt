package io.github.edfe.keytune.keytube

/**
 * O "visitante" que o YouTube dá a quem pede um vídeo (o `visitorData` da resposta). O app do
 * YouTube manda o mesmo em cada pedido; um pedido sem ele parece de robô e leva mais vezes o
 * aviso "confirme que você não é um robô". O caminho rápido ([InnerTubePlayer]) guarda o que
 * chega na resposta e o manda nos próximos pedidos; quando mesmo assim vem o aviso, troca pelo
 * que veio nessa resposta e tenta mais uma vez.
 *
 * Fica só na memória: ao abrir o app de novo, o primeiro pedido ganha um visitante novo.
 */
internal class KeyTubeVisitor {
    @Volatile
    private var value: String? = null

    /** O visitante a mandar no próximo pedido, ou `null` antes do primeiro. */
    fun current(): String? = value

    /** Guarda o visitante que veio numa resposta; um vazio ou estranho fica de fora. */
    fun remember(received: String?) {
        if (isValid(received)) value = received
    }

    /**
     * Com o aviso de robô ao mandar [sent], o visitante que vale a nova tentativa: o que a
     * resposta trouxe ([received]), se for outro. Devolve `null` quando não há outro para tentar.
     */
    fun replace(sent: String?, received: String?): String? {
        if (!isValid(received) || received == sent) {
            // O mesmo visitante de novo não adianta: o próximo pedido começa sem nenhum.
            if (value == sent) value = null
            return null
        }
        value = received
        return received
    }

    companion object {
        /** O visitante é um base64 de URL curto (com `%3D` no fim); nada que quebre o pedido. */
        private val VALID = Regex("""[A-Za-z0-9_\-%=]{8,256}""")

        fun isValid(visitor: String?): Boolean = visitor != null && VALID.matches(visitor)
    }
}

package io.github.edfe.keytune.core

/**
 * As contas do KeyTube guardadas no aparelho, e qual delas está em uso.
 *
 * O KeyTune para Windows usa uma sessão do navegador e escolhe, pelo `X-Goog-AuthUser`,
 * qual das contas Google dessa sessão responde. No Android cada login vira uma sessão
 * guardada, e uma sessão com mais de uma conta Google vira uma conta guardada para cada
 * uma (a mesma sessão, outro [authUser]). Trocar de conta é só mudar a [active].
 *
 * Esta parte não sabe de rede nem de cofre: só monta a lista, para ser testada no JVM.
 */
data class KeyTubeAccounts(
    val accounts: List<Account> = emptyList(),
    val activeId: String? = null,
) {
    data class Account(
        val id: String,
        /** O nome que o YouTube mostra no menu da conta; vazio enquanto não se sabe. */
        val name: String,
        /** Qual das contas Google da sessão responde (`X-Goog-AuthUser`). */
        val authUser: Int,
        val cookie: String,
        /** Se já se perguntou ao YouTube quantas contas a sessão tem. */
        val discovered: Boolean = false,
    )

    val active: Account? get() = accounts.firstOrNull { it.id == activeId } ?: accounts.firstOrNull()

    /** Um login novo: entra como uma conta ainda sem nome e passa a ser a ativa. */
    fun addSession(cookie: String): KeyTubeAccounts {
        val id = nextId()
        return copy(accounts = accounts + Account(id, "", 0, cookie), activeId = id)
    }

    /**
     * Depois de perguntar ao YouTube quais contas a sessão de [sessionId] tem ([found]:
     * índice e nome), troca aquela conta por uma para cada conta Google e ativa a de
     * [chosenAuthUser]. Uma conta que já estava guardada com o mesmo nome é substituída
     * pela nova (é o mesmo login, renovado), sem ficar repetida.
     */
    fun adoptSession(sessionId: String, found: List<Pair<Int, String>>, chosenAuthUser: Int): KeyTubeAccounts {
        val session = accounts.firstOrNull { it.id == sessionId } ?: return this
        if (found.isEmpty()) {
            return copy(accounts = accounts.map { if (it.id == sessionId) it.copy(discovered = true) else it })
        }
        val names = found.map { it.second }.toSet()
        // O que fica: as outras contas, menos as que esta sessão traz de novo.
        val kept = accounts.filter { it.id != sessionId && (it.name.isEmpty() || it.name !in names) }
        var counter = (accounts.mapNotNull { it.id.toIntOrNull() }.maxOrNull() ?: 0)
        val added = found.map { (authUser, name) ->
            val id = if (authUser == session.authUser) session.id else (++counter).toString()
            Account(id, name, authUser, session.cookie, discovered = true)
        }
        val index = accounts.indexOfFirst { it.id == sessionId }.coerceAtMost(kept.size)
        val merged = kept.subList(0, index) + added + kept.subList(index, kept.size)
        val chosen = added.firstOrNull { it.authUser == chosenAuthUser } ?: added.first()
        return copy(accounts = merged, activeId = chosen.id)
    }

    /** Dá nome a uma conta (o nome chega depois do login). */
    fun rename(id: String, name: String): KeyTubeAccounts =
        copy(accounts = accounts.map { if (it.id == id) it.copy(name = name) else it })

    fun switchTo(id: String): KeyTubeAccounts = if (accounts.any { it.id == id }) copy(activeId = id) else this

    /**
     * Tira uma conta. Se era a ativa, passa para a primeira que sobrou. As outras contas da
     * mesma sessão continuam: desconectar uma conta Google não sai das outras.
     */
    fun remove(id: String): KeyTubeAccounts {
        val left = accounts.filter { it.id != id }
        val active = if (activeId == id || activeId == null) left.firstOrNull()?.id else activeId
        return KeyTubeAccounts(left, active)
    }

    /** Se nenhuma outra conta guardada usa o mesmo cookie de [id] (para saber se o login acabou de vez). */
    fun isLastOfSession(id: String): Boolean {
        val cookie = accounts.firstOrNull { it.id == id }?.cookie ?: return true
        return accounts.none { it.id != id && it.cookie == cookie }
    }

    private fun nextId(): String = ((accounts.mapNotNull { it.id.toIntOrNull() }.maxOrNull() ?: 0) + 1).toString()

    companion object {
        /** Quantas contas Google de uma sessão o KeyTune procura, como o Windows. */
        const val MAX_SESSION_ACCOUNTS = 6

        /**
         * Junta o que o YouTube respondeu para cada índice: para no primeiro que não tem
         * sessão ([names] com `null`) e no primeiro que repete o nome do índice 0 (o YouTube
         * responde com a conta principal a um índice que não existe). Nome vazio vira
         * "Conta N" pelo [fallback].
         */
        fun sessionAccounts(names: List<String?>, fallback: (Int) -> String): List<Pair<Int, String>> {
            val result = mutableListOf<Pair<Int, String>>()
            val seen = mutableSetOf<String>()
            for ((index, name) in names.withIndex()) {
                if (name == null) break
                val label = name.ifEmpty { fallback(index + 1) }
                if (index > 0 && name.isNotEmpty() && name in seen) break
                seen += name
                result += index to label
            }
            return result
        }
    }
}

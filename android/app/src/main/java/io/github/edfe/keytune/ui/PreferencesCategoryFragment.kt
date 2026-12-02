package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R

/**
 * Uma tela das Preferências: as linhas são refeitas com os valores de agora a cada mudança.
 * Tudo são linhas comuns, iguais às das outras telas: uma chave diz Ligado ou Desligado, uma
 * escolha mostra o valor atual no detalhe e abre a lista de opções.
 */
abstract class PreferencesCategoryFragment : ListScreen() {
    /** As linhas da tela, com os valores de agora. */
    protected abstract fun rows(): List<Row>

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    protected fun refresh() {
        if (!isViewReady) return
        showRows(rows(), "")
    }

    protected fun heading(id: String, title: String) = Row(id = id, title = title, heading = true)

    /**
     * Uma chave: o toque alterna, e a linha troca sozinha para o TalkBack ler o estado novo.
     * Com [rebuild], a tela é refeita no lugar, porque as linhas que dependem da chave aparecem
     * ou somem; a chave fica na mesma vista, com o foco do TalkBack nela.
     */
    protected fun switchRow(
        id: String,
        title: String,
        detail: String,
        checked: Boolean,
        rebuild: Boolean = false,
        onChange: (Boolean) -> Unit,
    ): Row = Row(
        id = id,
        title = title,
        detail = detail,
        clickLabel = getString(R.string.prefs_switch),
        checked = checked,
        onClick = {
            val now = !checked
            onChange(now)
            if (rebuild) refresh() else replaceRow(switchRow(id, title, detail, now, rebuild, onChange))
        },
    )
}

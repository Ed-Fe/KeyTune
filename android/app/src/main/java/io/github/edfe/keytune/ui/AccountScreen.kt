package io.github.edfe.keytune.ui

import android.view.View

/** Uma tela com conta: o botão Conta aparece no canto direito da barra do alto. */
interface AccountScreen {
    /** O rótulo do botão, que o TalkBack lê: "Conectar conta" ou "Conta: nome". */
    val accountLabel: String

    /** Toque no botão Conta; [anchor] é o próprio botão, para abrir o menu ao lado dele. */
    fun openAccount(anchor: View)
}

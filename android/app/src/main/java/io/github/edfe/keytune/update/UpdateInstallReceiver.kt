package io.github.edfe.keytune.update

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * Recebe a resposta do instalador de pacotes. Fica fechado para outros apps no manifesto,
 * então só a PendingIntent que o [UpdateInstaller] entregou ao sistema chega aqui.
 */
class UpdateInstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != UpdateInstaller.ACTION_STATUS) return
        UpdateInstaller.deliver(context, intent)
    }
}

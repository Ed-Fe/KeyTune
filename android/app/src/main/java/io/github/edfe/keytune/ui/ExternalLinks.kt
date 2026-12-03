package io.github.edfe.keytune.ui

import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.net.Uri
import android.util.Log
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.LinkText

/**
 * Abre um endereço da web fora do KeyTune, no navegador (ou no app que o Android escolher
 * para ele), e avisa pelo TalkBack. Só `http` e `https`: um link de outro tipo, vindo de uma
 * descrição de podcast, não abre nada.
 */
object ExternalLinks {
    private const val TAG = "KeyTuneLinks"

    /** Abre [url]; [name] é o que o aviso diz que está abrindo (o nome do link ou o endereço). */
    fun open(context: Context, url: String, name: String = url): Boolean {
        if (!LinkText.isWebAddress(url)) return false
        val main = mainActivity(context)
        return try {
            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE))
            main?.announce(context.getString(R.string.about_opening, name))
            true
        } catch (exc: Exception) {
            // Sem navegador (ActivityNotFoundException) ou um app que recusa abrir (SecurityException).
            Log.w(TAG, "No app opens $url", exc)
            main?.announce(context.getString(R.string.about_open_failed))
            false
        }
    }

    /** A tela do KeyTune por trás de [context], que pode ser o tema de uma caixa de diálogo. */
    private fun mainActivity(context: Context): MainActivity? {
        var current: Context? = context
        while (current != null) {
            if (current is MainActivity) return current
            current = (current as? ContextWrapper)?.baseContext
        }
        return null
    }
}

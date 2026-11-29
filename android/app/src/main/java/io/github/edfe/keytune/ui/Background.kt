package io.github.edfe.keytune.ui

import android.util.Log
import androidx.fragment.app.Fragment
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Roda [work] fora da thread principal (pastas, rede) e entrega o resultado na tela,
 * se ela ainda estiver aberta. Erros chegam em [onError].
 */
fun <T> Fragment.background(
    work: () -> T,
    onError: (Exception) -> Unit = {},
    onResult: (T) -> Unit,
): Job = viewLifecycleOwner.lifecycleScope.launch {
    val result = try {
        withContext(Dispatchers.IO) { work() }
    } catch (exc: Exception) {
        if (exc is kotlinx.coroutines.CancellationException) throw exc
        Log.w("KeyTuneUi", "Background work failed", exc)
        onError(exc)
        return@launch
    }
    onResult(result)
}

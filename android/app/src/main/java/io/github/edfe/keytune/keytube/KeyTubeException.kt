package io.github.edfe.keytune.keytube

import android.content.Context
import io.github.edfe.keytune.R
import java.io.IOException

/** Um erro do KeyTube com o motivo que a tela explica. */
class KeyTubeException(val reason: Reason, cause: Throwable? = null) : IOException(reason.name, cause) {
    enum class Reason { NETWORK, BOT_CHECK, UNAVAILABLE, LIVE, NO_AUDIO, SIGNED_OUT, FAILED, DOWNLOAD_FORMAT }

    companion object {
        /** O motivo de [error], olhando a cadeia de causas (o player embrulha o erro). */
        fun reasonOf(error: Throwable?): Reason? {
            var current = error
            var depth = 0
            while (current != null && depth < 8) {
                if (current is KeyTubeException) return current.reason
                current = current.cause
                depth++
            }
            return null
        }

        fun message(context: Context, error: Throwable?): String = message(context, reasonOf(error) ?: Reason.FAILED)

        fun message(context: Context, reason: Reason): String = context.getString(
            when (reason) {
                Reason.NETWORK -> R.string.keytube_error_network
                Reason.BOT_CHECK -> R.string.keytube_error_bot
                Reason.UNAVAILABLE -> R.string.keytube_error_unavailable
                Reason.LIVE -> R.string.keytube_error_live
                Reason.NO_AUDIO -> R.string.keytube_error_no_audio
                Reason.DOWNLOAD_FORMAT -> R.string.download_error_stream_unsupported
                Reason.SIGNED_OUT -> R.string.keytube_error_signed_out
                Reason.FAILED -> R.string.keytube_error_failed
            },
        )
    }
}

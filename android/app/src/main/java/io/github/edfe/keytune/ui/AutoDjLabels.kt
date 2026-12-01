package io.github.edfe.keytune.ui

import android.content.Context
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AutoDj

/** Os nomes do AutoDJ que as Preferências e o AutoDJ de cada playlist mostram, como no Windows. */
object AutoDjLabels {
    fun profile(context: Context, profile: String): String = context.getString(
        when (profile) {
            AutoDj.PARTY -> R.string.autodj_profile_party
            AutoDj.ELECTRONIC -> R.string.autodj_profile_electronic
            else -> R.string.autodj_profile_smooth
        },
    )

    fun beats(context: Context, beats: Int): String = context.getString(R.string.autodj_beats_count, beats)
}

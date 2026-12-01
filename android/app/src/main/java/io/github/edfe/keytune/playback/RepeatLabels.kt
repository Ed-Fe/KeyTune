package io.github.edfe.keytune.playback

import androidx.annotation.StringRes
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.RepeatModes

/** O nome de cada modo de repetição, o mesmo do `REPEAT_MODE_LABELS` do Windows. */
@StringRes
fun repeatLabel(mode: Int): Int = when (mode) {
    RepeatModes.ONE -> R.string.repeat_one
    RepeatModes.ALL -> R.string.repeat_all
    RepeatModes.STOP -> R.string.repeat_stop
    else -> R.string.repeat_off
}

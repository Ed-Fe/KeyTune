package io.github.edfe.keytune.download

import android.content.Context
import io.github.edfe.keytune.R

/** What a download is doing now, in the order it happens. */
enum class DownloadStep { PREPARING, DOWNLOADING, DOWNLOADING_AUDIO, EXTRACTING, CONVERTING, MERGING, REPACKING }

/**
 * Which percentages of one download are worth speaking: 25, 50 and 75, never twice and never on
 * top of each other. A download that jumps past several says only the last one, and a short one
 * may say none at all, since its end is announced right after.
 */
internal class DownloadMilestones(private var lastAt: Long, private val gapMs: Long = 3_000L) {
    private var spoken = 0

    fun next(percent: Int, now: Long): Int? {
        val reached = (percent / 25 * 25).coerceAtMost(75)
        if (reached <= spoken || percent >= 100 || now - lastAt < gapMs) return null
        spoken = reached
        lastAt = now
        return reached
    }
}

/** The step in words, with the percentage when it is known: for the notification and the bar on screen. */
internal fun MediaDownloads.Status.stepText(context: Context): String {
    val text = when (step) {
        DownloadStep.PREPARING -> context.getString(R.string.download_step_preparing)
        DownloadStep.DOWNLOADING -> context.getString(R.string.download_step_downloading)
        DownloadStep.DOWNLOADING_AUDIO -> context.getString(R.string.download_step_audio)
        DownloadStep.EXTRACTING -> context.getString(R.string.download_step_extracting)
        DownloadStep.CONVERTING -> context.getString(R.string.download_step_converting, format)
        DownloadStep.REPACKING -> context.getString(R.string.download_step_repacking)
        DownloadStep.MERGING -> context.getString(R.string.download_step_merging)
    }
    return percent?.let { context.getString(R.string.download_step_percent, text, it) } ?: text
}

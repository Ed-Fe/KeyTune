package io.github.edfe.keytune.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.TrackGroup
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(UnstableApi::class)
class LocalAudioTracksTest {
    private val video = group("video", MimeTypes.VIDEO_H264)
    private val original = group("original", MimeTypes.AUDIO_AAC, selected = true)
    private val dubbed = group("dubbed", MimeTypes.AUDIO_AAC)
    private val unsupported = group("unsupported", MimeTypes.AUDIO_AAC, support = C.FORMAT_UNSUPPORTED_SUBTYPE)
    private val subtitle = group("subtitle", MimeTypes.TEXT_VTT)

    @Test
    fun keepsOnlySupportedAudioFromTheVideoAndMarksTheSelectedTrack() {
        val choices = LocalAudioTracks.choicesOf(Tracks(listOf(video, original, dubbed, unsupported, subtitle)))
        assertEquals(listOf("original", "dubbed"), choices.map { it.group.id })
        assertEquals(listOf(true, false), choices.map { it.selected })
    }

    @Test
    fun audioOnlyDoesNotOfferTheVideoAudioMenu() {
        assertTrue(LocalAudioTracks.choicesOf(Tracks(listOf(original, dubbed))).isEmpty())
    }

    @Test
    fun allSupportedIndexesInAnAudioGroupRemainSelectable() {
        val audio = TrackGroup(
            "two",
            Format.Builder().setSampleMimeType(MimeTypes.AUDIO_AAC).setLabel("Um").build(),
            Format.Builder().setSampleMimeType(MimeTypes.AUDIO_AAC).setLabel("Dois").build(),
        )
        val options = Tracks.Group(audio, false, intArrayOf(C.FORMAT_HANDLED, C.FORMAT_HANDLED), booleanArrayOf(false, true))
        val choices = LocalAudioTracks.choicesOf(Tracks(listOf(video, options)))
        assertEquals(listOf(0, 1), choices.map { it.index })
        assertEquals(listOf(false, true), choices.map { it.selected })
    }

    private fun group(id: String, mimeType: String, support: Int = C.FORMAT_HANDLED, selected: Boolean = false): Tracks.Group =
        Tracks.Group(
            TrackGroup(id, Format.Builder().setSampleMimeType(mimeType).build()),
            false,
            intArrayOf(support),
            booleanArrayOf(selected),
        )
}

package io.github.edfe.keytune.playback

import android.content.Context
import android.os.Bundle
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.TrackGroup
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import io.github.edfe.keytune.R
import java.util.Locale

/** Escolhe o áudio do arquivo atual sem reconstruir a fila, preparar de novo ou buscar um ponto. */
@OptIn(UnstableApi::class)
internal class LocalAudioTracks(private val context: Context) {
    private var mediaId: String? = null
    private var mediaIndex = C.INDEX_UNSET
    private var choices: List<Choice> = emptyList()
    private var selectedIndex = -1
    private var revision = 0
    private var overrideApplied = false

    fun itemChanged(player: Player) {
        mediaId = null
        mediaIndex = C.INDEX_UNSET
        choices = emptyList()
        selectedIndex = -1
        revision++
        if (overrideApplied) {
            overrideApplied = false
            player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
                .clearOverridesOfType(C.TRACK_TYPE_AUDIO)
                .build()
        }
    }

    /** Chamado após o lote de eventos, quando o item e seu catálogo já concordam. */
    fun refresh(player: Player): Boolean {
        val item = player.currentMediaItem
        val uri = item?.localConfiguration?.uri
        val local = uri?.scheme?.lowercase().let { it == "content" || it == "file" }
        val now = if (local) choicesOf(player.currentTracks) else emptyList()
        val id = item?.mediaId.takeIf { now.isNotEmpty() }
        val index = if (id == null) C.INDEX_UNSET else player.currentMediaItemIndex
        val changed = id != mediaId || index != mediaIndex || now.map(Choice::key) != choices.map(Choice::key)
        val selected = now.indexOfFirst(Choice::selected)
        val selectionChanged = selected != selectedIndex
        if (changed) revision++
        choices = now
        mediaId = id
        mediaIndex = index
        selectedIndex = selected
        return changed || selectionChanged
    }

    fun putState(extras: Bundle) {
        val id = mediaId ?: return
        if (choices.size < 2) return
        extras.putString(PlaybackCommands.EXTRA_AUDIO_TRACK_MEDIA, id)
        extras.putInt(PlaybackCommands.EXTRA_AUDIO_TRACK_REVISION, revision)
        extras.putStringArray(PlaybackCommands.EXTRA_AUDIO_TRACK_LABELS, choices.mapIndexed(::label).toTypedArray())
        extras.putInt(PlaybackCommands.EXTRA_AUDIO_TRACK_SELECTED, selectedIndex)
    }

    fun select(player: Player, expectedRevision: Int, index: Int): String {
        refresh(player)
        if (expectedRevision != revision || choices.size < 2 || index !in choices.indices) {
            return context.getString(R.string.audio_track_unavailable)
        }
        val choice = choices[index]
        val current = player.trackSelectionParameters
        val next = current.buildUpon()
            .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, false)
            .setOverrideForType(TrackSelectionOverride(choice.group, choice.index))
            .build()
        overrideApplied = true
        if (current != next) player.trackSelectionParameters = next
        return context.getString(R.string.audio_track_selected, label(index, choice))
    }

    private fun label(index: Int, choice: Choice): String {
        val format = choice.group.getFormat(choice.index)
        val locale = context.resources.configuration.locales[0]
        val language = format.language.orEmpty().trim().replace('_', '-')
            .takeUnless { it.isEmpty() || it.equals("und", ignoreCase = true) }
            ?.let { Locale.forLanguageTag(it).getDisplayLanguage(locale).ifBlank { it } }
            .orEmpty()
        val description = listOf(format.label.orEmpty().trim(), language)
            .filter(String::isNotEmpty)
            .distinctBy { it.lowercase(locale) }
            .joinToString(", ")
        return if (description.isEmpty()) context.getString(R.string.audio_track_number, index + 1)
        else context.getString(R.string.audio_track_description, index + 1, description)
    }

    internal data class Choice(val group: TrackGroup, val index: Int, val selected: Boolean) {
        fun key() = group to index
    }

    companion object {
        internal fun choicesOf(tracks: Tracks): List<Choice> {
            if (tracks.groups.none { it.type == C.TRACK_TYPE_VIDEO }) return emptyList()
            return buildList {
                tracks.groups.filter { it.type == C.TRACK_TYPE_AUDIO }.forEach { group ->
                    for (index in 0 until group.length) {
                        if (group.isTrackSupported(index)) {
                            add(Choice(group.mediaTrackGroup, index, group.isTrackSelected(index)))
                        }
                    }
                }
            }
        }
    }
}

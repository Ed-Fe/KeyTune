package io.github.edfe.keytune.ui

import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.M3uEntry

/** Pergunta em que playlist pôr os itens; a primeira opção cria uma playlist nova. */
object PlaylistPicker {
    fun add(screen: androidx.fragment.app.Fragment, entries: List<M3uEntry>) {
        if (entries.isEmpty()) return
        val context = screen.requireContext()
        val app = context.applicationContext as KeyTuneApp
        val playlists = app.playlists.all()
        val options = listOf(context.getString(R.string.playlist_new)) + playlists.map { it.name }
        Dialogs.choose(context, context.getString(R.string.add_to_playlist), options) { which ->
            if (which == 0) {
                Dialogs.askText(context, context.getString(R.string.playlist_new), context.getString(R.string.playlist_name)) { name ->
                    val created = app.playlists.create(name, entries)
                    (screen.activity as? MainActivity)?.announce(
                        if (created == null) context.getString(R.string.playlist_save_error)
                        else context.getString(R.string.playlist_added_to, entries.size, name),
                    )
                }
            } else {
                val playlist = playlists[which - 1]
                val saved = app.playlists.save(playlist.copy(entries = playlist.entries + entries))
                (screen.activity as? MainActivity)?.announce(
                    if (saved) context.getString(R.string.playlist_added_to, entries.size, playlist.name)
                    else context.getString(R.string.playlist_save_error),
                )
            }
        }
    }
}

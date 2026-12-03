package io.github.edfe.keytune.ui

import android.net.Uri
import androidx.activity.result.contract.ActivityResultContracts
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PlaylistExport
import io.github.edfe.keytune.data.Playlist
import io.github.edfe.keytune.library.PlaylistFiles

/**
 * Exportar playlists para arquivos M3U8, como o "Salvar playlist" do Windows: uma playlist
 * abre o "Salvar como" do sistema já com o nome dela; todas pedem uma pasta e viram um
 * arquivo cada. Criado no começo da tela, porque os seletores do sistema são registrados ali.
 */
class PlaylistExportFlow(private val screen: Fragment) {
    private var pendingId: String? = null

    private val saveAs = screen.registerForActivityResult(ActivityResultContracts.CreateDocument(PlaylistFiles.OCTET_STREAM)) { document: Uri? ->
        val id = pendingId
        pendingId = null
        if (document == null || id == null) return@registerForActivityResult
        val app = app()
        val playlist = app.playlists.get(id) ?: return@registerForActivityResult announce(screen.getString(R.string.playlist_export_error))
        screen.background(
            work = { PlaylistFiles(app, app.library).exportTo(playlist, document) },
            onError = { announce(screen.getString(R.string.playlist_export_error)) },
        ) {
            announce(screen.getString(R.string.playlist_exported, playlist.name))
        }
    }

    private val pickFolder = screen.registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree: Uri? ->
        if (tree == null) return@registerForActivityResult
        val app = app()
        val playlists = app.playlists.all()
        screen.background(
            work = { PlaylistFiles(app, app.library).exportAll(playlists, tree) },
            onError = { announce(screen.getString(R.string.playlist_export_error)) },
        ) { written ->
            announce(
                if (written == playlists.size) screen.getString(R.string.playlists_exported, written)
                else screen.getString(R.string.playlists_exported_partly, written, playlists.size),
            )
        }
    }

    fun exportOne(playlist: Playlist) {
        pendingId = playlist.id
        saveAs.launch(PlaylistExport.fileName(playlist.name))
    }

    fun exportAll() {
        if (app().playlists.all().isEmpty()) {
            announce(screen.getString(R.string.playlists_empty))
            return
        }
        announce(screen.getString(R.string.playlists_export_pick_folder))
        pickFolder.launch(null)
    }

    private fun app(): KeyTuneApp = screen.requireContext().applicationContext as KeyTuneApp

    private fun announce(text: String) {
        (screen.activity as? MainActivity)?.announce(text)
    }
}

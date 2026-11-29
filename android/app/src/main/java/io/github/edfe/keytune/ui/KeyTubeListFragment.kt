package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.keytube.KeyTubeItem

/**
 * Um álbum, uma playlist, um artista, um canal, uma seção ou uma pasta (um país do Em
 * alta, uma categoria de Moods e gêneros) do KeyTube, aberto por cima da tela anterior.
 * Tocar uma música toca a lista a partir dela.
 */
class KeyTubeListFragment : KeyTubeScreen() {
    private val args: Bundle get() = requireArguments()

    override val screenTitle: String get() = args.getString(ARG_TITLE).orEmpty().ifEmpty { getString(R.string.keytube_title) }

    private val kind: KeyTubeItem.Kind
        get() = runCatching { KeyTubeItem.Kind.valueOf(args.getString(ARG_KIND).orEmpty()) }.getOrDefault(KeyTubeItem.Kind.PLAYLIST)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(screenTitle)
        val shelfKey = args.getString(ARG_SHELF)
        val shown = KeyTubeItem(
            kind = kind,
            title = screenTitle,
            openRef = args.getString(ARG_REF),
            children = shelfKey?.let(KeyTubeShelves::get).orEmpty(),
        )
        if (canPlayContents(shown)) {
            setActions(
                listOf(
                    ScreenAction(getString(R.string.play)) { play(items, 0, shuffled = false) },
                    ScreenAction(getString(R.string.play_shuffled)) { play(items, 0, shuffled = true) },
                    ScreenAction(getString(R.string.add_to_queue)) { enqueue(items) },
                    ScreenAction(getString(R.string.add_to_playlist)) { PlaylistPicker.add(this, entriesOf(items)) },
                ),
            )
        }
        if (shelfKey != null) {
            val children = KeyTubeShelves.get(shelfKey)
            if (children == null) showMessage(getString(R.string.keytube_shelf_gone)) else showLoaded(children, getString(R.string.keytube_empty_list))
            return
        }
        val loader = contentsLoader(shown)
        if (loader == null) {
            showMessage(getString(R.string.keytube_empty_list))
            return
        }
        load(getString(R.string.keytube_empty_list), loader)
    }

    override fun onDestroy() {
        if (isRemoving) args.getString(ARG_SHELF)?.let(KeyTubeShelves::remove)
        super.onDestroy()
    }

    companion object {
        private const val ARG_TITLE = "title"
        private const val ARG_KIND = "kind"
        private const val ARG_REF = "ref"
        private const val ARG_SHELF = "shelf"

        fun create(item: KeyTubeItem) = KeyTubeListFragment().apply {
            arguments = bundleOf(
                ARG_TITLE to item.title,
                ARG_KIND to item.kind.name,
                ARG_REF to item.openRef,
                ARG_SHELF to if (item.kind == KeyTubeItem.Kind.SHELF) KeyTubeShelves.put(item.children) else null,
            )
        }
    }
}

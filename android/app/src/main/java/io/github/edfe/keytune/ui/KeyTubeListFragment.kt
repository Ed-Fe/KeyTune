package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.core.DownloadFilename
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.LinkText
import io.github.edfe.keytune.keytube.ChannelState
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems

/**
 * Um álbum, uma playlist, um artista, um canal, uma seção ou uma pasta (um país do Em
 * alta, uma categoria de Moods e gêneros) do KeyTube, aberto por cima da tela anterior.
 * Tocar uma música toca a lista a partir dela. Aberto de outra lista do KeyTube, é uma
 * pasta como as da biblioteca: a Pasta acima no topo, o caminho no nome da lista, o som
 * de pasta aberta quando chega e o de volta ao sair.
 */
class KeyTubeListFragment : KeyTubeScreen() {
    private val args: Bundle get() = requireArguments()

    override val screenTitle: String get() = args.getString(ARG_TITLE).orEmpty().ifEmpty { getString(R.string.keytube_title) }

    private val kind: KeyTubeItem.Kind
        get() = runCatching { KeyTubeItem.Kind.valueOf(args.getString(ARG_KIND).orEmpty()) }.getOrDefault(KeyTubeItem.Kind.PLAYLIST)

    override fun downloadPosition(index: Int): DownloadFilename.PlaylistPosition? =
        if (kind == KeyTubeItem.Kind.PLAYLIST || kind == KeyTubeItem.Kind.ALBUM) {
            DownloadFilename.PlaylistPosition(screenTitle, index + 1, items.size)
        } else null

    /** O link do canal que esta tela mostra, quando ela é um canal do YouTube. */
    private val channelUrl: String?
        get() = args.getString(ARG_REF)?.takeIf {
            it.startsWith("http") && (kind == KeyTubeItem.Kind.CHANNEL || kind == KeyTubeItem.Kind.ARTIST)
        }

    /** O id `UC...` do canal, guardado depois da primeira vez que se descobre. */
    private var channelId: String? = null

    override fun leadingRows(): List<Row> {
        val up = listOfNotNull(nestedUpRow())
        if (channelUrl == null) return up
        val channel = screenTitle
        return up + buildList {
            add(Row(
                id = "channel-search",
                title = getString(R.string.yt_channel_search),
                clickLabel = getString(R.string.search),
                onClick = { searchChannel(channel) },
            ))
            if (app.keyTubeAccount.isSignedIn) {
                add(Row(
                    id = "channel-subscription",
                    title = getString(R.string.yt_channel_subscription),
                    clickLabel = getString(R.string.keytube_open),
                    onClick = { manageSubscription(channel) },
                ))
            }
            add(Row(
                id = "channel-about",
                title = getString(R.string.yt_channel_about),
                clickLabel = getString(R.string.keytube_open),
                onClick = { showAbout(channel) },
            ))
            add(Row(
                id = "channel-posts",
                title = getString(R.string.yt_channel_posts),
                detail = getString(R.string.library_kind_folder),
                clickLabel = getString(R.string.keytube_open),
                onClick = { channelUrl?.let { main.push(ChannelPostsFragment.create(it, channel, asParent())) } },
            ))
        }
    }

    /** Numa playlist da conta no YouTube Music, cada faixa pode sair dela, como no Windows. */
    override fun extraActions(item: KeyTubeItem): List<RowAction> {
        val ref = args.getString(ARG_REF) ?: return emptyList()
        val shown = KeyTubeItem(kind = kind, title = screenTitle, openRef = ref)
        if (!KeyTubeAccountActions.isOwnPlaylist(shown) || !app.keyTubeAccount.isSignedIn || item.videoId == null) return emptyList()
        return listOf(RowAction(getString(R.string.yt_remove_from_playlist)) {
            background(
                work = { app.keyTubeAccount.removeFromPlaylist(ref, item) },
                onError = { exc ->
                    Cues.play(requireContext(), Cue.FAILURE)
                    announce(getString(R.string.yt_remove_from_playlist_failed) + " " + KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
                },
            ) {
                removeItem(item)
                Cues.play(Cue.SUCCESS)
                announce(getString(R.string.yt_removed_from_playlist, item.title), AnnounceKind.CONFIRMATIONS)
            }
        })
    }

    /** Descobre o id do canal (pelo link, ou perguntando ao YouTube) e faz [then] com ele. */
    private fun withChannelId(then: (String) -> Unit) {
        channelId?.let { then(it); return }
        val url = channelUrl ?: return
        background(
            work = { app.youTubeWeb.channelId(url) ?: throw KeyTubeException(KeyTubeException.Reason.UNAVAILABLE) },
            onError = { exc -> announce(KeyTubeException.message(requireContext(), exc)) },
        ) { id ->
            channelId = id
            then(id)
        }
    }

    private fun searchChannel(channel: String) {
        val url = channelUrl ?: return
        Dialogs.askText(requireContext(), getString(R.string.yt_channel_search_title), getString(R.string.yt_channel_search_label, channel)) { query ->
            announce(getString(R.string.yt_channel_searching, query))
            main.push(
                create(
                    KeyTubeItem(
                        kind = KeyTubeItem.Kind.PLAYLIST,
                        title = getString(R.string.yt_channel_results, query, channel),
                        openRef = KeyTubeItem.CHANNEL_SEARCH_PREFIX + url + "\n" + query,
                    ),
                    asParent(),
                ),
            )
        }
    }

    /**
     * Como no Windows: sem inscrição, pergunta se quer se inscrever; com ela, escolhe o que
     * o sino avisa ou cancela a inscrição.
     */
    private fun manageSubscription(channel: String) {
        withChannelId { id ->
            announce(getString(R.string.yt_subscription_checking, channel), AnnounceKind.PROGRESS)
            background(
                work = { app.youTubeWeb.channelState(id) },
                onError = { exc ->
                    Cues.play(requireContext(), Cue.FAILURE)
                    announce(getString(R.string.yt_subscription_check_failed) + " " + KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
                },
            ) { state ->
                if (!state.subscribed) {
                    Dialogs.confirm(
                        requireContext(),
                        getString(R.string.yt_subscription_title),
                        getString(R.string.yt_subscription_ask, channel),
                        getString(R.string.yt_subscribe),
                    ) {
                        channelChange(channel, { app.youTubeWeb.subscribe(id) }, getString(R.string.yt_subscribed, channel))
                    }
                    return@background
                }
                val bells = listOf(
                    ChannelState.Bell.ALL to R.string.yt_bell_all,
                    ChannelState.Bell.PERSONALIZED to R.string.yt_bell_personalized,
                    ChannelState.Bell.NONE to R.string.yt_bell_none,
                )
                val options = bells.map { getString(it.second) } + getString(R.string.yt_unsubscribe)
                val checked = bells.indexOfFirst { it.first == state.bell }
                Dialogs.choose(requireContext(), getString(R.string.yt_subscription_subscribed, channel), options, checked) { which ->
                    if (which == bells.size) {
                        channelChange(channel, { app.youTubeWeb.unsubscribe(id) }, getString(R.string.yt_unsubscribed, channel))
                    } else {
                        val bell = bells[which]
                        if (bell.first == state.bell) return@choose
                        channelChange(channel, { app.youTubeWeb.setBell(id, bell.first) }, getString(R.string.yt_bell_set, channel, getString(bellLevel(bell.first))))
                    }
                }
            }
        }
    }

    private fun bellLevel(bell: ChannelState.Bell): Int = when (bell) {
        ChannelState.Bell.ALL -> R.string.yt_bell_level_all
        ChannelState.Bell.PERSONALIZED -> R.string.yt_bell_level_personalized
        ChannelState.Bell.NONE -> R.string.yt_bell_level_none
    }

    private fun channelChange(channel: String, work: () -> Unit, done: String) {
        background(
            work = work,
            onError = { exc ->
                Cues.play(requireContext(), Cue.FAILURE)
                announce(getString(R.string.yt_channel_change_failed, channel) + " " + KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
            },
        ) {
            // Como no Windows: o som de sucesso e o aviso das confirmações.
            Cues.play(requireContext(), Cue.SUCCESS)
            announce(done, AnnounceKind.CONFIRMATIONS)
        }
    }

    /** O "Sobre" do canal na caixa de leitura, uma informação por linha, como no Windows. */
    private fun showAbout(channel: String) {
        withChannelId { id ->
            announce(getString(R.string.yt_channel_about_loading))
            background(
                work = { app.youTubeWeb.channelAbout(id) },
                onError = { exc ->
                    Cues.play(requireContext(), Cue.FAILURE)
                    announce(getString(R.string.yt_channel_about_failed) + " " + KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
                },
            ) { about ->
                // Os links do canal ficam sob um cabeçalho, e cada um abre no navegador.
                val lines = buildList {
                    add(ReadingDialog.Line(channel))
                    listOf(about.subscribers, about.videos, about.views).filter { it.isNotEmpty() }
                        .takeIf { it.isNotEmpty() }?.let { add(ReadingDialog.Line(it.joinToString(" · "))) }
                    if (about.joined.isNotEmpty()) add(ReadingDialog.Line(about.joined))
                    if (about.country.isNotEmpty()) add(ReadingDialog.Line(getString(R.string.yt_channel_country, about.country)))
                    addAll(LinkText.paragraphs(about.description).map { ReadingDialog.Line(it) })
                    if (about.links.isNotEmpty()) {
                        add(ReadingDialog.Line(getString(R.string.yt_channel_links), heading = true))
                        addAll(about.links.map { ReadingDialog.Line(it) })
                    }
                    if (about.url.isNotEmpty()) add(ReadingDialog.Line(about.url))
                }
                ReadingDialog.show(requireContext(), getString(R.string.yt_channel_about_title, channel), lines)
            }
        }
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        // Aberta como pasta, o Voltar (e a Pasta acima) a fecha com o som de volta.
        val nested = parentList != null
        setCanGoBack(nested)
        // O som de entrar na pasta toca uma vez só: não ao girar a tela nem depois de entrar na conta.
        openCuePending = nested && savedInstanceState == null
        setHeading(nestedHeading(screenTitle))
        val shelfKey = args.getString(ARG_SHELF)
        val shown = KeyTubeItem(
            kind = kind,
            title = screenTitle,
            openRef = args.getString(ARG_REF),
            children = shelfKey?.let(KeyTubeShelves::get).orEmpty(),
        )
        // Tocar, aleatório, fila, playlist e Baixar tudo quando a lista tem músicas; o Localizar sempre.
        setActions(
            if (canPlayContents(shown)) {
                listOf(
                    ScreenAction(getString(R.string.play)) { play(items, 0, shuffled = false) },
                    ScreenAction(getString(R.string.play_shuffled)) { play(items, 0, shuffled = true) },
                    ScreenAction(getString(R.string.add_to_queue)) { enqueue(items) },
                    ScreenAction(getString(R.string.add_to_playlist)) { PlaylistPicker.add(this, entriesOf(items)) },
                    ScreenAction(getString(R.string.download_all)) {
                        DownloadActions.requestAll(main, items.map(MediaItems::keyTube), screenTitle)
                    },
                    failedDownloadsAction { screenTitle },
                    findAction(),
                )
            } else {
                listOf(findAction())
            },
        )
        if (shelfKey != null) {
            val children = KeyTubeShelves.get(shelfKey)
            if (children == null) {
                showMessage(getString(R.string.keytube_shelf_gone))
            } else {
                showLoaded(children, getString(R.string.keytube_empty_list), focusIndex = if (nested) 0 else null)
                playOpenCue()
            }
            return
        }
        val loader = contentsLoader(shown)
        if (loader == null) {
            showMessage(getString(R.string.keytube_empty_list))
            return
        }
        load(getString(R.string.keytube_empty_list), loader) { playOpenCue() }
    }

    private var openCuePending = false

    private fun playOpenCue() {
        if (!openCuePending) return
        openCuePending = false
        Cues.play(Cue.OPEN)
    }

    override fun onBack() = closeNested()

    override fun onDestroy() {
        if (isRemoving) args.getString(ARG_SHELF)?.let(KeyTubeShelves::remove)
        super.onDestroy()
    }

    companion object {
        private const val ARG_TITLE = "title"
        private const val ARG_KIND = "kind"
        private const val ARG_REF = "ref"
        private const val ARG_SHELF = "shelf"

        /** [parent] é a lista de onde ele foi aberto como pasta; sem ela (um link, o canal do player), é uma tela só. */
        fun create(item: KeyTubeItem, parent: ParentList? = null) = KeyTubeListFragment().apply {
            arguments = bundleOf(
                ARG_TITLE to item.title,
                ARG_KIND to item.kind.name,
                ARG_REF to item.openRef,
                ARG_SHELF to if (item.kind == KeyTubeItem.Kind.SHELF) KeyTubeShelves.put(item.children) else null,
            ).also { bundle -> parent?.putInto(bundle) }
        }
    }
}

package io.github.edfe.keytune.ui

import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.DownloadFilename
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.KeyTubePage
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.Job
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * A base das telas do KeyTube: mostra uma lista de músicas, vídeos, álbuns, playlists e
 * seções, com "Carregar mais" no fim quando o YouTube tem mais. As músicas tocam pelo
 * player do app; o resto abre numa tela por cima.
 */
abstract class KeyTubeScreen : ListScreen() {
    protected var items: List<KeyTubeItem> = emptyList()
        private set
    private var more: (() -> KeyTubePage)? = null
    private var loadJob: Job? = null
    private var emptyText = ""

    /** A conta cuja sessão não valeu e o que refaz a lista depois de entrar de novo. */
    private var signedOutId: String? = null
    private var retry: (() -> Unit)? = null

    /** Tocar uma linha toca a lista inteira a partir dela (playlists) ou só ela (busca). */
    protected open val playsWholeList: Boolean = true

    /** Search/results are standalone items; only real playlists expose a source position. */
    protected open fun downloadPosition(index: Int): DownloadFilename.PlaylistPosition? = null

    /** Se a lista é a das playlists da conta, que dá para excluir do YouTube Music. */
    protected open val ownsPlaylists: Boolean = false

    /**
     * Linhas que vêm antes dos itens, como no Windows: num canal, Buscar neste canal,
     * Inscrição e notificações, Sobre o canal e a pasta Posts.
     */
    protected open fun leadingRows(): List<Row> = emptyList()

    /** Ações a mais de uma música desta lista (Remover desta playlist, por exemplo). */
    protected open fun extraActions(item: KeyTubeItem): List<RowAction> = emptyList()

    /** Monta de novo as linhas, sem mexer no foco (as linhas de cima mudaram). */
    protected fun refreshRows() {
        if (isViewReady && (items.isNotEmpty() || leadingRows().isNotEmpty())) render(focusIndex = null)
    }

    /**
     * Carrega a primeira página; [work] roda fora da thread principal. [notice] é falado
     * antes do resultado (o aviso de que a conta entrou, por exemplo), para que o anúncio
     * da contagem não o apague.
     */
    protected fun load(
        emptyText: String,
        work: () -> KeyTubePage,
        notice: String? = null,
        onLoaded: (KeyTubePage) -> Unit = {},
    ) {
        loadJob?.cancel()
        this.emptyText = emptyText
        items = emptyList()
        more = null
        retry = null
        showWithLeading(getString(R.string.loading))
        loadJob = background(
            work = work,
            onError = { exc ->
                showError(exc, notice)
                if (KeyTubeException.reasonOf(exc) == KeyTubeException.Reason.SIGNED_OUT) {
                    signedOutId = app.keyTubeAccount.activeId
                    retry = { load(emptyText, work, onLoaded = onLoaded) }
                }
            },
        ) { page ->
            items = page.items
            more = page.more
            render(focusIndex = 0)
            announce(listOfNotNull(notice, getString(R.string.keytube_count, items.size)).joinToString(" "))
            onLoaded(page)
        }
    }

    /** Mostra itens que já estão na memória (uma seção da página inicial); [focusIndex] é a linha que recebe o foco. */
    protected fun showLoaded(found: List<KeyTubeItem>, emptyText: String, focusIndex: Int? = null) {
        loadJob?.cancel()
        this.emptyText = emptyText
        items = found
        more = null
        render(focusIndex = focusIndex)
    }

    /** Mostra linhas que não são itens do YouTube (as pastas do início do KeyTube). */
    protected fun showFolders(rows: List<Row>, emptyText: String, focusIndex: Int?) {
        loadJob?.cancel()
        items = emptyList()
        more = null
        showRows(rows, emptyText, focusIndex)
    }

    protected fun showMessage(text: String) {
        loadJob?.cancel()
        items = emptyList()
        more = null
        showRows(emptyList(), text)
    }

    private fun showError(exc: Exception, notice: String? = null) {
        val message = KeyTubeException.message(requireContext(), exc)
        val signedOut = KeyTubeException.reasonOf(exc) == KeyTubeException.Reason.SIGNED_OUT
        showWithLeading(message, if (signedOut) listOf(signInAgainRow()) else emptyList())
        announce(listOfNotNull(notice, message).joinToString(" "))
        onLoadError(exc)
    }

    protected open fun onLoadError(exc: Exception) {}

    private fun signInAgainRow() = Row(
        id = "sign-in-again",
        title = getString(R.string.keytube_sign_in_again),
        clickLabel = getString(R.string.keytube_open),
        onClick = { main.push(KeyTubeLoginFragment()) },
    )

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady && retry != null && app.keyTubeAccount.activeId != signedOutId) reloadAfterSignIn()
    }

    /** Voltou do login com outra sessão: refaz a lista que a sessão vencida não abriu. */
    protected open fun reloadAfterSignIn() {
        retry?.invoke()
    }

    /** Sem itens: as linhas de cima continuam, e [text] vem como uma linha depois delas, antes de [trailing]. */
    private fun showWithLeading(text: String, trailing: List<Row> = emptyList()) {
        val leading = leadingRows()
        if (leading.isEmpty() && trailing.isEmpty()) {
            showRows(emptyList(), text)
        } else {
            showRows(leading + Row(id = "status", title = text) + trailing, text)
        }
    }

    private fun loadMore() {
        val next = more ?: return
        val firstNew = items.size
        more = null
        Cues.play(Cue.LOADING)
        render(focusIndex = null, loading = true)
        loadJob = background(
            work = next,
            onError = { exc ->
                more = next
                render(focusIndex = null)
                announce(KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
            },
        ) { page ->
            items = items + page.items
            more = page.more
            render(focusIndex = firstNew + leadingRows().size)
            announce(getString(R.string.keytube_more_loaded, page.items.size))
        }
    }

    private fun render(focusIndex: Int?, loading: Boolean = false) {
        val rows = (leadingRows() + items.mapIndexed { index, item -> rowFor(item, index) }).toMutableList()
        if (items.isEmpty() && !loading && more == null && rows.isNotEmpty()) rows += Row(id = "status", title = emptyText)
        if (loading) {
            rows += Row(id = "more", title = getString(R.string.loading))
        } else if (more != null) {
            rows += Row(
                id = "more",
                title = getString(R.string.keytube_load_more),
                clickLabel = getString(R.string.keytube_load_more),
                onClick = { loadMore() },
            )
        }
        showRows(rows, emptyText, focusIndex)
    }

    private fun rowFor(item: KeyTubeItem, index: Int): Row {
        val detail = buildList {
            add(kindLabel(item.kind))
            if (item.kind == KeyTubeItem.Kind.SHELF) {
                add(getString(R.string.keytube_shelf_count, item.children.size))
            }
            if (item.subtitle.isNotEmpty()) add(item.subtitle)
            if (item.isLive) add(getString(R.string.live))
            if (item.durationSeconds > 0) add(PositionText.format(item.durationSeconds * 1000))
        }.joinToString(". ")
        if (item.isPlayable) {
            return Row(
                id = "${item.videoId}-$index",
                title = item.title,
                detail = detail,
                clickLabel = getString(if (playsWholeList) R.string.play_from_here else R.string.play),
                onClick = { playFrom(item) },
                actions = MediaItems.keyTube(item)?.let { media ->
                    TrackActions.base(
                        this, media, play = { playFrom(item) }, duration = item.durationSeconds * 1000L,
                        downloadPosition = downloadPosition(index),
                    )
                }.orEmpty() + extraActions(item),
            )
        }
        val canPlayAll = canPlayContents(item)
        return Row(
            id = "${item.openRef ?: item.title}-$index",
            title = item.title,
            detail = detail,
            clickLabel = getString(R.string.keytube_open),
            onClick = { open(item) },
            actions = buildList {
                if (canPlayAll) {
                    add(RowAction(getString(R.string.play)) { withContents(item) { play(it, 0, shuffled = false) } })
                    add(RowAction(getString(R.string.play_shuffled)) { withContents(item) { play(it, 0, shuffled = true) } })
                    add(RowAction(getString(R.string.add_to_queue)) { withContents(item) { enqueue(it) } })
                }
                if (ownsPlaylists && KeyTubeAccountActions.isOwnPlaylist(item) && app.keyTubeAccount.isSignedIn) {
                    add(RowAction(getString(R.string.yt_delete_playlist)) {
                        KeyTubeAccountActions.deletePlaylist(main, item) { removeItem(item) }
                    })
                }
            },
        )
    }

    /** Tira uma linha que deixou de existir (uma playlist excluída), com o foco na seguinte. */
    protected fun removeItem(item: KeyTubeItem) {
        if (!isViewReady) return
        val index = items.indexOf(item)
        if (index < 0) return
        items = items - item
        render(focusIndex = index.coerceAtMost(items.lastIndex).takeIf { it >= 0 }?.plus(leadingRows().size))
    }

    private fun playFrom(item: KeyTubeItem) {
        if (!playsWholeList) {
            play(listOf(item), 0, shuffled = false)
            return
        }
        val playable = items.filter { it.isPlayable }
        play(playable, playable.indexOf(item).coerceAtLeast(0), shuffled = false)
    }

    /** Toca as músicas de [list]; [startIndex] conta só as que tocam. */
    protected fun play(list: List<KeyTubeItem>, startIndex: Int, shuffled: Boolean) {
        val playable = list.filter { it.isPlayable }
        val ordered = if (shuffled) playable.shuffled() else playable
        val media = ordered.mapNotNull(MediaItems::keyTube)
        if (media.isEmpty()) {
            announce(getString(R.string.playlist_nothing_to_play))
            return
        }
        val start = if (shuffled) 0 else startIndex.coerceIn(0, media.lastIndex)
        main.hub.play(media, start)
        announce(getString(R.string.keytube_opening, ordered[start].title))
    }

    protected fun enqueue(list: List<KeyTubeItem>) {
        val media = list.mapNotNull(MediaItems::keyTube)
        if (media.isEmpty()) {
            announce(getString(R.string.playlist_nothing_to_play))
            return
        }
        main.hub.enqueue(media)
        Cues.play(Cue.QUEUE_ADDED)
        announce(getString(R.string.added_count_to_queue, media.size), AnnounceKind.CONFIRMATIONS)
    }

    protected fun entriesOf(list: List<KeyTubeItem>): List<M3uEntry> =
        list.mapNotNull { item -> item.videoId?.let { M3uEntry(YouTubeLinks.watchUrl(it), item.title) } }

    /** Carrega a primeira página de um álbum ou playlist e faz [then] com as faixas. */
    private fun withContents(item: KeyTubeItem, then: (List<KeyTubeItem>) -> Unit) {
        if (item.kind == KeyTubeItem.Kind.SHELF) {
            then(item.children)
            return
        }
        announce(getString(R.string.loading), AnnounceKind.PROGRESS)
        background(
            work = { contentsLoader(item)?.invoke()?.items.orEmpty() },
            onError = { exc -> announce(KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS) },
        ) { found -> then(found) }
    }

    /** Abre o item por cima desta lista, como uma pasta: com a Pasta acima e o caminho até ele. */
    private fun open(item: KeyTubeItem) {
        main.push(KeyTubeListFragment.create(item, asParent()))
    }

    private fun kindLabel(kind: KeyTubeItem.Kind): String = getString(
        when (kind) {
            KeyTubeItem.Kind.SONG -> R.string.keytube_kind_song
            KeyTubeItem.Kind.VIDEO -> R.string.keytube_kind_video
            KeyTubeItem.Kind.ALBUM -> R.string.keytube_kind_album
            KeyTubeItem.Kind.PLAYLIST -> R.string.keytube_kind_playlist
            KeyTubeItem.Kind.ARTIST -> R.string.keytube_kind_artist
            KeyTubeItem.Kind.CHANNEL -> R.string.keytube_kind_channel
            KeyTubeItem.Kind.SHELF -> R.string.keytube_kind_shelf
            KeyTubeItem.Kind.CATEGORY -> R.string.library_kind_folder
        },
    )

    /** O que carrega o conteúdo de um item que se abre: pela conta (browseId) ou sem ela (link). */
    protected fun contentsLoader(item: KeyTubeItem): (() -> KeyTubePage)? {
        val ref = item.openRef ?: return null
        val account = app.keyTubeAccount
        return when {
            ref.startsWith(KeyTubeItem.CHART_PREFIX) -> { { account.charts(ref.removePrefix(KeyTubeItem.CHART_PREFIX)) } }
            ref.startsWith(KeyTubeItem.MOOD_PREFIX) -> { { account.moodPlaylists(ref.removePrefix(KeyTubeItem.MOOD_PREFIX)) } }
            ref.startsWith(KeyTubeItem.CHANNEL_SEARCH_PREFIX) -> {
                val (url, query) = ref.removePrefix(KeyTubeItem.CHANNEL_SEARCH_PREFIX).split('\n', limit = 2).let { it[0] to it.getOrElse(1) { "" } }
                val web = app.youTubeWeb
                val loader: () -> KeyTubePage = {
                    val id = web.channelId(url) ?: throw KeyTubeException(KeyTubeException.Reason.UNAVAILABLE)
                    web.channelSearch(id, query)
                }
                loader
            }
            ref.startsWith("http") && (item.kind == KeyTubeItem.Kind.CHANNEL || item.kind == KeyTubeItem.Kind.ARTIST) ->
                { { KeyTubeExtractor.channel(ref) } }
            ref.startsWith("http") -> { { KeyTubeExtractor.playlist(ref) } }
            else -> { { account.open(ref, item.kind) } }
        }
    }

    /**
     * Se o que o item abre tem músicas para Tocar, Aleatório e Adicionar à fila: não vale
     * para pastas (países, categorias) nem para os artistas do YouTube Music, que abrem em
     * seções. Uma seção vale quando traz alguma música.
     */
    protected fun canPlayContents(item: KeyTubeItem): Boolean = when (item.kind) {
        KeyTubeItem.Kind.CATEGORY -> false
        KeyTubeItem.Kind.ARTIST -> item.openRef?.startsWith("http") == true
        KeyTubeItem.Kind.SHELF -> item.children.any { it.isPlayable }
        else -> true
    }
}

/** As seções da página inicial ficam na memória enquanto a tela delas está aberta. */
object KeyTubeShelves {
    private val shelves = ConcurrentHashMap<String, List<KeyTubeItem>>()

    fun put(items: List<KeyTubeItem>): String = UUID.randomUUID().toString().also { shelves[it] = items }

    fun get(key: String): List<KeyTubeItem>? = shelves[key]

    fun remove(key: String) {
        shelves.remove(key)
    }
}

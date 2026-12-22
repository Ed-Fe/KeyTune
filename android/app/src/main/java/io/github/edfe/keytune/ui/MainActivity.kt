package io.github.edfe.keytune.ui

import android.os.Bundle
import android.text.InputType
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.view.updatePadding
import androidx.fragment.app.Fragment
import androidx.fragment.app.FragmentManager
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.MimeTypes
import androidx.media3.session.MediaController
import androidx.media3.common.Player
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.download.MediaDownloads
import io.github.edfe.keytune.download.stepText
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Announcements
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.StartScreens
import io.github.edfe.keytune.core.WebMediaLink
import io.github.edfe.keytune.databinding.ActivityMainBinding
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.WebMediaStreams
import io.github.edfe.keytune.net.WebPlaylistImport
import io.github.edfe.keytune.update.UpdateInstaller
import io.github.edfe.keytune.plugins.ui.PortablePluginsFragment
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * A janela do app: a barra do alto, a linha de avisos, o conteúdo, o mini player e as
 * abas de baixo. Cada aba é uma tela que fica guardada; as telas de detalhe (uma
 * playlist, os episódios de um podcast) entram por cima e saem com o Voltar. O KeyTube
 * (YouTube Music), o histórico de reprodução, as Preferências e o equalizador abrem pela
 * barra do alto, porque as abas de baixo vão até cinco: os quatro ficam juntos, à direita,
 * em toda a aba, e só nela. O canto esquerdo é só do Voltar, que aparece quando há para onde
 * voltar: um botão que muda de função no mesmo lugar fazia o TalkBack dizer "Equalizador"
 * logo depois do Voltar.
 */
class MainActivity : AppCompatActivity() {
    private lateinit var binding: ActivityMainBinding
    private lateinit var miniActions: MiniPlayerActions
    /** O último destino já enfileirado, mas que ainda não entrou pela transação do FragmentManager. */
    private var pendingScreen: Fragment? = null
    private var openMediaJob: Job? = null
    private val marksChanged: () -> Unit = { hub.controller?.let(::updateMiniPlayer) }
    lateinit var hub: PlayerHub
        private set
    /** As atualizações: a verificação de quando o app abre e a das Preferências. */
    val updates = UpdateFlow(this)
    /** O teclado físico, com as teclas do Windows ([KeyboardShortcuts]). */
    val shortcuts = KeyboardShortcuts(this)

    private val tabs = listOf(
        Tab(R.id.tab_library, "tab_library", StartScreens.LIBRARY) { LibraryFragment() },
        Tab(R.id.tab_playlists, "tab_playlists", StartScreens.PLAYLISTS) { PlaylistsFragment() },
        Tab(R.id.tab_radios, "tab_radios", StartScreens.RADIOS) { RadiosFragment() },
        Tab(R.id.tab_podcasts, "tab_podcasts", StartScreens.PODCASTS) { PodcastsFragment() },
        Tab(R.id.tab_plugins, "tab_plugins", StartScreens.PLUGINS) { PortablePluginsFragment.launcher() },
    )

    /** Uma aba de baixo; [startKey] é o nome dela em "Abrir ao iniciar" ([StartScreens]). */
    private class Tab(val menuId: Int, val tag: String, val startKey: String, val create: () -> Fragment)

    private val connectionListener: (MediaController) -> Unit = { updateMiniPlayer(it) }

    private val miniListener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            updateMiniPlayer(player)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        binding = ActivityMainBinding.inflate(layoutInflater)
        setContentView(binding.root)
        Cues.attach(this)
        hub = PlayerHub(this)
        hub.onNotice = ::announce

        ViewCompat.setOnApplyWindowInsetsListener(binding.root) { view, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            view.updatePadding(left = bars.left, top = bars.top, right = bars.right)
            insets
        }

        binding.toolbar.inflateMenu(R.menu.main)
        // O botão do canto esquerdo: o Voltar, que só aparece quando há para onde voltar.
        binding.toolbar.setNavigationOnClickListener {
            val visible = visibleFragment() as? ListScreen
            if (visible?.goBackWithinScreen() != true && supportFragmentManager.backStackEntryCount > 0) {
                onBackPressedDispatcher.onBackPressed()
            }
        }
        binding.toolbar.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                R.id.action_equalizer -> {
                    rememberReturnAnchor(item.itemId)
                    openEqualizer()
                    true
                }
                R.id.action_keytube -> {
                    rememberReturnAnchor(item.itemId)
                    if (visibleFragment() !is KeyTubeFragment) push(KeyTubeFragment())
                    true
                }
                R.id.action_history -> {
                    rememberReturnAnchor(item.itemId)
                    openHistory()
                    true
                }
                R.id.action_open_media_link -> {
                    Dialogs.askText(this, getString(R.string.open_media_link), getString(R.string.open_media_address),
                        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI) { openMediaLink(it) }
                    true
                }
                R.id.action_settings -> {
                    rememberReturnAnchor(item.itemId)
                    if (!isPreferencesRoot(visibleFragment())) push(PreferencesFragment.newInstance())
                    true
                }
                R.id.action_account -> {
                    val anchor = binding.toolbar.findViewById<android.view.View>(R.id.action_account) ?: binding.toolbar
                    (visibleFragment() as? AccountScreen)?.openAccount(anchor)
                    true
                }
                else -> false
            }
        }

        binding.bottomNav.setOnItemSelectedListener { item -> showTab(item.itemId) }
        binding.bottomNav.setOnItemReselectedListener { showTab(it.itemId) }
        supportFragmentManager.addOnBackStackChangedListener {
            if (pendingScreen?.isAdded != false) pendingScreen = null
            refreshTitle()
            if (supportFragmentManager.backStackEntryCount == 0) focusReturnAnchor()
        }

        // O mini player é o caminho para o player; na tela do player, ele some.
        binding.miniTitle.setOnClickListener {
            rememberReturnAnchor(R.id.miniTitle)
            openPlayer()
        }
        miniActions = MiniPlayerActions(binding.miniTitle, ::performMiniAction)
        binding.miniPlayPause.setOnClickListener {
            hub.run { player -> if (player.mediaItemCount > 0) togglePlayPause(player) }
        }

        if (savedInstanceState == null) {
            // O som de "KeyTune aberto", como no Windows: uma vez quando o app começa, e não
            // quando a janela volta (a tela girou, o app voltou do segundo plano).
            if (!openedCuePlayed) {
                openedCuePlayed = true
                Cues.play(Cue.APP_OPENED)
            }
            openStartScreen()
            if (intent.getBooleanExtra(EXTRA_OPEN_PLAYER, false)) openPlayer()
            if (intent.getBooleanExtra(EXTRA_OPEN_YOUTUBE_NOTIFICATIONS, false)) push(KeyTubeNotificationsFragment.create())
            if (intent.getBooleanExtra(EXTRA_OPEN_DOWNLOADS, false)) openDownloadProgress()
            openLinkFrom(intent)
        } else {
            refreshTitle()
        }
        hub.addPlayerListener(miniListener)
        hub.addConnectionListener(connectionListener)
        updates.scheduleStartupCheck()
    }

    override fun onResume() {
        super.onResume()
        updates.onResume()
        UpdateInstaller.listener = updates::onInstallStatus
    }

    override fun onPause() {
        UpdateInstaller.listener = null
        super.onPause()
    }

    /** Os avisos dos downloads e da cópia com efeitos, falados por esta janela enquanto ela está à vista. */
    private val downloadAnnouncer: (String, AnnounceKind) -> Unit = { text, kind -> announce(text, kind) }

    /**
     * A barra do download de agora, acima do mini player: um item só para o TalkBack, com o
     * título, a etapa e a porcentagem. Não é região viva: quem fala sozinho são os avisos.
     */
    private val downloadBar: (MediaDownloads.Status?) -> Unit = { status ->
        binding.downloadPanel.isVisible = status != null
        if (status != null) {
            val step = status.stepText(this)
            val waiting = when {
                status.items > 0 -> ". " + getString(R.string.download_panel_item, status.item, status.items)
                status.waiting > 0 -> ". " + getString(R.string.download_progress_waiting, status.waiting)
                else -> ""
            }
            val text = "${status.title}\n$step$waiting"
            if (binding.downloadText.text.toString() != text) {
                binding.downloadText.text = text
                binding.downloadPanel.contentDescription = getString(R.string.download_panel, status.title, step + waiting)
            }
            val percent = status.percent
            binding.downloadBar.isIndeterminate = percent == null
            if (percent != null) binding.downloadBar.progress = percent
        }
    }

    override fun onStart() {
        super.onStart()
        val app = application as KeyTuneApp
        app.libraryMarks.addListener(marksChanged)
        hub.connect()
        app.downloads.announcer = downloadAnnouncer
        app.downloads.screenListener = downloadBar
        downloadBar(app.downloads.status)
        EffectCopyRun.announcer = downloadAnnouncer
    }

    override fun onStop() {
        val app = application as KeyTuneApp
        app.libraryMarks.removeListener(marksChanged)
        miniActions.update()
        val downloads = app.downloads
        // Só larga os avisos se ainda são desta janela: outra janela do app pode tê-los pegado.
        if (downloads.announcer === downloadAnnouncer) downloads.announcer = null
        if (downloads.screenListener === downloadBar) downloads.screenListener = null
        if (EffectCopyRun.announcer === downloadAnnouncer) EffectCopyRun.announcer = null
        hub.release()
        super.onStop()
    }

    override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean =
        shortcuts.dispatch(event) || super.dispatchKeyEvent(event)

    /** A notificação do player abre o app já no player; um link do YouTube de outro app abre no KeyTube. */
    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        if (intent.getBooleanExtra(EXTRA_OPEN_PLAYER, false)) openPlayer()
        // O aviso de notificações novas do YouTube abre a tela delas.
        if (intent.getBooleanExtra(EXTRA_OPEN_YOUTUBE_NOTIFICATIONS, false)) push(KeyTubeNotificationsFragment.create())
        if (intent.getBooleanExtra(EXTRA_OPEN_DOWNLOADS, false)) openDownloadProgress()
        openLinkFrom(intent)
    }

    /** A tela de andamento, se há o que mostrar e ela já não é a que está à vista. */
    fun openDownloadProgress() {
        val downloads = (application as KeyTuneApp).downloads
        if (downloads.items.isNotEmpty() && visibleFragment() !is DownloadProgressFragment) push(DownloadProgressFragment())
    }

    /**
     * Um link do YouTube tocado ou compartilhado em outro app, como no Windows: o vídeo toca,
     * a playlist e o canal abrem no KeyTube. Reabrir o app pelos recentes não repete o link.
     */
    private fun openLinkFrom(intent: android.content.Intent?) {
        intent ?: return
        if (intent.flags and android.content.Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        // Um arquivo do aparelho aberto por outro app toca aqui; o resto pode ser link do YouTube.
        if (ExternalFiles.handles(intent)) {
            openMediaJob?.cancel()
            ExternalFiles.open(this, intent)
            return
        }
        val link = KeyTubeLinks.linkOf(intent) ?: return
        openMediaLink(link, fromOtherApp = true)
    }

    private fun openMediaLink(text: String, fromOtherApp: Boolean = false) {
        openMediaJob?.cancel()
        val address = text.trim()
        // Keep the existing routing for YouTube channels, playlists and videos.
        val native = runCatching { YouTubeLinks.target(address) }.getOrNull()
        val link = WebMediaLink.parse(address)
        val explicitlyWeb = address.startsWith("http://", true) || address.startsWith("https://", true)
        if (link == null && (native == null || explicitlyWeb)) {
            announce(getString(R.string.open_media_link_invalid), AnnounceKind.ERRORS)
            return
        }
        if (native != null || link?.let { WebMediaLink.isYouTube(it.host) } == true) {
            KeyTubeLinks.open(this, address, fromOtherApp)
            return
        }
        val source = link ?: return
        if (source.kind == WebMediaLink.Kind.PLAYLIST) {
            openWebPlaylist(source)
            return
        }
        val page = source.kind == WebMediaLink.Kind.PAGE
        if (page) announce(getString(R.string.keytube_opening, source.host))
        openMediaJob = lifecycleScope.launch {
            val result = try {
                if (page) WebMediaStreams.prepare(applicationContext, source.url) else null
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                announce(getString(R.string.web_link_resolution_error, source.host), AnnounceKind.ERRORS)
                return@launch
            }
            val title = result?.title?.takeIf { it.isNotBlank() } ?: source.host
            val hls = source.kind == WebMediaLink.Kind.HLS || result?.primary?.isHls == true
            val video = source.kind in setOf(WebMediaLink.Kind.VIDEO, WebMediaLink.Kind.HLS) ||
                result?.primary?.hasVideo == true
            // Use explicit HLS MIME for extracted pages; other media is sniffed by Media3.
            val item = MediaItems.externalWeb(source.url, title, if (hls) MimeTypes.APPLICATION_M3U8 else null, page, video)
            hub.play(listOf(item), 0)
            announce(getString(R.string.keytube_opening, title))
        }
    }

    private fun openWebPlaylist(source: WebMediaLink.Link) {
        announce(getString(R.string.loading), AnnounceKind.PROGRESS)
        val app = application as KeyTuneApp
        openMediaJob = lifecycleScope.launch {
            try {
                val imported = withContext(Dispatchers.IO) { WebPlaylistImport.load(source) }
                if (imported.hls) {
                    val item = MediaItems.externalWeb(imported.address, imported.name, MimeTypes.APPLICATION_M3U8,
                        needsResolver = false, video = true)
                    hub.play(listOf(item))
                    return@launch
                }
                if (imported.entries.isEmpty()) {
                    announce(getString(R.string.playlist_nothing_to_play), AnnounceKind.ERRORS)
                    return@launch
                }
                val playlist = withContext(Dispatchers.IO) { app.playlists.create(imported.name, imported.entries) }
                    ?: throw java.io.IOException("Unable to save playlist")
                push(PlaylistDetailFragment.create(playlist.id))
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                announce(getString(R.string.playlist_file_error), AnnounceKind.ERRORS)
            }
        }
    }

    /**
     * O que "Abrir ao iniciar" pede, só quando o app começa (não quando a janela é refeita,
     * que volta onde estava): uma aba, ou o KeyTube por cima da Biblioteca. O player e os
     * links de outro app abrem depois, por cima.
     */
    private fun openStartScreen() {
        val settings = (application as io.github.edfe.keytune.KeyTuneApp).settings
        val start = StartScreens.resolve(settings.startScreen, settings.lastTab)
        showTab(tabs.firstOrNull { it.startKey == start }?.menuId ?: R.id.tab_library)
        if (start == StartScreens.KEYTUBE) {
            push(KeyTubeFragment())
            // Já aberto, para o player ou um link que abram em seguida esconderem o KeyTube.
            supportFragmentManager.executePendingTransactions()
        }
    }

    /** Abre o equalizador por cima da tela atual, se ele ainda não está aberto. */
    fun openEqualizer() {
        if (visibleFragment() !is EqualizerFragment) push(EqualizerFragment())
    }

    /** Abre o histórico de reprodução por cima da tela atual, se ele ainda não está aberto. */
    fun openHistory() {
        val visible = visibleFragment()
        if (visible !is SmartListFragment || !visible.isHistory) push(SmartListFragment.create(SmartListFragment.HISTORY))
    }

    private fun isPreferencesRoot(fragment: Fragment?): Boolean =
        fragment is PreferencesFragment && fragment.arguments == null

    /** Abre o player por cima da tela atual, se ele ainda não está aberto. */
    fun openPlayer() {
        if (visibleFragment() !is NowPlayingFragment) push(NowPlayingFragment())
    }

    /**
     * O botão da aba (da barra do alto ou o mini player) que abriu a tela de cima. Ao voltar
     * à aba, o foco volta a ele: o Voltar some com o foco do TalkBack em cima, e sem isso o
     * TalkBack ficava sem lugar na tela. Uma tela aberta por uma linha já devolve o foco a
     * ela ([ListScreen]).
     */
    private var returnAnchor: Int? = null
    /** O foco ainda por voltar ao botão; trocar de aba antes dele o cancela. */
    private var pendingReturnFocus: Runnable? = null

    private fun rememberReturnAnchor(viewId: Int) {
        if (supportFragmentManager.backStackEntryCount == 0) returnAnchor = viewId
    }

    private fun focusReturnAnchor() {
        val anchor = returnAnchor ?: return
        returnAnchor = null
        pendingReturnFocus?.let(binding.root::removeCallbacks)
        val task = Runnable {
            pendingReturnFocus = null
            if (isFinishing || supportFragmentManager.backStackEntryCount != 0) return@Runnable
            val view = findViewById<android.view.View>(anchor)?.takeIf { it.isShown } ?: return@Runnable
            val talkBack = getSystemService(android.view.accessibility.AccessibilityManager::class.java)?.isTouchExplorationEnabled == true
            if (talkBack) {
                view.performAccessibilityAction(androidx.core.view.accessibility.AccessibilityNodeInfoCompat.ACTION_ACCESSIBILITY_FOCUS, null)
            } else if (!view.isInTouchMode) {
                view.requestFocus()
            }
        }
        pendingReturnFocus = task
        binding.root.postDelayed(task, RETURN_FOCUS_DELAY_MS)
    }

    /** Mostra uma aba. Telas de detalhe abertas por cima de outra aba são fechadas. */
    fun showTab(menuId: Int): Boolean {
        val manager = supportFragmentManager
        if (manager.isStateSaved) return false
        // Uma tela pedida no mesmo quadro também faz parte da pilha que a aba vai fechar.
        if (pendingScreen != null) manager.executePendingTransactions()
        // Trocar de aba fecha toda a pilha, inclusive uma conversão coberta por outra tela.
        for (conversion in manager.fragments.asReversed().filterIsInstance<ConversionFragment>()) {
            if (!conversion.isAdded) continue
            val deferred = conversion.confirmCancel {
                if (!manager.isStateSaved && conversion.isAdded) switchTab(menuId)
            }
            if (deferred) return false // Mantém a aba marcada até a confirmação.
        }
        switchTab(menuId)
        return true
    }

    private fun switchTab(menuId: Int) {
        // Trocar de aba não é voltar: o foco fica onde o toque levou.
        returnAnchor = null
        pendingReturnFocus?.let(binding.root::removeCallbacks)
        pendingReturnFocus = null
        val manager = supportFragmentManager
        if (manager.backStackEntryCount > 0) manager.popBackStackImmediate(null, FragmentManager.POP_BACK_STACK_INCLUSIVE)
        val transaction = manager.beginTransaction().setReorderingAllowed(true)
        for (tab in tabs) {
            val existing = manager.findFragmentByTag(tab.tag)
            if (tab.menuId == menuId) {
                if (existing == null) transaction.add(R.id.content, tab.create(), tab.tag) else transaction.show(existing)
            } else if (existing != null) {
                transaction.hide(existing)
            }
        }
        transaction.commitNow()
        // Para "Última aba usada", em Abrir ao iniciar.
        tabs.firstOrNull { it.menuId == menuId }?.let { (application as io.github.edfe.keytune.KeyTuneApp).settings.lastTab = it.startKey }
        // Marca a aba sem passar por selectedItemId: ele chama o ouvinte das abas de novo,
        // e quando showTab vem desse ouvinte a aba ainda não está marcada, o que fazia as
        // duas chamarem uma à outra sem parar até o app fechar.
        binding.bottomNav.menu.findItem(menuId)?.isChecked = true
        refreshTitle()
    }

    /** Abre uma tela de detalhe por cima da atual; o Voltar a fecha. */
    fun push(fragment: Fragment) {
        val manager = supportFragmentManager
        if (manager.isStateSaved) return
        val queued = pendingScreen
        // Dois toques rápidos não empilham Downloads, KeyTube ou outra tela sem argumentos.
        if (queued != null && queued.javaClass == fragment.javaClass && queued.arguments == null && fragment.arguments == null) return
        val current = queued ?: visibleFragment()
        val transaction = manager.beginTransaction().setReorderingAllowed(true)
        current?.let(transaction::hide)
        transaction.add(R.id.content, fragment).addToBackStack(null).commit()
        pendingScreen = fragment
    }

    fun visibleFragment(): Fragment? =
        supportFragmentManager.fragments.lastOrNull { it.isAdded && !it.isHidden && it.id == R.id.content }

    fun refreshTitleNow() = refreshTitle()

    /** Se o Voltar tem para onde ir: uma tela aberta por cima ou uma pasta dentro da aba. */
    private fun canGoBack(): Boolean =
        supportFragmentManager.backStackEntryCount > 0 || (visibleFragment() as? ListScreen)?.handlesBack == true

    /**
     * O botão do canto esquerdo da barra do alto: o Voltar, como no topo de toda tela do
     * Android, quando há para onde voltar (uma tela aberta por cima, uma pasta dentro da
     * aba); sem ele, o canto fica vazio. As telas de lista chamam ao entrar e sair de pastas.
     *
     * O botão nunca vira outra coisa: com o foco do TalkBack nele, trocar o rótulo (Voltar
     * virando Equalizador ao chegar no começo da aba) fazia o TalkBack ler o rótulo novo, como
     * se o toque tivesse aberto o equalizador.
     */
    fun refreshNavigation() {
        if (!::binding.isInitialized) return
        val toolbar = binding.toolbar
        val back = canGoBack()
        val description = getString(R.string.navigate_back)
        if (!back) {
            if (toolbar.navigationIcon != null) toolbar.navigationIcon = null
            return
        }
        if (toolbar.navigationIcon != null && toolbar.navigationContentDescription?.toString() == description) return
        toolbar.setNavigationIcon(R.drawable.ic_back)
        toolbar.navigationContentDescription = description
    }

    private fun refreshTitle() {
        val visible = visibleFragment()
        val title = (visible as? Titled)?.screenTitle ?: getString(R.string.app_name)
        binding.toolbar.title = title
        setTitle(title)
        // A barra do alto não oferece a tela em que já se está; a conta só aparece no
        // KeyTube, no canto direito, com o nome dela no rótulo que o TalkBack lê.
        val menu = binding.toolbar.menu
        // O equalizador, o KeyTube, o histórico e as Preferências ficam só nas abas (no
        // começo delas e dentro das pastas): numa tela aberta por cima (as Preferências, o
        // player, o KeyTube, o histórico), a barra tem o Voltar e o que é da própria tela.
        val onTab = tabs.any { it.tag == visible?.tag }
        menu.findItem(R.id.action_equalizer)?.isVisible = onTab
        menu.findItem(R.id.action_keytube)?.isVisible = onTab && visible !is KeyTubeFragment
        menu.findItem(R.id.action_history)?.isVisible = onTab
        menu.findItem(R.id.action_settings)?.isVisible = onTab && !isPreferencesRoot(visible)
        refreshNavigation()
        hub.controller?.let(::updateMiniPlayer)
        menu.findItem(R.id.action_account)?.let { item ->
            val account = visible as? AccountScreen
            item.isVisible = account != null
            if (account != null) {
                item.title = account.accountLabel
                item.contentDescription = account.accountLabel
            }
        }
    }

    /** Fala uma frase pelo TalkBack (e a mostra na linha de avisos) sem tirar o foco de onde está. */
    fun announce(text: String) = announce(text, AnnounceKind.GENERAL)

    /**
     * O mesmo, para um aviso de uma categoria ([kind]) que a pessoa pode calar em
     * Preferências, Acessibilidade; com os anúncios desligados, nada fala.
     */
    fun announce(text: String, kind: AnnounceKind) {
        if (text.isEmpty()) return
        val settings = (application as io.github.edfe.keytune.KeyTuneApp).settings
        if (!Announcements.shouldSpeak(kind, settings.announcementsEnabled, settings.disabledAnnouncements)) return
        // A linha de avisos é uma região viva educada: dois textos no mesmo quadro, e o
        // TalkBack só leria o último. Os avisos que chegam juntos (na mesma volta da linha
        // principal) são juntados e falados de uma vez, logo depois dela.
        if (pendingAnnouncements.isEmpty()) binding.status.post(speakPending)
        if (text !in pendingAnnouncements) pendingAnnouncements += text
    }

    /** Os avisos que chegaram juntos, à espera de [speakPending]. */
    private val pendingAnnouncements = mutableListOf<String>()

    private val speakPending = Runnable {
        if (pendingAnnouncements.isEmpty()) return@Runnable
        // Um ponto entre os avisos, para o TalkBack fazer a pausa entre eles.
        val text = pendingAnnouncements.singleOrNull()
            ?: pendingAnnouncements.joinToString(". ") { it.trimEnd().removeSuffix(".") }
        pendingAnnouncements.clear()
        val status = binding.status
        if (status.text == text) status.text = ""
        status.text = text
        status.isVisible = true
        // A linha some depois de um tempo, para não ficar um aviso velho no alto de toda tela.
        status.removeCallbacks(hideStatus)
        status.postDelayed(hideStatus, STATUS_SECONDS * 1000L)
    }

    private val hideStatus = Runnable { binding.status.isVisible = false }

    private fun updateMiniPlayer(player: Player) {
        val hasMedia = player.mediaItemCount > 0
        binding.miniPlayer.isVisible = hasMedia && visibleFragment() !is NowPlayingFragment
        if (!hasMedia) {
            miniActions.update()
            return
        }
        val title = MediaItems.label(player.mediaMetadata).ifEmpty { getString(R.string.untitled) }
        binding.miniTitle.text = title
        binding.miniTitle.contentDescription = getString(R.string.mini_player_title, title)
        val playing = player.wantsToPlay
        binding.miniPlayPause.text = getString(if (playing) R.string.pause else R.string.play)
        val item = player.currentMediaItem?.takeIf(LibraryMarkActions::applies)
        val marks = (application as KeyTuneApp).libraryMarks
        miniActions.update(
            playing = playing.takeIf { player.isCommandAvailable(Player.COMMAND_PLAY_PAUSE) },
            previous = canSkipMini(player, previous = true),
            next = canSkipMini(player, previous = false),
            favorite = item?.let { marks.marks.isFavorite(it.mediaId) },
        )
    }

    private fun canSkipMini(player: Player, previous: Boolean): Boolean = if (previous) {
        player.isCommandAvailable(Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM) && player.hasPreviousMediaItem()
    } else {
        player.isCommandAvailable(Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM) && player.hasNextMediaItem()
    }

    private fun performMiniAction(action: MiniPlayerActions.Action): Boolean {
        val player = hub.controller ?: return false
        if (!binding.miniPlayer.isVisible || player.mediaItemCount == 0) return false
        when (action) {
            MiniPlayerActions.Action.PLAY_PAUSE -> {
                if (!player.isCommandAvailable(Player.COMMAND_PLAY_PAUSE)) return false
                togglePlayPause(player)
            }
            MiniPlayerActions.Action.PREVIOUS -> {
                if (!canSkipMini(player, previous = true)) return false
                player.seekToPreviousMediaItem()
            }
            MiniPlayerActions.Action.NEXT -> {
                if (!canSkipMini(player, previous = false)) return false
                player.seekToNextMediaItem()
            }
            MiniPlayerActions.Action.FAVORITE -> {
                val item = player.currentMediaItem?.takeIf(LibraryMarkActions::applies) ?: return false
                announce(LibraryMarkActions.toggleFavorite(this, item))
            }
        }
        return true
    }

    companion object {
        const val EXTRA_OPEN_DOWNLOADS = "io.github.edfe.keytune.OPEN_DOWNLOADS"
        const val EXTRA_OPEN_PLAYER = "io.github.edfe.keytune.OPEN_PLAYER"
        const val EXTRA_OPEN_YOUTUBE_NOTIFICATIONS = "io.github.edfe.keytune.OPEN_YOUTUBE_NOTIFICATIONS"

        /** A espera para a aba aparecer de volta antes de o foco voltar ao botão que abriu a tela. */
        private const val RETURN_FOCUS_DELAY_MS = 250L

        /** Quanto tempo a linha de avisos fica à vista depois do último aviso. */
        private const val STATUS_SECONDS = 8

        /** Se o som de "KeyTune aberto" já tocou neste processo. */
        private var openedCuePlayed = false
    }

    override fun onDestroy() {
        if (::binding.isInitialized) {
            binding.status.removeCallbacks(hideStatus)
            binding.status.removeCallbacks(speakPending)
        }
        hub.removePlayerListener(miniListener)
        hub.removeConnectionListener(connectionListener)
        super.onDestroy()
    }
}

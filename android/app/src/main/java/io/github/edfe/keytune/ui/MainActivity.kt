package io.github.edfe.keytune.ui

import android.os.Bundle
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.view.updatePadding
import androidx.fragment.app.Fragment
import androidx.fragment.app.FragmentManager
import androidx.media3.session.MediaController
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Announcements
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.StartScreens
import io.github.edfe.keytune.databinding.ActivityMainBinding
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.update.UpdateInstaller

/**
 * A janela do app: a barra do alto, a linha de avisos, o conteúdo, o mini player e as
 * abas de baixo. Cada aba é uma tela que fica guardada; as telas de detalhe (uma
 * playlist, os episódios de um podcast) entram por cima e saem com o Voltar. O KeyTube
 * (YouTube Music) e as Preferências abrem pela barra do alto, porque as abas de baixo vão
 * até cinco; o equalizador fica no canto esquerdo dela, o primeiro item que o TalkBack
 * encontra na tela. Dentro de uma pasta de uma aba, onde esse canto é o Voltar, o
 * equalizador passa para o lado do KeyTube e das Preferências: os três ficam juntos em
 * toda a aba, e só nela.
 */
class MainActivity : AppCompatActivity() {
    private lateinit var binding: ActivityMainBinding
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
        // O botão do canto esquerdo: Voltar quando há para onde voltar, e o equalizador nas abas.
        binding.toolbar.setNavigationOnClickListener {
            if (canGoBack()) onBackPressedDispatcher.onBackPressed() else openEqualizer()
        }
        binding.toolbar.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                R.id.action_equalizer -> {
                    openEqualizer()
                    true
                }
                R.id.action_keytube -> {
                    if (visibleFragment() !is KeyTubeFragment) push(KeyTubeFragment())
                    true
                }
                R.id.action_settings -> {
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

        binding.bottomNav.setOnItemSelectedListener { item ->
            showTab(item.itemId)
            true
        }
        binding.bottomNav.setOnItemReselectedListener { showTab(it.itemId) }
        supportFragmentManager.addOnBackStackChangedListener { refreshTitle() }

        // O mini player é o caminho para o player; na tela do player, ele some.
        binding.miniTitle.setOnClickListener { openPlayer() }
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

    /** Os avisos dos downloads, falados por esta janela enquanto ela está à vista. */
    private val downloadAnnouncer: (String, AnnounceKind) -> Unit = { text, kind -> announce(text, kind) }

    override fun onStart() {
        super.onStart()
        hub.connect()
        (application as io.github.edfe.keytune.KeyTuneApp).downloads.announcer = downloadAnnouncer
    }

    override fun onStop() {
        val downloads = (application as io.github.edfe.keytune.KeyTuneApp).downloads
        // Só larga os avisos se ainda são desta janela: outra janela do app pode tê-los pegado.
        if (downloads.announcer === downloadAnnouncer) downloads.announcer = null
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
        openLinkFrom(intent)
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
            ExternalFiles.open(this, intent)
            return
        }
        val link = KeyTubeLinks.linkOf(intent) ?: return
        KeyTubeLinks.open(this, link, fromOtherApp = true)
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

    private fun isPreferencesRoot(fragment: Fragment?): Boolean =
        fragment is PreferencesFragment && fragment.arguments == null

    /** Abre o player por cima da tela atual, se ele ainda não está aberto. */
    fun openPlayer() {
        if (visibleFragment() !is NowPlayingFragment) push(NowPlayingFragment())
    }

    /** Mostra uma aba. Telas de detalhe abertas por cima de outra aba são fechadas. */
    fun showTab(menuId: Int) {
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
        val current = visibleFragment()
        val transaction = manager.beginTransaction().setReorderingAllowed(true)
        current?.let(transaction::hide)
        transaction.add(R.id.content, fragment).addToBackStack(null).commit()
    }

    fun visibleFragment(): Fragment? =
        supportFragmentManager.fragments.lastOrNull { it.isAdded && !it.isHidden && it.id == R.id.content }

    fun refreshTitleNow() = refreshTitle()

    /** Se o Voltar tem para onde ir: uma tela aberta por cima ou uma pasta dentro da aba. */
    private fun canGoBack(): Boolean =
        supportFragmentManager.backStackEntryCount > 0 || (visibleFragment() as? ListScreen)?.handlesBack == true

    /**
     * O botão do canto esquerdo da barra do alto: Voltar, como no topo de toda tela do
     * Android, quando há para onde voltar (uma tela aberta por cima, uma pasta dentro da
     * aba); nas abas, o equalizador. As telas de lista chamam ao entrar e sair de pastas.
     * Numa pasta da aba, o equalizador continua na barra, à direita ([R.id.action_equalizer]).
     */
    fun refreshNavigation() {
        if (!::binding.isInitialized) return
        val toolbar = binding.toolbar
        val back = canGoBack()
        // Numa pasta da aba, o Voltar toma o canto esquerdo e o equalizador vai para a direita,
        // junto do KeyTube e das Preferências; numa tela aberta por cima, nenhum dos três aparece.
        toolbar.menu.findItem(R.id.action_equalizer)?.isVisible = back && supportFragmentManager.backStackEntryCount == 0
        val (icon, label) = if (back) R.drawable.ic_back to R.string.navigate_back else R.drawable.ic_equalizer to R.string.equalizer_title
        val description = getString(label)
        if (toolbar.navigationContentDescription?.toString() == description) return
        toolbar.setNavigationIcon(icon)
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
        // O KeyTube e as Preferências ficam só nas abas: numa tela aberta por cima (as
        // Preferências, o player, o KeyTube), a barra tem o Voltar e o que é da própria tela.
        val onTab = supportFragmentManager.backStackEntryCount == 0
        menu.findItem(R.id.action_keytube)?.isVisible = onTab && visible !is KeyTubeFragment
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
        if (!hasMedia) return
        val title = MediaItems.label(player.mediaMetadata).ifEmpty { getString(R.string.untitled) }
        binding.miniTitle.text = title
        binding.miniTitle.contentDescription = getString(R.string.mini_player_title, title)
        val playing = player.playWhenReady && player.playbackState != Player.STATE_ENDED
        binding.miniPlayPause.text = getString(if (playing) R.string.pause else R.string.play)
    }

    companion object {
        const val EXTRA_OPEN_PLAYER = "io.github.edfe.keytune.OPEN_PLAYER"
        const val EXTRA_OPEN_YOUTUBE_NOTIFICATIONS = "io.github.edfe.keytune.OPEN_YOUTUBE_NOTIFICATIONS"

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

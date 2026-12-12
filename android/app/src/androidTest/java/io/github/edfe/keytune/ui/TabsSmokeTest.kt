package io.github.edfe.keytune.ui

import android.view.View
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.google.android.material.bottomnavigation.BottomNavigationView
import io.github.edfe.keytune.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Abre cada aba como o usuário faz (tocando nela), volta a cada uma, abre as Preferências, o
 * player (que não é mais uma aba), o equalizador, o KeyTube e o login dele, e recria a janela. Se alguma tela fechar o app, o teste falha.
 */
@RunWith(AndroidJUnit4::class)
class TabsSmokeTest {
    private val tabs = listOf(
        R.id.tab_library to LibraryFragment::class.java,
        R.id.tab_playlists to PlaylistsFragment::class.java,
        R.id.tab_radios to RadiosFragment::class.java,
        R.id.tab_podcasts to PodcastsFragment::class.java,
        R.id.tab_plugins to io.github.edfe.keytune.plugins.ui.PortablePluginsFragment::class.java,
    )

    @Test
    fun openDownloadsFromLibraryAndReturn() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val instrumentation = InstrumentationRegistry.getInstrumentation()
            scenario.onActivity { it.findViewById<View>(R.id.tab_library).performClick() }
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity ->
                val library = activity.visibleFragment() as LibraryFragment
                val list = library.requireView().findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                val downloads = (list.adapter as RowAdapter).rows.single { it.id == "library_downloads" }
                assertEquals(activity.getString(R.string.library_open_downloads), downloads.title)
                checkNotNull(downloads.onClick).invoke()
            }
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is DownloadsFragment)
                activity.onBackPressedDispatcher.onBackPressed()
            }
            instrumentation.waitForIdleSync()
            scenario.onActivity { assertTrue(it.visibleFragment() is LibraryFragment) }
        }
    }

    @Test
    fun rapidOpenAndToolbarBackRestoreLibraryShortcuts() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val instrumentation = InstrumentationRegistry.getInstrumentation()
            scenario.onActivity { activity ->
                activity.showTab(R.id.tab_library)
                val library = activity.visibleFragment() as LibraryFragment
                val list = library.requireView().findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                val open = checkNotNull((list.adapter as RowAdapter).rows.single { it.id == "library_downloads" }.onClick)
                open()
                open()
            }
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is DownloadsFragment)
                assertEquals(1, activity.supportFragmentManager.backStackEntryCount)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                val backDescription = activity.getString(R.string.navigate_back)
                val back = (0 until toolbar.childCount).map(toolbar::getChildAt)
                    .single { it is android.widget.ImageButton && it.contentDescription?.toString() == backDescription }
                assertTrue(back.performClick())
            }
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is LibraryFragment)
                assertEquals(0, activity.supportFragmentManager.backStackEntryCount)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertNull(toolbar.navigationIcon)
                assertTrue(toolbar.menu.findItem(R.id.action_settings).isVisible)
                assertTrue(toolbar.menu.findItem(R.id.action_keytube).isVisible)
            }
        }
    }

    @Test
    fun historyButtonOpensTheHistoryOnce() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val instrumentation = InstrumentationRegistry.getInstrumentation()
            scenario.onActivity { activity ->
                activity.showTab(R.id.tab_library)
            }
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity ->
                activity.findViewById<View>(R.id.action_history).performClick()
            }
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity ->
                val visible = activity.visibleFragment()
                assertTrue(visible is SmartListFragment && visible.isHistory)
                assertEquals(1, activity.supportFragmentManager.backStackEntryCount)
                // Já aberto, o histórico não entra de novo por cima (o Ctrl+Shift+H faz o mesmo).
                activity.openHistory()
            }
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity ->
                assertEquals(1, activity.supportFragmentManager.backStackEntryCount)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertTrue(!toolbar.menu.findItem(R.id.action_history).isVisible)
            }
        }
    }

    @Test
    fun changingTabsClosesADetailScreenThatIsStillQueued() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                activity.showTab(R.id.tab_library)
                activity.push(DownloadsFragment())
                activity.showTab(R.id.tab_radios)
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is RadiosFragment)
                assertEquals(0, activity.supportFragmentManager.backStackEntryCount)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertNull(toolbar.navigationIcon)
                assertTrue(toolbar.menu.findItem(R.id.action_keytube).isVisible)
                assertTrue(toolbar.menu.findItem(R.id.action_settings).isVisible)
            }
        }
    }

    @Test
    fun everyTabOpensWithoutClosingTheApp() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            repeat(2) {
                for ((menuId, screen) in tabs) {
                    scenario.onActivity { activity ->
                        activity.findViewById<View>(menuId).performClick()
                    }
                    InstrumentationRegistry.getInstrumentation().waitForIdleSync()
                    scenario.onActivity { activity ->
                        assertEquals(screen, activity.visibleFragment()?.javaClass)
                        val nav = activity.findViewById<BottomNavigationView>(R.id.bottomNav)
                        assertEquals(menuId, nav.selectedItemId)
                    }
                }
            }

            // Tocar de novo na aba atual, abrir as Preferências pela barra do alto e voltar
            // para outra aba. Nas abas, o equalizador fica à direita da barra, com o KeyTube, o
            // histórico e as Preferências, e o canto esquerdo fica vazio; numa tela aberta por
            // cima, ali fica o Voltar, e os quatro somem.
            scenario.onActivity { activity ->
                activity.findViewById<View>(R.id.tab_podcasts).performClick()
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertNull(toolbar.navigationIcon)
                assertTrue(toolbar.menu.findItem(R.id.action_equalizer).isVisible)
                assertTrue(toolbar.menu.findItem(R.id.action_history).isVisible)
                activity.findViewById<View>(R.id.action_settings).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is PreferencesFragment)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertEquals(activity.getString(R.string.navigate_back), toolbar.navigationContentDescription?.toString())
                assertTrue(!toolbar.menu.findItem(R.id.action_settings).isVisible)
                assertTrue(!toolbar.menu.findItem(R.id.action_keytube).isVisible)
                assertTrue(!toolbar.menu.findItem(R.id.action_equalizer).isVisible)
                assertTrue(!toolbar.menu.findItem(R.id.action_history).isVisible)
                // As categorias na ordem das abas do Windows: Geral, Reprodução, Acessibilidade,
                // Biblioteca, KeyTube, Rádios e podcasts, AutoDJ, Plugins, Equalizador e Teclado físico.
                val list = activity.visibleFragment()!!.requireView().findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                assertEquals(listOf("general", "playback", "accessibility", "library", "keytube", "radio_podcasts", "autodj", "plugins", "audio", "shortcuts"), (list.adapter as RowAdapter).rows.map { it.id })
                activity.push(PreferencesFragment.newInstance(PreferencesFragment.AUTODJ))
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                // O AutoDJ começa desligado, como no Windows, e as opções dele só aparecem com ele ligado.
                val list = activity.visibleFragment()!!.requireView().findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                val rows = (list.adapter as RowAdapter).rows
                assertEquals(false, rows.first { it.id == "autodj_enabled" }.checked)
                assertTrue(rows.none { it.id == "autodj_profile" || it.id == "autodj_beats" })
                activity.push(PreferencesFragment.newInstance(PreferencesFragment.PLAYBACK))
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                // O crossfade fica na Reprodução com o nome e o valor padrão do Windows (0 desativa).
                val list = activity.visibleFragment()!!.requireView().findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                val rows = (list.adapter as RowAdapter).rows
                assertEquals(
                    activity.getString(R.string.prefs_crossfade_off, activity.getString(R.string.settings_crossfade_help)),
                    rows.first { it.id == "crossfade" }.detail,
                )
                assertEquals(false, rows.first { it.id == "crossfade_manual" }.checked)
                // A reprodução automática do Windows começa ligada.
                assertEquals(true, rows.first { it.id == "autoplay_next" }.checked)
                activity.findViewById<View>(R.id.tab_playlists).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertEquals(PlaylistsFragment::class.java, activity.visibleFragment()?.javaClass)
                activity.findViewById<View>(R.id.tab_radios).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()

            // Dentro de uma pasta da aba, o Voltar aparece no canto esquerdo e o equalizador
            // continua à direita, junto do KeyTube e das Preferências; ao subir, o Voltar some
            // e nada toma o lugar dele (o botão não muda de função sob o foco do TalkBack).
            scenario.onActivity { activity ->
                val list = activity.visibleFragment()!!.requireView().findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                (list.adapter as RowAdapter).rows.first { it.id.startsWith("FAVORITES|") }.onClick!!.invoke()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertEquals(activity.getString(R.string.navigate_back), toolbar.navigationContentDescription?.toString())
                assertTrue(toolbar.menu.findItem(R.id.action_equalizer).isVisible)
                assertTrue(toolbar.menu.findItem(R.id.action_keytube).isVisible)
                activity.findViewById<View>(R.id.action_equalizer).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is EqualizerFragment)
                activity.onBackPressedDispatcher.onBackPressed()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertEquals(RadiosFragment::class.java, activity.visibleFragment()?.javaClass)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertTrue(toolbar.menu.findItem(R.id.action_equalizer).isVisible)
                activity.onBackPressedDispatcher.onBackPressed()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertNull(toolbar.navigationIcon)
                assertTrue(toolbar.menu.findItem(R.id.action_equalizer).isVisible)
                activity.findViewById<View>(R.id.tab_playlists).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()

            // O player abre por cima da aba (é o mini player que o abre), só com os controles,
            // a fila e Mais opções; a barra de baixo tem as cinco abas.
            scenario.onActivity { activity ->
                val nav = activity.findViewById<BottomNavigationView>(R.id.bottomNav)
                assertEquals(tabs.size, nav.menu.size())
                activity.openPlayer()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is NowPlayingFragment)
                val playerView = activity.visibleFragment()!!.requireView()
                assertNotNull(playerView.findViewById<View>(R.id.moreOptions))
                assertNotNull(playerView.findViewById<View>(R.id.queue))
                assertEquals(View.GONE, activity.findViewById<View>(R.id.miniPlayer).visibility)
                // Abrir de novo não empilha outro player.
                activity.openPlayer()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()

            // Mais opções abre por cima do player, começando pelos modos de reprodução, e sai com o Voltar.
            scenario.onActivity { activity ->
                activity.push(PlayerOptionsFragment())
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is PlayerOptionsFragment)
                val list = activity.visibleFragment()!!.requireView().findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                val ids = (list.adapter as RowAdapter).rows.map { it.id }
                // Sem o player conectado ainda, a lista pode estar vazia (carregando).
                if (ids.isNotEmpty()) {
                    assertEquals("modes_heading", ids.first())
                    assertTrue(ids.containsAll(listOf("speed", "pitch", "repeat", "shuffle", "autoplay_next", "skip_silence", "sleep", "equalizer", "autodj")))
                    // "Salvar cópia com os efeitos atuais" fica logo abaixo do tom.
                    assertEquals("save_copy", ids[ids.indexOf("pitch") + 1])
                }
                activity.onBackPressedDispatcher.onBackPressed()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertEquals(NowPlayingFragment::class.java, activity.visibleFragment()?.javaClass)
            }

            // A tela do equalizador abre por cima do player e sai com o Voltar. As ações do
            // preset ficam todas no botão Ações; com o preset padrão (embutido), Novo e
            // Salvar cópia, sem uma linha Editar à parte.
            scenario.onActivity { activity ->
                activity.push(EqualizerFragment())
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is EqualizerFragment)
                val view = activity.visibleFragment()!!.requireView()
                val rows = (view.findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list).adapter as RowAdapter).rows
                assertTrue(rows.none { it.id == "edit" })
                assertTrue(rows.any { it.id == "preset" })
                val actions = view.findViewById<android.widget.Button>(R.id.actionsButton)
                assertEquals(View.VISIBLE, actions.visibility)
                assertEquals(activity.getString(R.string.screen_actions), actions.text.toString())
                activity.onBackPressedDispatcher.onBackPressed()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertEquals(NowPlayingFragment::class.java, activity.visibleFragment()?.javaClass)
            }

            // O KeyTube abre pela barra do alto, que só o oferece nas abas; o login (a página
            // do Google) abre por cima dele, e os dois saem com o Voltar do alto da tela.
            scenario.onActivity { activity ->
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertTrue(!toolbar.menu.findItem(R.id.action_keytube).isVisible)
                activity.onBackPressedDispatcher.onBackPressed()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertEquals(PlaylistsFragment::class.java, activity.visibleFragment()?.javaClass)
                activity.findViewById<View>(R.id.action_keytube).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            // No KeyTube, a conta fica no canto direito da barra do alto: sem conta, o botão
            // se chama Conectar conta e abre o login.
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is KeyTubeFragment)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                val account = toolbar.menu.findItem(R.id.action_account)
                assertTrue(account.isVisible)
                assertEquals(activity.getString(R.string.keytube_connect), account.title.toString())
                assertTrue(!toolbar.menu.findItem(R.id.action_keytube).isVisible)
                // Sem conta, o início mostra o YouTube (só com a linha de conectar dentro), o
                // YouTube Music, Em alta e Moods e gêneros, e a busca tem Onde buscar ao lado do
                // Tipo, como no Windows.
                val keyTubeView = activity.visibleFragment()!!.requireView()
                val list = keyTubeView.findViewById<androidx.recyclerview.widget.RecyclerView>(R.id.list)
                val rootRows = (list.adapter as RowAdapter).rows
                assertEquals(listOf("YOUTUBE", "MUSIC", "CHARTS", "MOODS"), rootRows.map { it.id })
                rootRows.first().onClick!!.invoke()
                val groupRows = (list.adapter as RowAdapter).rows
                assertEquals(listOf(UP_ROW_ID, "connect-account"), groupRows.map { it.id })
                assertEquals(activity.getString(R.string.keytube_connect_youtube), groupRows[1].title)
                // O Voltar do grupo sobe para o início, pela própria tela.
                activity.onBackPressedDispatcher.onBackPressed()
                assertEquals(rootRows.map { it.id }, (list.adapter as RowAdapter).rows.map { it.id })
                // No YouTube Music, sem a conta, fica o Para você e a linha de conectar no lugar das pastas dela.
                (list.adapter as RowAdapter).rows[1].onClick!!.invoke()
                assertEquals(listOf(UP_ROW_ID, "HOME", "connect-account"), (list.adapter as RowAdapter).rows.map { it.id })
                activity.onBackPressedDispatcher.onBackPressed()
                val source = keyTubeView.findViewById<android.widget.Button>(R.id.searchSource)
                assertEquals(View.VISIBLE, source.visibility)
                assertEquals(
                    activity.getString(R.string.keytube_search_source_button, activity.getString(R.string.keytube_source_music)),
                    source.text.toString(),
                )
                activity.findViewById<View>(R.id.action_account).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            // Sem sessão, Concluir login avisa o que falta e a tela continua aberta.
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is KeyTubeLoginFragment)
                activity.findViewById<View>(R.id.finish).performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is KeyTubeLoginFragment)
                assertEquals(
                    activity.getString(R.string.keytube_sign_in_not_yet),
                    activity.findViewById<android.widget.TextView>(R.id.status).text.toString(),
                )
                activity.onBackPressedDispatcher.onBackPressed()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertTrue(activity.visibleFragment() is KeyTubeFragment)
                // O Voltar do canto esquerdo da barra fecha o KeyTube, como o do aparelho.
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertEquals(activity.getString(R.string.navigate_back), toolbar.navigationContentDescription?.toString())
                val up = (0 until toolbar.childCount).map(toolbar::getChildAt)
                    .first { it is android.widget.ImageButton && it.contentDescription?.toString() == activity.getString(R.string.navigate_back) }
                up.performClick()
            }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                assertEquals(PlaylistsFragment::class.java, activity.visibleFragment()?.javaClass)
                val toolbar = activity.findViewById<androidx.appcompat.widget.Toolbar>(R.id.toolbar)
                assertNull(toolbar.navigationIcon)
            }

            // Girar a tela ou trocar o tema recria a janela com as abas guardadas.
            scenario.recreate()
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity -> assertNotNull(activity.visibleFragment()) }
        }
    }
}

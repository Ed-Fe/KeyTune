package io.github.edfe.keytune.ui

import android.annotation.SuppressLint
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.core.view.ViewCompat
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewFeature
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.databinding.FragmentKeytubeLoginBinding
import io.github.edfe.keytune.keytube.YouTubeMusicAccount

/**
 * Entrar na conta do YouTube Music: a página de login do próprio Google, dentro do app.
 * A senha é digitada na página do Google e o KeyTune não a vê. Quando o navegador chega
 * a uma página do YouTube com a sessão gravada, o app sai da página (para ela não trocar
 * os cookies no meio da leitura), guarda só o cookie da sessão (cifrado), apaga o que
 * ficou no navegador interno e fecha a tela.
 *
 * O Google nem sempre volta para o music.youtube.com (pode parar no www ou no m.youtube.com,
 * e o YouTube Music troca de página sem recarregar). Por isso a tela confere a sessão a cada
 * página e também de tempos em tempos, e tem o botão Concluir login de reserva.
 */
class KeyTubeLoginFragment : Fragment(R.layout.fragment_keytube_login), Titled {
    private var binding: FragmentKeytubeLoginBinding? = null
    private var finished = false

    /** A sessão já existe e a página está sendo trocada por uma em branco, para ler os cookies. */
    private var capturing = false

    override val screenTitle: String get() = getString(R.string.keytube_connect)

    private val main: MainActivity get() = requireActivity() as MainActivity

    @SuppressLint("SetJavaScriptEnabled")
    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        val views = FragmentKeytubeLoginBinding.bind(view)
        binding = views
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)
        views.cancel.setOnClickListener { close() }
        views.finish.setOnClickListener { checkSession(automatic = false) }

        val web = views.web
        val cookies = CookieManager.getInstance()
        cookies.setAcceptCookie(true)
        cookies.setAcceptThirdPartyCookies(web, true)
        web.settings.javaScriptEnabled = true
        web.settings.domStorageEnabled = true
        // O Google recusa logins em navegadores embutidos que se apresentam como tal ("; wv").
        web.settings.userAgentString = web.settings.userAgentString.replace("; wv", "")
        hideRequestedWith(web)
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                // Só as páginas do Google e do YouTube abrem aqui; o resto não carrega.
                return !isAllowedHost(request.url)
            }

            override fun onPageFinished(view: WebView, url: String?) {
                if (capturing && url == BLANK_URL) finishCapture() else checkSession(automatic = true)
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
                // O YouTube Music troca de página sem recarregar: só este aviso chega.
                checkSession(automatic = true)
            }
        }
        if (savedInstanceState == null || web.restoreState(savedInstanceState) == null) {
            web.loadUrl(YouTubeMusicAccount.SIGN_IN_URL)
        }
        view.postDelayed(poll, POLL_MS)
    }

    /**
     * Nem pelo cabeçalho X-Requested-With, que leva o nome do app: sem ele, o Google para de
     * dizer às vezes que "este navegador ou app pode não ser seguro". O WebView novo já não
     * manda o cabeçalho; isto vale para os que ainda mandam. A androidx.webkit marca a
     * constante do recurso como restrita, mas é ela que diz se o WebView sabe fazer isso.
     */
    @SuppressLint("RestrictedApi")
    private fun hideRequestedWith(web: WebView) {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.REQUESTED_WITH_HEADER_ALLOW_LIST)) {
            WebSettingsCompat.setRequestedWithHeaderOriginAllowList(web.settings, emptySet())
        }
    }

    private val poll: Runnable = object : Runnable {
        override fun run() {
            val root = binding?.root ?: return
            if (!checkSession(automatic = true)) root.postDelayed(this, POLL_MS)
        }
    }

    /** Se o aviso da página em branco não chegar, a leitura segue assim mesmo. */
    private val captureTimeout = Runnable { finishCapture() }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        // No meio da leitura a página é a em branco: ao voltar, o login recomeça.
        if (!capturing) binding?.web?.saveState(outState)
    }

    /**
     * Começa a guardar a sessão se ela já está completa. Sozinha ([automatic]), a tela só
     * age quando a página do YouTube terminou de carregar; pelo botão, basta a sessão
     * existir, e se ela ainda não existe o app avisa o que falta. Devolve se o login terminou.
     */
    private fun checkSession(automatic: Boolean): Boolean {
        if (finished) return true
        if (capturing) return false
        val web = binding?.web ?: return false
        if (automatic && (web.progress < 100 || !YouTubeMusicAccount.isYouTubePage(web.url))) return false
        if (!YouTubeMusicAccount.isCompleteSession(browserCookie())) {
            if (!automatic) main.announce(getString(R.string.keytube_sign_in_not_yet))
            return false
        }
        capturing = true
        web.stopLoading()
        web.loadUrl(BLANK_URL)
        web.postDelayed(captureTimeout, CAPTURE_TIMEOUT_MS)
        return false
    }

    private fun browserCookie(): String {
        val cookies = CookieManager.getInstance()
        return YouTubeMusicAccount.mergeCookies(YouTubeMusicAccount.SESSION_ORIGINS.map(cookies::getCookie))
    }

    /** Com a página parada, guarda a sessão e fecha a tela. */
    private fun finishCapture() {
        val web = binding?.web ?: return
        if (finished || !capturing) return
        web.removeCallbacks(captureTimeout)
        capturing = false
        val cookie = browserCookie()
        if (!YouTubeMusicAccount.isCompleteSession(cookie)) {
            // A página apagou a sessão ao sair: volta para o login.
            web.loadUrl(YouTubeMusicAccount.SIGN_IN_URL)
            return
        }
        finished = true
        val app = requireContext().applicationContext as KeyTuneApp
        val saved = app.keyTubeAccount.saveSession(cookie)
        clearBrowserSession()
        // O sucesso é anunciado pela tela do KeyTube, junto com o que ela carrega da conta.
        if (!saved) main.announce(getString(R.string.keytube_sign_in_failed))
        close()
    }

    private fun close() {
        if (isAdded) parentFragmentManager.popBackStack()
    }

    override fun onDestroyView() {
        binding?.root?.removeCallbacks(poll)
        binding?.web?.let { web ->
            web.removeCallbacks(captureTimeout)
            web.stopLoading()
            web.destroy()
        }
        // Saiu sem terminar (Cancelar ou voltar): o que o navegador interno guardou não fica.
        if (!finished) clearBrowserSession()
        binding = null
        super.onDestroyView()
    }

    companion object {
        /** De quanto em quanto tempo a tela confere se a sessão já existe. */
        private const val POLL_MS = 1_500L
        private const val BLANK_URL = "about:blank"
        private const val CAPTURE_TIMEOUT_MS = 3_000L

        private val ALLOWED_SUFFIXES = listOf("google.com", "youtube.com", "gstatic.com", "googleusercontent.com", "google.com.br")

        /** Os domínios do Google de cada país: google.de, google.com.br, google.co.uk. */
        private val GOOGLE_COUNTRY_HOST = Regex("""([a-z0-9-]+\.)*google\.(com\.|co\.)?[a-z]{2}""")

        fun isAllowedHost(uri: Uri): Boolean {
            if (uri.scheme != "https") return false
            val host = uri.host?.lowercase() ?: return false
            return ALLOWED_SUFFIXES.any { host == it || host.endsWith(".$it") } || GOOGLE_COUNTRY_HOST.matches(host)
        }

        /** Apaga os cookies e os dados do navegador interno: a sessão fica só no cofre do app. */
        fun clearBrowserSession() {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
            WebStorage.getInstance().deleteAllData()
        }
    }
}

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
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.databinding.FragmentKeytubeLoginBinding
import io.github.edfe.keytune.keytube.YouTubeMusicAccount

/**
 * Entrar na conta do YouTube Music: a página de login do próprio Google, dentro do app.
 * A senha é digitada na página do Google e o KeyTune não a vê. Quando o Google volta
 * para o YouTube Music, o app guarda só o cookie da sessão (cifrado) e apaga o que
 * ficou no navegador interno.
 */
class KeyTubeLoginFragment : Fragment(R.layout.fragment_keytube_login), Titled {
    private var binding: FragmentKeytubeLoginBinding? = null
    private var finished = false

    override val screenTitle: String get() = getString(R.string.keytube_sign_in)

    private val main: MainActivity get() = requireActivity() as MainActivity

    @SuppressLint("SetJavaScriptEnabled")
    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        val views = FragmentKeytubeLoginBinding.bind(view)
        binding = views
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)
        views.cancel.setOnClickListener { close() }

        val web = views.web
        val cookies = CookieManager.getInstance()
        cookies.setAcceptCookie(true)
        cookies.setAcceptThirdPartyCookies(web, true)
        web.settings.javaScriptEnabled = true
        web.settings.domStorageEnabled = true
        // O Google recusa logins em navegadores embutidos que se apresentam como tal ("; wv").
        web.settings.userAgentString = web.settings.userAgentString.replace("; wv", "")
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                // Só as páginas do Google e do YouTube abrem aqui; o resto não carrega.
                return !isAllowedHost(request.url)
            }

            override fun onPageFinished(view: WebView, url: String?) {
                checkSession(url)
            }
        }
        if (savedInstanceState == null) web.loadUrl(YouTubeMusicAccount.SIGN_IN_URL) else web.restoreState(savedInstanceState)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        binding?.web?.saveState(outState)
    }

    private fun checkSession(url: String?) {
        if (finished || url == null) return
        val host = Uri.parse(url).host.orEmpty()
        if (host != "music.youtube.com") return
        val cookie = CookieManager.getInstance().getCookie(YouTubeMusicAccount.ORIGIN).orEmpty()
        if (YouTubeMusicAccount.sapisid(cookie) == null) return
        finished = true
        val app = requireContext().applicationContext as KeyTuneApp
        val saved = app.keyTubeAccount.saveSession(cookie)
        clearBrowserSession()
        main.announce(getString(if (saved) R.string.keytube_signed_in else R.string.keytube_sign_in_failed))
        close()
    }

    private fun close() {
        if (isAdded) parentFragmentManager.popBackStack()
    }

    override fun onDestroyView() {
        binding?.web?.let { web ->
            web.stopLoading()
            web.destroy()
        }
        binding = null
        super.onDestroyView()
    }

    companion object {
        private val ALLOWED_SUFFIXES = listOf("google.com", "youtube.com", "gstatic.com", "googleusercontent.com", "google.com.br")

        fun isAllowedHost(uri: Uri): Boolean {
            if (uri.scheme != "https") return false
            val host = uri.host?.lowercase() ?: return false
            return ALLOWED_SUFFIXES.any { host == it || host.endsWith(".$it") } || host.matches(Regex("(.+\\.)?google\\.[a-z.]+"))
        }

        /** Apaga os cookies e os dados do navegador interno: a sessão fica só no cofre do app. */
        fun clearBrowserSession() {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
            WebStorage.getInstance().deleteAllData()
        }
    }
}

package io.github.edfe.keytune.keytube

/**
 * O que o player manda junto com o pedido do áudio. O servidor do YouTube confere se o
 * pedido parece vir do mesmo tipo de app que pediu o link (o parâmetro `c=`), então o
 * User-Agent segue esse app. O link também diz até quando vale (`expire=`).
 */
object StreamHeaders {
    const val BROWSER_USER_AGENT = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0"
    private const val ANDROID_USER_AGENT = "com.google.android.youtube/20.10.38 (Linux; U; Android 15; US) gzip"
    private const val ANDROID_VR_USER_AGENT =
        "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip"
    private const val IOS_USER_AGENT = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)"

    private const val FALLBACK_LIFETIME_MS = 5 * 60 * 60 * 1000L

    /** O app do YouTube que pediu o link, em maiúsculas (`ANDROID`, `IOS`, `WEB`...), ou `null`. */
    fun client(url: String): String? = YouTubeLinks.queryValue(url.substringAfter('?', ""), "c")?.uppercase()

    fun forUrl(url: String): Map<String, String> = when (client(url)) {
        "ANDROID", "ANDROID_MUSIC" -> mapOf("User-Agent" to ANDROID_USER_AGENT)
        "ANDROID_VR" -> mapOf("User-Agent" to ANDROID_VR_USER_AGENT)
        "IOS", "IOS_MUSIC" -> mapOf("User-Agent" to IOS_USER_AGENT)
        else -> mapOf(
            "User-Agent" to BROWSER_USER_AGENT,
            "Origin" to "https://www.youtube.com",
            "Referer" to "https://www.youtube.com/",
        )
    }

    /** Até quando o link vale, em milissegundos desde 1970; sem `expire=`, 5 horas a partir de [nowMs]. */
    fun expiresAtMs(url: String, nowMs: Long): Long {
        val seconds = YouTubeLinks.queryValue(url.substringAfter('?', ""), "expire")?.toLongOrNull()
        return if (seconds != null && seconds > 0) seconds * 1000 else nowMs + FALLBACK_LIFETIME_MS
    }
}

package io.github.edfe.keytune.update

import android.util.Log
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.core.UpdateChannels
import io.github.edfe.keytune.core.UpdateChannels.Release
import io.github.edfe.keytune.net.Http
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.security.MessageDigest

/**
 * Procura e baixa atualizações nas releases do GitHub, como `src/player/update/service.py`
 * do Windows: as mesmas releases, os mesmos canais e a mesma conferência do SHA-256. O
 * Android usa o seu próprio arquivo, [APK_NAME], com o `.sha256` dele ao lado.
 */
object Updates {
    const val APK_NAME = "KeyTune-Android.apk"
    const val CHECKSUM_NAME = "$APK_NAME.sha256"
    /** Quanto o app espera depois de abrir para verificar sozinho, como no Windows. */
    const val STARTUP_CHECK_DELAY_MS = 2_000L
    private const val TIMEOUT_MS = 20_000
    private const val ALPHA_RELEASES_PAGE_SIZE = 30
    private const val TAG = "KeyTuneUpdates"
    private const val SIZE_MARGIN_BYTES = 1024L * 1024
    private const val MAX_APK_BYTES = 200L * 1024 * 1024

    /** Um problema que a tela explica; [reason] diz qual. */
    class UpdateException(val reason: Reason, cause: Throwable? = null, val version: String = "") : IOException(reason.name, cause)

    enum class Reason { CHECK_FAILED, NO_APK, DOWNLOAD_FAILED, CHECKSUM_FAILED, CANCELLED }

    data class UpdateInfo(
        val currentVersion: String,
        val latestVersion: String,
        val releaseName: String,
        val pageUrl: String,
        val notes: String,
        val apkName: String,
        val apkUrl: String,
        val apkSizeBytes: Long,
        val checksumUrl: String,
        val prerelease: Boolean,
    )

    /**
     * A atualização do [channel], ou `null` quando o app já está na versão mais nova.
     * [language] escolhe as notas (`en`, `es`); o português fica no corpo da release.
     */
    @Throws(UpdateException::class)
    fun check(channel: String, language: String, currentVersion: String = BuildConfig.VERSION_NAME): UpdateInfo? {
        val normalized = UpdateChannels.normalizeChannel(channel)
        val base = "https://api.github.com/repos/${BuildConfig.UPDATE_REPOSITORY_OWNER}/${BuildConfig.UPDATE_REPOSITORY_NAME}/releases"
        val release: Release? = try {
            if (normalized == UpdateChannels.ALPHA) {
                // Uma alfa só vale com o APK e o .sha256 já enviados: o GitHub mostra a release antes.
                latestAlphaWithApk(base)
            } else {
                // /latest nunca aponta para uma pré-release; mesmo assim o canal estável confere.
                UpdateChannels.pickRelease(listOf(parseRelease(JSONObject(fetchText("$base/latest", JSON)))), normalized)
            }
        } catch (exc: UpdateException) {
            throw exc
        } catch (exc: Exception) {
            Log.w(TAG, "Could not read the releases", exc)
            throw UpdateException(Reason.CHECK_FAILED, exc)
        }
        if (release == null) return null
        if (!UpdateChannels.isNewerVersion(release.version, currentVersion)) return null
        // A versão do Windows pode sair antes da do Android; aí não há o que instalar ainda.
        val apk = release.asset(APK_NAME)?.takeIf { it.url.isNotBlank() } ?: throw UpdateException(Reason.NO_APK, version = release.version)
        val checksum = release.asset(CHECKSUM_NAME)?.takeIf { it.url.isNotBlank() }
            ?: throw UpdateException(Reason.NO_APK, version = release.version)
        return UpdateInfo(
            currentVersion = UpdateChannels.normalizeVersion(currentVersion),
            latestVersion = release.version,
            releaseName = release.name.ifBlank { release.tagName },
            pageUrl = release.pageUrl,
            notes = localizedNotes(release, language).trim(),
            apkName = apk.name,
            apkUrl = apk.url,
            apkSizeBytes = apk.sizeBytes,
            checksumUrl = checksum.url,
            prerelease = release.prerelease || UpdateChannels.isPrereleaseVersion(release.version),
        )
    }

    /**
     * Baixa o APK de [info] para [directory] e confere o SHA-256 antes de entregar o arquivo;
     * um arquivo que não confere é apagado.
     */
    @Throws(UpdateException::class)
    fun download(info: UpdateInfo, directory: File, onProgress: (Long, Long) -> Unit, isCancelled: () -> Boolean): File {
        directory.mkdirs()
        directory.listFiles()?.forEach { it.delete() }
        val target = File(directory, APK_NAME)
        val expected: String? = try {
            UpdateChannels.checksumFrom(fetchText(info.checksumUrl, "text/plain"))
        } catch (exc: Exception) {
            Log.w(TAG, "Could not read the checksum", exc)
            null
        }
        if (expected == null) throw UpdateException(Reason.CHECKSUM_FAILED)
        try {
            // O tamanho que a release informa, com folga; sem ele, um teto que nenhum APK do KeyTune passa.
            val limit = if (info.apkSizeBytes > 0) info.apkSizeBytes + SIZE_MARGIN_BYTES else MAX_APK_BYTES
            Http.download(info.apkUrl, target, TIMEOUT_MS, onProgress, isCancelled, limit)
        } catch (exc: IOException) {
            target.delete()
            throw UpdateException(if (isCancelled()) Reason.CANCELLED else Reason.DOWNLOAD_FAILED, exc)
        }
        if (sha256(target) != expected) {
            target.delete()
            throw UpdateException(Reason.CHECKSUM_FAILED)
        }
        return target
    }

    private fun latestAlphaWithApk(base: String): Release? {
        var page = 1
        while (true) {
            val list = JSONArray(fetchText("$base?per_page=$ALPHA_RELEASES_PAGE_SIZE&page=$page", JSON))
            val releases = (0 until list.length()).mapNotNull { list.optJSONObject(it)?.let(::parseRelease) }
            val release = UpdateChannels.pickRelease(releases, UpdateChannels.ALPHA, ::hasApk)
            if (release != null || list.length() < ALPHA_RELEASES_PAGE_SIZE) return release
            page++
        }
    }

    private fun hasApk(release: Release): Boolean =
        release.asset(APK_NAME)?.url?.isNotBlank() == true &&
            release.asset(CHECKSUM_NAME)?.url?.isNotBlank() == true

    /** As notas em Markdown, como a release as publica; a caixa de atualização as divide em linhas. */
    private fun localizedNotes(release: Release, language: String): String {
        for (name in UpdateChannels.notesAssetNames(language)) {
            val asset = release.asset(name)?.takeIf { it.url.isNotBlank() } ?: continue
            try {
                val text = fetchText(asset.url, "text/plain").trim()
                if (text.isNotEmpty()) return text
            } catch (exc: Exception) {
                Log.w(TAG, "Could not download the release notes $name", exc)
            }
        }
        return release.body
    }

    private fun parseRelease(item: JSONObject): Release {
        val assets = item.optJSONArray("assets") ?: JSONArray()
        return Release(
            tagName = item.text("tag_name"),
            name = item.text("name"),
            draft = item.optBoolean("draft"),
            prerelease = item.optBoolean("prerelease"),
            body = item.text("body"),
            pageUrl = item.text("html_url"),
            assets = (0 until assets.length()).mapNotNull { index ->
                val asset = assets.optJSONObject(index) ?: return@mapNotNull null
                UpdateChannels.Asset(asset.text("name"), asset.text("browser_download_url"), asset.optLong("size"))
            },
        )
    }

    /** O texto de [key]; o `null` do JSON vira texto vazio, e não "null". */
    private fun JSONObject.text(key: String): String = if (isNull(key)) "" else optString(key)

    private fun fetchText(url: String, accept: String): String =
        String(Http.get(url, accept = accept, maxBytes = 2 * 1024 * 1024, timeoutMs = TIMEOUT_MS), Charsets.UTF_8)

    private fun sha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                digest.update(buffer, 0, read)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private const val JSON = "application/vnd.github+json"
}

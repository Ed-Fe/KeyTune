package io.github.edfe.keytune.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AboutDocs
import java.io.IOException

/**
 * O Histórico de mudanças e os Créditos, como em Ajuda no KeyTune para Windows, abertos de
 * Preferências, Geral, Sobre. O texto vem dos mesmos arquivos do Windows (`docs`), que o build
 * põe no APK; aqui ele vira linhas de lista, só para ler. Um link só abre o navegador quando a
 * pessoa toca na linha dele.
 */
class AboutFragment : ListScreen() {
    private val page: String get() = arguments?.getString(ARG_PAGE) ?: CHANGELOG
    private val file: String get() = arguments?.getString(ARG_FILE).orEmpty()

    override val screenTitle: String
        get() = when (page) {
            CREDITS -> getString(R.string.about_credits)
            VERSION -> getString(R.string.about_version_title, AboutDocs.parseChangelogName(file)?.version.orEmpty())
            else -> getString(R.string.about_changelog)
        }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        val context = requireContext().applicationContext
        val language = resources.configuration.locales[0].language
        val page = page
        val file = file
        // O nome da tela no alto, como nas outras listas: sem ele, ficava uma faixa vazia ali.
        setHeading(screenTitle)
        showRows(emptyList(), getString(R.string.loading))
        background(
            work = {
                when (page) {
                    CREDITS -> creditsDoc(context.assets, language)
                    VERSION -> readAsset(context.assets, "$CHANGELOG_DIR/$file")
                    else -> versionsDoc(context.assets, language)
                }
            },
            onError = { showRows(emptyList(), getString(R.string.about_unavailable)) },
        ) { doc -> show(doc) }
    }

    private fun show(doc: Any?) {
        if (!isViewReady) return
        val rows = when (doc) {
            is VersionsDoc -> versionRows(doc)
            is CreditsDoc -> creditRows(doc)
            is String -> noteRows(doc)
            else -> emptyList()
        }
        showRows(rows, getString(R.string.about_unavailable))
    }

    // --- Histórico de mudanças -------------------------------------------------

    private class VersionsDoc(val files: List<Pair<AboutDocs.ChangelogFile, String>>)

    private fun versionsDoc(assets: android.content.res.AssetManager, language: String): VersionsDoc {
        val names = assets.list(CHANGELOG_DIR)?.toList().orEmpty()
        val files = AboutDocs.changelogFiles(names, language)
        return VersionsDoc(files.map { it to AboutDocs.releaseDate(readAsset(assets, "$CHANGELOG_DIR/${it.name}")) })
    }

    /** Uma linha por versão, da mais nova para a mais antiga, com a data no detalhe. */
    private fun versionRows(doc: VersionsDoc): List<Row> = doc.files.map { (entry, date) ->
        Row(
            id = "version_${entry.version}",
            title = getString(R.string.about_version_title, entry.version),
            detail = longDate(date),
            clickLabel = getString(R.string.open),
            onClick = { main.push(newVersion(entry.name)) },
        )
    }

    /** A data do título (2026-11-27) por extenso, no idioma do app. */
    private fun longDate(date: String): String = try {
        java.time.LocalDate.parse(date)
            .format(java.time.format.DateTimeFormatter.ofLocalizedDate(java.time.format.FormatStyle.LONG).withLocale(resources.configuration.locales[0]))
    } catch (exc: java.time.format.DateTimeParseException) {
        date
    }

    /** As notas de uma versão: os grupos (Adicionado, Corrigido) são cabeçalhos, e cada item uma linha. */
    private fun noteRows(markdown: String): List<Row> =
        AboutDocs.changelogLines(markdown).mapIndexed { index, line ->
            Row(id = "line_$index", title = line.text, heading = line.heading)
        }

    // --- Créditos -----------------------------------------------------------------

    private class CreditsDoc(val contributors: List<AboutDocs.Link>)

    private fun creditsDoc(assets: android.content.res.AssetManager, language: String): CreditsDoc {
        val suffix = AboutDocs.languageSuffix(language)
        val names = assets.list(CREDITS_DIR)?.toSet().orEmpty()
        val name = "credits.$suffix.md".takeIf { suffix.isNotEmpty() && it in names } ?: "credits.md"
        val markdown = if (name in names) readAsset(assets, "$CREDITS_DIR/$name") else ""
        return CreditsDoc(AboutDocs.contributors(markdown))
    }

    private fun creditRows(doc: CreditsDoc): List<Row> = buildList {
        add(heading("app_heading", getString(R.string.about_app_heading)))
        add(linkRow("app_license", getString(R.string.about_app_name), license("GPL-3.0"), APP_LICENSE_URL))
        add(heading("libraries_heading", getString(R.string.about_libraries_heading)))
        for (library in LIBRARIES) add(linkRow("lib_${library.name}", library.name, license(library.license), library.url))
        add(heading("services_heading", getString(R.string.about_services_heading)))
        add(linkRow("svc_radio", "Radio Browser", getString(R.string.about_service_radio), "https://www.radio-browser.info/"))
        add(linkRow("svc_lyrics", "LRCLIB", getString(R.string.about_service_lyrics), "https://lrclib.net/"))
        add(linkRow("svc_sponsorblock", "SponsorBlock", getString(R.string.about_service_sponsorblock), "https://sponsor.ajay.app/"))
        add(Row(id = "svc_podcasts", title = getString(R.string.about_service_podcasts_name), detail = getString(R.string.about_service_podcasts)))
        add(heading("sounds_heading", getString(R.string.about_sounds_heading)))
        add(linkRow("snd_mixkit", "Mixkit", getString(R.string.about_sound_autodj), "https://mixkit.co/"))
        add(linkRow("snd_cues", getString(R.string.cues_group), license("CC0"), CUES_LICENSE_URL))
        if (doc.contributors.isNotEmpty()) {
            add(heading("people_heading", getString(R.string.about_people_heading)))
            doc.contributors.forEachIndexed { index, person -> add(linkRow("person_$index", person.name, "", person.url)) }
        }
    }

    private fun license(name: String) = getString(R.string.about_license, name)

    private fun linkRow(id: String, title: String, detail: String, url: String) = Row(
        id = id,
        title = title,
        detail = detail,
        clickLabel = getString(R.string.about_open_link),
        onClick = { openLink(title, url) },
    )

    private fun openLink(name: String, url: String) {
        if (!url.startsWith("https://")) return
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE))
            announce(getString(R.string.about_opening, name))
        } catch (exc: ActivityNotFoundException) {
            announce(getString(R.string.about_open_failed))
        }
    }

    private fun heading(id: String, title: String) = Row(id = id, title = title, heading = true)

    private data class Library(val name: String, val license: String, val url: String)

    companion object {
        private const val ARG_PAGE = "page"
        private const val ARG_FILE = "file"
        private const val CHANGELOG = "changelog"
        private const val VERSION = "version"
        private const val CREDITS = "credits"

        /** As pastas em que o build põe os arquivos de `docs` (veja `app/build.gradle.kts`). */
        private const val CHANGELOG_DIR = "changelog"
        private const val CREDITS_DIR = "credits"

        private const val APP_LICENSE_URL = "https://github.com/Ed-Fe/KeyTune/blob/main/android/LICENSE"
        private const val CUES_LICENSE_URL = "https://github.com/Ed-Fe/KeyTune/blob/main/android/CUES_LICENSE.md"

        /** As bibliotecas que vão no APK, como as de `docs/credits.md` no Windows. */
        private val LIBRARIES = listOf(
            Library("AndroidX", "Apache-2.0", "https://developer.android.com/jetpack/androidx"),
            Library("AndroidX Media3", "Apache-2.0", "https://developer.android.com/media/media3"),
            Library("Material Components", "Apache-2.0", "https://github.com/material-components/material-components-android"),
            Library("Kotlin, kotlinx.coroutines", "Apache-2.0", "https://github.com/Kotlin/kotlinx.coroutines"),
            Library("NewPipe Extractor", "GPL-3.0", "https://github.com/TeamNewPipe/NewPipeExtractor"),
            Library("jaudiotagger", "LGPL-2.1", "https://bitbucket.org/ijabz/jaudiotagger"),
            Library("desugar_jdk_libs", "GPL-2.0 with Classpath Exception", "https://github.com/google/desugar_jdk_libs"),
        )

        fun changelog() = AboutFragment().apply { arguments = bundleOf(ARG_PAGE to CHANGELOG) }

        fun credits() = AboutFragment().apply { arguments = bundleOf(ARG_PAGE to CREDITS) }

        private fun newVersion(file: String) = AboutFragment().apply { arguments = bundleOf(ARG_PAGE to VERSION, ARG_FILE to file) }

        private fun readAsset(assets: android.content.res.AssetManager, path: String): String = try {
            assets.open(path).bufferedReader(Charsets.UTF_8).use { it.readText() }
        } catch (exc: IOException) {
            ""
        }
    }
}

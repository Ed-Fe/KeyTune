package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AboutDocsTest {
    private val names = listOf(
        "1.0.0.md", "1.0.0.en.md", "1.0.0.es.md",
        "2.10.0.md", "2.9.1.md", "2.9.1.en.md",
        "unreleased.md", "unreleased.en.md", "README.txt",
    )

    @Test
    fun picksTheAppLanguageAndFallsBackToPortuguese() {
        val files = AboutDocs.changelogFiles(names, "en")
        assertEquals(listOf("2.10.0.md", "2.9.1.en.md", "1.0.0.en.md"), files.map { it.name })
    }

    @Test
    fun portugueseIsTheDefault() {
        assertEquals(listOf("2.10.0.md", "2.9.1.md", "1.0.0.md"), AboutDocs.changelogFiles(names, "pt").map { it.name })
        assertEquals(listOf("2.10.0.md", "2.9.1.md", "1.0.0.md"), AboutDocs.changelogFiles(names, "fr").map { it.name })
        assertEquals("es", AboutDocs.languageSuffix("es-419"))
    }

    @Test
    fun unreleasedNotesAreLeftOut() {
        assertNull(AboutDocs.parseChangelogName("unreleased.md"))
        assertNull(AboutDocs.parseChangelogName("unreleased.es.md"))
    }

    @Test
    fun versionsCompareAsNumbers() {
        assertTrue(AboutDocs.compareVersions("2.10.0", "2.9.9") > 0)
        assertEquals(0, AboutDocs.compareVersions("2.0", "2.0.0"))
    }

    @Test
    fun notesBecomeHeadingsAndItems() {
        val markdown = """
            ## [2.6.0] - 2026-11-27

            Esta versão traz a versão **portátil**.

            ### Adicionado

            - **Versão portátil**: extraia o `KeyTune-Portable.zip`
              e abra o [manual](docs/manual.md).
            - Outra coisa.

            ### Corrigido

            * Um erro.
        """.trimIndent()
        assertEquals("2026-11-27", AboutDocs.releaseDate(markdown))
        assertEquals(
            listOf(
                AboutDocs.Line("Esta versão traz a versão portátil."),
                AboutDocs.Line("Adicionado", heading = true),
                AboutDocs.Line("Versão portátil: extraia o KeyTune-Portable.zip e abra o manual."),
                AboutDocs.Line("Outra coisa."),
                AboutDocs.Line("Corrigido", heading = true),
                AboutDocs.Line("Um erro."),
            ),
            AboutDocs.changelogLines(markdown),
        )
    }

    @Test
    fun contributorsComeFromTheLastSection() {
        val markdown = """
            # Créditos

            ## Bibliotecas de terceiros

            - [wxPython](https://pypi.org/project/wxPython/)

            ## Contribuidores

            - [Ed-Fe](https://github.com/Ed-Fe)
            - [Alguém](http://example.com)
            - Sem link
        """.trimIndent()
        assertEquals(listOf(AboutDocs.Link("Ed-Fe", "https://github.com/Ed-Fe")), AboutDocs.contributors(markdown))
    }
}

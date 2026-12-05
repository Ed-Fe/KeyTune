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
        assertEquals(listOf("unreleased.en.md", "2.10.0.md", "2.9.1.en.md", "1.0.0.en.md"), files.map { it.name })
    }

    @Test
    fun portugueseIsTheDefault() {
        assertEquals(listOf("unreleased.md", "2.10.0.md", "2.9.1.md", "1.0.0.md"), AboutDocs.changelogFiles(names, "pt").map { it.name })
        assertEquals(listOf("unreleased.md", "2.10.0.md", "2.9.1.md", "1.0.0.md"), AboutDocs.changelogFiles(names, "fr").map { it.name })
        assertEquals("es", AboutDocs.languageSuffix("es-419"))
    }

    @Test
    fun unreleasedNotesComeFirst() {
        val unreleased = AboutDocs.parseChangelogName("unreleased.es.md")!!
        assertTrue(unreleased.unreleased)
        assertEquals("es", unreleased.language)
        assertEquals(listOf("unreleased.es.md"), AboutDocs.changelogFiles(listOf("unreleased.md", "unreleased.es.md"), "es").map { it.name })
        assertEquals("", AboutDocs.releaseDate("## [Não lançado]\n\n### Adicionado"))
        assertNull(AboutDocs.parseChangelogName("notes.md"))
    }

    @Test
    fun manualFallsBackFromSpanishToEnglish() {
        val manuals = listOf("manual.md", "manual.en.md")
        assertEquals("manual.en.md", AboutDocs.manualFile(manuals, "en"))
        assertEquals("manual.en.md", AboutDocs.manualFile(manuals, "es"))
        assertEquals("manual.md", AboutDocs.manualFile(manuals, "pt"))
        assertEquals("manual.md", AboutDocs.manualFile(listOf("manual.md"), "es"))
        assertNull(AboutDocs.manualFile(emptyList(), "pt"))
    }

    @Test
    fun manualHeadingsBecomeHeadingRows() {
        val markdown = """
            # Manual do KeyTune para Android

            Este manual descreve o que o app faz. Veja o [README](../README.pt-BR.md).

            ## Recursos

            - **Biblioteca:** o usuário escolhe uma pasta
              e navega por ela.

            ### Passos

            1. Abra a **Biblioteca**.
            2. Toque em `Escolher pasta`.

            | Tecla | Ação |
            | --- | --- |
            | `Espaço` | Tocar ou pausar |

            A linha `#KEYTUNE-AUTODJ` não é título.
        """.trimIndent()
        assertEquals(
            listOf(
                AboutDocs.Line("Este manual descreve o que o app faz. Veja o README."),
                AboutDocs.Line("Recursos", heading = true),
                AboutDocs.Line("Biblioteca: o usuário escolhe uma pasta e navega por ela."),
                AboutDocs.Line("Passos", heading = true),
                AboutDocs.Line("1. Abra a Biblioteca."),
                AboutDocs.Line("2. Toque em Escolher pasta."),
                AboutDocs.Line("Espaço: Tocar ou pausar"),
                AboutDocs.Line("A linha #KEYTUNE-AUTODJ não é título."),
            ),
            AboutDocs.manualLines(markdown),
        )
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
        // Na caixa de atualização, os links ficam, para abrir no navegador.
        assertEquals(
            listOf(
                AboutDocs.Line("Versão portátil: extraia o KeyTune-Portable.zip e abra o manual."),
                AboutDocs.Line("Veja o [site](https://keytune.example)."),
            ),
            AboutDocs.changelogLines("- **Versão portátil**: extraia o `KeyTune-Portable.zip` e abra o [manual](docs/manual.md).\n- Veja o [site](https://keytune.example).", keepLinks = true),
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
    @Test
    fun changelogShowsOverviewAndKeepsNestedTopicsCollapsedUntilOpened() {
        val lines = AboutDocs.changelogTopics(
            """
                ## [3.0.0] - 2026-12-05
                Notas de teste.

                ### Adicionado
                - Um resumo.
                #### Reprodução
                - Primeira mudança.
                - [Veja o site](https://keytune.example).
                ### Corrigido
                - Outra mudança.
            """.trimIndent(),
            keepLinks = true,
        )
        fun rows(vararg open: Int) = AboutDocs.visibleTopics(lines, open.toSet())
        val closed = rows()
        assertEquals(listOf("Notas de teste.", "Adicionado", "Corrigido"), closed.map { it.line.text })
        assertEquals(listOf(null, false, false), closed.map { it.expanded })
        val added = closed[1]
        val opened = rows(added.id)
        val playback = opened.single { it.line.text == "Reprodução" }
        assertEquals(1, playback.depth)
        assertEquals(false, playback.expanded)
        assertEquals(listOf("Notas de teste.", "Adicionado", "Um resumo.", "Reprodução", "Corrigido"), opened.map { it.line.text })
        val nested = rows(added.id, playback.id)
        assertEquals(2, nested.single { it.line.text == "Primeira mudança." }.depth)
        assertTrue(nested.any { it.line.text.contains("[Veja o site](https://keytune.example)") })
        assertEquals(closed, rows(playback.id))
    }

    @Test
    fun flatReleaseNotesNeedNoExpansion() {
        val rows = AboutDocs.visibleTopics(AboutDocs.changelogTopics("Um parágrafo.\n\n- Um item."), emptySet())
        assertEquals(listOf("Um parágrafo.", "Um item."), rows.map { it.line.text })
        assertTrue(rows.all { it.expanded == null })
    }

    @Test
    fun headingsInsideAFenceAreNotTopics() {
        val lines = AboutDocs.changelogTopics("### Código C#\n~~~markdown\n### Literal\n~~~\n### A seguir ###")
        assertEquals(listOf("Código C#", "A seguir"), lines.filter { it.heading }.map { it.text })
        assertEquals("### Literal", lines.single { !it.heading }.text)
    }

}

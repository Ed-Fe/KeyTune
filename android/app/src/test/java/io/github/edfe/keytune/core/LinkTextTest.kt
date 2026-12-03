package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.LinkText.Segment
import org.junit.Assert.assertEquals
import org.junit.Test

class LinkTextTest {
    @Test
    fun splitsMarkdownAndBareLinks() {
        assertEquals(
            listOf(
                Segment("Veja o "),
                Segment("site", "https://a.com/x"),
                Segment(" e "),
                Segment("https://b.com/y", "https://b.com/y"),
                Segment("."),
            ),
            LinkText.segments("Veja o [site](https://a.com/x) e https://b.com/y."),
        )
    }

    @Test
    fun keepsBalancedParenthesesAndDropsOtherSchemes() {
        assertEquals(
            listOf(Segment("("), Segment("https://w.org/A_(b)", "https://w.org/A_(b)"), Segment(")")),
            LinkText.segments("(https://w.org/A_(b))"),
        )
        assertEquals(listOf(Segment("[e-mail](mailto:a@b.com)")), LinkText.segments("[e-mail](mailto:a@b.com)"))
        assertEquals(listOf(Segment("sem links aqui")), LinkText.segments("sem links aqui"))
    }

    @Test
    fun paragraphsDropBlankLines() {
        assertEquals(listOf("Um", "Dois"), LinkText.paragraphs("  Um \r\n\n\nDois\n"))
    }

    @Test
    fun buildsMarkdownLinks() {
        assertEquals("[Site](https://a.com)", LinkText.markdown(" Site ", "https://a.com"))
        assertEquals("https://a.com", LinkText.markdown("https://a.com", "https://a.com"))
        assertEquals("https://a.com", LinkText.markdown("", "https://a.com"))
        assertEquals("e-mail", LinkText.markdown("e-mail", "mailto:a@b.com"))
        assertEquals("[a (b)](https://a.com)", LinkText.markdown("a [b]", "https://a.com"))
        // Os parênteses do endereço não quebram o link.
        assertEquals("[Verbete](https://w.org/A_%28b%29)", LinkText.markdown("Verbete", "https://w.org/A_(b)"))
        assertEquals(
            listOf(Segment("Verbete", "https://w.org/A_%28b%29")),
            LinkText.segments(LinkText.markdown("Verbete", "https://w.org/A_(b)")),
        )
    }

    @Test
    fun siteLinkAddsTheScheme() {
        // Os links de um canal do YouTube vêm sem "https://".
        assertEquals("[instagram.com/canal](https://instagram.com/canal)", LinkText.siteLink(" instagram.com/canal "))
        assertEquals("https://a.com/x", LinkText.siteLink("https://a.com/x"))
        assertEquals("", LinkText.siteLink("  "))
    }
}

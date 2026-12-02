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
        assertEquals(emptyList<Segment>(), LinkText.links("sem links aqui"))
        assertEquals("Veja o site.", LinkText.plain("Veja o [site](https://a.com)."))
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
    }
}

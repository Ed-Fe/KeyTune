package io.github.edfe.keytune.plugins.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class PortableViewTest {
    private val options = listOf(
        mapOf("id" to "first", "label" to "Primeira faixa"),
        mapOf("id" to "second", "label" to "Segunda faixa"),
    )

    private fun control(id: String, kind: String, vararg extra: Pair<String, Any?>) =
        mapOf("id" to id, "kind" to kind, "label" to "Pesquisar mídia") + extra

    private fun screen(vararg controls: Map<String, Any?>) =
        mapOf("version" to 1, "id" to "search", "title" to "Busca", "controls" to controls.toList())

    @Test
    fun preservesNativeOrderAndTypedEvents() {
        val view = PortableView.parse(screen(
            control("heading", "heading"), control("query", "text"), control("filter", "checkbox"),
            control("sort", "select", "options" to options, "value" to "first"),
            control("results", "list", "options" to options), control("go", "button"),
        ))
        assertEquals(listOf("heading", "query", "filter", "sort", "results", "go"), view.controls.map { it.id })
        assertEquals(mapOf("viewId" to "search", "controlId" to "go", "type" to "activate"), view.event("go", "activate"))
        assertEquals("rádio", view.event("query", "change", "rádio")["value"])
        assertEquals(false, view.event("filter", "change", false)["value"])
        assertEquals("second", view.event("sort", "change", "second")["value"])
        assertNull(view.controls[4].value)
    }

    @Test
    fun rejectsUnknownCodeAndBadLabelsBeforeRendering() {
        for (invalid in listOf(
            control("query", "html"), control("query", "button", "onClick" to "execute"),
            control("query", "text", "enabled" to 1), control("query", "text", "value" to null),
            control("query", "text", "label" to "\u200b"), control("query", "text", "label" to "\u202eAbrir"),
        )) {
            assertThrows(IllegalArgumentException::class.java) { PortableView.parse(screen(invalid)) }
        }
    }

    @Test
    fun rejectsDisabledOrInventedEventsAndWrongValueTypes() {
        val view = PortableView.parse(screen(
            control("filter", "checkbox"), control("go", "button", "enabled" to false),
            control("sort", "select", "options" to options, "value" to "first"),
        ))
        assertThrows(IllegalArgumentException::class.java) { view.event("go", "activate") }
        assertThrows(IllegalArgumentException::class.java) { view.event("filter", "change", 1) }
        assertThrows(IllegalArgumentException::class.java) { view.event("filter", "activate") }
        assertThrows(IllegalArgumentException::class.java) { view.event("sort", "change", "invented") }
    }

    @Test
    fun enforcesUniqueIdsAndTextAndCountBounds() {
        val fullOptions = (0 until 30).map { mapOf("id" to "row$it", "label" to "a".repeat(120)) }
        for (invalid in listOf(
            screen(control("query", "text"), control("query", "button")),
            screen(control("query", "text", "value" to "🙂".repeat(257))),
            screen(control("query", "list", "options" to options + options)),
            screen(control("query", "select", "options" to options)),
            screen(*(0..32).map { control("label$it", "label") }.toTypedArray()),
            screen(*(0..2).map { control("list$it", "list", "options" to fullOptions) }.toTypedArray()),
        )) {
            assertThrows(IllegalArgumentException::class.java) { PortableView.parse(invalid) }
        }
    }
}

package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class OpmlTest {
    @Test
    fun readsFeedsAtAnyLevelWithoutRepeating() {
        val opml = """
            <?xml version="1.0" encoding="UTF-8"?>
            <opml version="2.0"><body>
              <outline text="Notícias">
                <outline type="rss" text="Primeiro" xmlUrl="https://exemplo.com/um.xml"/>
              </outline>
              <outline title="Segundo" xmlUrl="https://exemplo.com/dois.xml"/>
              <outline text="Repetido" xmlUrl="https://exemplo.com/um.xml/"/>
              <outline text="Sem feed"/>
              <outline text="Arquivo" xmlUrl="file:///etc/passwd"/>
            </body></opml>
        """.trimIndent().toByteArray()
        val shows = Opml.parse(opml)
        assertEquals(listOf("Primeiro", "Segundo"), shows.map { it.title })
        assertEquals("https://exemplo.com/dois.xml", shows[1].feedUrl)
    }

    @Test
    fun refusesEntitiesAndOtherDocuments() {
        val entity = """<?xml version="1.0"?><!DOCTYPE opml [<!ENTITY a "x">]><opml><body/></opml>""".toByteArray()
        assertThrows(Opml.OpmlException::class.java) { Opml.parse(entity) }
        assertThrows(Opml.OpmlException::class.java) { Opml.parse("<rss/>".toByteArray()) }
    }

    @Test
    fun exportReadsBack() {
        val shows = listOf(PodcastShow("Café & \"Prosa\" <1>", "https://exemplo.com/feed?a=1&b=2"))
        val back = Opml.parse(Opml.build(shows).toByteArray())
        assertEquals(shows.map { it.title to it.feedUrl }, back.map { it.title to it.feedUrl })
    }
}

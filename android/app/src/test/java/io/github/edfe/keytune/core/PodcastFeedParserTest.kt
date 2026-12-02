package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class PodcastFeedParserTest {
    private val rss = """
        <?xml version="1.0" encoding="UTF-8"?>
        <rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"
             xmlns:content="http://purl.org/rss/1.0/modules/content/">
          <channel>
            <title>Tech Exemplo</title>
            <itunes:author>Fulano</itunes:author>
            <itunes:image href="https://exemplo.com/capa.jpg"/>
            <description>Um &lt;b&gt;podcast&lt;/b&gt;</description>
            <item>
              <title>Episódio antigo</title>
              <enclosure url="https://exemplo.com/1.mp3" type="audio/mpeg" length="1"/>
              <pubDate>Mon, 01 Jan 2024 10:00:00 +0000</pubDate>
              <itunes:duration>1:02:03</itunes:duration>
            </item>
            <item>
              <title>Episódio novo</title>
              <itunes:title>Título do iTunes</itunes:title>
              <guid>ep-2</guid>
              <enclosure url="https://exemplo.com/2.mp3" type="audio/mpeg"/>
              <pubDate>Tue, 02 Jan 2024 10:00:00 GMT</pubDate>
              <itunes:duration>125</itunes:duration>
              <content:encoded><![CDATA[<p>Primeiro</p><p>Segundo &amp; fim</p>]]></content:encoded>
            </item>
            <item><title>Sem arquivo</title></item>
          </channel>
        </rss>
    """.trimIndent()

    @Test
    fun readsRss() {
        val feed = PodcastFeedParser.parse(rss.toByteArray(), "https://exemplo.com/feed")
        assertEquals("Tech Exemplo", feed.show.title)
        assertEquals("Fulano", feed.show.author)
        assertEquals("https://exemplo.com/capa.jpg", feed.show.imageUrl)
        assertEquals("Um podcast", feed.show.description)
        assertEquals(listOf("Episódio novo", "Episódio antigo"), feed.episodes.map { it.title })
        val newest = feed.episodes[0]
        assertEquals("ep-2", newest.key)
        assertEquals(125_000L, newest.durationMs)
        assertEquals("Primeiro\nSegundo & fim", newest.description)
        assertEquals(3_723_000L, feed.episodes[1].durationMs)
        assertEquals(1_704_103_200L, feed.episodes[1].publishedEpochSeconds)
    }

    @Test
    fun readsAtom() {
        val atom = """
            <feed xmlns="http://www.w3.org/2005/Atom">
              <title>Atom Cast</title>
              <entry>
                <title>Um</title>
                <id>tag:1</id>
                <updated>2024-05-01T10:00:00Z</updated>
                <link rel="enclosure" type="audio/ogg" href="https://exemplo.com/um.ogg"/>
              </entry>
            </feed>
        """.trimIndent()
        val feed = PodcastFeedParser.parse(atom.toByteArray(), "https://exemplo.com/atom")
        assertEquals("Atom Cast", feed.show.title)
        assertEquals("https://exemplo.com/um.ogg", feed.episodes.single().mediaUrl)
        assertEquals(1_714_557_600L, feed.episodes.single().publishedEpochSeconds)
    }

    @Test
    fun rejectsDoctypeAndNonFeeds() {
        val evil = "<?xml version=\"1.0\"?><!DOCTYPE rss [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><rss><channel><title>&x;</title></channel></rss>"
        assertThrows(PodcastFeedException::class.java) { PodcastFeedParser.parse(evil.toByteArray(), "u") }
        assertThrows(PodcastFeedException::class.java) { PodcastFeedParser.parse("<html/>".toByteArray(), "u") }
        // A expansão de entidades internas (o parser do Android aceita DOCTYPE) também é recusada.
        val bomb = "<?xml version=\"1.0\"?><!DOCTYPE rss [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;&a;\">]><rss><channel><title>&b;</title></channel></rss>"
        assertThrows(PodcastFeedException::class.java) { PodcastFeedParser.parse(bomb.toByteArray(), "u") }
        assertThrows(PodcastFeedException::class.java) { PodcastFeedParser.parse(bomb.toByteArray(Charsets.UTF_16LE), "u") }
        // O DOCTYPE sozinho, dos feeds RSS 0.91 antigos, não é motivo para recusar o feed.
        val old = "<?xml version=\"1.0\"?><!DOCTYPE rss PUBLIC \"-//Netscape Communications//DTD RSS 0.91//EN\" \"\"><rss version=\"0.91\"><channel><title>Velho</title></channel></rss>"
        assertEquals(true, PodcastFeedParser.declaresEntity(bomb.toByteArray()))
        assertEquals(false, PodcastFeedParser.declaresEntity(old.toByteArray()))
    }

    @Test
    fun durationsAndText() {
        assertEquals(0L, PodcastText.parseDuration("abc"))
        assertEquals(90_000L, PodcastText.parseDuration("1:30"))
        assertEquals("a & b", PodcastText.htmlToText("a &#38; b"))
    }

    @Test
    fun descriptionKeepsParagraphsAndLinks() {
        val html = "<p>Ouça no <a href=\"https://exemplo.com/ep?a=1&amp;b=2\">site</a>.<p>Siga: " +
            "<a href='https://exemplo.com/x'>https://exemplo.com/x</a><br>Contato: <a href=\"mailto:a@b.com\">e-mail</a>" +
            "<ul><li>Um</li><li>Dois</ul>"
        assertEquals(
            "Ouça no [site](https://exemplo.com/ep?a=1&b=2).\nSiga: https://exemplo.com/x\nContato: e-mail\nUm\nDois",
            PodcastText.htmlToText(html),
        )
        // Sem HTML, as linhas ficam e as vazias saem.
        assertEquals("Linha um\nLinha dois", PodcastText.htmlToText("Linha um\n\n  Linha dois  "))
        // Um "$" no nome do link fica como está.
        assertEquals("[R$ 10](https://a.com)", PodcastText.htmlToText("<a href=\"https://a.com\">R$ 10</a>"))
    }
}

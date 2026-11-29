package io.github.edfe.keytune.keytube

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A leitura das respostas do YouTube Music, com respostas reduzidas no formato do site.
 * Roda no aparelho porque precisa do org.json de verdade.
 */
@RunWith(AndroidJUnit4::class)
class InnerTubeParserTest {
    private fun runs(vararg texts: String) =
        """{"runs":[${texts.joinToString(",") { """{"text":"$it"}""" }}]}"""

    private fun songRow(videoId: String, title: String, artist: String, album: String, duration: String) = """
        {"musicResponsiveListItemRenderer":{
          "flexColumns":[
            {"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"$title",
              "navigationEndpoint":{"watchEndpoint":{"videoId":"$videoId",
                "watchEndpointMusicSupportedConfigs":{"watchEndpointMusicConfig":{"musicVideoType":"MUSIC_VIDEO_TYPE_ATV"}}}}}]}}},
            {"musicResponsiveListItemFlexColumnRenderer":{"text":${runs(artist)}}},
            {"musicResponsiveListItemFlexColumnRenderer":{"text":${runs(album)}}}
          ],
          "fixedColumns":[{"musicResponsiveListItemFixedColumnRenderer":{"text":${runs(duration)}}}],
          "playlistItemData":{"videoId":"$videoId"}
        }}
    """.trimIndent()

    private fun card(title: String, subtitle: String, browseId: String, pageType: String) = """
        {"musicTwoRowItemRenderer":{
          "title":${runs(title)},
          "subtitle":${runs(subtitle)},
          "navigationEndpoint":{"browseEndpoint":{"browseId":"$browseId",
            "browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"$pageType"}}}}
        }}
    """.trimIndent()

    @Test
    fun readsThePlaylistRows() {
        val response = JSONObject(
            """
            {"responseContext":{"serviceTrackingParams":[{"params":[{"key":"logged_in","value":"1"}]}]},
             "contents":{"singleColumnBrowseResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[
               {"musicPlaylistShelfRenderer":{"contents":[
                 ${songRow("aaaaaaaaaaa", "Primeira", "Artista Um", "Álbum Um", "3:45")},
                 ${songRow("bbbbbbbbbbb", "Segunda", "Artista Dois", "Álbum Dois", "1:02:03")},
                 {"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"NEXT"}}}}
               ]}}
             ]}}}}]}}}
            """.trimIndent(),
        )
        val items = InnerTubeParser.items(response)
        assertEquals(2, items.size)
        val first = items[0]
        assertEquals(KeyTubeItem.Kind.SONG, first.kind)
        assertEquals("Primeira", first.title)
        assertEquals("Artista Um", first.artist)
        assertEquals("Artista Um • Álbum Um", first.subtitle)
        assertEquals("aaaaaaaaaaa", first.videoId)
        assertEquals(225L, first.durationSeconds)
        assertEquals(3723L, items[1].durationSeconds)
        assertEquals(InnerTubeParser.Continuation("NEXT", legacy = false), InnerTubeParser.continuation(response))
        assertEquals(true, InnerTubeParser.isLoggedIn(response))
    }

    @Test
    fun readsTheHomeShelves() {
        val response = JSONObject(
            """
            {"responseContext":{},
             "contents":{"sectionListRenderer":{"contents":[
               {"musicCarouselShelfRenderer":{
                 "header":{"musicCarouselShelfBasicHeaderRenderer":{"title":${runs("Ouvir de novo")}}},
                 "contents":[
                   ${card("Rock Clássico", "Playlist • KeyTune", "VLPL123", "MUSIC_PAGE_TYPE_PLAYLIST")},
                   ${card("Um Álbum", "Álbum • Banda", "MPREb_abc", "MUSIC_PAGE_TYPE_ALBUM")},
                   ${card("Uma Banda", "Artista", "UCxyz", "MUSIC_PAGE_TYPE_ARTIST")}
                 ]}},
               {"musicCarouselShelfRenderer":{
                 "header":{"musicCarouselShelfBasicHeaderRenderer":{"title":${runs("Vazio")}}},
                 "contents":[]}}
             ],
             "continuations":[{"nextContinuationData":{"continuation":"OLD"}}]}}}
            """.trimIndent(),
        )
        val shelves = InnerTubeParser.shelves(response)
        assertEquals(1, shelves.size)
        val shelf = shelves[0]
        assertEquals(KeyTubeItem.Kind.SHELF, shelf.kind)
        assertEquals("Ouvir de novo", shelf.title)
        assertEquals(
            listOf(KeyTubeItem.Kind.PLAYLIST, KeyTubeItem.Kind.ALBUM, KeyTubeItem.Kind.ARTIST),
            shelf.children.map { it.kind },
        )
        assertEquals("VLPL123", shelf.children[0].openRef)
        assertFalse(shelf.children[0].isPlayable)
        assertEquals(InnerTubeParser.Continuation("OLD", legacy = true), InnerTubeParser.continuation(response))
        assertNull(InnerTubeParser.isLoggedIn(response))
    }

    @Test
    fun noticesASignedOutAnswer() {
        val response = JSONObject("""{"responseContext":{"serviceTrackingParams":[{"params":[{"key":"logged_in","value":"0"}]}]}}""")
        assertEquals(false, InnerTubeParser.isLoggedIn(response))
        assertTrue(InnerTubeParser.items(response).isEmpty())
    }

    @Test
    fun readsTheAccountName() {
        val response = JSONObject(
            """
            {"actions":[{"openPopupAction":{"popup":{"multiPageMenuRenderer":{
              "header":{"activeAccountHeaderRenderer":{"accountName":${runs("Eduardo Teste")},"channelHandle":${runs("@teste")}}}
            }}}}]}
            """,
        )
        assertEquals("Eduardo Teste", InnerTubeParser.accountName(response))
        assertEquals("", InnerTubeParser.accountName(JSONObject("{}")))
    }
}

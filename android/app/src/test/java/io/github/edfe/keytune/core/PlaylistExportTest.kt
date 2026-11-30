package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PlaylistExportTest {
    private val tree = "content://com.android.externalstorage.documents/tree/primary%3AM%C3%BAsica"

    private fun file(path: String) = "$tree/document/" + path.replace(":", "%3A").replace("/", "%2F").replace(" ", "%20").replace("ú", "%C3%BA")

    @Test
    fun documentIdFromAContentAddress() {
        assertEquals("primary:Música/Rock/a b.mp3", PlaylistExport.documentIdOf(file("primary:Música/Rock/a b.mp3")))
        assertNull(PlaylistExport.documentIdOf("https://exemplo.com/radio.mp3"))
        assertNull(PlaylistExport.documentIdOf("content://media/external/audio/media/12"))
    }

    @Test
    fun filesGoRelativeToThePlaylistFolder() {
        val song = file("primary:Música/Rock/a b.mp3")
        assertEquals("../Rock/a b.mp3", PlaylistExport.relativeLocation(song, "primary:Música/Playlists", "primary:Música"))
        assertEquals("Rock/a b.mp3", PlaylistExport.relativeLocation(song, "primary:Música", null))
        assertEquals("a b.mp3", PlaylistExport.relativeLocation(song, "primary:Música/Rock", null))
        assertEquals("Música/Rock/a b.mp3", PlaylistExport.relativeLocation(song, "primary:", null))
    }

    @Test
    fun anotherVolumeUsesThePathInsideTheLibrary() {
        val song = file("primary:Música/Rock/a b.mp3")
        assertEquals("Rock/a b.mp3", PlaylistExport.relativeLocation(song, "1234-ABCD:Playlists", "primary:Música"))
        assertEquals("a b.mp3", PlaylistExport.relativeLocation(song, null, "primary:Outra"))
    }

    @Test
    fun linksAndOpaqueIdsStayAsTheyAre() {
        assertEquals("https://exemplo.com/a.mp3", PlaylistExport.relativeLocation("https://exemplo.com/a.mp3", "primary:Música", null))
        val download = "content://com.android.providers.downloads.documents/document/msf%3A123"
        assertEquals(download, PlaylistExport.relativeLocation(download, "primary:Música", null))
    }

    @Test
    fun fileNames() {
        assertEquals("Rock e MPB.m3u8", PlaylistExport.fileName("Rock e MPB"))
        assertEquals("AC DC Melhores.m3u8", PlaylistExport.fileName("AC/DC: Melhores?"))
        assertEquals("Playlist.m3u8", PlaylistExport.fileName("..."))
        assertEquals(listOf("Rock.m3u8", "Pop.m3u8", "rock (2).m3u8"), PlaylistExport.uniqueFileNames(listOf("Rock", "Pop", "rock")))
    }

    @Test
    fun documentKeepsNameTitlesAndDirectives() {
        val text = PlaylistExport.document(
            "Minha",
            listOf(M3uEntry(file("primary:Música/Rock/a.mp3"), "Canção A"), M3uEntry("https://exemplo.com/b.mp3", null)),
            listOf("#KEYTUNE-AUTODJ:x"),
            "primary:Música",
            "primary:Música",
        )
        assertEquals("#EXTM3U\n#PLAYLIST:Minha\n#KEYTUNE-AUTODJ:x\n#EXTINF:-1,Canção A\nRock/a.mp3\nhttps://exemplo.com/b.mp3\n", text)
    }
}

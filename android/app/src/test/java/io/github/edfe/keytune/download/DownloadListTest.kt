package io.github.edfe.keytune.download

import io.github.edfe.keytune.download.DownloadList.State
import org.junit.Assert.assertEquals
import org.junit.Test

class DownloadListTest {
    private fun request(key: String, id: Long) = MediaDownloads.Request(key, "", videoId = key, id = id)
    private fun DownloadList.shown() = items.map { it.request.title to it.state }

    @Test fun tryingAFailedSongAgainKeepsTheWholeListAndItsPlace() {
        val list = DownloadList()
        list.add(request("a", 1), idle = true)
        list.add(request("b", 2), idle = false)
        list.update(1, State.FAILED, "motivo")
        list.update(2, State.DONE)
        assertEquals("motivo", list.items.first().reason)
        list.add(request("a", 3), idle = true)
        assertEquals(listOf("a" to State.WAITING, "b" to State.DONE), list.shown())
        list.update(1, State.CANCELLED) // o pedido antigo não mexe no novo
        assertEquals(State.WAITING, list.items.first().state)
        assertEquals(true, list.update(3, State.ACTIVE))
        assertEquals(false, list.update(3, State.ACTIVE))
    }

    @Test fun aNewRoundStartsOverAndCancellingKeepsWhatFinished() {
        val list = DownloadList()
        list.add(request("a", 1), idle = true)
        list.update(1, State.DONE)
        list.add(request("b", 2), idle = true)
        list.add(request("c", 3), idle = false)
        assertEquals(listOf("b" to State.WAITING, "c" to State.WAITING), list.shown())
        list.update(2, State.DONE)
        list.cancelRest()
        assertEquals(listOf("b" to State.DONE, "c" to State.CANCELLED), list.shown())
    }
}

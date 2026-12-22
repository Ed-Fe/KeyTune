package io.github.edfe.keytune.download

/**
 * What the progress screen shows: every request of the current round, finished ones included, in
 * the order they were asked for. A new round starts over, except when it repeats something that is
 * already here: trying a failed song again updates its own line.
 */
internal class DownloadList {
    enum class State { WAITING, ACTIVE, DONE, FAILED, CANCELLED }

    data class Item(val request: MediaDownloads.Request, val state: State, val reason: String = "")

    @Volatile
    var items: List<Item> = emptyList()
        private set

    /** [idle]: nothing was downloading or waiting when [request] came in. */
    @Synchronized
    fun add(request: MediaDownloads.Request, idle: Boolean) {
        val item = Item(request, State.WAITING)
        val index = items.indexOfFirst { it.request.key == request.key }
        items = when {
            index >= 0 -> items.toMutableList().also { it[index] = item }
            idle -> listOf(item)
            else -> items + item
        }
    }

    /** Whether anything changed. */
    @Synchronized
    fun update(id: Long, state: State, reason: String = ""): Boolean {
        val index = items.indexOfFirst { it.request.id == id }
        val item = items.getOrNull(index)?.copy(state = state, reason = reason) ?: return false
        if (item == items[index]) return false
        items = items.toMutableList().also { it[index] = item }
        return true
    }

    /** Everything still to come was cancelled at once. */
    @Synchronized
    fun cancelRest() {
        items = items.map { if (it.state == State.WAITING || it.state == State.ACTIVE) it.copy(state = State.CANCELLED) else it }
    }
}

package io.github.edfe.keytune.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import android.view.View
import androidx.core.content.getSystemService
import androidx.core.os.bundleOf
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.ChatCueRule
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.LiveChatBatch
import io.github.edfe.keytune.keytube.LiveChatMessage
import io.github.edfe.keytune.playback.Cues
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * O chat ao vivo de uma transmissão do YouTube, como no KeyTune para Windows: no alto,
 * "Enviar uma mensagem..." (ou por que a conta não pode escrever ali) e, embaixo, as
 * mensagens, das mais antigas às mais novas. As novas entram no fim sem tirar o foco de
 * onde ele está e, com "Falar as mensagens do chat" ligado (o padrão, como no Windows),
 * o TalkBack as lê quando chegam. A tela só pede mensagens enquanto o app está aberto.
 */
class LiveChatFragment : ListScreen() {
    private val args: Bundle get() = requireArguments()
    private val videoId: String get() = args.getString(ARG_VIDEO).orEmpty()
    private val shownTitle: String get() = args.getString(ARG_TITLE).orEmpty()

    override val screenTitle: String get() = getString(R.string.live_chat_title, shownTitle)

    private var continuation: String? = null
    private var sendParams: String? = null
    private var restriction: String? = null
    private var started = false
    private var ended = false
    private var messageCount = 0
    private val seen = LinkedHashSet<String>()
    private var pollJob: Job? = null
    private var shownSignedIn: Boolean? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        shownSignedIn = app.keyTubeAccount.isSignedIn
        setHeading(screenTitle)
        updateActions()
        restart()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        // Volta do login: o chat abre de novo, agora com o que a conta pode fazer nele.
        val signedIn = app.keyTubeAccount.isSignedIn
        if (!hidden && isViewReady && shownSignedIn != signedIn) {
            shownSignedIn = signedIn
            restart()
        }
    }

    private fun updateActions() {
        setActions(
            listOf(
                ScreenAction(getString(if (speaks) R.string.live_chat_speech_off else R.string.live_chat_speech_on)) {
                    speaks = !speaks
                    updateActions()
                    announce(getString(if (speaks) R.string.live_chat_speech_enabled else R.string.live_chat_speech_disabled))
                },
                ScreenAction(getString(R.string.refresh)) { restart() },
            ),
        )
    }

    /** Abre o chat do começo: as últimas mensagens e, depois, as que forem chegando. */
    private fun restart() {
        pollJob?.cancel()
        continuation = null
        sendParams = null
        restriction = null
        started = false
        ended = false
        messageCount = 0
        seen.clear()
        showRows(emptyList(), getString(R.string.loading))
        val owner = viewLifecycleOwner
        pollJob = owner.lifecycleScope.launch {
            owner.repeatOnLifecycle(Lifecycle.State.STARTED) { poll() }
        }
    }

    private suspend fun poll() {
        while (!ended) {
            val token = continuation ?: openChat() ?: return
            val batch = try {
                withContext(Dispatchers.IO) { app.youTubeWeb.liveChat(token) }
            } catch (exc: Exception) {
                if (exc is CancellationException) throw exc
                if (!started) {
                    fail(exc)
                    return
                }
                delay(RETRY_MS)
                continue
            }
            if (batch == null) {
                finish()
                return
            }
            show(batch)
            val next = batch.continuation
            if (next == null) {
                finish()
                return
            }
            continuation = next
            delay(batch.timeoutMs)
        }
    }

    /** Pede ao vídeo a continuação que abre o chat; sem chat, diz isso e para. */
    private suspend fun openChat(): String? {
        val found = try {
            withContext(Dispatchers.IO) { app.youTubeWeb.liveChatToken(videoId) }
        } catch (exc: Exception) {
            if (exc is CancellationException) throw exc
            fail(exc)
            return null
        }
        if (found == null) {
            ended = true
            showRows(emptyList(), getString(R.string.live_chat_none))
            announce(getString(R.string.live_chat_none))
            return null
        }
        continuation = found
        return found
    }

    private fun fail(exc: Exception) {
        val message = getString(R.string.live_chat_open_failed) + " " + KeyTubeException.message(requireContext(), exc)
        showRows(emptyList(), message)
        announce(message)
    }

    private fun finish() {
        ended = true
        if (!started) {
            showRows(emptyList(), getString(R.string.live_chat_ended))
        }
        Cues.play(requireContext(), Cue.CHAT_ENDED)
        announce(getString(R.string.live_chat_ended), AnnounceKind.CHAT_STATUS)
    }

    // --- Linhas ----------------------------------------------------------------

    private fun show(batch: LiveChatBatch) {
        val fresh = batch.messages.filter { seen.add(it.id) }
        trimSeen()
        if (!started) {
            started = true
            sendParams = batch.sendParams
            restriction = batch.restriction
            val kept = fresh.takeLast(MAX_MESSAGES)
            messageCount = kept.size
            showRows(listOf(headerRow()) + kept.map(::messageRow), getString(R.string.live_chat_empty), focusIndex = 0)
            announce(getString(R.string.live_chat_opened, shownTitle))
            return
        }
        // As respostas seguintes quase nunca trazem a caixa de escrever; só uma que traz muda o alto.
        val changed = (batch.sendParams != null && batch.sendParams != sendParams) ||
            (batch.restriction != null && (batch.restriction != restriction || sendParams != null))
        if (changed) {
            sendParams = batch.sendParams
            restriction = batch.restriction
            replaceRow(headerRow())
        }
        if (fresh.isEmpty()) return
        val added = fresh.takeLast(MAX_MESSAGES)
        val overflow = (messageCount + added.size - MAX_MESSAGES).coerceAtLeast(0)
        // As mais antigas saem logo depois da linha de enviar, que fica sempre no alto.
        appendRows(added.map(::messageRow), getString(R.string.live_chat_empty), dropFrom = 1, dropCount = overflow)
        messageCount = messageCount + added.size - overflow
        if (!isHidden) Cues.play(requireContext(), chatCue(added))
        if (speaks && !isHidden) announce(added.joinToString("\n") { spoken(it) }, AnnounceKind.CHAT_MESSAGES)
    }

    /** O som das mensagens que chegaram: menção ao nome da conta > paga > comum, como no Windows. */
    private fun chatCue(messages: List<LiveChatMessage>): Cue = ChatCueRule.cueFor(
        messages.map { ChatCueRule.Message(it.author, it.text, it.amount.isNotEmpty()) },
        app.keyTubeAccount.accountName,
    )

    private fun trimSeen() {
        if (seen.size <= MAX_SEEN) return
        val keep = seen.toList().takeLast(MAX_SEEN / 2)
        seen.clear()
        seen.addAll(keep)
    }

    private fun headerRow(): Row {
        val params = sendParams
        return when {
            params != null -> Row(
                id = "send",
                title = getString(R.string.live_chat_send_row),
                clickLabel = getString(R.string.live_chat_send),
                onClick = { send() },
            )
            restriction != null -> Row(id = "send", title = getString(R.string.live_chat_cannot_write, restriction))
            !app.keyTubeAccount.isSignedIn -> Row(
                id = "send",
                title = getString(R.string.live_chat_sign_in),
                clickLabel = getString(R.string.keytube_connect),
                onClick = { main.push(KeyTubeLoginFragment()) },
            )
            else -> Row(id = "send", title = getString(R.string.live_chat_cannot_write_generic))
        }
    }

    private fun spoken(message: LiveChatMessage): String = when {
        message.amount.isEmpty() -> getString(R.string.live_chat_message, message.author, message.text)
        message.text.isEmpty() -> getString(R.string.live_chat_message, message.author, message.amount)
        else -> getString(R.string.live_chat_message_paid, message.author, message.amount, message.text)
    }

    private fun messageRow(message: LiveChatMessage): Row = Row(
        id = "m:" + message.id,
        title = spoken(message),
        clickLabel = getString(R.string.live_chat_read_whole),
        onClick = { Dialogs.showText(requireContext(), getString(R.string.live_chat_message_by, message.author), message.text.ifEmpty { message.amount }) },
        actions = listOf(
            RowAction(getString(R.string.live_chat_copy)) { copy(message) },
        ),
    )

    private fun copy(message: LiveChatMessage) {
        val clipboard = requireContext().getSystemService<ClipboardManager>() ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText(message.author, message.text.ifEmpty { message.amount }))
        announce(getString(R.string.live_chat_copied))
    }

    // --- Enviar ----------------------------------------------------------------

    private fun send() {
        val params = sendParams
        if (params == null) {
            val reason = restriction
            Cues.play(requireContext(), Cue.FAILURE)
            announce(if (reason != null) getString(R.string.live_chat_cannot_write, reason) else getString(R.string.live_chat_cannot_write_generic), AnnounceKind.ERRORS)
            return
        }
        Dialogs.askText(requireContext(), getString(R.string.live_chat_send), getString(R.string.live_chat_send_label)) { text ->
            background(
                work = { app.youTubeWeb.sendChatMessage(params, text) },
                onError = { exc ->
                    Cues.play(requireContext(), Cue.FAILURE)
                    announce(getString(R.string.live_chat_send_failed) + " " + KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
                },
            ) {
                Cues.play(requireContext(), Cue.CHAT_SENT)
                announce(getString(R.string.live_chat_sent), AnnounceKind.CHAT_STATUS)
            }
        }
    }

    companion object {
        private const val ARG_VIDEO = "video"
        private const val ARG_TITLE = "title"
        private const val MAX_MESSAGES = 200
        private const val MAX_SEEN = 2000
        private const val RETRY_MS = 5_000L

        /** Se as mensagens novas são faladas; vale para todos os chats enquanto o app está aberto. */
        private var speaks = true

        /** O chat ao vivo do vídeo [videoId]; [title] é o nome dele, no título da tela. */
        fun open(main: MainActivity, videoId: String, title: String) {
            main.push(LiveChatFragment().apply { arguments = bundleOf(ARG_VIDEO to videoId, ARG_TITLE to title) })
        }
    }
}

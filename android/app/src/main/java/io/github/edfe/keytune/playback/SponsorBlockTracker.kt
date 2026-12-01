package io.github.edfe.keytune.playback

import android.content.Context
import android.os.Bundle
import android.os.Handler
import android.os.SystemClock
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.SponsorBlockClient
import io.github.edfe.keytune.keytube.SponsorBlockClient.SponsorBlockException
import io.github.edfe.keytune.keytube.SponsorBlockSegments
import io.github.edfe.keytune.keytube.SponsorBlockSegments.Segment
import io.github.edfe.keytune.keytube.YouTubeLinks
import java.net.HttpURLConnection
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * O SponsorBlock na reprodução, como no KeyTune para Windows: ao começar um vídeo do
 * YouTube, busca os trechos marcados pela comunidade; ao entrar num, pula (ou silencia,
 * quando o trecho é de silenciar) e avisa, ou só avisa, conforme as Preferências. Dá para
 * pular o trecho avisado, voltar ao último pulado e, quem quiser ajudar, marcar e enviar
 * trechos novos e votar nos que passaram.
 */
internal class SponsorBlockTracker(
    private val context: Context,
    private val player: Player,
    private val handler: Handler,
    private val settings: Settings,
    /** Se o crossfade está mexendo no volume agora: o silêncio de um trecho não entra no meio. */
    private val crossfading: () -> Boolean,
    /** Um aviso falado, com a categoria das Preferências, Acessibilidade em que ele entra. */
    private val notice: (String, AnnounceKind) -> Unit,
    private val changed: () -> Unit,
) {
    private val executor: ExecutorService = Executors.newSingleThreadExecutor()

    /** Os trechos de um vídeo, buscados com certas categorias. */
    private class State(val videoId: String, val categories: List<String>) {
        var tracker: SponsorBlockSegments.Tracker? = null
        var attempts = 0
        var retryAt: Long? = null
    }

    private var state: State? = null
    /** O trecho avisado (modo Só avisar), que o comando Pular trecho pula. */
    private var pending: Segment? = null
    /** O último trecho que passou, para desfazer o pulo e votar: de qual vídeo e qual. */
    private var last: Pair<String, Segment>? = null
    private var muted: Segment? = null
    /** O início marcado de um trecho a enviar: de qual vídeo e onde. */
    private var markedStart: Pair<String, Long>? = null

    private val ticker = object : Runnable {
        override fun run() {
            check()
            if (player.isPlaying && wanted()) handler.postDelayed(this, TICK_MS)
        }
    }

    fun onItemChanged(item: MediaItem?) {
        endMute()
        pending = null
        val videoId = item?.let(::videoIdOf)
        if (videoId == null || videoId != state?.videoId) state = null
        if (videoId != null && settings.sponsorBlockEnabled) stateFor(videoId)
        changed()
        onIsPlayingChanged(player.isPlaying)
    }

    fun onIsPlayingChanged(isPlaying: Boolean) {
        handler.removeCallbacks(ticker)
        if (isPlaying && wanted()) handler.post(ticker)
    }

    /** As Preferências mudaram: o tique volta a olhar, e as categorias novas refazem a busca. */
    fun refresh() {
        if (!settings.sponsorBlockEnabled) {
            endMute()
            state = null
            pending = null
        }
        onIsPlayingChanged(player.isPlaying)
        changed()
    }

    /** Depois do fim do serviço, o que uma busca ainda em andamento devolve é ignorado. */
    @Volatile
    private var released = false

    fun release() {
        released = true
        handler.removeCallbacks(ticker)
        executor.shutdownNow()
    }

    private fun wanted(): Boolean = settings.sponsorBlockEnabled && currentVideoId() != null

    private fun videoIdOf(item: MediaItem): String? = YouTubeLinks.videoId(item.mediaId)

    private fun currentVideoId(): String? {
        if (player.isCurrentMediaItemLive) return null
        return player.currentMediaItem?.let(::videoIdOf)
    }

    private fun stateFor(videoId: String): State {
        val categories = settings.sponsorBlockCategories
        state?.takeIf { it.videoId == videoId && it.categories == categories }?.let { return it }
        return State(videoId, categories).also {
            state = it
            fetch(it)
        }
    }

    private fun fetch(target: State) {
        target.attempts++
        target.retryAt = null
        executor.execute {
            val found = SponsorBlockClient.segments(target.videoId, target.categories)
            handler.post {
                if (released || state !== target) return@post
                if (found == null) {
                    // Falhou: sem trechos por ora, e outra tentativa mais tarde.
                    if (target.attempts < FETCH_MAX_ATTEMPTS) target.retryAt = SystemClock.elapsedRealtime() + FETCH_RETRY_MS
                } else {
                    target.tracker = SponsorBlockSegments.Tracker(found)
                }
            }
        }
    }

    /** O tique: pula, silencia ou avisa ao entrar num trecho marcado. */
    private fun check() {
        if (!settings.sponsorBlockEnabled) {
            endMute()
            state = null
            return
        }
        val videoId = currentVideoId()
        if (videoId == null) {
            endMute()
            return
        }
        val current = stateFor(videoId)
        current.retryAt?.let { if (SystemClock.elapsedRealtime() >= it) fetch(current) }
        val position = player.currentPosition
        updateMute(position)
        val segment = current.tracker?.enter(position) ?: return
        last = videoId to segment
        if (settings.sponsorBlockMode == SponsorBlockSegments.MODE_NOTIFY) {
            pending = segment
            notice(context.getString(R.string.sb_notice_here, SponsorBlockLabels.category(context, segment.category), PositionText.format(segment.endMs)), AnnounceKind.TRACK)
            changed()
        } else if (segment.actionType == SponsorBlockSegments.ACTION_MUTE) {
            startMute(segment)
        } else {
            skip(segment)
        }
    }

    // --- Silenciar ---------------------------------------------------------------

    private fun startMute(segment: Segment) {
        endMute()
        muted = segment
        if (!crossfading()) player.volume = 0f
        notice(context.getString(R.string.sb_muted, SponsorBlockLabels.category(context, segment.category)), AnnounceKind.TRACK)
        reportSkip(segment)
        changed()
    }

    /** O som volta ao sair do trecho; dentro dele, fica sem som mesmo depois de pausar e voltar. */
    private fun updateMute(positionMs: Long) {
        val segment = muted ?: return
        if (positionMs < segment.startMs || positionMs >= segment.endMs) {
            endMute()
        } else if (!crossfading() && player.volume != 0f) {
            player.volume = 0f
        }
    }

    private fun endMute() {
        if (muted == null) return
        muted = null
        if (!crossfading() && player.volume == 0f) player.volume = 1f
    }

    // --- Pular -------------------------------------------------------------------

    private fun skip(segment: Segment) {
        val duration = player.duration
        val target = if (duration != C.TIME_UNSET) segment.endMs.coerceAtMost(duration) else segment.endMs
        player.seekTo(target)
        Cues.play(Cue.SEGMENT_SKIPPED)
        notice(context.getString(R.string.sb_skipped, SponsorBlockLabels.category(context, segment.category)), AnnounceKind.TRACK)
        reportSkip(segment)
        changed()
    }

    private fun reportSkip(segment: Segment) {
        if (!settings.sponsorBlockContribute || segment.uuid.isEmpty()) return
        executor.execute { SponsorBlockClient.reportSkip(segment.uuid) }
    }

    /** O comando Pular o trecho avisado (no modo Só avisar). */
    fun skipPending(): String {
        val segment = pending
        val position = player.currentPosition
        if (segment == null || currentVideoId() == null ||
            position < segment.startMs - SponsorBlockSegments.REARM_MARGIN_MS || position >= segment.endMs
        ) {
            return context.getString(R.string.sb_nothing_to_skip)
        }
        pending = null
        val duration = player.duration
        player.seekTo(if (duration != C.TIME_UNSET) segment.endMs.coerceAtMost(duration) else segment.endMs)
        reportSkip(segment)
        changed()
        return context.getString(R.string.sb_skipped, SponsorBlockLabels.category(context, segment.category))
    }

    private fun lastHere(): Segment? {
        val (videoId, segment) = last ?: return null
        return segment.takeIf { videoId == currentVideoId() }
    }

    /** Volta ao começo do último trecho pulado; ele continua tratado e não é pulado de novo. */
    fun undo(): String {
        val segment = lastHere() ?: return context.getString(R.string.sb_nothing_skipped)
        endMute()
        player.seekTo(segment.startMs)
        return context.getString(R.string.sb_back_to_start, SponsorBlockLabels.category(context, segment.category))
    }

    // --- Ajudar o SponsorBlock -----------------------------------------------------

    /** O id do vídeo atual, ou a frase que explica por que não dá para contribuir. */
    private fun contributionTarget(): Pair<String?, String> {
        if (!settings.sponsorBlockContribute) return null to context.getString(R.string.sb_contribute_off)
        val videoId = currentVideoId() ?: return null to context.getString(R.string.sb_not_youtube)
        return videoId to ""
    }

    fun markStart(): String {
        val (videoId, problem) = contributionTarget()
        if (videoId == null) return problem
        val position = player.currentPosition
        markedStart = videoId to position
        changed()
        return context.getString(R.string.sb_start_marked, PositionText.format(position))
    }

    /** O fim é [endMs] (ou a posição de agora); o envio responde depois, pelo aviso do player. */
    fun submit(category: String, endMs: Long): String {
        val (videoId, problem) = contributionTarget()
        if (videoId == null) return problem
        if (category !in SponsorBlockSegments.CATEGORIES) return ""
        val marked = markedStart?.takeIf { it.first == videoId } ?: return context.getString(R.string.sb_mark_first)
        val start = marked.second
        val end = if (endMs >= 0) endMs else player.currentPosition
        if (end - start < SponsorBlockSegments.MINIMUM_SUBMITTED_MS) return context.getString(R.string.sb_end_before_start)
        val duration = player.duration.takeIf { it != C.TIME_UNSET && it > 0 } ?: 0L
        val userId = settings.sponsorBlockUserId
        markedStart = null
        changed()
        executor.execute {
            val message = try {
                SponsorBlockClient.submit(videoId, userId, start, end, category, duration)
                context.getString(R.string.sb_submitted)
            } catch (exc: SponsorBlockException) {
                errorText(exc, context.getString(R.string.sb_segment_refused))
            }
            handler.post { if (!released) notice(message, AnnounceKind.CONFIRMATIONS) }
        }
        return context.getString(R.string.sb_submitting)
    }

    fun vote(up: Boolean): String {
        val (videoId, problem) = contributionTarget()
        if (videoId == null) return problem
        val segment = lastHere()?.takeIf { it.uuid.isNotEmpty() } ?: return context.getString(R.string.sb_nothing_to_vote)
        val userId = settings.sponsorBlockUserId
        executor.execute {
            val message = try {
                SponsorBlockClient.vote(segment.uuid, userId, up)
                context.getString(R.string.sb_voted)
            } catch (exc: SponsorBlockException) {
                errorText(exc, context.getString(R.string.sb_vote_refused))
            }
            handler.post { if (!released) notice(message, AnnounceKind.CONFIRMATIONS) }
        }
        return ""
    }

    private fun errorText(exc: SponsorBlockException, refused: String): String = when (exc.code) {
        429 -> context.getString(R.string.sb_too_many_requests)
        HttpURLConnection.HTTP_CONFLICT -> context.getString(R.string.sb_already_sent)
        HttpURLConnection.HTTP_NOT_FOUND -> context.getString(R.string.sb_not_found)
        HttpURLConnection.HTTP_BAD_REQUEST, HttpURLConnection.HTTP_FORBIDDEN ->
            if (exc.reason.isEmpty()) refused else context.getString(R.string.sb_refused_reason, refused, exc.reason)
        else -> context.getString(R.string.sb_unreachable)
    }

    /** O que as telas precisam: se o vídeo atual tem SponsorBlock, o trecho avisado, o último e o início marcado. */
    fun putState(extras: Bundle) {
        val videoId = currentVideoId()
        extras.putBoolean(PlaybackCommands.EXTRA_SB_VIDEO, videoId != null)
        extras.putBoolean(PlaybackCommands.EXTRA_SB_PENDING, pending != null && videoId != null)
        extras.putBoolean(PlaybackCommands.EXTRA_SB_LAST, lastHere() != null)
        extras.putLong(PlaybackCommands.EXTRA_SB_MARK_START, markedStart?.takeIf { it.first == videoId }?.second ?: -1L)
    }

    private companion object {
        const val TICK_MS = 250L
        /** Quando a busca falha (rede ou servidor), tenta de novo algumas vezes neste intervalo. */
        const val FETCH_RETRY_MS = 30_000L
        const val FETCH_MAX_ATTEMPTS = 3
    }
}

/** Os nomes das categorias do SponsorBlock, os mesmos do Windows. */
object SponsorBlockLabels {
    fun category(context: Context, category: String): String = when (category) {
        "sponsor" -> context.getString(R.string.sb_category_sponsor)
        "selfpromo" -> context.getString(R.string.sb_category_selfpromo)
        "interaction" -> context.getString(R.string.sb_category_interaction)
        "intro" -> context.getString(R.string.sb_category_intro)
        "outro" -> context.getString(R.string.sb_category_outro)
        "preview" -> context.getString(R.string.sb_category_preview)
        "hook" -> context.getString(R.string.sb_category_hook)
        "filler" -> context.getString(R.string.sb_category_filler)
        "music_offtopic" -> context.getString(R.string.sb_category_music_offtopic)
        else -> category
    }
}

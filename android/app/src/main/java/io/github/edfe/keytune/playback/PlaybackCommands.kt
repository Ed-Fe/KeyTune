package io.github.edfe.keytune.playback

import android.os.Bundle
import androidx.media3.session.SessionCommand

/**
 * Os comandos do KeyTune que não fazem parte do player padrão. Só as telas do próprio
 * app recebem esses comandos; outros controles (relógio, carro, fones) ficam com os comuns.
 */
object PlaybackCommands {
    const val AB_PRESS = "io.github.edfe.keytune.AB_PRESS"
    const val AB_BOOKMARKS = "io.github.edfe.keytune.AB_BOOKMARKS"
    const val AB_CLEAR = "io.github.edfe.keytune.AB_CLEAR"
    const val SET_SKIP_SILENCE = "io.github.edfe.keytune.SET_SKIP_SILENCE"
    /** O modo de repetição do Windows, em [ARG_MODE]: um dos [io.github.edfe.keytune.core.RepeatModes]. */
    const val SET_REPEAT = "io.github.edfe.keytune.SET_REPEAT"
    /** Passa ao modo de repetição seguinte, na ordem da tecla R do Windows; o serviço sabe qual é o atual. */
    const val CYCLE_REPEAT = "io.github.edfe.keytune.CYCLE_REPEAT"
    /** Liga ou desliga ([ARG_ENABLED]) a reprodução automática, como no Windows. */
    const val SET_AUTOPLAY_NEXT = "io.github.edfe.keytune.SET_AUTOPLAY_NEXT"
    /** Liga o temporizador: [ARG_MINUTES] minutos, ou 0 para pausar ao fim da faixa atual. */
    const val SLEEP_SET = "io.github.edfe.keytune.SLEEP_SET"
    const val SLEEP_CANCEL = "io.github.edfe.keytune.SLEEP_CANCEL"
    /** Relê os ajustes do equalizador e aplica no player. */
    const val EQ_APPLY = "io.github.edfe.keytune.EQ_APPLY"
    /** Relê o AutoDJ das Preferências e das playlists e prepara de novo a próxima transição. */
    const val AUTODJ_REFRESH = "io.github.edfe.keytune.AUTODJ_REFRESH"
    /**
     * A sessão AutoDJ ("Tocar com AutoDJ"): começar com a playlist [ARG_PLAYLIST] a partir de
     * [ARG_INDEX], trocar a próxima, recalcular a sequência, pausar ou retomar a preparação e encerrar.
     */
    const val AUTODJ_SESSION_START = "io.github.edfe.keytune.AUTODJ_SESSION_START"
    const val AUTODJ_SESSION_NEXT = "io.github.edfe.keytune.AUTODJ_SESSION_NEXT"
    const val AUTODJ_SESSION_RECALCULATE = "io.github.edfe.keytune.AUTODJ_SESSION_RECALCULATE"
    const val AUTODJ_SESSION_PREPARATION = "io.github.edfe.keytune.AUTODJ_SESSION_PREPARATION"
    const val AUTODJ_SESSION_END = "io.github.edfe.keytune.AUTODJ_SESSION_END"
    /** Capítulos: o próximo, o anterior, um da lista ([ARG_INDEX]) e pedir os do vídeo do YouTube. */
    const val CHAPTER_NEXT = "io.github.edfe.keytune.CHAPTER_NEXT"
    const val CHAPTER_PREVIOUS = "io.github.edfe.keytune.CHAPTER_PREVIOUS"
    const val CHAPTER_GO = "io.github.edfe.keytune.CHAPTER_GO"
    /** Troca somente o áudio do vídeo local atual: revisão do catálogo e índice da lista. */
    const val SET_LOCAL_AUDIO_TRACK = "io.github.edfe.keytune.SET_LOCAL_AUDIO_TRACK"
    const val CHAPTERS_REQUEST = "io.github.edfe.keytune.CHAPTERS_REQUEST"
    /** SponsorBlock: pular o trecho avisado, voltar ao último pulado, marcar o início, enviar ([ARG_CATEGORY]) e votar ([ARG_ENABLED] é a favor). */
    const val SB_SKIP = "io.github.edfe.keytune.SB_SKIP"
    const val SB_UNDO = "io.github.edfe.keytune.SB_UNDO"
    const val SB_MARK_START = "io.github.edfe.keytune.SB_MARK_START"
    const val SB_SUBMIT = "io.github.edfe.keytune.SB_SUBMIT"
    const val SB_VOTE = "io.github.edfe.keytune.SB_VOTE"
    /** Relê as Preferências do SponsorBlock. */
    const val SB_REFRESH = "io.github.edfe.keytune.SB_REFRESH"
    /** As Preferências mudaram o intervalo das notificações do YouTube. */
    const val YT_NOTIFY_REFRESH = "io.github.edfe.keytune.YT_NOTIFY_REFRESH"
    /**
     * Vem logo antes dos itens de uma lista nova que não é playlist salva: a ordem aleatória e
     * a repetição com que ela começa, em [NewListModes.ARG_SHUFFLE] e [NewListModes.ARG_REPEAT].
     */
    const val NEW_LIST_MODES = "io.github.edfe.keytune.NEW_LIST_MODES"

    const val ARG_ENABLED = "enabled"
    const val ARG_MINUTES = "minutes"
    const val ARG_INDEX = "index"
    const val ARG_CATEGORY = "category"
    const val ARG_END_MS = "end_ms"
    const val ARG_PLAYLIST = "playlist"
    const val ARG_MODE = "mode"
    const val ARG_AUDIO_TRACK_REVISION = "audio_track_revision"

    /** Na resposta de um comando: a frase que a tela anuncia. */
    const val RESULT_MESSAGE = "message"

    // O estado que o serviço publica nos extras da sessão.
    const val EXTRA_AB_START = "ab_start_ms"
    const val EXTRA_AB_END = "ab_end_ms"
    const val EXTRA_AB_PENDING = "ab_pending_ms"
    const val EXTRA_SKIP_SILENCE = "skip_silence"
    /** "Tocar apenas esta faixa" está ligado (o player fica sem repetição). */
    const val EXTRA_REPEAT_STOP = "repeat_stop"
    /** A música que a rádio atual diz que está tocando (o título ICY, já limpo); ausente fora de uma rádio ou sem título. */
    const val EXTRA_RADIO_TITLE = "radio_title"
    const val EXTRA_AUTOPLAY_NEXT = "autoplay_next"
    const val EXTRA_NOTICE = "notice"
    const val EXTRA_NOTICE_SEQUENCE = "notice_sequence"
    /** De que tipo é o aviso: a chave de um [io.github.edfe.keytune.core.AnnounceKind]. */
    const val EXTRA_NOTICE_KIND = "notice_kind"
    /** Quando o temporizador termina, no relógio de [android.os.SystemClock.elapsedRealtime]. */
    const val EXTRA_SLEEP_AT = "sleep_at_elapsed_ms"
    const val EXTRA_SLEEP_END_OF_ITEM = "sleep_end_of_item"
    /** O aparelho oferece equalizador para o player. */
    const val EXTRA_EQ_AVAILABLE = "eq_available"
    /** O aparelho tem o processador de dinâmica (Android 9 ou mais novo): compressor e ReplayGain funcionam. */
    const val EXTRA_EQ_DYNAMICS = "eq_dynamics"
    /** A playlist do item que toca, se ele veio de uma: a tela do equalizador mostra o equalizador próprio dela. */
    const val EXTRA_EQ_PLAYLIST = "eq_playlist"
    /**
     * As tags da faixa que toca têm o ganho de ReplayGain da faixa (o player o aplica com o
     * ReplayGain ligado e o processador de dinâmica), e de qual mídia são essas tags.
     */
    const val EXTRA_REPLAYGAIN_TAGGED = "replaygain_tagged"
    const val EXTRA_REPLAYGAIN_MEDIA = "replaygain_media"
    /** Os capítulos da mídia atual: de qual mídia são, os títulos, os inícios e se ainda estão chegando. */
    const val EXTRA_CHAPTERS_MEDIA = "chapters_media"
    const val EXTRA_CHAPTER_TITLES = "chapter_titles"
    const val EXTRA_CHAPTER_STARTS = "chapter_starts_ms"
    const val EXTRA_CHAPTERS_LOADING = "chapters_loading"
    const val EXTRA_AUDIO_TRACK_MEDIA = "audio_track_media"
    const val EXTRA_AUDIO_TRACK_REVISION = "audio_track_revision"
    const val EXTRA_AUDIO_TRACK_LABELS = "audio_track_labels"
    const val EXTRA_AUDIO_TRACK_SELECTED = "audio_track_selected"
    /** SponsorBlock: se a mídia atual é um vídeo do YouTube, se há trecho avisado, se há um último trecho e o início marcado (ou -1). */
    const val EXTRA_SB_VIDEO = "sb_video"
    const val EXTRA_SB_PENDING = "sb_pending"
    const val EXTRA_SB_LAST = "sb_last"
    const val EXTRA_SB_MARK_START = "sb_mark_start_ms"
    /** A sessão AutoDJ, quando há uma: um Bundle com as chaves SESSION_* abaixo. */
    const val EXTRA_AUTODJ_SESSION = "autodj_session"
    const val SESSION_SOURCE = "source"
    const val SESSION_REMAINING = "remaining"
    const val SESSION_PAUSED = "paused"
    /** O que o AutoDJ está fazendo: IDLE, PAUSED, ANALYZING, READY ou NO_MATCH. */
    const val SESSION_ACTIVITY = "activity"
    /** As faixas depois da atual que já têm análise. */
    const val SESSION_ANALYZED = "analyzed"
    /** A transição pronta para a próxima (só quando há uma). */
    const val SESSION_NEXT_ID = "next_id"
    const val SESSION_FALLBACK = "fallback"
    const val SESSION_REASON = "reason"
    const val SESSION_BEATS = "beats"
    const val SESSION_TEMPO = "tempo_ratio"
    const val SESSION_GAIN = "gain_db"
    const val SESSION_VOCALS = "vocals"
    const val SESSION_OUT_BPM = "outgoing_bpm"
    const val SESSION_IN_BPM = "incoming_bpm"

    val ALL = listOf(
        AB_PRESS, AB_BOOKMARKS, AB_CLEAR, SET_SKIP_SILENCE, SET_REPEAT, CYCLE_REPEAT, SET_AUTOPLAY_NEXT, SLEEP_SET, SLEEP_CANCEL, EQ_APPLY,
        CHAPTER_NEXT, CHAPTER_PREVIOUS, CHAPTER_GO, CHAPTERS_REQUEST, SET_LOCAL_AUDIO_TRACK, AUTODJ_REFRESH,
        SB_SKIP, SB_UNDO, SB_MARK_START, SB_SUBMIT, SB_VOTE, SB_REFRESH, YT_NOTIFY_REFRESH, NEW_LIST_MODES,
        AUTODJ_SESSION_START, AUTODJ_SESSION_NEXT, AUTODJ_SESSION_RECALCULATE, AUTODJ_SESSION_PREPARATION, AUTODJ_SESSION_END,
    )

    fun command(action: String) = SessionCommand(action, Bundle.EMPTY)
}

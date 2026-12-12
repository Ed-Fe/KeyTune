package io.github.edfe.keytune.core

/**
 * Os atalhos de teclado físico, com as mesmas teclas do KeyTune para Windows.
 *
 * Como no Windows, as teclas sem Ctrl ou Alt (Espaço, setas, letras) só valem com o foco
 * no player: em qualquer outra tela elas continuam andando pelas listas e escrevendo nos
 * campos. As com Ctrl ou Alt valem em qualquer tela, menos com o foco num campo de texto.
 *
 * Esta parte só monta a tabela e a procura; quem lê o teclado e faz cada coisa é a tela.
 */
object Shortcuts {
    enum class Key {
        SPACE, LEFT, RIGHT, UP, DOWN, HOME, END, PAGE_UP, PAGE_DOWN,
        PERIOD, COMMA, LEFT_BRACKET, RIGHT_BRACKET, BACKSLASH, F1, F3,
        A, B, C, D, E, F, G, H, I, J, K, L, M, N, P, Q, R, S, T, U, V, Y,
        DIGIT_0, DIGIT_1, DIGIT_2, DIGIT_3, DIGIT_4, DIGIT_5,
    }

    enum class Action {
        PLAY_PAUSE, SEEK_BACK, SEEK_FORWARD, SEEK_BACK_MINUTE, SEEK_FORWARD_MINUTE,
        VOLUME_UP, VOLUME_DOWN, GO_START, GO_END,
        CHAPTER_PREVIOUS, CHAPTER_NEXT, CHAPTER_LIST,
        BOOKMARK_ADD, BOOKMARK_PREVIOUS, BOOKMARK_NEXT, BOOKMARK_LIST,
        AB_PRESS, AB_BOOKMARKS,
        STOP, TRACK_PREVIOUS, TRACK_NEXT, SHUFFLE, REPEAT,
        SPEED_UP, SPEED_DOWN, SPEED_RESET, PITCH_UP, PITCH_DOWN, PITCH_RESET,
        ANNOUNCE_TIME, ANNOUNCE_VOLUME, ANNOUNCE_STATUS,
        QUEUE, SLEEP_TIMER, EQUALIZER, KEYTUBE, RADIOS, PODCASTS, PREFERENCES, TRACK_INFO, HELP,
        SPONSORBLOCK_SKIP, SPONSORBLOCK_UNDO, SPONSORBLOCK_MARK_START, SPONSORBLOCK_SUBMIT, SPONSORBLOCK_VOTE_UP, SPONSORBLOCK_VOTE_DOWN,
        FAVORITE, RATE_0, RATE_1, RATE_2, RATE_3, RATE_4, RATE_5, HISTORY, CONTINUE_LISTENING, KEYTUBE_RADIO, DOWNLOAD, CONVERT, SAVE_EFFECT_COPY,
        RELATED_AUTOPLAY, READ_SUBTITLES, FIND, FIND_NEXT, FIND_PREVIOUS,
        YT_LIKE, YT_DISLIKE, YT_ADD_TO_PLAYLIST, COMMENTS, LYRICS, EDIT_TAGS, COPY_LINK,
        EQ_PRESET_NEXT, EQ_PRESET_PREVIOUS, LIBRARY_SEARCH, TOGGLE_VIDEO,
    }

    data class Chord(
        val key: Key,
        val ctrl: Boolean = false,
        val alt: Boolean = false,
        val shift: Boolean = false,
    ) {
        /** Sem Ctrl e sem Alt: tecla que só vale no player (o F1 e o F3 valem em todo lugar). */
        val playerOnly: Boolean get() = !ctrl && !alt && key != Key.F1 && key != Key.F3
    }

    data class Shortcut(val chord: Chord, val action: Action)

    private fun plain(key: Key, action: Action) = Shortcut(Chord(key), action)
    private fun shift(key: Key, action: Action) = Shortcut(Chord(key, shift = true), action)
    private fun ctrl(key: Key, action: Action) = Shortcut(Chord(key, ctrl = true), action)
    private fun ctrlShift(key: Key, action: Action) = Shortcut(Chord(key, ctrl = true, shift = true), action)
    private fun ctrlAlt(key: Key, action: Action) = Shortcut(Chord(key, ctrl = true, alt = true), action)

    /** Na ordem em que a lista de atalhos (F1) mostra. */
    val ALL: List<Shortcut> = listOf(
        // No player, como no Windows com o foco no player.
        plain(Key.SPACE, Action.PLAY_PAUSE),
        plain(Key.LEFT, Action.SEEK_BACK),
        plain(Key.RIGHT, Action.SEEK_FORWARD),
        shift(Key.LEFT, Action.SEEK_BACK_MINUTE),
        shift(Key.RIGHT, Action.SEEK_FORWARD_MINUTE),
        plain(Key.UP, Action.VOLUME_UP),
        plain(Key.DOWN, Action.VOLUME_DOWN),
        plain(Key.HOME, Action.GO_START),
        plain(Key.END, Action.GO_END),
        plain(Key.PAGE_UP, Action.CHAPTER_PREVIOUS),
        plain(Key.PAGE_DOWN, Action.CHAPTER_NEXT),
        shift(Key.PAGE_UP, Action.BOOKMARK_PREVIOUS),
        shift(Key.PAGE_DOWN, Action.BOOKMARK_NEXT),
        plain(Key.L, Action.AB_PRESS),
        shift(Key.L, Action.AB_BOOKMARKS),
        plain(Key.E, Action.SHUFFLE),
        plain(Key.R, Action.REPEAT),
        plain(Key.A, Action.RELATED_AUTOPLAY),
        plain(Key.RIGHT_BRACKET, Action.SPEED_UP),
        plain(Key.LEFT_BRACKET, Action.SPEED_DOWN),
        plain(Key.BACKSLASH, Action.SPEED_RESET),
        shift(Key.RIGHT_BRACKET, Action.PITCH_UP),
        shift(Key.LEFT_BRACKET, Action.PITCH_DOWN),
        shift(Key.BACKSLASH, Action.PITCH_RESET),
        plain(Key.T, Action.ANNOUNCE_TIME),
        plain(Key.V, Action.ANNOUNCE_VOLUME),
        plain(Key.S, Action.ANNOUNCE_STATUS),
        // Em qualquer tela.
        ctrl(Key.PAGE_UP, Action.TRACK_PREVIOUS),
        ctrl(Key.PAGE_DOWN, Action.TRACK_NEXT),
        ctrl(Key.PERIOD, Action.STOP),
        ctrl(Key.M, Action.BOOKMARK_ADD),
        ctrlAlt(Key.M, Action.BOOKMARK_LIST),
        ctrlAlt(Key.P, Action.CHAPTER_LIST),
        ctrlShift(Key.Q, Action.QUEUE),
        ctrlShift(Key.D, Action.SLEEP_TIMER),
        ctrlShift(Key.E, Action.EQUALIZER),
        ctrlShift(Key.Y, Action.KEYTUBE),
        ctrlShift(Key.N, Action.RADIOS),
        ctrlShift(Key.P, Action.PODCASTS),
        ctrlShift(Key.I, Action.TRACK_INFO),
        ctrl(Key.D, Action.FAVORITE),
        ctrl(Key.DIGIT_0, Action.RATE_0),
        ctrl(Key.DIGIT_1, Action.RATE_1),
        ctrl(Key.DIGIT_2, Action.RATE_2),
        ctrl(Key.DIGIT_3, Action.RATE_3),
        ctrl(Key.DIGIT_4, Action.RATE_4),
        ctrl(Key.DIGIT_5, Action.RATE_5),
        ctrlShift(Key.H, Action.HISTORY),
        ctrlShift(Key.R, Action.CONTINUE_LISTENING),
        ctrl(Key.R, Action.KEYTUBE_RADIO),
        ctrlShift(Key.B, Action.DOWNLOAD),
        ctrlShift(Key.K, Action.CONVERT),
        ctrlAlt(Key.S, Action.SAVE_EFFECT_COPY),
        ctrlAlt(Key.G, Action.READ_SUBTITLES),
        // A mídia atual, com as teclas do Windows. O Alt+Seta para a esquerda e para a direita
        // (faixa anterior e próxima) fica de fora: no Android essas teclas são do TalkBack.
        ctrl(Key.L, Action.YT_LIKE),
        ctrlShift(Key.L, Action.YT_DISLIKE),
        ctrlShift(Key.A, Action.YT_ADD_TO_PLAYLIST),
        ctrlShift(Key.M, Action.COMMENTS),
        ctrlAlt(Key.L, Action.LYRICS),
        ctrl(Key.I, Action.EDIT_TAGS),
        ctrlShift(Key.C, Action.COPY_LINK),
        ctrlAlt(Key.PERIOD, Action.EQ_PRESET_NEXT),
        ctrlAlt(Key.COMMA, Action.EQ_PRESET_PREVIOUS),
        ctrlAlt(Key.V, Action.TOGGLE_VIDEO),
        ctrl(Key.G, Action.LIBRARY_SEARCH),
        // O Localizar das listas, como no Windows: Ctrl+F pergunta o texto, F3 e Shift+F3 andam nos resultados.
        ctrl(Key.F, Action.FIND),
        plain(Key.F3, Action.FIND_NEXT),
        shift(Key.F3, Action.FIND_PREVIOUS),
        // O SponsorBlock, com as teclas do Windows.
        ctrl(Key.J, Action.SPONSORBLOCK_SKIP),
        ctrlShift(Key.J, Action.SPONSORBLOCK_UNDO),
        ctrl(Key.LEFT_BRACKET, Action.SPONSORBLOCK_MARK_START),
        ctrl(Key.RIGHT_BRACKET, Action.SPONSORBLOCK_SUBMIT),
        ctrl(Key.U, Action.SPONSORBLOCK_VOTE_UP),
        ctrlShift(Key.U, Action.SPONSORBLOCK_VOTE_DOWN),
        ctrl(Key.COMMA, Action.PREFERENCES),
        plain(Key.F1, Action.HELP),
    )

    private val byChord: Map<Chord, Action> = ALL.associate { it.chord to it.action }

    /** A ação da combinação, ou null. As teclas só do player não valem fora dele. */
    fun find(chord: Chord, onPlayer: Boolean): Action? {
        if (chord.playerOnly && !onPlayer) return null
        return byChord[chord]
    }

    // --- Velocidade e tom, com os passos e os limites do Windows ----------------

    const val SPEED_STEP = 0.25f
    const val SPEED_MIN = 0.25f
    const val SPEED_MAX = 3f
    const val PITCH_MIN = -12
    const val PITCH_MAX = 12

    /** As velocidades da escolha do player, como no Windows: de 0,25x a 3x, de 0,25 em 0,25. */
    val SPEED_CHOICES: List<Float> = (1..Math.round(SPEED_MAX / SPEED_STEP)).map { it * SPEED_STEP }

    /** A posição de [speed] em [SPEED_CHOICES], ou -1 quando ela não é exatamente uma delas. */
    fun speedChoiceIndex(speed: Float): Int = SPEED_CHOICES.indexOfFirst { Math.abs(it - speed) < SPEED_TOLERANCE }

    /** Só a diferença de arredondamento do float; 1,1x não conta como 1x nem como 1,25x. */
    private const val SPEED_TOLERANCE = 0.001f

    /** A velocidade depois de um passo, arredondada ao passo e dentro dos limites. */
    fun stepSpeed(current: Float, up: Boolean): Float {
        val steps = Math.round(current / SPEED_STEP)
        val next = (if (up) steps + 1 else steps - 1) * SPEED_STEP
        return next.coerceIn(SPEED_MIN, SPEED_MAX)
    }

    /** As estrelas de uma ação de avaliar (`Ctrl+0` a `Ctrl+5`), ou null. */
    fun ratingOf(action: Action): Int? = when (action) {
        Action.RATE_0 -> 0
        Action.RATE_1 -> 1
        Action.RATE_2 -> 2
        Action.RATE_3 -> 3
        Action.RATE_4 -> 4
        Action.RATE_5 -> 5
        else -> null
    }

    /**
     * O preset do equalizador depois de um giro do "dial" (`Ctrl+Alt+.` e `Ctrl+Alt+,`), como
     * no Windows: a posição em [ids], dando a volta nas pontas. Desligado, o primeiro giro só
     * liga no preset que já estava escolhido; um preset que sumiu volta ao primeiro.
     */
    fun dialIndex(ids: List<String>, currentId: String, enabled: Boolean, step: Int): Int {
        if (ids.isEmpty()) return -1
        val index = ids.indexOf(currentId)
        return when {
            index < 0 -> 0
            !enabled -> index
            else -> Math.floorMod(index + step, ids.size)
        }
    }

    fun stepPitch(current: Int, up: Boolean): Int = (if (up) current + 1 else current - 1).coerceIn(PITCH_MIN, PITCH_MAX)

    /** O tom em semitons vira a escala que o player usa: 12 semitons dobram a frequência. */
    fun pitchScale(semitones: Int): Float = Math.pow(2.0, semitones / 12.0).toFloat()

    /** O contrário de [pitchScale], arredondado ao semitom mais perto. */
    fun semitones(pitchScale: Float): Int =
        if (pitchScale <= 0f) 0 else Math.round(12 * Math.log(pitchScale.toDouble()) / Math.log(2.0)).toInt()
}

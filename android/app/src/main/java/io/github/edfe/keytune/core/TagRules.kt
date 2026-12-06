package io.github.edfe.keytune.core

/**
 * As regras do editor de tags, iguais às do `tags/editor.py` do Windows, sem ler nem
 * gravar arquivo nenhum: que arquivos aceitam tags, o número da faixa, a capa e o plano
 * do que gravar em cada arquivo quando vários são editados juntos.
 *
 * O editor mexe em cinco coisas: título, artista, álbum, número da faixa e capa. Só se
 * grava o que mudou; a remoção precisa ser marcada explicitamente.
 */
object TagRules {
    enum class Field { TITLE, ARTIST, ALBUM, TRACK }

    enum class Format { ID3, FLAC, OGG, MP4 }

    enum class CoverAction { KEEP, REPLACE, REMOVE }

    const val MIME_JPEG = "image/jpeg"
    const val MIME_PNG = "image/png"

    /** Uma capa maior que isto não é capa: é engano de arquivo (e o FLAC nem aceita). */
    const val MAX_COVER_BYTES = 10 * 1024 * 1024

    // O Opus fica de fora no Android: a biblioteca que grava as tags não o conhece.
    private val FORMAT_BY_EXTENSION = mapOf(
        "mp3" to Format.ID3,
        "flac" to Format.FLAC,
        "ogg" to Format.OGG,
        "oga" to Format.OGG,
        "m4a" to Format.MP4,
        "m4b" to Format.MP4,
        "mp4" to Format.MP4,
    )

    private val TRACK = Regex("""^\s*(\d{1,4})\s*(?:/\s*(\d{1,4})\s*)?$""")

    class Cover(val data: ByteArray, val mime: String)

    /** As tags que o editor mostra, como texto; [track] é "3" ou "3/12". */
    data class FileTags(
        val id: String,
        val title: String = "",
        val artist: String = "",
        val album: String = "",
        val track: String = "",
        val coverMime: String = "",
        val coverSize: Int = 0,
    ) {
        val hasCover: Boolean get() = coverMime.isNotEmpty()

        fun value(field: Field): String = when (field) {
            Field.TITLE -> title
            Field.ARTIST -> artist
            Field.ALBUM -> album
            Field.TRACK -> track
        }
    }

    /** O que gravar num arquivo: [fields] só tem os campos mudados ("" tira a tag). */
    data class Changes(
        val fields: Map<Field, String> = emptyMap(),
        val coverAction: CoverAction = CoverAction.KEEP,
        val cover: Cover? = null,
    ) {
        val isEmpty: Boolean get() = fields.isEmpty() && coverAction == CoverAction.KEEP
    }

    /** O formato das tags pelo nome do arquivo, ou `null` se o editor não o aceita. */
    fun formatOf(fileName: String): Format? = FORMAT_BY_EXTENSION[MediaTypes.extensionOf(fileName)]

    fun isTaggable(fileName: String): Boolean = formatOf(fileName) != null

    // --- Número da faixa ---------------------------------------------------------

    /** Resultado de [parseTrack]: vazio é (null, null), que tira o número da faixa. */
    data class Track(val number: Int?, val total: Int?)

    /** O número e o total de "3" ou "3/12"; `null` se o texto não serve. */
    fun parseTrack(text: String?): Track? {
        val value = text.orEmpty().trim()
        if (value.isEmpty()) return Track(null, null)
        val match = TRACK.matchEntire(value) ?: return null
        val number = match.groupValues[1].toInt()
        val total = match.groupValues[2].takeIf { it.isNotEmpty() }?.toInt()
        if (number < 1 || (total != null && total < 1)) return null
        return Track(number, total)
    }

    fun formatTrack(number: Int?, total: Int? = null): String = when {
        number == null || number == 0 -> ""
        total != null && total != 0 -> "$number/$total"
        else -> number.toString()
    }

    /** O número como o editor mostra ("03/12" vira "3/12"); texto estranho fica como veio. */
    fun normalizeTrack(text: String?): String {
        val value = text.orEmpty().trim()
        val parsed = parseTrack(value)
        if (parsed?.number == null) return value
        return formatTrack(parsed.number, parsed.total)
    }

    fun trackIsValid(text: String?): Boolean = parseTrack(text) != null

    // --- Capa -------------------------------------------------------------------

    /** O tipo da imagem pelos primeiros bytes; "" se não for JPEG nem PNG. */
    fun coverMimeFor(data: ByteArray): String = when {
        data.size >= 3 && data[0] == 0xFF.toByte() && data[1] == 0xD8.toByte() && data[2] == 0xFF.toByte() -> MIME_JPEG
        data.size >= 8 && data.copyOfRange(0, 8).contentEquals(PNG_SIGNATURE) -> MIME_PNG
        else -> ""
    }

    private val PNG_SIGNATURE = byteArrayOf(0x89.toByte(), 'P'.code.toByte(), 'N'.code.toByte(), 'G'.code.toByte(), 0x0D, 0x0A, 0x1A, 0x0A)

    /** A largura e a altura de uma imagem JPEG ou PNG, lidas do cabeçalho; `null` se não der. */
    fun imageSize(data: ByteArray): Pair<Int, Int>? {
        fun u8(i: Int) = data[i].toInt() and 0xFF
        fun u16(i: Int) = (u8(i) shl 8) or u8(i + 1)
        fun u32(i: Int) = (u16(i) shl 16) or u16(i + 2)
        return when (coverMimeFor(data)) {
            MIME_PNG -> if (data.size >= 24) (u32(16) to u32(20)).takeIf { it.first > 0 && it.second > 0 } else null
            MIME_JPEG -> {
                var i = 2
                while (i + 9 < data.size) {
                    if (u8(i) != 0xFF) return null
                    val marker = u8(i + 1)
                    if (marker == 0xFF) { i++; continue }
                    // Os marcadores SOF trazem o tamanho; DHT (C4), JPG (C8) e DAC (CC) não.
                    if (marker in 0xC0..0xCF && marker != 0xC4 && marker != 0xC8 && marker != 0xCC) {
                        return (u16(i + 7) to u16(i + 5)).takeIf { it.first > 0 && it.second > 0 }
                    }
                    if (marker == 0xD9 || marker == 0xDA) return null
                    i += 2 + u16(i + 2)
                }
                null
            }
            else -> null
        }
    }

    fun coverKind(mime: String): String = when (mime) {
        MIME_JPEG -> "JPEG"
        MIME_PNG -> "PNG"
        else -> ""
    }

    // --- Vários arquivos de uma vez ----------------------------------------------

    /** O valor que todos têm, ou `null` quando eles diferem. */
    fun commonValue(values: List<String>): String? {
        if (values.isEmpty()) return ""
        val first = values.first()
        return if (values.all { it == first }) first else null
    }

    /** Para cada campo, o texto que o campo mostra e se os arquivos diferem nele. */
    fun initialValues(files: List<FileTags>): Map<Field, Pair<String, Boolean>> =
        Field.entries.associateWith { field ->
            val common = commonValue(files.map { it.value(field) })
            if (common == null) "" to true else common to false
        }

    /** O número [position], mantendo o total que o arquivo já tinha ("3/12"), se couber. */
    fun numberedTrack(position: Int, currentTrack: String): String {
        val total = parseTrack(currentTrack)?.total
        return if (total != null && total >= position) formatTrack(position, total) else position.toString()
    }

    /**
     * O que gravar em cada arquivo, na ordem: só os arquivos que mudam. [edited] é o texto
     * final de cada campo; um campo conta como mudado quando difere do que o editor mostrou
     * ao abrir. Com [numberInOrder], cada arquivo recebe o número da sua posição na lista.
     */
    fun plan(
        files: List<FileTags>,
        edited: Map<Field, String>,
        numberInOrder: Boolean = false,
        coverAction: CoverAction = CoverAction.KEEP,
        cover: Cover? = null,
        clearFields: Set<Field> = emptySet(),
    ): List<Pair<FileTags, Changes>> {
        val initial = initialValues(files)
        val changed = LinkedHashMap<Field, String>()
        for (field in Field.entries) {
            if (field in clearFields) {
                changed[field] = ""
                continue
            }
            var value = edited[field].orEmpty().trim()
            if (value.isEmpty() || value == initial.getValue(field).first) continue
            if (field == Field.TRACK) value = normalizeTrack(value)
            if (value.isNotEmpty()) changed[field] = value
        }
        return files.mapIndexedNotNull { index, tags ->
            val fields = LinkedHashMap<Field, String>()
            for ((field, value) in changed) {
                if (field == Field.TRACK && numberInOrder) continue
                if (tags.value(field) != value) fields[field] = value
            }
            if (numberInOrder) {
                val number = numberedTrack(index + 1, tags.track)
                if (tags.track != number) fields[Field.TRACK] = number
            }
            val fileCover = if (coverAction == CoverAction.REMOVE && !tags.hasCover) CoverAction.KEEP else coverAction
            val changes = Changes(fields, fileCover, if (fileCover == CoverAction.REPLACE) cover else null)
            if (changes.isEmpty) null else tags to changes
        }
    }
}

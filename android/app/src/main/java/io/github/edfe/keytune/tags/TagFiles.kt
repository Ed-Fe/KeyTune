package io.github.edfe.keytune.tags

import io.github.edfe.keytune.core.TagRules
import org.jaudiotagger.audio.AudioFile
import org.jaudiotagger.audio.AudioFileIO
import org.jaudiotagger.audio.exceptions.CannotReadException
import org.jaudiotagger.audio.exceptions.CannotWriteException
import org.jaudiotagger.audio.exceptions.NoWritePermissionsException
import org.jaudiotagger.audio.exceptions.ReadOnlyFileException
import org.jaudiotagger.audio.flac.metadatablock.MetadataBlockDataPicture
import org.jaudiotagger.audio.mp3.MP3File
import org.jaudiotagger.tag.FieldKey
import org.jaudiotagger.tag.Tag
import org.jaudiotagger.tag.TagOptionSingleton
import org.jaudiotagger.tag.images.Artwork
import java.io.File
import java.io.IOException
import java.util.logging.Level
import java.util.logging.Logger

/**
 * Lê e grava as tags de um arquivo de áudio que está no armazenamento do app (o editor
 * copia o arquivo da biblioteca para cá, edita e devolve). Usa a jaudiotagger, que faz no
 * Android o que a mutagen faz no Windows: MP3 (ID3), FLAC, OGG Vorbis e M4A.
 *
 * Num MP3 a versão do ID3 que já existe fica; um MP3 sem tags ganha o ID3 2.3, como no
 * Windows. O ID3 1, se o arquivo tem, é refeito com os valores novos.
 */
object TagFiles {
    enum class Problem { UNSUPPORTED, READ_ONLY, DAMAGED }

    class TagFileException(val problem: Problem, cause: Throwable? = null) : IOException(problem.name, cause)

    init {
        // A capa é lida e gravada como bytes: nada de java.awt, que o Android não tem.
        TagOptionSingleton.getInstance().isAndroid = true
        Logger.getLogger("org.jaudiotagger").level = Level.OFF
    }

    /** As tags de [file] como o editor mostra; [id] identifica o arquivo no plano. */
    @Throws(TagFileException::class)
    fun read(file: File, id: String): TagRules.FileTags {
        val tag = open(file).tag
        val cover = tag?.let { safe { it.firstArtwork }?.binaryData }
        val coverMime = cover?.let { TagRules.coverMimeFor(it).ifEmpty { "image" } }.orEmpty()
        return TagRules.FileTags(
            id = id,
            title = tag.text(FieldKey.TITLE),
            artist = tag.text(FieldKey.ARTIST),
            album = tag.text(FieldKey.ALBUM),
            track = trackText(tag.text(FieldKey.TRACK), tag.text(FieldKey.TRACK_TOTAL)),
            coverMime = coverMime,
            coverSize = cover?.size ?: 0,
        )
    }

    /** Grava em [file] o que [changes] diz; o resto das tags fica como está. */
    @Throws(TagFileException::class)
    fun write(file: File, changes: TagRules.Changes) {
        if (changes.isEmpty) return
        val audio = open(file)
        val tag = audio.tagOrCreateAndSetDefault
        try {
            for ((field, value) in changes.fields) {
                when (field) {
                    TagRules.Field.TITLE -> tag.put(FieldKey.TITLE, value)
                    TagRules.Field.ARTIST -> tag.put(FieldKey.ARTIST, value)
                    TagRules.Field.ALBUM -> tag.put(FieldKey.ALBUM, value)
                    TagRules.Field.TRACK -> {
                        val track = TagRules.parseTrack(value) ?: throw TagFileException(Problem.DAMAGED)
                        tag.put(FieldKey.TRACK, track.number?.toString().orEmpty())
                        tag.put(FieldKey.TRACK_TOTAL, track.total?.toString().orEmpty())
                    }
                }
            }
            when (changes.coverAction) {
                TagRules.CoverAction.KEEP -> Unit
                TagRules.CoverAction.REMOVE -> tag.deleteArtworkField()
                TagRules.CoverAction.REPLACE -> {
                    val cover = changes.cover ?: throw TagFileException(Problem.DAMAGED)
                    tag.deleteArtworkField()
                    tag.setField(CoverArtwork(cover))
                }
            }
            // O ID3 1 só tem uns poucos campos curtos; ele é refeito do ID3 2 para não
            // ficar com os valores antigos.
            if (audio is MP3File && audio.hasID3v1Tag() && audio.hasID3v2Tag()) {
                audio.setID3v1Tag(audio.iD3v2Tag as org.jaudiotagger.tag.id3.AbstractTag)
            }
            audio.commit()
        } catch (exc: TagFileException) {
            throw exc
        } catch (exc: NoWritePermissionsException) {
            throw TagFileException(Problem.READ_ONLY, exc)
        } catch (exc: CannotWriteException) {
            throw TagFileException(Problem.DAMAGED, exc)
        } catch (exc: Exception) {
            throw TagFileException(Problem.DAMAGED, exc)
        }
    }

    private fun open(file: File): AudioFile {
        if (TagRules.formatOf(file.name) == null) throw TagFileException(Problem.UNSUPPORTED)
        return try {
            AudioFileIO.read(file)
        } catch (exc: ReadOnlyFileException) {
            throw TagFileException(Problem.READ_ONLY, exc)
        } catch (exc: CannotReadException) {
            throw TagFileException(Problem.DAMAGED, exc)
        } catch (exc: Exception) {
            throw TagFileException(Problem.DAMAGED, exc)
        }
    }

    /** "3" e "12" viram "3/12"; um número estranho fica como veio. */
    private fun trackText(number: String, total: String): String {
        val n = number.trim().toIntOrNull()
        val t = total.trim().toIntOrNull()
        if (n == null) return TagRules.normalizeTrack(number)
        return TagRules.formatTrack(n, t?.takeIf { it > 0 })
    }

    private fun Tag?.text(key: FieldKey): String = this?.let { tag -> safe { tag.getFirst(key) } }.orEmpty().trim()

    /** Um campo vazio tira a tag; os outros trocam o valor. */
    private fun Tag.put(key: FieldKey, value: String) {
        if (value.isEmpty()) {
            safe { deleteField(key) }
        } else {
            setField(key, value)
        }
    }

    private inline fun <T> safe(block: () -> T): T? =
        try {
            block()
        } catch (exc: UnsupportedOperationException) {
            null
        } catch (exc: RuntimeException) {
            null
        }

    /**
     * A capa nova. A jaudiotagger mede a imagem com o java.awt para o FLAC e o OGG, que o
     * Android não tem; aqui a medida vem do cabeçalho da própria imagem.
     */
    private class CoverArtwork(cover: TagRules.Cover) : Artwork {
        private var data = cover.data
        private var mime = cover.mime
        private var description = ""
        private var pictureType = 3 // capa da frente
        private var width = 0
        private var height = 0

        init {
            TagRules.imageSize(data)?.let { (w, h) ->
                width = w
                height = h
            }
        }

        override fun getBinaryData(): ByteArray = data
        override fun setBinaryData(binaryData: ByteArray) {
            data = binaryData
        }
        override fun getMimeType(): String = mime
        override fun setMimeType(mimeType: String) {
            mime = mimeType
        }
        override fun getDescription(): String = description
        override fun setDescription(description: String) {
            this.description = description
        }
        override fun getHeight(): Int = height
        override fun getWidth(): Int = width
        override fun setWidth(width: Int) {
            this.width = width
        }
        override fun setHeight(height: Int) {
            this.height = height
        }
        override fun setImageFromData(): Boolean = true
        override fun getImage(): Any = data
        override fun isLinked(): Boolean = false
        override fun setLinked(linked: Boolean) = Unit
        override fun getImageUrl(): String = ""
        override fun setImageUrl(imageUrl: String) = Unit
        override fun getPictureType(): Int = pictureType
        override fun setPictureType(pictureType: Int) {
            this.pictureType = pictureType
        }
        override fun setFromFile(file: File) = throw UnsupportedOperationException()
        override fun setFromMetadataBlockDataPicture(coverArt: MetadataBlockDataPicture) = throw UnsupportedOperationException()
    }
}

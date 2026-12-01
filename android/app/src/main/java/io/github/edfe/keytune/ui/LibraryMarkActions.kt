package io.github.edfe.keytune.ui

import android.content.Context
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.playback.MediaItems

/**
 * Favoritar e avaliar uma faixa, como o `Ctrl+D` e o `Ctrl+0` a `Ctrl+5` do Windows: pelo
 * menu de qualquer faixa ou pelo teclado, para a que está tocando. Cada mudança é falada,
 * porque o marcador não aparece no nome da faixa.
 */
object LibraryMarkActions {
    private fun app(context: Context) = context.applicationContext as KeyTuneApp

    /** Rádios têm os favoritos delas; o resto (arquivos, KeyTube, episódios) usa estes. */
    fun applies(item: MediaItem): Boolean =
        item.mediaId.isNotEmpty() && item.mediaMetadata.mediaType != MediaMetadata.MEDIA_TYPE_RADIO_STATION

    private fun label(context: Context, item: MediaItem): String =
        MediaItems.label(item.mediaMetadata).ifEmpty { context.getString(R.string.untitled) }

    fun toggleFavorite(context: Context, item: MediaItem): String {
        if (!applies(item)) return context.getString(R.string.marks_not_available)
        val name = label(context, item)
        val now = app(context).libraryMarks.change {
            it.toggleFavorite(item.mediaId, MediaItems.label(item.mediaMetadata), item.mediaMetadata.artist?.toString().orEmpty())
        } ?: return context.getString(R.string.marks_not_available)
        return context.getString(if (now) R.string.marks_favorited else R.string.marks_unfavorited, name)
    }

    fun rate(context: Context, item: MediaItem, rating: Int): String {
        if (!applies(item)) return context.getString(R.string.marks_not_available)
        val stars = LibraryMarks.clampRating(rating)
        app(context).libraryMarks.change {
            it.setRating(item.mediaId, stars, MediaItems.label(item.mediaMetadata), item.mediaMetadata.artist?.toString().orEmpty())
        }
        return context.getString(R.string.marks_rated, label(context, item), ratingText(context, stars))
    }

    /** Pergunta as estrelas, já na avaliação de agora. */
    fun chooseRating(context: Context, item: MediaItem, announce: (String) -> Unit) {
        val current = app(context).libraryMarks.marks.rating(item.mediaId)
        val options = (0..LibraryMarks.MAX_RATING).map { ratingText(context, it) }
        Dialogs.choose(context, context.getString(R.string.marks_rate), options, checked = current) { stars ->
            announce(rate(context, item, stars))
        }
    }

    fun ratingText(context: Context, stars: Int): String = when (stars) {
        0 -> context.getString(R.string.marks_rating_none)
        1 -> context.getString(R.string.marks_rating_one)
        else -> context.getString(R.string.marks_rating_many, stars)
    }

    /**
     * Os marcadores de uma mídia para o detalhe da linha, como os que o Windows põe ao lado do
     * nome: "Favorito, 5 estrelas". Vazio quando ela não tem nenhum.
     */
    fun marksText(context: Context, mediaId: String): String {
        val record = app(context).libraryMarks.marks.record(mediaId) ?: return ""
        return listOfNotNull(
            context.getString(R.string.info_favorite).takeIf { record.favorite },
            ratingText(context, record.rating).takeIf { record.rating > 0 },
        ).joinToString(", ")
    }

    /** As linhas da janela de informações: favorito, avaliação e quantas vezes tocou. */
    fun infoLines(context: Context, item: MediaItem): List<String> {
        if (!applies(item)) return emptyList()
        val record = app(context).libraryMarks.marks.record(item.mediaId) ?: return emptyList()
        return buildList {
            if (record.favorite) add(context.getString(R.string.info_favorite))
            if (record.rating > 0) add(context.getString(R.string.info_rating, ratingText(context, record.rating)))
            if (record.playCount > 0) add(context.getString(R.string.info_play_count, record.playCount))
        }
    }

    /** As ações do menu da faixa. */
    fun rowActions(context: Context, item: MediaItem, announce: (String) -> Unit): List<RowAction> {
        if (!applies(item)) return emptyList()
        val favorite = app(context).libraryMarks.marks.isFavorite(item.mediaId)
        return listOf(
            RowAction(context.getString(if (favorite) R.string.marks_unfavorite else R.string.marks_favorite)) {
                announce(toggleFavorite(context, item))
            },
            RowAction(context.getString(R.string.marks_rate)) { chooseRating(context, item, announce) },
        )
    }
}

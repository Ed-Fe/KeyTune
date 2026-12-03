package io.github.edfe.keytune.ui

import android.content.Context
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.AudioEffects
import io.github.edfe.keytune.core.EqualizerCurves.Preset

/**
 * Os nomes e as descrições do equalizador, os mesmos do Windows: os presets, os efeitos, o
 * compressor e o ReplayGain. A tela do equalizador, as opções do player e o teclado (o dial
 * dos presets) dizem do mesmo jeito.
 */
object EqualizerLabels {
    /** O nome que a lista mostra: o do Windows para um embutido, o que a pessoa deu para um personalizado. */
    fun presetName(context: Context, preset: Preset): String {
        val key = preset.key ?: return preset.name ?: context.getString(R.string.equalizer_custom_name)
        return context.getString(
            when (key) {
                "classical" -> R.string.eq_preset_classical
                "club" -> R.string.eq_preset_club
                "dance" -> R.string.eq_preset_dance
                "fullbass" -> R.string.eq_preset_fullbass
                "fullbasstreble" -> R.string.eq_preset_fullbasstreble
                "fulltreble" -> R.string.eq_preset_fulltreble
                "headphones" -> R.string.eq_preset_headphones
                "largehall" -> R.string.eq_preset_largehall
                "live" -> R.string.eq_preset_live
                "party" -> R.string.eq_preset_party
                "pop" -> R.string.eq_preset_pop
                "reggae" -> R.string.eq_preset_reggae
                "rock" -> R.string.eq_preset_rock
                "ska" -> R.string.eq_preset_ska
                "soft" -> R.string.eq_preset_soft
                "softrock" -> R.string.eq_preset_softrock
                "techno" -> R.string.eq_preset_techno
                "fmradio" -> R.string.eq_preset_fmradio
                "fmradiowarm" -> R.string.eq_preset_fmradiowarm
                "amradio" -> R.string.eq_preset_amradio
                "telephone" -> R.string.eq_preset_telephone
                "vinyl" -> R.string.eq_preset_vinyl
                "neighborparty" -> R.string.eq_preset_neighborparty
                "carsound" -> R.string.eq_preset_carsound
                else -> R.string.eq_preset_flat
            },
        )
    }

    fun presetDescription(context: Context, preset: Preset): String {
        val key = preset.key ?: return context.getString(R.string.equalizer_custom_description)
        return context.getString(
            when (key) {
                "classical" -> R.string.eq_desc_classical
                "club" -> R.string.eq_desc_club
                "dance" -> R.string.eq_desc_dance
                "fullbass" -> R.string.eq_desc_fullbass
                "fullbasstreble" -> R.string.eq_desc_fullbasstreble
                "fulltreble" -> R.string.eq_desc_fulltreble
                "headphones" -> R.string.eq_desc_headphones
                "largehall" -> R.string.eq_desc_largehall
                "live" -> R.string.eq_desc_live
                "party" -> R.string.eq_desc_party
                "pop" -> R.string.eq_desc_pop
                "reggae" -> R.string.eq_desc_reggae
                "rock" -> R.string.eq_desc_rock
                "ska" -> R.string.eq_desc_ska
                "soft" -> R.string.eq_desc_soft
                "softrock" -> R.string.eq_desc_softrock
                "techno" -> R.string.eq_desc_techno
                "fmradio" -> R.string.eq_desc_fmradio
                "fmradiowarm" -> R.string.eq_desc_fmradiowarm
                "amradio" -> R.string.eq_desc_amradio
                "telephone" -> R.string.eq_desc_telephone
                "vinyl" -> R.string.eq_desc_vinyl
                "neighborparty" -> R.string.eq_desc_neighborparty
                "carsound" -> R.string.eq_desc_carsound
                else -> R.string.eq_desc_flat
            },
        )
    }

    fun effectLabel(context: Context, effect: String): String = context.getString(
        when (effect) {
            AudioEffects.EIGHT_D -> R.string.effect_8d
            AudioEffects.CONCERT_HALL -> R.string.effect_hall
            AudioEffects.CINEMA -> R.string.effect_cinema
            else -> R.string.effect_none
        },
    )

    fun effectDescription(context: Context, effect: String): String = context.getString(
        when (effect) {
            AudioEffects.EIGHT_D -> R.string.effect_8d_desc
            AudioEffects.CONCERT_HALL -> R.string.effect_hall_desc
            AudioEffects.CINEMA -> R.string.effect_cinema_desc
            else -> R.string.effect_none_desc
        },
    )

    fun compressorLabel(context: Context, mode: String): String = context.getString(
        when (mode) {
            AudioDynamics.COMPRESSOR_LIGHT -> R.string.compressor_light
            AudioDynamics.COMPRESSOR_STRONG -> R.string.compressor_strong
            AudioDynamics.COMPRESSOR_NIGHT -> R.string.compressor_night
            else -> R.string.audio_mode_off
        },
    )

    fun compressorDescription(context: Context, mode: String): String = context.getString(
        when (mode) {
            AudioDynamics.COMPRESSOR_LIGHT -> R.string.compressor_light_desc
            AudioDynamics.COMPRESSOR_STRONG -> R.string.compressor_strong_desc
            AudioDynamics.COMPRESSOR_NIGHT -> R.string.compressor_night_desc
            else -> R.string.compressor_off_desc
        },
    )

    fun replayGainLabel(context: Context, mode: String): String = context.getString(
        when (mode) {
            AudioDynamics.REPLAYGAIN_TRACK -> R.string.replaygain_track
            AudioDynamics.REPLAYGAIN_ALBUM -> R.string.replaygain_album
            else -> R.string.audio_mode_off
        },
    )

    fun replayGainDescription(context: Context, mode: String): String = context.getString(
        when (mode) {
            AudioDynamics.REPLAYGAIN_TRACK -> R.string.replaygain_track_desc
            AudioDynamics.REPLAYGAIN_ALBUM -> R.string.replaygain_album_desc
            else -> R.string.replaygain_off_desc
        },
    )
}

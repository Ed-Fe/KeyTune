package io.github.edfe.keytune.ui

import android.content.Context
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.AudioEffects
import io.github.edfe.keytune.core.EffectCopyPlan
import io.github.edfe.keytune.core.EffectCopyText

/**
 * Os textos de "Salvar cópia com os efeitos atuais": a caixa de cada efeito, com o valor de
 * agora ("Tom: +2 semitons"), e o sufixo e o título da cópia ("tom +2, 1,25x"). Os valores
 * saem como nas opções do player e no equalizador.
 */
object EffectCopyLabels {
    fun effect(context: Context, id: String, effects: EffectCopyPlan.Effects): String = when (id) {
        EffectCopyPlan.PITCH -> context.getString(
            R.string.effect_copy_pitch, PlayerStateText.pitchText(context, effects.pitchSemitones),
        )
        EffectCopyPlan.SPEED -> context.getString(R.string.effect_copy_speed, PlayerStateText.speedText(effects.speed))
        EffectCopyPlan.EQUALIZER -> context.getString(R.string.effect_copy_equalizer, effects.equalizerName)
        EffectCopyPlan.SPECIAL -> context.getString(
            R.string.effect_copy_special, EqualizerLabels.effectLabel(context, AudioEffects.normalize(effects.specialEffect)),
        )
        EffectCopyPlan.NORMALIZATION -> context.getString(R.string.effect_copy_normalization)
        EffectCopyPlan.COMPRESSOR -> context.getString(
            R.string.effect_copy_compressor,
            EqualizerLabels.compressorLabel(context, AudioDynamics.normalizeCompressorMode(effects.compressorMode)),
        )
        EffectCopyPlan.REPLAYGAIN -> context.getString(
            R.string.effect_copy_replaygain,
            EqualizerLabels.replayGainLabel(context, AudioDynamics.normalizeReplayGainMode(effects.replayGainMode)),
        )
        else -> id
    }

    /**
     * O sufixo do nome da cópia: "tom +2, 1,25x", "tom +2, efeitos" ou "efeitos", com os efeitos
     * que entram de fato nela ([applied], de `EffectCopyPlan.applied`).
     */
    fun suffix(context: Context, effects: EffectCopyPlan.Effects, applied: Collection<String>): String =
        EffectCopyText.suffixText(
            EffectCopyText.suffix(effects, applied),
            pitch = { context.getString(R.string.effect_copy_suffix_pitch, it) },
            speed = PlayerStateText::speedText,
            others = context.getString(R.string.effect_copy_suffix_effects),
        )
}

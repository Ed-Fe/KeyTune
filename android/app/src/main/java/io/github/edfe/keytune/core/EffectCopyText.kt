package io.github.edfe.keytune.core

/**
 * As partes de "Salvar cópia com os efeitos atuais" que não dependem da língua: o sinal do
 * tom, o que entra no sufixo do nome da cópia e o título dela. As palavras vêm da tela.
 */
object EffectCopyText {
    /** O tom com o sinal: "+2", "-1". */
    fun signed(semitones: Int): String = if (semitones > 0) "+$semitones" else semitones.toString()

    /**
     * O que o sufixo diz, na ordem: o tom ([pitch]) e a velocidade ([speed]) por extenso, e
     * [others] quando outro efeito também entra na cópia. Nulo é o que fica de fora.
     */
    data class Suffix(val pitch: Int?, val speed: Float?, val others: Boolean) {
        val isEmpty: Boolean get() = pitch == null && speed == null && !others
    }

    /**
     * O sufixo dos efeitos que entram de fato na cópia ([applied], de
     * `EffectCopyPlan.applied`, depois de ler o arquivo), com os valores de [effects].
     */
    fun suffix(effects: EffectCopyPlan.Effects, applied: Collection<String>): Suffix {
        val use = applied.toSet()
        return Suffix(
            pitch = effects.pitchSemitones.takeIf { EffectCopyPlan.PITCH in use },
            speed = effects.speed.takeIf { EffectCopyPlan.SPEED in use },
            others = use.any { it != EffectCopyPlan.PITCH && it != EffectCopyPlan.SPEED },
        )
    }

    /**
     * O sufixo em palavras, separado por vírgulas, como "tom +2, 1,25x" ou "tom +2, efeitos".
     * [pitch] recebe o tom com o sinal, [speed] a velocidade, e [others] é a palavra "efeitos".
     */
    fun suffixText(suffix: Suffix, pitch: (String) -> String, speed: (Float) -> String, others: String): String =
        listOfNotNull(
            suffix.pitch?.let { pitch(signed(it)) },
            suffix.speed?.let(speed),
            others.takeIf { suffix.others },
        ).joinToString(", ")

    /** O título da cópia: o da origem com o sufixo entre parênteses; nulo mantém o das tags. */
    fun title(sourceTitle: String?, suffixText: String): String? {
        val title = sourceTitle?.trim().orEmpty()
        if (title.isEmpty() || suffixText.isEmpty()) return null
        return "$title ($suffixText)"
    }
}

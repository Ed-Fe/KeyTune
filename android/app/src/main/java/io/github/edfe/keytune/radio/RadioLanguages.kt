package io.github.edfe.keytune.radio

import java.util.Locale

/**
 * Os idiomas do diretório, como no KeyTune para Windows: cada idioma aparece uma vez só,
 * com o nome na língua do aparelho, juntando as grafias que o diretório tem para ele
 * ("portuguese", "português", "brazilian portuguese"...).
 *
 * As grafias com o mesmo código ISO 639 ficam juntas; as sem código, pelo nome de
 * idioma que o Android reconhece nelas, ou sozinhas.
 */
object RadioLanguages {
    data class Group(val title: String, val variants: List<String>, val stationCount: Int) {
        /** Grafias somadas contam duas vezes a rádio que aparece em mais de uma. */
        val isEstimate: Boolean get() = variants.size > 1
    }

    fun group(spellings: List<RadioGroup>, locale: Locale = Locale.getDefault()): List<Group> {
        val byEnglishName = Locale.getISOLanguages().associateBy { code ->
            Locale.Builder().setLanguage(code).build().getDisplayLanguage(Locale.ENGLISH).lowercase(Locale.ROOT)
        }
        val groups = LinkedHashMap<String, MutableList<RadioGroup>>()
        for (spelling in spellings) {
            val name = spelling.name.trim().lowercase(Locale.ROOT)
            if (name.isEmpty()) continue
            val code = spelling.code.substringBefore(',').trim().lowercase(Locale.ROOT).takeIf { it.length in 2..3 && it.all { char -> char in 'a'..'z' } }
                ?: byEnglishName[name]
                ?: byEnglishName[name.substringAfterLast(' ')]
            groups.getOrPut(code ?: "name:$name") { mutableListOf() } += spelling
        }
        return groups.map { (key, members) ->
            val title = if (key.startsWith("name:")) {
                members.maxBy { it.stationCount }.name
            } else {
                runCatching { Locale.Builder().setLanguage(key).build().getDisplayLanguage(locale) }.getOrNull()
                    ?.takeIf { it.isNotEmpty() && it != key } ?: members.maxBy { it.stationCount }.name
            }
            Group(
                title = title.replaceFirstChar { it.titlecase(locale) },
                variants = members.sortedByDescending { it.stationCount }.map { it.name },
                stationCount = members.sumOf { it.stationCount },
            )
        }.sortedByDescending { it.stationCount }
    }
}

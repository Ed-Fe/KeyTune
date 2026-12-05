package io.github.edfe.keytune.ui

import android.content.Context
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.EqualizerCurves.Preset

/**
 * O que a tela do equalizador e o editor de preset usam: a lista de presets, os
 * nomes (pedir um que nenhum outro use, sugerir "Preset personalizado 2") e, na tela do
 * equalizador, excluir um preset personalizado, devolvendo ao padrão quem o usava, como no
 * Windows.
 */
class EqualizerPresetNames(private val context: Context, private val announce: (String, AnnounceKind) -> Unit) {
    private val app: KeyTuneApp get() = context.applicationContext as KeyTuneApp

    fun all(): List<Preset> = EqualizerCurves.BUILTIN + app.equalizerPresets.all()

    fun name(preset: Preset): String = EqualizerLabels.presetName(context, preset)

    fun isTaken(candidate: String, except: String? = null): Boolean =
        all().any { it.id != except && name(it).equals(candidate.trim(), ignoreCase = true) }

    /** Pede um nome que nenhum outro preset use, como no Windows. */
    fun ask(title: String, initial: String, except: String? = null, onName: (String) -> Unit) {
        Dialogs.askText(context, title, context.getString(R.string.equalizer_preset_name), initial) { name ->
            if (isTaken(name, except)) {
                announce(context.getString(R.string.equalizer_name_taken), AnnounceKind.ERRORS)
                ask(title, name, except, onName)
            } else {
                onName(name)
            }
        }
    }

    /** "Preset personalizado", ou "Preset personalizado 2" se já existir. */
    fun suggest(base: String): String {
        val names = all().map { name(it).lowercase() }.toSet()
        if (base.lowercase() !in names) return base
        return (2..999).map { "$base $it" }.firstOrNull { it.lowercase() !in names } ?: base
    }

    /** Pergunta e exclui [preset]; quem o usava (o geral e as playlists) volta ao padrão. */
    fun confirmDelete(preset: Preset, onDeleted: () -> Unit) {
        if (preset.isBuiltin) return
        val name = name(preset)
        Dialogs.confirm(
            context,
            context.getString(R.string.equalizer_delete_title),
            context.getString(R.string.equalizer_delete_question, name),
            context.getString(R.string.equalizer_delete),
        ) {
            app.equalizerPresets.remove(preset.id)
            val settings = app.settings
            val deleted = EqualizerCurves.normalizeId(preset.id)
            if (EqualizerCurves.normalizeId(settings.equalizerPresetId) == deleted) {
                settings.equalizerPresetId = EqualizerCurves.DEFAULT_PRESET_ID
            }
            settings.resetPlaylistEqualizers({ EqualizerCurves.normalizeId(it) == deleted }, EqualizerCurves.DEFAULT_PRESET_ID)
            onDeleted()
            announce(context.getString(R.string.equalizer_deleted, name), AnnounceKind.CONFIRMATIONS)
        }
    }
}

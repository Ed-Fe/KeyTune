package io.github.edfe.keytune.ui

import android.app.Activity
import android.app.Dialog
import android.content.ActivityNotFoundException
import android.content.DialogInterface
import android.net.Uri
import android.os.Bundle
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.core.view.ViewCompat
import androidx.fragment.app.DialogFragment
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.EffectCopyPlan
import io.github.edfe.keytune.core.Shortcuts

/**
 * A caixa "Salvar cópia": uma barra de Tom (-12 a +12 semitons, começando no tom do player),
 * uma caixa de seleção para cada outro efeito ativo, todas marcadas, a pasta
 * de saída (escolhida pelo seletor de pastas do Android, como na conversão) e Salvar e
 * Cancelar. Salvar com o tom original e nenhum efeito marcado avisa e deixa a caixa aberta; sem pasta, abre o
 * seletor e salva assim que a pessoa escolhe uma.
 */
class EffectCopyDialog : DialogFragment() {
    /** O que a caixa mostra, decidido por [EffectCopyFlow]. */
    internal data class Job(
        val input: ConversionInput,
        val effects: EffectCopyPlan.Effects,
        /** Os efeitos ativos menos o tom, que tem a barra própria. */
        val active: List<String>,
        val sourceTitle: String?,
        /** A pasta do arquivo original, quando o KeyTune pode gravar nela. */
        val original: Uri?,
        val destination: Uri?,
    )

    // Os efeitos não cabem num Bundle. Sobrevivem a mudanças de configuração; se o processo
    // morrer, a caixa fecha sem salvar nada.
    internal class Pending : ViewModel() {
        var job: Job? = null
        var unchecked: Set<String> = emptySet()
        var pitch: Int = 0
        var destination: Uri? = null
        var saveAfterPick = false
    }

    private val pending get() = ViewModelProvider(requireActivity())[Pending::class.java]
    private var job: Job? = null
    private lateinit var folder: Button

    private val pickFolder = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val state = pending
        val saveAfter = state.saveAfterPick
        state.saveAfterPick = false
        if (result.resultCode != Activity.RESULT_OK) return@registerForActivityResult
        val data = result.data ?: return@registerForActivityResult
        val tree = data.data ?: return@registerForActivityResult
        if (!OutputFolders.keepGrant(requireContext(), data, tree)) {
            window().announce(getString(R.string.effect_copy_folder_denied), AnnounceKind.ERRORS)
            return@registerForActivityResult
        }
        requireContext().getSharedPreferences(OutputFolders.PREFERENCES, 0).edit()
            .putString(OutputFolders.KEY_TREE, tree.toString()).apply()
        state.destination = tree
        render()
        if (saveAfter) save()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        job = pending.job
    }

    override fun onCreateDialog(savedInstanceState: Bundle?): Dialog {
        val request = job ?: return Dialog(requireContext())
        val context = requireContext()
        val state = pending
        val content = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            val padding = (context.resources.displayMetrics.density * 20).toInt()
            setPadding(padding, padding / 2, padding, padding / 2)
        }
        // "Efeitos que entram na cópia:" é o título da lista: o TalkBack o anuncia como título.
        content.addView(
            TextView(context).apply {
                setText(R.string.effect_copy_effects)
                ViewCompat.setAccessibilityHeading(this, true)
            },
        )
        content.addView(pitchBar(state))
        for (id in request.active) {
            // O TalkBack lê o efeito com o valor de agora e o estado da caixa.
            content.addView(
                CheckBox(context).apply {
                    text = EffectCopyLabels.effect(context, id, request.effects)
                    isChecked = id !in state.unchecked
                    setOnCheckedChangeListener { _, checked ->
                        state.unchecked = if (checked) state.unchecked - id else state.unchecked + id
                    }
                },
            )
        }
        folder = Button(context).apply {
            isAllCaps = false
            setOnClickListener { openPicker() }
        }
        content.addView(
            folder,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT),
        )
        render()
        return MaterialAlertDialogBuilder(context)
            .setTitle(R.string.effect_copy_dialog_title)
            .setView(ScrollView(context).apply { addView(content) })
            .setPositiveButton(R.string.effect_copy_save, null)
            .setNegativeButton(R.string.cancel, null)
            .create()
    }

    override fun onStart() {
        super.onStart()
        if (job == null) {
            dismissAllowingStateLoss()
            return
        }
        // O Salvar com tudo desmarcado não fecha a caixa.
        (dialog as? AlertDialog)?.getButton(AlertDialog.BUTTON_POSITIVE)?.setOnClickListener { save() }
    }

    override fun onDismiss(dialog: DialogInterface) {
        if (activity?.isChangingConfigurations == false && pending.job === job) {
            pending.job = null
            pending.saveAfterPick = false
        }
        super.onDismiss(dialog)
    }

    /**
     * A barra do tom, como a das opções do player: o TalkBack lê "Tom", o valor ("+2 semitons"
     * ou "Tom original") e anda um semitom por gesto; as setas de um teclado também.
     */
    private fun pitchBar(state: Pending): SeekBar {
        val context = requireContext()
        val steps = Shortcuts.PITCH_MAX - Shortcuts.PITCH_MIN
        val bar = SeekBar(context).apply {
            contentDescription = getString(R.string.pitch_title)
            max = steps
            keyProgressIncrement = 1
            progress = state.pitch - Shortcuts.PITCH_MIN
        }
        fun describe(semitones: Int) {
            val text = PlayerStateText.pitchText(context, semitones)
            ViewCompat.setStateDescription(bar, text)
            ViewCompat.setAccessibilityDelegate(
                bar,
                RowAdapter.SliderDelegate(RowSlider(steps, semitones - Shortcuts.PITCH_MIN, text) { bar.progress = it }),
            )
        }
        describe(state.pitch)
        bar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(seekBar: SeekBar, progress: Int, fromUser: Boolean) {
                state.pitch = (progress + Shortcuts.PITCH_MIN).coerceIn(Shortcuts.PITCH_MIN, Shortcuts.PITCH_MAX)
                describe(state.pitch)
            }

            override fun onStartTrackingTouch(seekBar: SeekBar) = Unit

            override fun onStopTrackingTouch(seekBar: SeekBar) = Unit
        })
        return bar
    }

    /** O botão da pasta diz para onde a cópia vai, como "Escolher pasta de saída: Music". */
    private fun render() {
        if (!::folder.isInitialized) return
        val request = job ?: return
        val destination = pending.destination
        val where = when {
            destination == null -> getString(R.string.effect_copy_no_folder)
            destination == request.original -> getString(R.string.conversion_same_folder)
            else -> OutputFolders.label(requireContext(), destination)
        }
        folder.text = getString(R.string.download_options_label_value, getString(R.string.conversion_choose_folder), where)
    }

    private fun save() {
        val request = job ?: return
        val pitch = pending.pitch
        // O tom escolhido aqui substitui o do player; no tom original, ele fica de fora.
        val selected = request.active.filter { it !in pending.unchecked }.toSet() +
            (if (pitch != 0) setOf(EffectCopyPlan.PITCH) else emptySet())
        if (selected.isEmpty()) {
            window().announce(getString(R.string.effect_copy_none_checked), AnnounceKind.ERRORS)
            return
        }
        val destination = pending.destination
        if (destination == null) {
            window().announce(getString(R.string.effect_copy_pick_folder))
            openPicker(saveAfter = true)
            return
        }
        val copy = EffectCopyRun.Request(
            request.input.uri, request.input.name, request.effects.copy(pitchSemitones = pitch), selected,
            request.sourceTitle, destination,
        )
        val window = window()
        dismiss()
        if (EffectCopyRun.start(window, copy)) {
            window.announce(window.getString(R.string.effect_copy_started))
        } else {
            // Outra cópia começou enquanto a caixa estava aberta.
            EffectCopyRun.progress?.let { window.announce(EffectCopyRun.progressText(window, it)) }
        }
    }

    /** O seletor abre na pasta escolhida; sem ela, na do arquivo original. */
    private fun openPicker(saveAfter: Boolean = false) {
        val request = job ?: return
        val chosen = pending.destination?.takeIf { it != request.original && it.scheme != "file" }
        pending.saveAfterPick = saveAfter
        try {
            pickFolder.launch(OutputFolders.pickerIntent(chosen ?: OutputFolders.originalFolder(request.input)))
        } catch (_: ActivityNotFoundException) {
            pending.saveAfterPick = false
            window().announce(getString(R.string.effect_copy_folder_denied), AnnounceKind.ERRORS)
        }
    }

    private fun window() = requireActivity() as MainActivity

    companion object {
        private const val TAG = "effect_copy"

        internal fun show(window: MainActivity, job: Job) {
            val fragments = window.supportFragmentManager
            if (fragments.isStateSaved || fragments.findFragmentByTag(TAG) != null) return
            ViewModelProvider(window)[Pending::class.java].apply {
                this.job = job
                unchecked = emptySet()
                pitch = job.effects.pitchSemitones.coerceIn(Shortcuts.PITCH_MIN, Shortcuts.PITCH_MAX)
                destination = job.destination
                saveAfterPick = false
            }
            EffectCopyDialog().showNow(fragments, TAG)
        }
    }
}

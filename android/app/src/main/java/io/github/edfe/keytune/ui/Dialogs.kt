package io.github.edfe.keytune.ui

import android.content.Context
import android.text.InputType
import android.view.LayoutInflater
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.databinding.DialogTextInputBinding

/** Caixas de diálogo comuns, com os componentes do sistema que o TalkBack já conhece. */
object Dialogs {
    private const val MULTI_LINE_ROWS = 6

    fun askText(
        context: Context,
        title: String,
        label: String,
        initial: String = "",
        inputType: Int = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES,
        allowEmpty: Boolean = false,
        onOk: (String) -> Unit,
    ) {
        val binding = DialogTextInputBinding.inflate(LayoutInflater.from(context))
        binding.inputLayout.hint = label
        binding.input.inputType = inputType
        // Um texto de várias linhas (um comentário) mostra algumas delas, não só a primeira.
        if ((inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0) binding.input.maxLines = MULTI_LINE_ROWS
        binding.input.setText(initial)
        binding.input.setSelection(initial.length)
        MaterialAlertDialogBuilder(context)
            .setTitle(title)
            .setView(binding.root)
            .setPositiveButton(R.string.ok) { _, _ ->
                val text = binding.input.text?.toString()?.trim().orEmpty()
                if (text.isNotEmpty() || allowEmpty) onOk(text)
            }
            .setNegativeButton(R.string.cancel, null)
            .show()
        binding.input.requestFocus()
    }

    fun confirm(context: Context, title: String, message: String, confirmLabel: String, onConfirm: () -> Unit) {
        MaterialAlertDialogBuilder(context)
            .setTitle(title)
            .setMessage(message)
            .setPositiveButton(confirmLabel) { _, _ -> onConfirm() }
            .setNegativeButton(R.string.cancel, null)
            .show()
        // O som da pergunta de confirmação, como no Windows.
        Cues.play(context, Cue.QUESTION)
    }

    fun choose(context: Context, title: String, options: List<String>, checked: Int = -1, onChoose: (Int) -> Unit) {
        val builder = MaterialAlertDialogBuilder(context).setTitle(title).setNegativeButton(R.string.cancel, null)
        if (checked >= 0) {
            builder.setSingleChoiceItems(options.toTypedArray(), checked) { dialog, which ->
                dialog.dismiss()
                onChoose(which)
            }
        } else {
            builder.setItems(options.toTypedArray()) { _, which -> onChoose(which) }
        }
        builder.show()
    }

    /** Um campo de [askFields]: o rótulo, a ajuda que o TalkBack lê depois dele e o valor inicial. */
    data class Field(
        val label: String,
        val help: String = "",
        val initial: String = "",
        val inputType: Int = InputType.TYPE_CLASS_TEXT,
    )

    /**
     * Vários campos numa caixa só (o cadastro de uma rádio, por exemplo). [onOk] recebe os
     * textos, na ordem dos campos, e devolve o índice do campo com problema e a mensagem;
     * com `null`, a caixa fecha. Com problema, ela fica aberta, com o foco e o erro no campo.
     */
    fun askFields(
        context: Context,
        title: String,
        intro: String,
        fields: List<Field>,
        onOk: (List<String>) -> Pair<Int, String>?,
    ) {
        val padding = (context.resources.displayMetrics.density * 24).toInt()
        val column = android.widget.LinearLayout(context).apply {
            orientation = android.widget.LinearLayout.VERTICAL
            setPadding(padding, padding / 3, padding, 0)
        }
        if (intro.isNotEmpty()) {
            column.addView(
                android.widget.TextView(context).apply {
                    text = intro
                    setPadding(0, 0, 0, padding / 3)
                },
            )
        }
        val layouts = fields.map { field ->
            val layout = com.google.android.material.textfield.TextInputLayout(context)
            val input = com.google.android.material.textfield.TextInputEditText(layout.context)
            input.inputType = field.inputType
            input.maxLines = 1
            input.setText(field.initial)
            layout.addView(input)
            layout.hint = field.label
            if (field.help.isNotEmpty()) layout.helperText = field.help
            column.addView(layout)
            layout
        }
        val scroll = android.widget.ScrollView(context).apply { addView(column) }
        val dialog = MaterialAlertDialogBuilder(context)
            .setTitle(title)
            .setView(scroll)
            .setPositiveButton(R.string.ok, null)
            .setNegativeButton(R.string.cancel, null)
            .show()
        layouts.firstOrNull()?.editText?.requestFocus()
        dialog.getButton(android.content.DialogInterface.BUTTON_POSITIVE).setOnClickListener {
            layouts.forEach { it.error = null }
            val problem = onOk(layouts.map { it.editText?.text?.toString()?.trim().orEmpty() })
            if (problem == null) {
                dialog.dismiss()
            } else {
                val layout = layouts.getOrNull(problem.first) ?: return@setOnClickListener
                layout.error = problem.second
                layout.editText?.requestFocus()
            }
        }
    }

    /**
     * Um texto só para ler (uma descrição, as informações de uma faixa): cada linha de [text]
     * fica separada para o TalkBack, e os links abrem no navegador ([ReadingDialog]).
     */
    fun showText(context: Context, title: String, text: String) = ReadingDialog.show(context, title, text)
}

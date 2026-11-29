package io.github.edfe.keytune.ui

import android.content.Context
import android.text.InputType
import android.view.LayoutInflater
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.R
import io.github.edfe.keytune.databinding.DialogTextInputBinding

/** Caixas de diálogo comuns, com os componentes do sistema que o TalkBack já conhece. */
object Dialogs {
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

    fun showText(context: Context, title: String, text: String) {
        MaterialAlertDialogBuilder(context)
            .setTitle(title)
            .setMessage(text)
            .setPositiveButton(R.string.close, null)
            .show()
    }
}

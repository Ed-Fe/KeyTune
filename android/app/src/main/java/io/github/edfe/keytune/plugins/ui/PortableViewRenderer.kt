package io.github.edfe.keytune.plugins.ui

import android.graphics.Typeface
import android.text.InputFilter
import android.text.InputType
import android.util.TypedValue
import android.view.View
import android.view.ViewGroup
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.Spinner
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.widget.doAfterTextChanged

/** Adds native widgets to a host-owned vertical container; never renders markup or changes focus. */
internal object PortableViewRenderer {
    /** Call on the UI thread. [dispatch] should hand work to the host event queue, not run scripts. */
    fun populate(container: LinearLayout, raw: Any?, dispatch: (Map<String, Any?>) -> Unit): PortableView {
        val view = PortableView.parse(raw) // Reject the entire description before adding any child.
        require(container.orientation == LinearLayout.VERTICAL)
        val context = container.context

        fun append(widget: View, height: Int = ViewGroup.LayoutParams.WRAP_CONTENT) {
            container.addView(widget, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, height))
        }

        fun label(text: String, input: View) {
            input.id = View.generateViewId()
            append(TextView(context).apply {
                this.text = text
                labelFor = input.id
            })
        }

        fun emit(control: PortableControl, type: String, value: Any? = null) {
            val event = try {
                view.event(control.id, type, value)
            } catch (_: IllegalArgumentException) {
                return // Filter a paste containing control characters; never send invalid data.
            }
            dispatch(event)
        }

        for (control in view.controls) {
            when (control.kind) {
                PortableControlKind.HEADING, PortableControlKind.LABEL -> append(TextView(context).apply {
                    text = control.label
                    if (control.kind == PortableControlKind.HEADING) {
                        setTypeface(typeface, Typeface.BOLD)
                        ViewCompat.setAccessibilityHeading(this, true)
                    }
                })
                PortableControlKind.BUTTON -> append(Button(context).apply {
                    text = control.label
                    isEnabled = control.enabled
                    setOnClickListener { emit(control, "activate") }
                })
                PortableControlKind.CHECKBOX -> append(CheckBox(context).apply {
                    text = control.label
                    isEnabled = control.enabled
                    isChecked = control.value as Boolean
                    setOnCheckedChangeListener { _, checked -> emit(control, "change", checked) }
                })
                PortableControlKind.TEXT -> {
                    val input = EditText(context).apply {
                        setSingleLine()
                        inputType = InputType.TYPE_CLASS_TEXT
                        filters = arrayOf(InputFilter.LengthFilter(MAX_CONTROL_TEXT))
                        isEnabled = control.enabled
                        setText(control.value as String)
                        doAfterTextChanged { emit(control, "change", it.toString()) }
                    }
                    label(control.label, input)
                    append(input)
                }
                PortableControlKind.SELECT -> {
                    val input = Spinner(context).apply {
                        adapter = ArrayAdapter(context, android.R.layout.simple_spinner_item, control.options.map { it.label })
                            .apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
                        isEnabled = control.enabled
                        var selected = control.value as String
                        setSelection(control.options.indexOfFirst { it.id == selected })
                        onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                            override fun onNothingSelected(parent: AdapterView<*>?) = Unit
                            override fun onItemSelected(parent: AdapterView<*>?, item: View?, position: Int, id: Long) {
                                val next = control.options.getOrNull(position)?.id ?: return
                                if (next == selected) return // Ignore initial layout callbacks.
                                selected = next
                                emit(control, "change", next)
                            }
                        }
                    }
                    label(control.label, input)
                    append(input)
                }
                PortableControlKind.LIST -> {
                    val input = ListView(context).apply {
                        isEnabled = control.enabled
                        choiceMode = ListView.CHOICE_MODE_SINGLE
                        adapter = ArrayAdapter(context, android.R.layout.simple_list_item_single_choice, control.options.map { it.label })
                        var selected = control.value as String?
                        val initial = control.options.indexOfFirst { it.id == selected }
                        if (initial >= 0) setItemChecked(initial, true)
                        setOnItemClickListener { _, _, position, _ ->
                            val next = control.options.getOrNull(position)?.id ?: return@setOnItemClickListener
                            if (next != selected) {
                                selected = next
                                emit(control, "change", next)
                            }
                        }
                    }
                    label(control.label, input)
                    val rows = minOf(control.options.size, 4)
                    val height = TypedValue.applyDimension(
                        TypedValue.COMPLEX_UNIT_DIP, rows * 56f, context.resources.displayMetrics,
                    ).toInt()
                    append(input, height)
                }
            }
        }
        return view
    }
}

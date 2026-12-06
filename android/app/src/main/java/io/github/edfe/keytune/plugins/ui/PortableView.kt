package io.github.edfe.keytune.plugins.ui

private const val MAX_CONTROLS = 32
private const val MAX_OPTIONS = 30
private const val MAX_LABEL = 120
internal const val MAX_CONTROL_TEXT = 512
private const val MAX_TOTAL_TEXT = 8192
private val identifierPattern = Regex("[A-Za-z][A-Za-z0-9_-]{0,47}")

internal enum class PortableControlKind(val wireName: String) {
    HEADING("heading"), LABEL("label"), TEXT("text"), CHECKBOX("checkbox"),
    BUTTON("button"), SELECT("select"), LIST("list"),
}

internal data class PortableOption(val id: String, val label: String)

internal data class PortableControl(
    val id: String,
    val kind: PortableControlKind,
    val label: String,
    val enabled: Boolean,
    val value: Any?,
    val options: List<PortableOption>,
)

internal class PortableView private constructor(
    val id: String,
    val title: String,
    val controls: List<PortableControl>,
) {
    fun event(controlId: String, type: String, value: Any? = null): Map<String, Any?> {
        val control = controls.firstOrNull { it.id == controlId && it.enabled }
            ?: throw IllegalArgumentException("Control is unavailable")
        val payload = mapOf("viewId" to id, "controlId" to controlId, "type" to type)
        if (type == "activate") {
            require(control.kind == PortableControlKind.BUTTON && value == null) { "Invalid activation" }
            return payload
        }
        require(type == "change") { "Invalid event type" }
        when (control.kind) {
            PortableControlKind.TEXT -> visible(value, MAX_CONTROL_TEXT, nonempty = false)
            PortableControlKind.CHECKBOX -> require(value is Boolean) { "Invalid checkbox value" }
            PortableControlKind.SELECT, PortableControlKind.LIST ->
                require(value is String && control.options.any { it.id == value }) { "Unknown option" }
            else -> throw IllegalArgumentException("Control does not accept changes")
        }
        return payload + ("value" to value)
    }

    companion object {
        /** Validate the decoded JSON tree before creating any view. */
        fun parse(raw: Any?): PortableView {
            val root = shape(raw, setOf("version", "id", "title", "controls"))
            val version = root["version"]
            require((version is Int && version == 1) || (version is Long && version == 1L)) {
                "Unsupported view version"
            }
            val id = identifier(root["id"])
            val title = visible(root["title"], MAX_LABEL)
            var budget = title.length
            val rawControls = root["controls"] as? List<*>
            require(rawControls != null && rawControls.size in 1..MAX_CONTROLS) { "Invalid control count" }
            val seen = mutableSetOf<String>()
            val required = setOf("id", "kind", "label")
            val parsed = rawControls.map { rawControl ->
                val item = shape(rawControl, required, setOf("enabled", "value", "options"))
                val kind = PortableControlKind.entries.firstOrNull { it.wireName == item["kind"] }
                    ?: throw IllegalArgumentException("Unsupported control kind")
                val allowed = when (kind) {
                    PortableControlKind.HEADING, PortableControlKind.LABEL -> emptySet()
                    PortableControlKind.BUTTON -> setOf("enabled")
                    PortableControlKind.CHECKBOX, PortableControlKind.TEXT -> setOf("enabled", "value")
                    PortableControlKind.SELECT, PortableControlKind.LIST -> setOf("enabled", "value", "options")
                }
                shape(item, required, allowed)
                val controlId = identifier(item["id"])
                require(seen.add(controlId)) { "Duplicate control ID" }
                val label = visible(item["label"], MAX_LABEL)
                budget += label.length
                val enabled = if (item.containsKey("enabled")) item["enabled"] else true
                require(enabled is Boolean) { "Invalid enabled state" }
                var value = item["value"]
                val options = when (kind) {
                    PortableControlKind.TEXT -> {
                        val text = visible(if (item.containsKey("value")) value else "", MAX_CONTROL_TEXT, nonempty = false)
                        value = text
                        budget += text.length
                        emptyList()
                    }
                    PortableControlKind.CHECKBOX -> {
                        if (!item.containsKey("value")) value = false
                        require(value is Boolean) { "Invalid checkbox value" }
                        emptyList()
                    }
                    PortableControlKind.SELECT, PortableControlKind.LIST -> {
                        val rawOptions = item["options"] as? List<*>
                        require(rawOptions != null && rawOptions.size in 1..MAX_OPTIONS) { "Invalid option count" }
                        val optionIds = mutableSetOf<String>()
                        val selected = rawOptions.map { entry ->
                            val option = shape(entry, setOf("id", "label"))
                            val key = identifier(option["id"])
                            require(optionIds.add(key)) { "Duplicate option ID" }
                            val optionLabel = visible(option["label"], MAX_LABEL)
                            budget += optionLabel.length
                            PortableOption(key, optionLabel)
                        }
                        require((kind == PortableControlKind.LIST && value == null)
                            || (value is String && value in optionIds)) { "Invalid selection" }
                        selected
                    }
                    else -> emptyList()
                }
                require(budget <= MAX_TOTAL_TEXT) { "View text budget exceeded" }
                PortableControl(controlId, kind, label, enabled, value, options)
            }
            return PortableView(id, title, parsed)
        }
    }
}

private fun shape(raw: Any?, required: Set<String>, allowed: Set<String> = emptySet()): Map<*, *> {
    require(raw is Map<*, *> && raw.keys.containsAll(required)
        && raw.keys.all { it in required || it in allowed }) { "Unknown or missing view field" }
    return raw
}

private fun identifier(value: Any?): String {
    require(value is String && identifierPattern.matches(value)) { "Invalid view identifier" }
    return value
}

private fun visible(value: Any?, maximum: Int, nonempty: Boolean = true): String {
    require(value is String && value.length <= maximum) { "Invalid visible text" }
    var hasText = false
    var index = 0
    while (index < value.length) {
        val code = value.codePointAt(index)
        val category = Character.getType(code)
        require(category != Character.CONTROL.toInt() && category != Character.SURROGATE.toInt()
            && category != Character.LINE_SEPARATOR.toInt() && category != Character.PARAGRAPH_SEPARATOR.toInt()
            && code !in 0x202A..0x202E && code !in 0x2066..0x2069) { "Invalid visible text" }
        hasText = hasText || (!Character.isWhitespace(code) && !Character.isSpaceChar(code)
            && category != Character.FORMAT.toInt())
        index += Character.charCount(code)
    }
    require(!nonempty || hasText) { "Missing accessible label" }
    return value
}

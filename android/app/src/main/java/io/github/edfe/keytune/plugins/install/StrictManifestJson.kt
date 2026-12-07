package io.github.edfe.keytune.plugins.install

/** JSONObject is lenient on Android. Enforce strict syntax and unique object keys before using it. */
internal object StrictManifestJson {
    fun validate(raw: String) = Parser(raw).document()

    private class Parser(private val raw: String) {
        private var offset = 0

        fun document() {
            space()
            expect('{')
            objectBody(1)
            space()
            require(offset == raw.length) { "Unexpected data after manifest" }
        }

        private fun current() = raw.getOrNull(offset)
        private fun space() {
            while (current() == ' ' || current() == '\r' || current() == '\n' || current() == '\t') offset++
        }
        private fun take(char: Char): Boolean {
            if (current() != char) return false
            offset++
            return true
        }
        private fun expect(char: Char) {
            require(take(char)) { "Invalid manifest JSON" }
        }
        private fun objectBody(depth: Int) {
            require(depth <= 16) { "Manifest too deeply nested" }
            space()
            if (take('}')) return
            val keys = mutableSetOf<String>()
            do {
                space()
                require(keys.add(string())) { "Duplicate manifest JSON key" }
                space()
                expect(':')
                value(depth)
                space()
            } while (take(','))
            expect('}')
        }
        private fun arrayBody(depth: Int) {
            require(depth <= 16) { "Manifest too deeply nested" }
            space()
            if (take(']')) return
            do {
                value(depth)
                space()
            } while (take(','))
            expect(']')
        }
        private fun value(depth: Int) {
            space()
            when (current()) {
                '{' -> { offset++; objectBody(depth + 1) }
                '[' -> { offset++; arrayBody(depth + 1) }
                '"' -> string()
                't' -> literal("true")
                'f' -> literal("false")
                'n' -> literal("null")
                '-', in '0'..'9' -> number()
                else -> throw IllegalArgumentException("Invalid manifest JSON value")
            }
        }
        private fun literal(value: String) {
            require(raw.startsWith(value, offset)) { "Invalid manifest JSON literal" }
            offset += value.length
        }
        private fun digits() {
            val start = offset
            while (current() in '0'..'9') offset++
            require(offset > start) { "Invalid manifest JSON number" }
        }
        private fun number() {
            take('-')
            if (!take('0')) digits()
            if (take('.')) digits()
            if (take('e') || take('E')) {
                if (!take('+')) take('-')
                digits()
            }
        }
        private fun string(): String {
            expect('"')
            val value = StringBuilder()
            while (true) {
                val char = current() ?: throw IllegalArgumentException("Truncated manifest JSON string")
                offset++
                when {
                    char == '"' -> break
                    char == '\\' -> {
                        val escaped = current() ?: throw IllegalArgumentException("Truncated manifest JSON escape")
                        offset++
                        value.append(when (escaped) {
                            '\\', '/', '"' -> escaped
                            'b' -> '\b'
                            'f' -> '\u000c'
                            'r' -> '\r'
                            'n' -> '\n'
                            't' -> '\t'
                            'u' -> {
                                require(offset <= raw.length - 4)
                                val hex = raw.substring(offset, offset + 4)
                                require(hex.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' })
                                offset += 4
                                hex.toInt(16).toChar()
                            }
                            else -> throw IllegalArgumentException("Invalid manifest JSON escape")
                        })
                    }
                    char < ' ' -> throw IllegalArgumentException("Invalid manifest JSON string")
                    else -> value.append(char)
                }
            }
            var i = 0
            while (i < value.length) {
                require(!Character.isLowSurrogate(value[i])) { "Invalid Unicode in manifest string" }
                if (Character.isHighSurrogate(value[i])) {
                    require(i + 1 < value.length && Character.isLowSurrogate(value[i + 1])) { "Invalid Unicode in manifest string" }
                    i++
                }
                i++
            }
            return value.toString()
        }
    }
}

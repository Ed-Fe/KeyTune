package io.github.edfe.keytune.core

/**
 * Ordem "natural" de nomes: "Faixa 2" vem antes de "Faixa 10", sem diferença
 * entre maiúsculas e minúsculas. É a ordem que o usuário espera numa pasta.
 */
object NaturalOrder : Comparator<String> {
    override fun compare(first: String, second: String): Int {
        var i = 0
        var j = 0
        while (i < first.length && j < second.length) {
            val a = first[i]
            val b = second[j]
            if (a.isDigit() && b.isDigit()) {
                val startA = i
                val startB = j
                while (i < first.length && first[i].isDigit()) i++
                while (j < second.length && second[j].isDigit()) j++
                val numberA = first.substring(startA, i).trimStart('0')
                val numberB = second.substring(startB, j).trimStart('0')
                if (numberA.length != numberB.length) return numberA.length - numberB.length
                val byDigits = numberA.compareTo(numberB)
                if (byDigits != 0) return byDigits
                // "01" e "1" valem o mesmo número; o mais curto vem antes para a ordem ser estável.
                val byLength = (i - startA) - (j - startB)
                if (byLength != 0) return byLength
            } else {
                val byChar = a.lowercaseChar().compareTo(b.lowercaseChar())
                if (byChar != 0) return byChar
                i++
                j++
            }
        }
        val byRest = (first.length - i) - (second.length - j)
        if (byRest != 0) return byRest
        return first.compareTo(second)
    }
}

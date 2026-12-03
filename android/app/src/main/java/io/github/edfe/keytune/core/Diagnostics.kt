package io.github.edfe.keytune.core

import java.util.Locale

/**
 * As regras do diagnóstico, como `diagnostics/report.py` no Windows: o estado de cada
 * verificação, o resumo, o relatório em texto corrido (resumo primeiro, depois os problemas,
 * os avisos e o que está em ordem) e a limpeza do registro do app antes de ele sair do aparelho.
 */
object Diagnostics {
    enum class Status { OK, WARNING, PROBLEM }

    /** Uma verificação: o nome, o estado, o que ela viu e, quando há, o que fazer. */
    data class Result(val title: String, val status: Status, val detail: String = "", val advice: String = "")

    /** Os textos do relatório, no idioma do app (vêm dos recursos de texto). */
    data class Labels(
        val ok: String,
        val warning: String,
        val problem: String,
        val noProblems: String,
        /** "Problemas: %1$d. Avisos: %2$d." */
        val counts: (problems: Int, warnings: Int) -> String,
        /** "O que fazer: %1$s" */
        val advice: (String) -> String,
        val logHeading: String,
    )

    private const val HIDDEN = "[***]"

    fun statusLabel(status: Status, labels: Labels): String = when (status) {
        Status.OK -> labels.ok
        Status.WARNING -> labels.warning
        Status.PROBLEM -> labels.problem
    }

    /** "Nenhum problema encontrado." ou quantos problemas e avisos houve. */
    fun summary(results: List<Result>, labels: Labels): String {
        val problems = results.count { it.status == Status.PROBLEM }
        val warnings = results.count { it.status == Status.WARNING }
        return if (problems == 0 && warnings == 0) labels.noProblems else labels.counts(problems, warnings)
    }

    /**
     * O relatório para copiar ou compartilhar: [title], o resumo, cada verificação (os
     * problemas primeiro, como no Windows) e, no fim, as linhas do registro do app, já limpas.
     */
    fun report(title: String, results: List<Result>, labels: Labels, log: List<String> = emptyList()): String {
        val blocks = mutableListOf(title, summary(results, labels))
        for (status in listOf(Status.PROBLEM, Status.WARNING, Status.OK)) {
            for (result in results.filter { it.status == status }) {
                val lines = mutableListOf("${statusLabel(status, labels)}: ${result.title}")
                if (result.detail.isNotEmpty()) lines += result.detail
                if (result.advice.isNotEmpty()) lines += labels.advice(result.advice)
                blocks += lines.joinToString("\n")
            }
        }
        if (log.isNotEmpty()) blocks += labels.logHeading + "\n" + log.joinToString("\n") { redact(it) }
        return blocks.joinToString("\n\n")
    }

    /**
     * Como os dois caminhos do YouTube se julgam, como os dois resolvedores do Windows: o que
     * funcionou está em ordem; o que falhou é só um aviso quando o outro funcionou (o YouTube
     * toca), e um problema quando nenhum funcionou.
     */
    fun youtubeStatus(worked: Boolean, otherWorked: Boolean): Status = when {
        worked -> Status.OK
        otherWorked -> Status.WARNING
        else -> Status.PROBLEM
    }

    /** Os segundos de [millis] com uma casa decimal, no jeito do idioma ("1,2" ou "1.2"). */
    fun seconds(millis: Long, locale: Locale): String = String.format(locale, "%.1f", millis.coerceAtLeast(0) / 1000.0)

    private val HEADER = Regex("""(?i)\b(cookie|set-cookie|authorization|x-goog-authuser|x-goog-visitor-id)\s*[:=]\s*.*""")
    private val BEARER = Regex("""(?i)\bbearer\s+\S+""")
    private val SECRET_PARAM = Regex(
        """(?i)\b(SAPISID|APISID|HSID|SSID|SID|SIDCC|LOGIN_INFO|__Secure-[\w-]+|access_token|refresh_token|id_token|token|key|sig|signature|pot|auth)=([^&\s;",]+)""",
    )
    private val URL_QUERY = Regex("""(https?://[^\s?#"']+)[?#][^\s"']*""")
    private val EMAIL = Regex("""[\w.+-]+@[\w-]+(?:\.[\w-]+)+""")

    /**
     * Uma linha do registro sem o que é da pessoa: cabeçalhos de sessão (cookie, autorização),
     * parâmetros com cara de chave ou de token, os parâmetros dos endereços (os links do
     * YouTube levam a assinatura do pedido) e endereços de e-mail.
     */
    fun redact(line: String): String {
        var text = HEADER.replace(line) { "${it.groupValues[1]}: $HIDDEN" }
        text = BEARER.replace(text, "Bearer $HIDDEN")
        text = URL_QUERY.replace(text) { "${it.groupValues[1]}?$HIDDEN" }
        text = SECRET_PARAM.replace(text) { "${it.groupValues[1]}=$HIDDEN" }
        text = EMAIL.replace(text, HIDDEN)
        return text
    }
}

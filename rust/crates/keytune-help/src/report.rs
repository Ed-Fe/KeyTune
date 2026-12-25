//! O relatório do diagnóstico em texto corrido, para ler linha a linha e copiar.
//!
//! Igual a `diagnostics/report.py`.

use std::path::Path;

use keytune_core::i18n::tr;
use keytune_core::tr;

use crate::results::{CheckResult, Status};

pub fn has_findings(results: &[CheckResult]) -> bool {
    results.iter().any(|result| result.status != Status::Ok)
}

pub fn summarize(results: &[CheckResult]) -> String {
    let count = |status| results.iter().filter(|result| result.status == status).count();
    let (problems, warnings) = (count(Status::Problem), count(Status::Warning));
    if problems == 0 && warnings == 0 {
        return tr("Nenhum problema encontrado.");
    }
    tr!("Problemas: {problems}. Avisos: {warnings}.", problems = problems, warnings = warnings)
}

/// A primeira linha do relatório que abre sozinho quando o player não inicia.
pub fn startup_failure_intro(results: &[CheckResult], error: &str) -> String {
    if has_findings(results) {
        return tr("O KeyTune não conseguiu iniciar o player e vai fechar. O diagnóstico encontrou o motivo abaixo.");
    }
    tr!(
        "O KeyTune não conseguiu iniciar o player e vai fechar. O diagnóstico não encontrou a causa. Erro: {error}",
        error = error
    )
}

/// Resumo primeiro, depois os problemas, os avisos e o que está em ordem.
pub fn format_report(results: &[CheckResult], intro: &str, log_dir: &Path) -> String {
    let labels = [(Status::Problem, tr("Problema")), (Status::Warning, tr("Aviso")), (Status::Ok, tr("Em ordem"))];
    let mut blocks: Vec<String> = Vec::new();
    if !intro.trim().is_empty() {
        blocks.push(intro.trim().to_owned());
    }
    blocks.push(summarize(results));
    for (status, label) in &labels {
        for result in results.iter().filter(|result| result.status == *status) {
            let mut lines = vec![format!("{label}: {}", result.title)];
            if !result.detail.is_empty() {
                lines.push(result.detail.clone());
            }
            if !result.advice.is_empty() {
                lines.push(tr!("O que fazer: {advice}", advice = result.advice));
            }
            blocks.push(lines.join("\n"));
        }
    }
    blocks.push(tr!("Arquivos de log: {path}", path = log_dir.display()));
    blocks.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(title: &str, status: Status, detail: &str, advice: &str) -> CheckResult {
        CheckResult::new(title, status, detail, advice)
    }

    #[test]
    fn nothing_found_says_so() {
        assert_eq!(summarize(&[]), "Nenhum problema encontrado.");
        assert_eq!(summarize(&[result("A", Status::Ok, "", "")]), "Nenhum problema encontrado.");
        assert!(!has_findings(&[result("A", Status::Ok, "", "")]));
    }

    #[test]
    fn counts_problems_and_warnings() {
        let results = [
            result("A", Status::Problem, "", ""),
            result("B", Status::Warning, "", ""),
            result("C", Status::Warning, "", ""),
            result("D", Status::Ok, "", ""),
        ];
        assert_eq!(summarize(&results), "Problemas: 1. Avisos: 2.");
        assert!(has_findings(&results));
    }

    #[test]
    fn the_report_lists_problems_then_warnings_then_what_is_fine() {
        let results = [
            result("Sistema", Status::Ok, "KeyTune 3.0.0.", ""),
            result("yt-dlp", Status::Warning, "Não está instalado.", "Instale."),
            result("MPV", Status::Problem, "Não carregou.", ""),
        ];
        let report = format_report(&results, "  Introdução.  ", Path::new("C:/logs"));
        let expected = [
            "Introdução.",
            "Problemas: 1. Avisos: 1.",
            "Problema: MPV\nNão carregou.",
            "Aviso: yt-dlp\nNão está instalado.\nO que fazer: Instale.",
            "Em ordem: Sistema\nKeyTune 3.0.0.",
            "Arquivos de log: C:/logs",
        ];
        assert_eq!(report, expected.join("\n\n"));
    }

    #[test]
    fn the_report_without_intro_starts_with_the_summary() {
        let report = format_report(&[], "   ", Path::new("logs"));
        assert_eq!(report, "Nenhum problema encontrado.\n\nArquivos de log: logs");
    }

    #[test]
    fn the_startup_intro_depends_on_what_was_found() {
        let found = [result("MPV", Status::Problem, "x", "")];
        assert!(startup_failure_intro(&found, "erro").ends_with("encontrou o motivo abaixo."));
        let none = [result("MPV", Status::Ok, "x", "")];
        assert!(startup_failure_intro(&none, "erro 7").ends_with("não encontrou a causa. Erro: erro 7"));
    }
}

//! Os textos das janelas de atualização, montados sem tocar em controle nenhum.

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_update::notes::format_byte_count;
use keytune_update::release::UpdateInfo;
use keytune_update::service::Progress;

/// O resumo no alto da janela "Atualização disponível".
pub fn summary(info: &UpdateInfo) -> String {
    let size = if info.archive_size_bytes > 0 {
        format_byte_count(info.archive_size_bytes)
    } else {
        tr("tamanho não informado")
    };
    let mut text = tr!(
        "Nova versão disponível: {current} → {latest}.\nArquivo: {file}.\nTamanho do download: {size}.",
        current = info.current_version,
        latest = info.latest_version,
        file = info.archive_name,
        size = size
    );
    if info.prerelease {
        text.push('\n');
        text.push_str(&tr("Esta é uma versão alfa, de testes, e pode ter erros."));
    }
    text
}

/// A linha de detalhes do download: quanto já veio e, se se sabe, de quanto.
pub fn download_detail(progress: &Progress) -> String {
    let downloaded = format_byte_count(progress.downloaded);
    if progress.total == 0 {
        return tr!("{downloaded} baixados.", downloaded = downloaded);
    }
    let total = format_byte_count(progress.total);
    let percent = percent_of(progress.downloaded, progress.total);
    tr!("{downloaded} de {total} baixados ({percent}%).", downloaded = downloaded, total = total, percent = percent)
}

/// Quantos por cento já vieram, de 0 a 100.
pub fn percent_of(downloaded: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    ((downloaded as f64 / total as f64) * 100.0).round().clamp(0.0, 100.0) as u64
}

/// A posição da barra, de 0 a 1000. `None` quando não se sabe o tamanho total.
pub fn gauge_value(downloaded: u64, total: u64) -> Option<i32> {
    (total > 0).then(|| ((downloaded as f64 / total as f64) * 1000.0).round().clamp(0.0, 1000.0) as i32)
}

/// O aviso de que a última atualização não terminou.
pub fn failed_update(target: &str, current: &str, portable: bool) -> String {
    let message = tr!(
        "A última atualização, para a versão {target}, não foi concluída. Você continua na versão {current}. Tente de novo em Ajuda > Verificar atualizações. Se o problema continuar, envie o arquivo de log ao desenvolvedor.",
        target = target,
        current = current
    );
    if portable {
        format!(
            "{message}\n\n{}",
            tr("O registro desta tentativa ficou em data/portable-update.log, ao lado do programa.")
        )
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> UpdateInfo {
        UpdateInfo {
            current_version: "3.0.0".into(),
            latest_version: "3.1.0".into(),
            archive_name: "KeyTune-Setup.exe".into(),
            archive_size_bytes: 3 * 1024 * 1024,
            ..UpdateInfo::default()
        }
    }

    #[test]
    fn summary_names_versions_file_and_size() {
        let text = summary(&info());
        assert_eq!(
            text,
            "Nova versão disponível: 3.0.0 → 3.1.0.\nArquivo: KeyTune-Setup.exe.\nTamanho do download: 3,0 MB."
        );
    }

    #[test]
    fn summary_says_when_the_size_is_unknown_and_warns_about_alphas() {
        let text = summary(&UpdateInfo { archive_size_bytes: 0, prerelease: true, ..info() });
        assert!(text.contains("Tamanho do download: tamanho não informado."));
        assert!(text.ends_with("\nEsta é uma versão alfa, de testes, e pode ter erros."));
    }

    #[test]
    fn detail_shows_percent_when_the_total_is_known() {
        let progress = Progress { downloaded: 512 * 1024, total: 1024 * 1024, message: String::new() };
        assert_eq!(download_detail(&progress), "512,0 KB de 1,0 MB baixados (50%).");
    }

    #[test]
    fn detail_shows_only_the_amount_when_the_total_is_unknown() {
        let progress = Progress { downloaded: 2048, total: 0, message: String::new() };
        assert_eq!(download_detail(&progress), "2,0 KB baixados.");
    }

    #[test]
    fn gauge_follows_the_download_and_never_leaves_its_range() {
        assert_eq!(gauge_value(0, 100), Some(0));
        assert_eq!(gauge_value(1, 3), Some(333));
        assert_eq!(gauge_value(200, 100), Some(1000));
        assert_eq!(gauge_value(50, 0), None);
        assert_eq!(percent_of(1, 3), 33);
        assert_eq!(percent_of(5, 0), 0);
    }

    #[test]
    fn failed_update_message_points_to_the_log_only_for_the_portable_version() {
        let installed = failed_update("3.1.0", "3.0.0", false);
        assert!(installed.starts_with("A última atualização, para a versão 3.1.0, não foi concluída."));
        assert!(installed.contains("Você continua na versão 3.0.0."));
        assert!(!installed.contains("portable-update.log"));
        let portable = failed_update("3.1.0", "3.0.0", true);
        assert!(
            portable
                .ends_with("\n\nO registro desta tentativa ficou em data/portable-update.log, ao lado do programa.")
        );
    }
}

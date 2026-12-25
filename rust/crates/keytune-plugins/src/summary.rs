//! Os textos que a pessoa lê antes de ativar, instalar ou baixar um plugin.
//!
//! São os mesmos de `src/player/plugins/dialog.py`: permissões, aviso de segurança,
//! resumo da instalação e detalhes do marketplace.

use std::collections::BTreeSet;

use keytune_core::i18n::tr;
use keytune_core::tr;

use crate::contract::windows_host;
use crate::manifest::{HostInfo, PluginManifest};
use crate::marketplace::MarketplaceEntry;
use crate::portable_marketplace::{portable_compatibility, valid_portable_entry};
use crate::service::{runs_only_in_python, unsupported_isolation};

/// "Windows, Android", só com as plataformas que o programa conhece.
pub fn platform_names(platforms: &BTreeSet<String>) -> String {
    [("windows", "Windows"), ("android", "Android")]
        .iter()
        .filter(|(key, _)| platforms.contains(*key))
        .map(|(_, label)| *label)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn runtime_name(runtime: &str) -> &'static str {
    if runtime == "python" { "Python" } else { "JavaScript" }
}

pub fn isolation_name(manifest: &PluginManifest) -> String {
    match manifest.isolation.as_str() {
        "process" => tr("Processo separado"),
        "in_process" => tr("No processo do player"),
        _ => tr("Sandbox"),
    }
}

/// Uma linha com marcador por permissão, na ordem do nome delas.
pub fn permission_summary(manifest: &PluginManifest) -> String {
    if manifest.permissions.is_empty() {
        return tr("Nenhuma permissão especial.");
    }
    manifest
        .permissions
        .iter()
        .map(|permission| format!("• {}", permission.description()))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn security_notice(manifest: &PluginManifest) -> String {
    if manifest.runtime == "javascript" {
        return tr("Este pacote requer o runtime JavaScript isolado e não é executado pelo host Python.");
    }
    if manifest.isolation == "in_process" {
        return tr(
            "Este plugin será executado dentro do processo do KeyTune e terá o mesmo acesso do aplicativo ao computador. Ative somente código de um autor em quem você confia plenamente.",
        );
    }
    tr(
        "O processo separado evita que falhas comuns derrubem o player e não recebe variáveis de ambiente sensíveis. As permissões acima controlam a API do KeyTune, mas o plugin ainda pode usar Python normalmente e acessar o computador; este modo não é uma sandbox de segurança.",
    )
}

/// O texto da janela "Permissões do plugin" ao ativar.
pub fn permission_warning(manifest: &PluginManifest) -> String {
    tr!(
        "{name}, de {author}, solicita:\n\n{permissions}\n\n{security_notice}",
        name = manifest.name,
        author = manifest.author,
        permissions = permission_summary(manifest),
        security_notice = security_notice(manifest)
    )
}

/// O texto de "Ver permissões" no gerenciador.
pub fn permission_view(manifest: &PluginManifest) -> String {
    format!("{}\n\n{}\n\n{}", manifest.name, permission_summary(manifest), security_notice(manifest))
}

/// O texto de "Ver permissões" na versão em Rust: o do Python e, para um plugin que só roda na
/// versão em Python, o aviso (com o nome dele) de que aqui ele não vai funcionar.
pub fn permission_view_in_rust(manifest: &PluginManifest) -> String {
    let text = permission_view(manifest);
    if runs_only_in_python(manifest) {
        return format!("{text}\n\n{}", unsupported_isolation(&manifest.name));
    }
    text
}

pub fn installation_summary(manifest: &PluginManifest, source: &str) -> String {
    let mut details = vec![
        tr!("Nome: {name}", name = manifest.name),
        tr!("Versão: {version}", version = manifest.version),
        tr!("Autor: {author}", author = manifest.author),
        tr!("Origem: {source}", source = source),
        tr!("Isolamento: {mode}", mode = isolation_name(manifest)),
        tr!("Plataformas: {platforms}", platforms = platform_names(&manifest.platforms)),
        tr!("Runtime: {runtime}", runtime = runtime_name(&manifest.runtime)),
        tr!("API: {version}", version = manifest.api_version),
    ];
    if !manifest.description.is_empty() {
        details.push(tr!("Descrição: {description}", description = manifest.description));
    }
    if !manifest.license.is_empty() {
        details.push(tr!("Licença: {license}", license = manifest.license));
    }
    if !manifest.homepage.is_empty() {
        details.push(tr!("Página: {homepage}", homepage = manifest.homepage));
    }
    if !manifest.network_origins.is_empty() {
        details.push(tr!("Origens de rede: {origins}", origins = manifest.network_origins.join(", ")));
    }
    tr!(
        "{details}\n\nPermissões solicitadas:\n{permissions}\n\n{security_notice}",
        details = details.join("\n"),
        permissions = permission_summary(manifest),
        security_notice = security_notice(manifest)
    )
}

/// O que impede a instalação desta entrada do catálogo, se algo impede.
pub fn entry_issue(entry: &MarketplaceEntry, host: &HostInfo) -> Option<String> {
    if entry.runtime != "javascript" {
        return entry.compatibility_error(host);
    }
    if !valid_portable_entry(entry) {
        return Some(tr("A entrada não pertence ao catálogo de plugins portáteis."));
    }
    portable_compatibility(entry)
}

/// A mesma coisa, para o Windows de hoje.
pub fn windows_entry_issue(entry: &MarketplaceEntry) -> Option<String> {
    entry_issue(entry, &windows_host())
}

/// A linha da lista do marketplace.
pub fn entry_label(entry: &MarketplaceEntry) -> String {
    format!("{} {} ({})", entry.name, entry.version, runtime_name(&entry.runtime))
}

pub fn marketplace_details(
    entry: &MarketplaceEntry,
    installed_version: Option<&str>,
    portable_runtime_available: bool,
) -> String {
    let mut status = match installed_version.filter(|version| !version.is_empty()) {
        Some(installed) if installed != entry.version => {
            tr!("Atualização disponível (versão instalada: {version})", version = installed)
        }
        Some(_) => tr("Já instalado"),
        None => tr("Disponível para instalar"),
    };
    let issue = windows_entry_issue(entry);
    if let Some(reason) = &issue {
        status = tr!("Incompatível: {reason}", reason = reason);
    }
    let mut details = vec![
        tr!("Versão: {version}", version = entry.version),
        tr!("Autor: {author}", author = entry.author),
        tr!("Plataformas: {platforms}", platforms = platform_names(&entry.platforms)),
        tr!("Runtime: {runtime}", runtime = runtime_name(&entry.runtime)),
    ];
    if let Some(version) = &entry.api_version {
        details.push(tr!("API: {version}", version = version));
    }
    if let Some(version) = &entry.minimum_keytune_version {
        details.push(tr!("KeyTune mínimo: {version}", version = version));
    }
    if !entry.description.is_empty() {
        details.push(tr!("Descrição: {description}", description = entry.description));
    }
    if entry.runtime == "javascript" && issue.is_none() && !portable_runtime_available {
        status.push(' ');
        status.push_str(&tr("O runtime portátil ainda não está disponível nesta versão do Windows."));
    }
    details.push(tr!("Status: {status}", status = status));
    let review = if entry.verified { tr("Revisado") } else { tr("Ainda não revisado") };
    details.push(tr!("Revisão do catálogo: {review}", review = review));
    details.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn manifest(changes: Value) -> PluginManifest {
        PluginManifest::from_value(&crate::manifest::tests::sample(changes)).unwrap()
    }

    fn entry(changes: Value) -> MarketplaceEntry {
        let mut value = json!({
            "id": "org.test.plugin", "name": "Teste", "version": "1.0.0", "description": "Faz coisas",
            "author": "Testes", "download_url": "https://example.com/p.ktplugin",
            "sha256": "a".repeat(64), "runtime": "python", "platforms": ["windows"],
            "api_version": "3.0", "minimum_keytune_version": "2.0.0", "verified": true
        });
        for (key, item) in changes.as_object().unwrap() {
            value[key] = item.clone();
        }
        MarketplaceEntry::from_value(&value).unwrap()
    }

    #[test]
    fn installation_summary_shows_manifest_details_and_permissions() {
        let parsed = manifest(json!({
            "description": "Plugin de teste", "license": "MIT", "homepage": "https://example.com/plugin",
            "isolation": "in_process", "permissions": ["network", "ui.tab"]
        }));
        let summary = installation_summary(&parsed, "Marketplace — revisão do catálogo: revisado");
        for expected in [
            "Nome: Teste",
            "Versão: 1.0.0",
            "Autor: Testes",
            "Plugin de teste",
            "Licença: MIT",
            "Página: https://example.com/plugin",
            "Origem: Marketplace — revisão do catálogo: revisado",
            "Isolamento: No processo do player",
            "Adicionar abas ao player",
            "Acessar a internet",
            "mesmo acesso do aplicativo",
        ] {
            assert!(summary.contains(expected), "{expected}\n{summary}");
        }
        assert!(summary.contains("\n\nPermissões solicitadas:\n• "));
    }

    #[test]
    fn the_permission_view_names_a_plugin_that_only_runs_in_python() {
        let in_process = manifest(json!({"isolation": "in_process", "permissions": ["ui.tab"]}));
        let text = permission_view_in_rust(&in_process);
        assert!(text.starts_with(&permission_view(&in_process)));
        assert!(text.ends_with(
            "O plugin Teste roda dentro do processo do player e só funciona na versão em Python do KeyTune."
        ));
        let separate = manifest(json!({"isolation": "process"}));
        assert_eq!(permission_view_in_rust(&separate), permission_view(&separate));
    }

    #[test]
    fn permissions_are_listed_in_name_order() {
        let parsed = manifest(json!({"permissions": ["ui.tab", "clipboard", "network"]}));
        let lines: Vec<String> = permission_summary(&parsed).lines().map(str::to_owned).collect();
        assert_eq!(
            lines,
            [
                "• Ler ou alterar a área de transferência",
                "• Acessar a internet e outros serviços de rede",
                "• Adicionar abas ao player"
            ]
        );
        assert_eq!(permission_summary(&manifest(json!({"permissions": []}))), "Nenhuma permissão especial.");
    }

    #[test]
    fn the_security_notice_depends_on_how_the_plugin_runs() {
        assert!(security_notice(&manifest(json!({}))).contains("não é uma sandbox de segurança"));
        assert!(security_notice(&manifest(json!({"isolation": "in_process"}))).contains("confia plenamente"));
        let portable = manifest(json!({
            "runtime": "javascript", "isolation": "sandbox", "entrypoint": "plugin.mjs", "permissions": ["ui.view"],
            "platforms": ["android", "windows"]
        }));
        assert!(security_notice(&portable).contains("runtime JavaScript isolado"));
    }

    #[test]
    fn the_consent_text_names_the_plugin_and_its_author() {
        let text = permission_warning(&manifest(json!({})));
        assert!(text.starts_with("Teste, de Testes, solicita:\n\n• "), "{text}");
        assert!(permission_view(&manifest(json!({}))).starts_with("Teste\n\n• "));
    }

    #[test]
    fn marketplace_details_tell_what_will_happen() {
        let item = entry(json!({}));
        let new = marketplace_details(&item, None, false);
        assert!(new.contains("Status: Disponível para instalar"));
        assert!(new.contains("Revisão do catálogo: Revisado"));
        assert!(
            new.contains("KeyTune mínimo: 2.0.0") && new.contains("API: 3.0") && new.contains("Descrição: Faz coisas")
        );
        assert!(marketplace_details(&item, Some("1.0.0"), false).contains("Status: Já instalado"));
        assert!(
            marketplace_details(&item, Some("0.9.0"), false)
                .contains("Atualização disponível (versão instalada: 0.9.0)")
        );
        assert!(marketplace_details(&entry(json!({"verified": false})), None, false).contains("Ainda não revisado"));
    }

    #[test]
    fn incompatible_entries_say_why() {
        let item = entry(json!({"runtime": "javascript", "platforms": ["windows", "android"]}));
        let text = marketplace_details(&item, None, false);
        assert!(
            text.contains("Status: Incompatível: A entrada não pertence ao catálogo de plugins portáteis."),
            "{text}"
        );
        assert!(windows_entry_issue(&item).is_some());
        assert!(windows_entry_issue(&entry(json!({}))).is_none());
    }

    #[test]
    fn portable_entries_warn_when_the_runtime_is_missing() {
        let item = entry(json!({
            "runtime": "javascript", "download_url": "https://github.com/Ed-Fe/keytune-plugins/releases/download/v1/p.ktplugin"
        }));
        let text = marketplace_details(&item, None, false);
        let invalid = text.contains("A entrada não pertence ao catálogo de plugins portáteis.");
        assert!(invalid || text.contains("O runtime portátil ainda não está disponível"), "{text}");
        assert!(!marketplace_details(&item, None, true).contains("O runtime portátil ainda não está disponível"));
    }

    #[test]
    fn list_labels_and_platforms_read_naturally() {
        assert_eq!(entry_label(&entry(json!({}))), "Teste 1.0.0 (Python)");
        let both: BTreeSet<String> = ["android", "windows"].into_iter().map(String::from).collect();
        assert_eq!(platform_names(&both), "Windows, Android");
    }
}

//! As playlists inteligentes: regras salvas nas preferências que viram uma lista
//! na hora de abrir.

use std::rc::Rc;

use keytune_core::i18n::{fill, tr, trn};
use keytune_core::tr;
use keytune_library::SmartRule;
use serde_json::{Map, Value, json};

use crate::app::{App, Notice};
use crate::dialogs::{self, Extras, ListAnswer};
use crate::form::{self, Field, Group, Question, check, number};
use crate::preferences::options;

pub(crate) const RULE: &[Group] = &[
    Group {
        title: "Playlists inteligentes",
        fields: &[Field::Text { key: "name", label: "&Nome da playlist", help: "" }],
    },
    Group {
        title: "Critérios",
        fields: &[
            check("favorites_only", "Somente &favoritos", ""),
            check("include_remote", "Incluir mídias &remotas", ""),
            check("include_never_played", "Incluir mídias &nunca tocadas", ""),
            number("minimum_rating", "A&valiação mínima (0 ignora)", "", (0, 5)),
            number("not_played_for_days", "Sem tocar há pelo menos (&dias, 0 ignora)", "", (0, 3650)),
            number("minimum_play_count", "Reproduções &mínimas (0 ignora)", "", (0, 100_000)),
            Field::Folder {
                key: "folder_path",
                label: "Limitar à &pasta (vazio ignora)",
                help: "",
                choose: "Escolha a pasta da playlist inteligente",
                browse: "&Escolher pasta...",
            },
        ],
    },
    Group {
        title: "Resultado",
        fields: &[
            Field::Choice { key: "sort_order", label: "&Ordenar por", help: "", options: orders },
            number("limit", "Número máximo de &itens", "", (1, 5000)),
        ],
    },
];

fn orders() -> Vec<(Value, String)> {
    options(&[
        ("recently_played", "Tocadas mais recentemente"),
        ("least_recently_played", "Sem tocar há mais tempo"),
        ("most_played", "Mais tocadas"),
        ("highest_rated", "Melhor avaliadas"),
        ("title", "Ordem alfabética"),
        ("random", "Aleatória"),
    ])
}

/// A regra numa frase.
fn describe(rule: &SmartRule) -> String {
    let count = |one: &str, many: &str, count: i64| fill(&trn(one, many, count), &[("count", &count.to_string())]);
    let mut parts = Vec::new();
    if rule.favorites_only {
        parts.push(tr("só favoritos"));
    }
    if rule.minimum_rating > 0 {
        parts.push(count("pelo menos {count} estrela", "pelo menos {count} estrelas", rule.minimum_rating));
    }
    if !rule.folder_path.is_empty() {
        parts.push(tr!("na pasta {folder}", folder = rule.folder_path));
    }
    if rule.not_played_for_days > 0 {
        parts.push(count("sem tocar há {count} dia", "sem tocar há {count} dias", rule.not_played_for_days));
    }
    if rule.minimum_play_count > 0 {
        parts.push(count("tocadas ao menos {count} vez", "tocadas ao menos {count} vezes", rule.minimum_play_count));
    }
    if !rule.include_never_played {
        parts.push(tr("sem as nunca tocadas"));
    }
    if !rule.exclude_remote {
        parts.push(tr("incluindo mídias remotas"));
    }
    if parts.is_empty() {
        parts.push(tr("toda a biblioteca"));
    }
    let sort = orders().into_iter().find(|(value, _)| *value == rule.sort_order).map(|(_, label)| label);
    tr!(
        "{criteria}; {sort}; até {limit} itens",
        criteria = parts.join(", "),
        sort = sort.unwrap_or_default().to_lowercase(),
        limit = rule.limit
    )
}

/// O nome, com um número se outra regra já o usa. `own` é a que está sendo editada.
fn unique_name(name: &str, rules: &[SmartRule], own: Option<usize>) -> String {
    let used = |name: &str| {
        let same =
            |(index, rule): (usize, &SmartRule)| Some(index) != own && rule.name.to_lowercase() == name.to_lowercase();
        rules.iter().enumerate().any(same)
    };
    let names = std::iter::once(name.to_owned()).chain((2..).map(|number| format!("{name} ({number})")));
    names.into_iter().find(|name| !used(name)).unwrap_or_default()
}

/// Os botões do gerenciador, depois do Abrir e antes do Fechar, na ordem do Python.
pub(crate) const MANAGER_ACTIONS: [&str; 3] = ["&Nova...", "&Editar...", "&Remover"];

/// O Abrir é o do Enter; o Fechar tem o atalho `e`, que o Editar também tem na versão em Python.
pub(crate) fn manager_extras() -> Extras {
    Extras {
        empty: tr("Nenhuma playlist inteligente ainda. Use Nova para criar a primeira."),
        intro: tr("Regras salvas. Enter abre a playlist selecionada."),
        confirm: tr("&Abrir"),
        close: tr("F&echar"),
        ..Extras::default()
    }
}

impl App {
    fn smart_rules(&self) -> Vec<SmartRule> {
        let rules = self.state.borrow().settings.value("smart_library_smart_playlists").clone();
        serde_json::from_value(rules).unwrap_or_default()
    }

    pub fn show_smart_playlists(self: &Rc<Self>) {
        if !self.has_library() {
            return;
        }
        let mut selected = 0;
        loop {
            let mut rules = self.smart_rules();
            let names: Vec<String> = rules.iter().map(|rule| format!("{} — {}", rule.name, describe(rule))).collect();
            let actions = MANAGER_ACTIONS.map(tr);
            let (title, label) = (tr("Playlists inteligentes"), tr("Playlists inteligentes salvas"));
            let (action, row) = match dialogs::list_with(
                &self.ui.frame,
                &title,
                &label,
                &names,
                selected,
                &actions,
                manager_extras(),
            ) {
                ListAnswer::Cancelled => return,
                ListAnswer::Chosen(row) => return self.open_smart_playlist(rules.swap_remove(row)),
                ListAnswer::Action(action, row) => (action, row),
            };
            let text = match (action, row) {
                (0, _) => {
                    let Some(rule) = self.ask_smart_rule(SmartRule::default(), &rules, None) else { continue };
                    let name = rule.name.clone();
                    selected = rules.len();
                    rules.push(rule);
                    tr!("Playlist inteligente {name} criada.", name = name)
                }
                (1, Some(row)) => {
                    selected = row;
                    let Some(rule) = self.ask_smart_rule(rules[row].clone(), &rules, Some(row)) else { continue };
                    let name = rule.name.clone();
                    rules[row] = rule;
                    tr!("Playlist inteligente {name} atualizada.", name = name)
                }
                (2, Some(row)) => {
                    let name = rules[row].name.clone();
                    let question = tr!("Deseja remover a playlist inteligente {name}?", name = name);
                    selected = row;
                    if !dialogs::confirm(&self.ui.frame, &tr("Remover playlist inteligente"), &question) {
                        continue;
                    }
                    rules.remove(row);
                    tr!("Playlist inteligente {name} removida.", name = name)
                }
                _ => continue,
            };
            self.set_setting("smart_library_smart_playlists", json!(rules));
            self.announce(text, Notice::Confirmations);
        }
    }

    /// Cria ou edita uma regra. `None` se a pessoa desistir.
    fn ask_smart_rule(&self, rule: SmartRule, rules: &[SmartRule], own: Option<usize>) -> Option<SmartRule> {
        let mut shown = json!(rule).as_object().cloned().unwrap_or_default();
        shown.insert("include_remote".into(), (!rule.exclude_remote).into());
        loop {
            let question = Question {
                title: tr("Regra da playlist inteligente"),
                intro: tr(
                    "A lista é montada toda vez que você abre a playlist, então ela acompanha as mudanças de avaliação e de histórico.",
                ),
                groups: RULE,
                confirm: tr("&Salvar"),
                refresh: |_| {},
            };
            let answer = form::ask(&self.ui.frame, &question, &|key| shown.get(key).cloned().unwrap_or_default())?;
            shown = answer.into_iter().map(|(key, value)| (key.to_owned(), value)).collect::<Map<_, _>>();
            let remote = shown.get("include_remote").and_then(Value::as_bool).unwrap_or(false);
            shown.insert("exclude_remote".into(), (!remote).into());
            let mut rule: SmartRule = serde_json::from_value(Value::Object(shown.clone())).ok()?;
            if !rule.name.is_empty() {
                rule.name = unique_name(&rule.name, rules, own);
                return Some(rule);
            }
            let text = tr("Dê um nome à playlist inteligente antes de salvar.");
            dialogs::warn(&self.ui.frame, &tr("Nome obrigatório"), &text);
        }
    }

    fn open_smart_playlist(self: &Rc<Self>, rule: SmartRule) {
        let name = rule.name.clone();
        self.ask_library(
            move |library| library.smart(&rule),
            move |app, found| match found {
                None => app.announce(tr("A biblioteca inteligente não está disponível agora."), Notice::Errors),
                Some(found) if found.is_empty() => {
                    let text = "A playlist inteligente {name} não encontrou nenhuma mídia agora.";
                    app.announce(tr!(text, name = name), Notice::Errors);
                }
                Some(found) => {
                    let text = trn("{name}: {count} item.", "{name}: {count} itens.", found.len() as i64);
                    let text = fill(&text, &[("name", &name), ("count", &found.len().to_string())]);
                    let items = found.into_iter().map(|media| (media.path, media.label)).collect();
                    app.open_items(&name, items, 0, text);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_and_names_rules() {
        let rule = SmartRule { name: "Boas".into(), favorites_only: true, minimum_rating: 4, ..SmartRule::default() };
        assert_eq!(describe(&rule), "só favoritos, pelo menos 4 estrelas; tocadas mais recentemente; até 100 itens");
        assert!(describe(&SmartRule::default()).starts_with("toda a biblioteca"));
        assert_eq!(unique_name("boas", std::slice::from_ref(&rule), None), "boas (2)");
        assert_eq!(unique_name("boas", &[rule], Some(0)), "boas");
        // Tudo o que a regra guarda tem um campo na janela.
        let fields: Vec<&str> = RULE
            .iter()
            .flat_map(|group| group.fields)
            .map(|field| match field {
                Field::Check { key, .. }
                | Field::Number { key, .. }
                | Field::Text { key, .. }
                | Field::Gain { key, .. }
                | Field::Folder { key, .. }
                | Field::Choice { key, .. } => *key,
                Field::Button { key, .. } | Field::Note { key, .. } | Field::CheckList { key, .. } => key,
                Field::Action { .. } | Field::Buttons { .. } => "",
            })
            .collect();
        for key in json!(SmartRule::default()).as_object().unwrap().keys() {
            assert!(fields.contains(&key.replace("exclude", "include").as_str()), "{key}");
        }
    }
}

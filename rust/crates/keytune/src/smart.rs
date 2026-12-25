//! As playlists inteligentes: regras salvas nas preferências que viram uma lista
//! na hora de abrir.

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::i18n::{fill, tr, trn};
use keytune_core::tr;
use keytune_library::SmartRule;
use serde_json::{Map, Value, json};
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::form::{Field, Group, check, number};
use crate::preferences::options;

/// O rótulo do nome: ele fica fora dos grupos, como no Python.
pub(crate) const NAME_LABEL: &str = "&Nome da playlist";

/// Os grupos do editor, depois do nome.
pub(crate) const RULE: &[Group] = &[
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
pub(crate) fn describe(rule: &SmartRule) -> String {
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

/// O que o editor diz embaixo dos campos, a cada mudança: o resumo falado da regra.
pub(crate) fn summary_text(rule: &SmartRule) -> String {
    tr!("Vai reunir: {summary}", summary = describe(rule))
}

/// O nome, com um número se outra regra já o usa. `own` é a que está sendo editada.
pub(crate) fn unique_name(name: &str, rules: &[SmartRule], own: Option<usize>) -> String {
    let used = |name: &str| {
        let same =
            |(index, rule): (usize, &SmartRule)| Some(index) != own && rule.name.to_lowercase() == name.to_lowercase();
        rules.iter().enumerate().any(same)
    };
    let names = std::iter::once(name.to_owned()).chain((2..).map(|number| format!("{name} ({number})")));
    names.into_iter().find(|name| !used(name)).unwrap_or_default()
}

/// Os valores de uma regra nas chaves dos campos do editor, que dizem "incluir" onde a regra diz "excluir".
pub(crate) fn rule_values(rule: &SmartRule) -> Map<String, Value> {
    let mut values = json!(rule).as_object().cloned().unwrap_or_default();
    values.insert("include_remote".into(), (!rule.exclude_remote).into());
    values
}

/// A regra que os campos do editor descrevem, com o nome sem espaços nas pontas.
pub(crate) fn rule_from_values(name: &str, fields: impl IntoIterator<Item = (&'static str, Value)>) -> SmartRule {
    let mut values = json!(SmartRule::default()).as_object().cloned().unwrap_or_default();
    for (key, value) in fields {
        if key == "include_remote" {
            values.insert("exclude_remote".into(), (!value.as_bool().unwrap_or(false)).into());
        } else {
            values.insert(key.to_owned(), value);
        }
    }
    values.insert("name".into(), name.trim().into());
    serde_json::from_value(Value::Object(values)).unwrap_or_default()
}

/// Os botões do gerenciador, na ordem do Python. O Abrir é o do Enter; o Fechar tem o atalho `e`,
/// que o Editar também tem na versão em Python.
pub(crate) const MANAGER_BUTTONS: [&str; 5] = ["&Abrir", "&Nova...", "&Editar...", "&Remover", "F&echar"];

/// As duas colunas de uma linha do gerenciador: o nome e a regra numa frase.
pub(crate) fn manager_row(rule: &SmartRule) -> [String; 2] {
    [rule.name.clone(), describe(rule)]
}

/// A situação do gerenciador, embaixo da lista.
pub(crate) fn manager_status(count: usize) -> String {
    if count == 0 {
        return tr("Nenhuma playlist inteligente ainda. Use Nova para criar a primeira.");
    }
    let text = trn("{count} playlist inteligente salva.", "{count} playlists inteligentes salvas.", count as i64);
    fill(&text, &[("count", &count.to_string())])
}

/// A linha que fica escolhida depois de mudar a lista: a pedida, ou a primeira.
pub(crate) fn target_row(preserve: Option<usize>, count: usize) -> Option<usize> {
    count.checked_sub(1).map(|last| preserve.unwrap_or(0).min(last))
}

/// Os ids de menu das playlists inteligentes: acima dos das listas recentes.
const FIRST_ID: i32 = 9600;
/// Quantas regras cabem no submenu; as outras continuam no gerenciador.
const MENU_SLOTS: usize = 300;
const MANAGE_ID: i32 = FIRST_ID + MENU_SLOTS as i32;
const EMPTY_ID: i32 = MANAGE_ID + 1;

thread_local! {
    /// A regra de cada item do submenu, na ordem dos ids a partir de `FIRST_ID`.
    static MENU_RULES: RefCell<Vec<SmartRule>> = const { RefCell::new(Vec::new()) };
}

/// O texto do item de menu de uma regra: o `&` do nome é dobrado para não virar tecla de acesso.
pub(crate) fn menu_label(name: &str) -> String {
    name.replace('&', "&&")
}

/// O submenu "Playlists inteligentes" da barra: o primeiro submenu do menu Biblioteca.
fn submenu(app: &App) -> Option<Menu> {
    let bar = app.ui.frame.get_menu_bar()?;
    let (_, library) = bar.find_item_and_menu(crate::menu::id_for("search_library")?)?;
    library.get_menu_items().into_iter().find_map(|item| item.get_sub_menu())
}

/// Refaz o submenu com as regras salvas: uma por item, e o gerenciador no fim.
pub fn refresh_menu(app: &App) {
    let Some(menu) = submenu(app) else { return };
    for item in menu.get_menu_items() {
        menu.delete_item(&item);
    }
    let rules = app.smart_rules();
    if rules.is_empty() {
        let text = tr("Nenhuma playlist inteligente ainda.");
        if let Some(placeholder) = menu.append(EMPTY_ID, &text, "", ItemKind::Normal) {
            placeholder.enable(false);
        }
    }
    let shown: Vec<SmartRule> = rules.into_iter().take(MENU_SLOTS).collect();
    for (slot, rule) in shown.iter().enumerate() {
        menu.append(FIRST_ID + slot as i32, &menu_label(&rule.name), "", ItemKind::Normal);
    }
    menu.append_separator();
    menu.append(MANAGE_ID, &tr("&Gerenciar playlists inteligentes..."), "", ItemKind::Normal);
    MENU_RULES.with(|rules| *rules.borrow_mut() = shown);
}

/// O clique num item do submenu. `false` se o id não é daqui.
pub fn menu_selected(app: &Rc<App>, id: i32) -> bool {
    if id == MANAGE_ID {
        app.show_smart_playlists();
        return true;
    }
    let rule =
        usize::try_from(id - FIRST_ID).ok().and_then(|slot| MENU_RULES.with(|rules| rules.borrow().get(slot).cloned()));
    match rule {
        Some(rule) => app.open_smart_playlist(rule),
        None => return false,
    }
    true
}

impl App {
    pub(crate) fn smart_rules(&self) -> Vec<SmartRule> {
        let rules = self.state.borrow().settings.value("smart_library_smart_playlists").clone();
        serde_json::from_value(rules).unwrap_or_default()
    }

    /// Grava as regras e refaz o submenu.
    fn store_smart_rules(&self, rules: &[SmartRule]) {
        if rules != self.smart_rules() {
            self.set_setting("smart_library_smart_playlists", json!(rules));
        }
        refresh_menu(self);
    }

    pub fn show_smart_playlists(self: &Rc<Self>) {
        if !self.has_library() {
            return;
        }
        let managed = crate::smart_dialogs::manage(self, self.smart_rules());
        // As regras valem mesmo quando a janela é fechada com Esc: criar ou editar já é uma ação concluída.
        self.store_smart_rules(&managed.rules);
        if let Some(rule) = managed.open.and_then(|row| managed.rules.get(row).cloned()) {
            self.open_smart_playlist(rule);
        }
    }

    pub(crate) fn open_smart_playlist(self: &Rc<Self>, rule: SmartRule) {
        if !self.has_library() {
            return;
        }
        let name = rule.name.clone();
        let summary = describe(&rule);
        self.ask_library(
            move |library| library.smart(&rule),
            move |app, found| match found {
                None => app.announce(tr("A biblioteca inteligente não está disponível agora."), Notice::Errors),
                Some(found) if found.is_empty() => {
                    let text = "A playlist inteligente {name} não encontrou nenhuma mídia agora.";
                    app.announce(tr!(text, name = name), Notice::Errors);
                    // Fica na barra de status o que a regra pedia, para conferir por que nada veio.
                    app.status(&tr!("{name}: {summary}", name = name, summary = summary));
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
        let mut fields: Vec<&str> = RULE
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
        fields.push("name");
        for key in json!(SmartRule::default()).as_object().unwrap().keys() {
            assert!(fields.contains(&key.replace("exclude", "include").as_str()), "{key}");
        }
    }

    #[test]
    fn a_manager_row_has_the_name_and_the_rule_sentence() {
        let rule = SmartRule { name: "Boas".into(), favorites_only: true, ..SmartRule::default() };
        let [name, text] = manager_row(&rule);
        assert_eq!(name, "Boas");
        assert_eq!(text, describe(&rule));
        assert!(text.starts_with("só favoritos"));
    }

    #[test]
    fn the_manager_status_counts_the_rules_or_invites_a_new_one() {
        assert_eq!(manager_status(0), "Nenhuma playlist inteligente ainda. Use Nova para criar a primeira.");
        assert_eq!(manager_status(1), "1 playlist inteligente salva.");
        assert_eq!(manager_status(3), "3 playlists inteligentes salvas.");
    }

    #[test]
    fn the_chosen_row_follows_the_change_and_stays_in_the_list() {
        assert_eq!(target_row(None, 0), None);
        assert_eq!(target_row(Some(4), 0), None);
        assert_eq!(target_row(None, 3), Some(0));
        assert_eq!(target_row(Some(1), 3), Some(1));
        // Depois de remover a última, a escolha vai para a nova última.
        assert_eq!(target_row(Some(3), 3), Some(2));
    }

    #[test]
    fn the_editor_summary_says_what_the_playlist_will_gather() {
        let rule = SmartRule { minimum_rating: 1, limit: 30, ..SmartRule::default() };
        assert_eq!(summary_text(&rule), "Vai reunir: pelo menos 1 estrela; tocadas mais recentemente; até 30 itens");
    }

    #[test]
    fn the_editor_fields_make_the_rule_with_a_trimmed_name() {
        let fields = [
            ("favorites_only", json!(true)),
            ("include_remote", json!(true)),
            ("include_never_played", json!(false)),
            ("minimum_rating", json!(3)),
            ("not_played_for_days", json!(30)),
            ("minimum_play_count", json!(2)),
            ("folder_path", json!("C:\\Música")),
            ("sort_order", json!("title")),
            ("limit", json!(50)),
        ];
        let rule = rule_from_values("  Boas  ", fields);
        let expected = SmartRule {
            name: "Boas".into(),
            favorites_only: true,
            minimum_rating: 3,
            folder_path: "C:\\Música".into(),
            not_played_for_days: 30,
            minimum_play_count: 2,
            include_never_played: false,
            exclude_remote: false,
            sort_order: "title".into(),
            limit: 50,
        };
        assert_eq!(rule, expected);
        // O que o editor mostra é o que a regra guarda, com o "incluir remotas" do avesso.
        let shown = rule_values(&rule);
        assert_eq!(shown.get("include_remote"), Some(&json!(true)));
        assert_eq!(shown.get("favorites_only"), Some(&json!(true)));
        let keys = [
            "favorites_only",
            "include_remote",
            "include_never_played",
            "minimum_rating",
            "not_played_for_days",
            "minimum_play_count",
            "folder_path",
            "sort_order",
            "limit",
        ];
        let again = rule_from_values("Boas", keys.map(|key| (key, shown[key].clone())));
        assert_eq!(again, expected.clone());
        assert_eq!(rule_from_values("", []), SmartRule::default());
    }

    #[test]
    fn the_manager_buttons_and_the_menu_follow_the_python_texts() {
        assert_eq!(MANAGER_BUTTONS, ["&Abrir", "&Nova...", "&Editar...", "&Remover", "F&echar"]);
        assert_eq!(menu_label("Rock & Roll"), "Rock && Roll");
        assert_eq!(menu_label("Boas"), "Boas");
        // Os ids de menu das regras não passam dos da lista de recentes nem dos de outras janelas.
        assert!(FIRST_ID >= 9600 && EMPTY_ID < 10_000);
    }
}

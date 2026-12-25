//! Conferências de acessibilidade das janelas descritas em tabelas: as teclas de
//! atalho (`&`) de cada janela não podem se repetir, senão o Alt+letra fica ambíguo
//! para quem usa o teclado e o leitor de tela.

use crate::form::{Field, Group};

/// A tecla de atalho de um texto: a letra depois do primeiro `&` (`&&` é um `&` de verdade).
fn mnemonic(text: &str) -> Option<char> {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('&') => {}
                Some(next) => return next.to_lowercase().next(),
                None => return None,
            }
        }
    }
    None
}

/// Os textos com atalho dos controles de um campo, na ordem da tela.
fn labels(field: &Field<'static>) -> Vec<&'static str> {
    match field {
        Field::Check { label, .. }
        | Field::Number { label, .. }
        | Field::Text { label, .. }
        | Field::Choice { label, .. }
        | Field::Gain { label, .. }
        | Field::CheckList { label, .. }
        | Field::Action { label, .. }
        | Field::Button { label, .. } => vec![label],
        Field::Buttons { buttons } => buttons.iter().map(|(_, label, _)| *label).collect(),
        Field::Folder { label, browse, .. } => vec![label, browse],
        Field::Note { .. } => vec![],
    }
}

/// Os atalhos repetidos entre os textos, cada um com os textos que o usam.
fn repeated<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<(char, Vec<&'a str>)> {
    let mut found: Vec<(char, Vec<&str>)> = Vec::new();
    for text in texts {
        let Some(key) = mnemonic(text) else { continue };
        match found.iter_mut().find(|(known, _)| *known == key) {
            Some((_, users)) => users.push(text),
            None => found.push((key, vec![text])),
        }
    }
    found.retain(|(_, users)| users.len() > 1);
    found
}

/// Os textos com atalho de uma janela: os campos dela e os botões.
fn dialog_texts<'a>(
    fields: impl IntoIterator<Item = &'a Field<'static>>,
    buttons: &[&'static str],
) -> Vec<&'static str> {
    fields.into_iter().flat_map(labels).chain(buttons.iter().copied()).collect()
}

/// Os campos de uma lista de grupos.
fn fields_of(groups: &'static [Group<'static>]) -> impl Iterator<Item = &'static Field<'static>> {
    groups.iter().flat_map(|group| group.fields)
}

/// Só o que a versão em Python também repete: o texto precisa ser o mesmo, então o atalho também.
fn assert_repeated(name: &str, texts: Vec<&str>, known: &[(char, &[&str])]) {
    let found = repeated(texts);
    let found: Vec<(char, Vec<&str>)> = found.into_iter().collect();
    let known: Vec<(char, Vec<&str>)> = known.iter().map(|(key, users)| (*key, users.to_vec())).collect();
    assert_eq!(found, known, "atalhos repetidos em {name}");
}

#[test]
fn a_mnemonic_is_the_letter_after_a_single_ampersand() {
    assert_eq!(mnemonic("&Salvar"), Some('s'));
    assert_eq!(mnemonic("Con&verter"), Some('v'));
    assert_eq!(mnemonic("Pesquisar && &trocar"), Some('t'));
    assert_eq!(mnemonic("Tom && volume"), None);
    assert_eq!(mnemonic("Sem atalho"), None);
}

#[test]
fn preferences_pages_repeat_only_what_the_python_version_repeats() {
    let python: &[(&str, &[(char, &[&str])])] = &[(
        "Reprodução",
        &[
            ('l', &["Passo de vo&lume", "Ler &legendas"]),
            ('s', &["Passar &sozinho para a próxima faixa ou vídeo", "&Salvar"]),
            ('i', &["Uma fala nova &interrompe a anterior", "Dispositivo da mon&itoração"]),
        ],
    )];
    for page in crate::preferences::pages::PAGES {
        let fields = page.shown().flat_map(fields_of);
        let texts = dialog_texts(fields, &["&Salvar", "&Cancelar"]);
        let known = python.iter().find(|(title, _)| *title == page.title).map_or(&[][..], |(_, known)| known);
        assert_repeated(page.title, texts, known);
    }
}

#[test]
fn the_convert_and_download_windows_have_no_repeated_mnemonic() {
    for groups in crate::tasks::CONVERT {
        assert_repeated("Converter mídia", dialog_texts(fields_of(groups), &["Con&verter", "&Cancelar"]), &[]);
    }
    assert_repeated("Baixar mídia", dialog_texts(fields_of(crate::downloads::OPTIONS), &["&Baixar", "&Cancelar"]), &[]);
}

#[test]
fn the_save_copy_window_has_no_repeated_mnemonic() {
    let fields = std::iter::once(&crate::copies::PITCH).chain(crate::copies::DESTINATION.iter());
    assert_repeated("Salvar cópia", dialog_texts(fields, &["&Salvar", "&Cancelar"]), &[]);
}

#[test]
fn the_smart_playlist_window_repeats_only_the_name_like_python() {
    let texts = dialog_texts(fields_of(crate::smart::RULE), &["&Salvar", "&Cancelar"]);
    assert_repeated(
        "Regra da playlist inteligente",
        texts,
        &[('n', &["&Nome da playlist", "Incluir mídias &nunca tocadas"])],
    );
}

/// Os textos com atalho de uma janela de busca.
fn finder_texts(finder: &crate::dialogs::Finder) -> Vec<String> {
    let mut texts = vec![finder.query_label.clone()];
    if !finder.choices.is_empty() {
        texts.push(finder.choice_label.clone());
    }
    texts.extend(finder.search_button.clone());
    texts.extend(finder.actions.clone());
    texts.push(finder.close.clone());
    texts
}

#[test]
fn the_history_window_has_no_repeated_mnemonic() {
    let texts = finder_texts(&crate::library::history_finder());
    assert_eq!(repeated(texts.iter().map(String::as_str)), []);
}

#[test]
fn the_library_search_window_repeats_only_what_the_python_version_repeats() {
    let texts = finder_texts(&crate::library::search_finder(String::new()));
    let found = repeated(texts.iter().map(String::as_str));
    let found: Vec<(char, Vec<&str>)> = found;
    assert_eq!(
        found,
        [('p', vec!["&Procurar por", "&Procurar"]), ('f', vec!["&Filtrar", "Adicionar à &fila", "&Fechar"])]
    );
}

/// Os atalhos repetidos em cada menu da barra e em cada submenu dele: `(onde, repetidos)`.
fn menu_repeats(title: &str, items: &'static [crate::menu::Item]) -> Vec<(String, Vec<(char, Vec<&'static str>)>)> {
    use crate::menu::Item;
    let mut texts: Vec<&'static str> = Vec::new();
    let mut found = Vec::new();
    for item in items {
        match item {
            Item::Action(_, text) | Item::Check(_, text) => texts.push(text),
            Item::Menu(text, inside) => {
                texts.push(text);
                found.extend(menu_repeats(&format!("{title} > {text}"), inside));
            }
            Item::Minutes(..) | Item::Separator => {}
        }
    }
    // A parte do atalho de teclado, depois do Tab, não conta.
    let names = texts.iter().map(|text| text.split('\t').next().unwrap_or(text));
    let repeats = repeated(names);
    if !repeats.is_empty() {
        found.push((title.to_owned(), repeats));
    }
    found
}

#[test]
fn the_menu_bar_repeats_only_what_the_python_version_repeats() {
    let titles = crate::menu::BAR.iter().map(|(title, _)| *title);
    assert_eq!(repeated(titles), [('b', vec!["&Biblioteca", "A&bas"])]);
    for (title, items) in crate::menu::BAR {
        assert_eq!(menu_repeats(title, items), [], "atalhos repetidos no menu {title}");
    }
}

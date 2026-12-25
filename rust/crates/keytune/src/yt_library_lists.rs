//! "Suas playlists e mixes" da aba KeyTube: as playlists da conta e as mixes personalizadas do início
//! do YouTube Music, juntas e em ordem alfabética, como na lista da biblioteca da versão em Python.
//!
//! O resumo falado da lista segue `frames/youtube_music/browse.py`: as playlists e as mixes são contadas
//! à parte ("21 playlists carregadas. 10 mixes personalizadas.").

use std::collections::HashSet;

use keytune_core::i18n::{fill, tr, trn};
use keytune_net::Page;
use keytune_net::account::Account;
use keytune_net::music::{self, Playlist, Token};
use keytune_net::yt_mixes;

/// O máximo de páginas da grade de playlists que um pedido junta: só uma trava contra um laço sem fim.
const MAX_PAGES: usize = 40;

/// Quanto se pede ao YouTube: as duas medidas das preferências da aba KeyTube.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// "Itens carregados por vez": quantas playlists cada página da lista junta, no mínimo.
    pub page_size: usize,
    /// "Mixes personalizadas para descobrir": quantas fileiras do início se varrem em busca de mixes.
    pub home_rows: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { page_size: 25, home_rows: yt_mixes::DEFAULT_HOME_ROWS }
    }
}

impl Limits {
    /// As medidas como as preferências as guardam.
    pub fn from_settings(settings: &keytune_core::settings::Settings) -> Self {
        let size = |key: &str| usize::try_from(settings.int(key)).ok().filter(|size| *size > 0);
        let default = Self::default();
        Self {
            page_size: size("youtube_music_library_page_size").unwrap_or(default.page_size),
            home_rows: size("youtube_music_home_discovery_limit").unwrap_or(default.home_rows),
        }
    }
}

/// Junta páginas da grade de playlists até haver `want` delas ou a grade acabar (como o `limit` do
/// `get_library_playlists` do Python). `fetch` pede a página que um código leva, ou a primeira sem ele.
/// Uma página que falha depois da primeira não perde o que já veio: o código dela fica para a próxima vez.
fn gather(
    first: Option<&Token>,
    want: usize,
    mut fetch: impl FnMut(Option<&Token>) -> Result<Page<Playlist>, String>,
) -> Result<Page<Playlist>, String> {
    let mut page = fetch(first)?;
    let mut items = std::mem::take(&mut page.items);
    for _ in 1..MAX_PAGES {
        let Some(token) = page.next.clone().filter(|_| items.len() < want) else { break };
        let Ok(mut more) = fetch(Some(&token)) else { break };
        items.append(&mut more.items);
        page = more;
    }
    // Uma playlist que a grade repete não entra duas vezes.
    let mut seen = HashSet::new();
    items.retain(|playlist| seen.insert(playlist.id.clone()));
    Ok(Page { has_more: page.next.is_some(), items, next: page.next })
}

/// Uma página da lista. Na primeira entram as mixes (um pedido só de leitura, que pode falhar sem
/// estragar a lista); nas seguintes, só as playlists que o YouTube ainda tem a entregar.
pub fn page(token: Option<&Token>, account: &Account, limits: Limits) -> Result<Page<Playlist>, String> {
    let fetch = |token: Option<&Token>| music::playlists(token, account).map_err(|error| error.to_string());
    let mut page = gather(token, limits.page_size, fetch)?;
    if token.is_none() {
        let mixes = yt_mixes::personalized_mixes(account, limits.home_rows).unwrap_or_default();
        page.items = yt_mixes::merge(std::mem::take(&mut page.items), mixes);
    }
    Ok(page)
}

/// Quantas playlists e quantas mixes (ids do YouTube que começam por "RD") há entre `ids`.
pub fn counts<'a>(ids: impl IntoIterator<Item = &'a str>) -> (usize, usize) {
    ids.into_iter().fold(
        (0, 0),
        |(playlists, mixes), id| {
            if yt_mixes::is_mix_id(id) { (playlists, mixes + 1) } else { (playlists + 1, mixes) }
        },
    )
}

fn with_count(text: String, count: usize) -> String {
    fill(&text, &[("count", &count.to_string())])
}

/// O resumo da lista ao abri-la ou voltar a ela: "Biblioteca do YouTube Music: 21 playlists carregadas.
/// 10 mixes personalizadas." e, havendo mais páginas e sendo para ler na tela, o aviso de descer.
pub fn loaded_text(playlists: usize, mixes: usize, hint: bool) -> String {
    let playlists_text = trn(
        "Biblioteca do YouTube Music: {count} playlist carregada.",
        "Biblioteca do YouTube Music: {count} playlists carregadas.",
        playlists as i64,
    );
    let mixes_text = trn("{count} mix personalizada.", "{count} mixes personalizadas.", mixes as i64);
    let mut parts = vec![with_count(playlists_text, playlists), with_count(mixes_text, mixes)];
    if hint {
        parts.push(tr("Desça até o fim da lista para carregar mais."));
    }
    parts.join(" ")
}

/// O que se fala depois de ler a lista de novo (F5): "Biblioteca do YouTube Music atualizada: 21 playlists.
/// 10 mixes.".
pub fn refreshed_text(playlists: usize, mixes: usize) -> String {
    let playlists_text = trn(
        "Biblioteca do YouTube Music atualizada: {count} playlist.",
        "Biblioteca do YouTube Music atualizada: {count} playlists.",
        playlists as i64,
    );
    let mixes_text = trn("{count} mix.", "{count} mixes.", mixes as i64);
    format!("{} {}", with_count(playlists_text, playlists), with_count(mixes_text, mixes))
}

/// O que se fala depois de carregar mais playlists: quantas a biblioteca tem agora (sem contar as mixes).
pub fn more_text(playlists: usize) -> String {
    let text = trn("{count} playlist na biblioteca agora.", "{count} playlists na biblioteca agora.", playlists as i64);
    with_count(text, playlists)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(id: &str) -> Playlist {
        Playlist { id: id.to_owned(), title: id.to_owned(), detail: String::new() }
    }

    fn tile_page(ids: &[&str], next: Option<&str>) -> Page<Playlist> {
        let next = next.map(|token| Token::Query(token.to_owned()));
        Page { items: ids.iter().map(|id| playlist(id)).collect(), has_more: next.is_some(), next }
    }

    /// Uma grade de playlists em páginas de três, com o pedido contado.
    fn grid(
        total: usize,
    ) -> (impl FnMut(Option<&Token>) -> Result<Page<Playlist>, String>, std::rc::Rc<std::cell::Cell<usize>>) {
        let asked = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = asked.clone();
        let fetch = move |token: Option<&Token>| {
            counter.set(counter.get() + 1);
            let first = match token {
                None => 0,
                Some(Token::Query(token)) => token.parse::<usize>().map_err(|error| error.to_string())?,
                Some(Token::Body(_)) => return Err("sem corpo".to_owned()),
            };
            let last = (first + 3).min(total);
            let ids: Vec<String> = (first..last).map(|index| format!("PL{index}")).collect();
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            let next = (last < total).then(|| last.to_string());
            Ok(tile_page(&ids, next.as_deref()))
        };
        (fetch, asked)
    }

    #[test]
    fn the_first_page_goes_on_until_it_has_the_page_size() {
        // Antes a primeira página era só o que a primeira resposta trazia (três aqui).
        let (fetch, asked) = grid(40);
        let page = gather(None, 25, fetch).unwrap();
        assert_eq!((page.items.len(), asked.get()), (27, 9));
        assert!(page.has_more);
        assert_eq!(page.next, Some(Token::Query("27".to_owned())));
    }

    #[test]
    fn a_short_library_ends_the_list() {
        let (fetch, asked) = grid(8);
        let page = gather(None, 25, fetch).unwrap();
        assert_eq!((page.items.len(), asked.get()), (8, 3));
        assert!(!page.has_more);
        assert_eq!(page.next, None);
    }

    #[test]
    fn the_next_page_continues_from_its_own_code() {
        let (fetch, _) = grid(40);
        let page = gather(Some(&Token::Query("27".to_owned())), 5, fetch).unwrap();
        let ids: Vec<&str> = page.items.iter().map(|playlist| playlist.id.as_str()).collect();
        assert_eq!(ids, ["PL27", "PL28", "PL29", "PL30", "PL31", "PL32"]);
        assert_eq!(page.next, Some(Token::Query("33".to_owned())));
    }

    #[test]
    fn a_page_that_fails_after_the_first_keeps_what_came() {
        let mut calls = 0;
        let fetch = |token: Option<&Token>| {
            calls += 1;
            match token {
                None => Ok(tile_page(&["PL0", "PL1"], Some("2"))),
                Some(_) => Err("rede".to_owned()),
            }
        };
        let page = gather(None, 25, fetch).unwrap();
        assert_eq!(page.items.len(), 2);
        // O código da página que falhou fica, para a próxima descida tentar de novo.
        assert_eq!(page.next, Some(Token::Query("2".to_owned())));
        assert!(page.has_more);
        // A primeira página que falha é um erro de verdade.
        assert_eq!(gather(None, 25, |_| Err("rede".to_owned())).unwrap_err(), "rede");
    }

    #[test]
    fn a_playlist_the_grid_repeats_comes_once() {
        let mut pages = vec![tile_page(&["PL1", "PL2"], Some("a")), tile_page(&["PL2", "PL3"], None)].into_iter();
        let page = gather(None, 25, |_| Ok(pages.next().unwrap())).unwrap();
        let ids: Vec<&str> = page.items.iter().map(|playlist| playlist.id.as_str()).collect();
        assert_eq!(ids, ["PL1", "PL2", "PL3"]);
    }

    #[test]
    fn the_preferences_set_the_two_limits() {
        assert_eq!(Limits::default(), Limits { page_size: 25, home_rows: 30 });
        let mut settings = keytune_core::settings::Settings::default();
        settings.set("youtube_music_library_page_size", 60);
        settings.set("youtube_music_home_discovery_limit", 12);
        assert_eq!(Limits::from_settings(&settings), Limits { page_size: 60, home_rows: 12 });
    }

    #[test]
    fn playlists_and_mixes_are_counted_apart() {
        assert_eq!(counts(["PLa", "RDx", "OLAK5uy_b", "RDAMVMc", "LM"]), (3, 2));
        assert_eq!(counts([]), (0, 0));
    }

    #[test]
    fn the_loaded_summary_says_playlists_then_mixes() {
        assert_eq!(
            loaded_text(21, 10, false),
            "Biblioteca do YouTube Music: 21 playlists carregadas. 10 mixes personalizadas."
        );
        assert_eq!(loaded_text(1, 1, false), "Biblioteca do YouTube Music: 1 playlist carregada. 1 mix personalizada.");
        assert_eq!(
            loaded_text(25, 0, true),
            "Biblioteca do YouTube Music: 25 playlists carregadas. 0 mixes personalizadas. \
             Desça até o fim da lista para carregar mais."
        );
    }

    #[test]
    fn the_refresh_summary_and_the_more_summary_follow_the_python_words() {
        assert_eq!(refreshed_text(21, 10), "Biblioteca do YouTube Music atualizada: 21 playlists. 10 mixes.");
        assert_eq!(refreshed_text(1, 1), "Biblioteca do YouTube Music atualizada: 1 playlist. 1 mix.");
        assert_eq!(more_text(1), "1 playlist na biblioteca agora.");
        assert_eq!(more_text(46), "46 playlists na biblioteca agora.");
    }
}

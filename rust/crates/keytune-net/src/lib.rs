//! As consultas do KeyTune à internet. Todas esperam pela rede: quem usa roda
//! isto fora da tela.

pub mod http;
pub mod lyrics;
pub mod podcasts;
pub mod radio;
pub mod youtube;

/// Quantos itens cada página de uma lista pede.
pub const PAGE_SIZE: usize = 50;

/// Um pedaço de uma lista que pode continuar.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub has_more: bool,
}

impl<T> Page<T> {
    /// Uma lista que chega inteira.
    pub fn whole(items: Vec<T>) -> Self {
        Self { items, has_more: false }
    }
}

/// Tira os itens repetidos, sem mudar a ordem.
fn unique<T>(items: impl IntoIterator<Item = T>, key: impl Fn(&T) -> String) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    items.into_iter().filter(|item| seen.insert(key(item))).collect()
}

//! "Suas playlists e mixes" da aba KeyTube: as playlists da conta e as mixes personalizadas do início
//! do YouTube Music, juntas e em ordem alfabética, como na lista da biblioteca da versão em Python.

use keytune_net::Page;
use keytune_net::account::Account;
use keytune_net::music::{self, Playlist, Token};
use keytune_net::yt_mixes;

/// Uma página da lista. Na primeira entram as mixes (um pedido só de leitura, que pode falhar sem
/// estragar a lista); nas seguintes, só as playlists que o YouTube ainda tem a entregar.
pub fn page(token: Option<&Token>, account: &Account) -> Result<Page<Playlist>, String> {
    let mut page = music::playlists(token, account).map_err(|error| error.to_string())?;
    if token.is_none() {
        let mixes = yt_mixes::personalized_mixes(account).unwrap_or_default();
        page.items = yt_mixes::merge(std::mem::take(&mut page.items), mixes);
    }
    Ok(page)
}

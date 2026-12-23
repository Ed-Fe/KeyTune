//! Consultas de verdade aos serviços. Fora do teste comum, porque um serviço
//! fora do ar não é um erro do KeyTune: `cargo test -p keytune-net -- --ignored`.

use keytune_net::{lyrics, music, podcasts, radio, related, youtube};

#[test]
#[ignore = "usa a internet"]
fn radio_browser_answers() {
    let query = radio::Query::Top { country_code: "BR".into() };
    let page = radio::stations(&query, 0).unwrap();
    assert!(page.has_more && page.items.iter().all(|station| station.country_code == "BR"), "{page:?}");
    assert!(radio::countries().unwrap().len() > 100);
    assert!(!radio::states("BR").unwrap().is_empty());
    assert!(!radio::tags(0).unwrap().items.is_empty());
}

#[test]
#[ignore = "usa a internet"]
fn apple_podcasts_and_a_feed_answer() {
    let page = podcasts::search_shows("ciência", "BR", 0).unwrap();
    let show = page.items.first().expect("um podcast");
    let (_, episodes) = podcasts::read_feed(show).unwrap();
    assert!(!episodes.is_empty(), "{show:?}");
    assert!(!podcasts::top_shows("BR").unwrap().is_empty());
    assert!(!podcasts::search_episodes("música", "BR", 0).unwrap().items.is_empty());
}

#[test]
#[ignore = "usa a internet"]
fn lrclib_answers() {
    let found = lyrics::find("Queen", "Bohemian Rhapsody", 0).unwrap();
    assert!(matches!(found, Some(lyrics::Lyrics::Text(..))));
}

#[test]
#[ignore = "usa a internet"]
fn youtube_search_answers() {
    let page = youtube::list(&youtube::Source::Search("música brasileira".into()), 0).unwrap();
    assert!(page.items.len() > 10, "{page:?}");
}

/// Uma playlist pública do YouTube Music, com mais de uma página e sem conta.
#[test]
#[ignore = "usa a internet"]
fn youtube_music_playlist_answers() {
    let page = music::list(&music::List::Playlist("PL4fGSI1pDJn6puJdseH2Rt9sMvt9E2M4i".into()), None, None).unwrap();
    assert!(page.items.len() > 10 && page.items.iter().all(|video| !video.channel.is_empty()), "{page:?}");
}

/// A busca de cada tipo, a página seguinte e o que há dentro dos resultados, sem conta.
#[test]
#[ignore = "usa a internet"]
fn youtube_music_search_answers() {
    use music::{Found, List, SearchKind, Target};
    let search = |kind, token: Option<&music::Token>| music::search("Legião Urbana", kind, token, None).unwrap();
    for kind in [SearchKind::Songs, SearchKind::Videos] {
        let page = search(kind, None);
        let complete =
            |item: &Found| matches!(item, Found::Track(video) if !video.channel.is_empty() && video.duration_ms > 0);
        assert!(page.items.len() > 10 && page.items.iter().all(complete), "{page:?}");
        assert!(!search(kind, page.next.as_ref()).items.is_empty());
    }
    let is_playlist = |target: &Target| matches!(target, Target::List(List::Playlist(_)));
    let playlists = search(SearchKind::Playlists, None);
    assert!(playlists.items.iter().any(|item| matches!(item, Found::Page { target, .. } if is_playlist(target))));

    let albums = search(SearchKind::Albums, None);
    let Some(Found::Page { target: Target::List(album @ List::Album(_)), .. }) = albums.items.first() else {
        panic!("{albums:?}")
    };
    let tracks = music::list(album, None, None).unwrap();
    assert!(!tracks.items.is_empty() && tracks.items.iter().all(|video| !video.channel.is_empty()), "{tracks:?}");

    let artists = search(SearchKind::Artists, None);
    let Some(Found::Page { target: Target::Artist(id), .. }) = artists.items.first() else { panic!("{artists:?}") };
    let sections = music::artist(id, None).unwrap();
    let more = sections.iter().find_map(|section| match section {
        Found::Page { target: Target::More { id, params }, .. } => Some((id, params)),
        _ => None,
    });
    let (id, params) = more.expect("uma lista completa");
    assert!(sections.len() > 2 && !music::more(id, params, None, None).unwrap().items.is_empty(), "{sections:?}");
}

/// Falha nos servidores do GitHub: ali o YouTube pede login para tocar.
#[test]
#[ignore = "usa a internet"]
fn youtube_gives_a_stream() {
    let stream = youtube::stream("https://www.youtube.com/watch?v=dQw4w9WgXcQ", false, None).unwrap();
    assert!(stream.url.starts_with("https://"));
}

/// A rádio de uma música e a continuação dela, sem conta.
#[test]
#[ignore = "usa a internet"]
fn related_tracks_answer() {
    let seeds = ["https://music.youtube.com/watch?v=wSg6tNk8620".to_owned()];
    let first = related::find(&seeds, None, Default::default(), None).unwrap();
    assert!(first.items.len() > 10 && first.next.is_some(), "{first:?}");
    let known = first.items.iter().map(|video| video.id.clone()).collect();
    assert!(!related::find(&seeds, first.next, known, None).unwrap().items.is_empty());
}

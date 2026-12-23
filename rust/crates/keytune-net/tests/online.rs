//! Consultas de verdade aos serviços. Fora do teste comum, porque um serviço
//! fora do ar não é um erro do KeyTune: `cargo test -p keytune-net -- --ignored`.

use keytune_net::{lyrics, music, podcasts, radio, youtube};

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

/// Falha nos servidores do GitHub: ali o YouTube pede login para tocar.
#[test]
#[ignore = "usa a internet"]
fn youtube_gives_a_stream() {
    let stream = youtube::stream("https://www.youtube.com/watch?v=dQw4w9WgXcQ", false, None).unwrap();
    assert!(stream.url.starts_with("https://"));
}

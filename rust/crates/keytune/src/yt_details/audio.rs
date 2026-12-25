//! A faixa de áudio de um vídeo do YouTube que tem dublagens: listar, escolher e recomeçar.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::yt_audio::{self, AudioTrack};

use super::{access, current_media, fail, is_latest, new_request};
use crate::app::{App, Attempt, Notice};
use crate::dialogs;

/// "Faixa de áudio" num vídeo do YouTube. `false` se a mídia atual não é do YouTube:
/// quem chamou segue com as faixas do player.
pub fn choose_audio(app: &Rc<App>) -> bool {
    let Some(media) = current_media(app) else { return false };
    let request = new_request();
    app.announce(tr("Procurando as faixas de áudio desta mídia."), Notice::Progress);
    let (url, access) = (media.url, access(app));
    let preference = app.state.borrow().settings.text("youtube_audio_language").to_owned();
    app.in_background(
        "yt-audio",
        move || list(&url, &preference, &access),
        move |app, found| {
            if !is_latest(request) {
                return;
            }
            match found {
                Ok(found) => present(app, found),
                Err(detail) => {
                    fail(app, &app.ui.frame, &tr("Não foi possível listar as faixas de áudio agora."), &detail)
                }
            }
        },
    );
    true
}

/// As faixas da mídia e a escolha de agora.
struct Found {
    url: String,
    tracks: Vec<AudioTrack>,
    /// A que está valendo: a pedida para esta mídia, a das preferências ou a padrão.
    current: usize,
}

fn list(url: &str, preference: &str, access: &keytune_net::yt_request::Access) -> Result<Found, String> {
    let tracks = yt_audio::list(url, access)?;
    let (choice, _) = yt_audio::choice_for(url, preference);
    let current = current_index(&tracks, &choice);
    Ok(Found { url: url.to_owned(), tracks, current })
}

/// A faixa que vale com a escolha `choice`; sem escolha, a padrão.
fn current_index(tracks: &[AudioTrack], choice: &str) -> usize {
    let picked = yt_audio::pick_track(tracks, choice);
    let default = || tracks.iter().find(|track| track.default);
    picked.or_else(default).and_then(|track| tracks.iter().position(|other| other.id == track.id)).unwrap_or(0)
}

fn present(app: &Rc<App>, found: Found) {
    // A mídia mudou enquanto a lista chegava: a escolha já não seria desta mídia.
    if current_media(app).is_none_or(|media| media.url != found.url) {
        return;
    }
    if found.tracks.len() < 2 {
        app.announce(tr("Esta mídia tem só uma faixa de áudio."), Notice::Errors);
        return;
    }
    let labels: Vec<String> = found.tracks.iter().map(AudioTrack::label).collect();
    let chosen = dialogs::choose(
        &app.ui.frame,
        &tr("Faixa de áudio"),
        &tr("Faixa de áudio desta mídia:"),
        &labels,
        found.current,
    );
    // Escolher a faixa que já vale não muda nada: a mídia segue como está, sem recomeçar.
    let Some(index) = changed_choice(chosen, found.current) else { return };
    // Enquanto a caixa estava aberta, a pessoa pode ter trocado de mídia.
    if current_media(app).is_none_or(|media| media.url != found.url) {
        return;
    }
    let track = &found.tracks[index];
    yt_audio::set_media_choice(&found.url, &track.id);
    restart(app, &track.label());
}

/// A faixa escolhida, se é outra além da que já valia.
fn changed_choice(chosen: Option<usize>, current: usize) -> Option<usize> {
    chosen.filter(|index| *index != current)
}

/// Toca de novo a mídia atual, do mesmo ponto, agora na faixa escolhida.
fn restart(app: &Rc<App>, name: &str) {
    let (tab, position, paused) = {
        let state = app.state.borrow();
        let player = state.player();
        (state.playing_tab, player.position_ms.unwrap_or(0), player.paused)
    };
    let announcement = Some(tr!("Áudio em {name}.", name = name));
    app.play_current(tab, position, paused, Attempt { announcement, ..Attempt::default() });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, language: &str, default: bool, original: bool) -> AudioTrack {
        AudioTrack {
            id: id.into(),
            name: language.into(),
            language: language.into(),
            default,
            original,
            descriptive: false,
        }
    }

    fn tracks() -> Vec<AudioTrack> {
        vec![
            track("pt-BR.4", "pt-BR", true, false),
            track("en.4", "en", false, true),
            track("es.4", "es", false, false),
        ]
    }

    #[test]
    fn choosing_the_track_already_playing_changes_nothing() {
        assert_eq!(changed_choice(Some(1), 0), Some(1));
        assert_eq!(changed_choice(Some(0), 0), None);
        assert_eq!(changed_choice(None, 0), None);
    }

    #[test]
    fn without_a_choice_the_default_track_is_current() {
        assert_eq!(current_index(&tracks(), ""), 0);
    }

    #[test]
    fn a_language_or_the_original_picks_its_track() {
        assert_eq!(current_index(&tracks(), "es"), 2);
        assert_eq!(current_index(&tracks(), "original"), 1);
        assert_eq!(current_index(&tracks(), "en.4"), 1);
    }

    #[test]
    fn a_choice_that_matches_nothing_falls_back_to_the_default() {
        assert_eq!(current_index(&tracks(), "ja"), 0);
        let no_default = vec![track("a", "pt", false, false), track("b", "en", false, false)];
        assert_eq!(current_index(&no_default, ""), 0);
    }
}

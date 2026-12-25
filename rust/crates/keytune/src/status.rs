//! A barra de status some sozinha (`_set_status_message` do Python): o texto fica uns segundos e a
//! barra esvazia. Ficam até a próxima mudança só os que dizem o que está tocando ou o que ainda está
//! em andamento, que no Python usam `auto_clear_ms=0`.

use std::cell::RefCell;

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

use crate::app::{App, current};

/// Quanto tempo uma mensagem fica na barra (`auto_clear_ms=6000`).
const CLEAR_AFTER_MS: i32 = 6000;

/// As mensagens a que o Python dá outro tempo (`auto_clear_ms` em `frames/autodj.py`): os avisos
/// do AutoDJ sobre a transição ficam 7 segundos, e o de quantas faixas ele escolheu, 5.
const TIMED: [(&str, i32); 4] = [
    ("O AutoDJ não conseguiu analisar estas faixas. Será usada a transição normal.", 7000),
    ("O AutoDJ não encontrou batidas compatíveis. Será usada a transição normal.", 7000),
    ("AutoDJ preparado: transição de {count} batidas.", 7000),
    ("AutoDJ selecionou {count} próximas faixas.", 5000),
];

/// As mensagens que o Python deixa na barra até a próxima: o que toca, o que está em andamento e o
/// fim de uma transmissão ou de um temporizador. Todas estão no catálogo do programa em Python,
/// com estes campos.
const STAYS: [&str; 27] = [
    "Tocando: {name}",
    "Pausado: {name}",
    "Ao vivo: {name}",
    "Parado.",
    "Resolvendo {label}...",
    "Convertendo...",
    "Convertendo... {percent}%",
    "Convertendo {index} de {total}...",
    "Convertendo {index} de {total}... {percent}%",
    "Baixando...",
    "Baixando... {percent}%",
    "Baixando {index} de {total}...",
    "Processando o arquivo...",
    "Salvando a cópia...",
    "Salvando a cópia... {percent}%",
    "AutoDJ preparando as próximas faixas da sessão...",
    "AutoDJ analisando a faixa atual e as próximas opções...",
    "Preparando as bibliotecas opcionais do AutoDJ...",
    "Verificando atualizações...",
    "Reconectando à transmissão ao vivo...",
    "A transmissão ao vivo terminou.",
    "Não foi possível reconectar à transmissão ao vivo.",
    "Temporizador concluído.",
    "Temporizador concluído. Reprodução pausada.",
    "Temporizador: fim da faixa. Reprodução encerrada.",
    "Atualização baixada. Fechando para atualizar...",
    "Atualização baixada. Reiniciando para instalar...",
];

thread_local! {
    static CLEAR: RefCell<Option<Timer<Frame>>> = const { RefCell::new(None) };
}

/// Se `text` é o `template` com os campos `{nome}` preenchidos.
fn fits(template: &str, text: &str) -> bool {
    let mut pieces = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        match rest[open..].find('}') {
            Some(close) => {
                pieces.push(&rest[..open]);
                rest = &rest[open + close + 1..];
            }
            None => break,
        }
    }
    pieces.push(rest);
    let (first, last) = (pieces[0], pieces[pieces.len() - 1]);
    if pieces.len() == 1 {
        return text == template;
    }
    if text.len() < first.len() + last.len() || !text.starts_with(first) || !text.ends_with(last) {
        return false;
    }
    // O que fica entre o começo e o fim, onde os pedaços do meio têm de aparecer na ordem.
    let mut middle = &text[first.len()..text.len() - last.len()];
    for piece in &pieces[1..pieces.len() - 1] {
        match middle.find(piece) {
            Some(at) => middle = &middle[at + piece.len()..],
            None => return false,
        }
    }
    true
}

/// Quanto tempo falta para a barra esvaziar depois de mostrar `text`; `None` se ela fica como está.
pub fn clear_after(text: &str) -> Option<i32> {
    let stays = text.is_empty() || STAYS.iter().any(|template| fits(&tr(template), text));
    if stays {
        return None;
    }
    let timed = TIMED.iter().find(|(template, _)| fits(&tr(template), text));
    Some(timed.map_or(CLEAR_AFTER_MS, |(_, milliseconds)| *milliseconds))
}

/// Marca quando a barra esvazia, contando de agora: cada mensagem nova recomeça a contagem.
pub fn keep_for(app: &App, text: &str) {
    CLEAR.with(|slot| {
        let mut slot = slot.borrow_mut();
        let timer = slot.get_or_insert_with(|| {
            let timer = Timer::new(&app.ui.frame);
            timer.on_tick(|_| {
                if let Some(app) = current() {
                    app.clear_status();
                }
            });
            timer
        });
        timer.stop();
        if let Some(milliseconds) = clear_after(text) {
            timer.start(milliseconds, true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_fade_after_six_seconds() {
        for text in ["Aleatório: ligado.", "Repetir: tudo.", "Volume 50.", "Playlist salva em C:\\a.m3u"] {
            assert_eq!(clear_after(text), Some(6000), "{text}");
        }
    }

    /// `auto_clear_ms=7000` e `5000` em `frames/autodj.py`.
    #[test]
    fn the_autodj_notices_keep_the_time_python_gives_them() {
        for text in [
            "O AutoDJ não conseguiu analisar estas faixas. Será usada a transição normal.",
            "O AutoDJ não encontrou batidas compatíveis. Será usada a transição normal.",
            "AutoDJ preparado: transição de 16 batidas.",
        ] {
            assert_eq!(clear_after(text), Some(7000), "{text}");
        }
        assert_eq!(clear_after("AutoDJ selecionou 5 próximas faixas."), Some(5000));
        // O que fica até o fim do trabalho não ganha relógio por causa disso.
        assert_eq!(clear_after("AutoDJ preparando as próximas faixas da sessão..."), None);
        assert_eq!(clear_after("AutoDJ analisando a faixa atual e as próximas opções..."), None);
        // Os outros avisos do AutoDJ seguem os 6 segundos de sempre.
        assert_eq!(clear_after("AutoDJ ligado."), Some(6000));
    }

    #[test]
    fn the_end_of_a_live_a_timer_or_an_update_stays() {
        for text in [
            "A transmissão ao vivo terminou.",
            "Não foi possível reconectar à transmissão ao vivo.",
            "Temporizador concluído.",
            "Temporizador concluído. Reprodução pausada.",
            "Temporizador: fim da faixa. Reprodução encerrada.",
            "Atualização baixada. Fechando para atualizar...",
            "Atualização baixada. Reiniciando para instalar...",
        ] {
            assert_eq!(clear_after(text), None, "{text}");
        }
    }

    #[test]
    fn what_is_playing_and_what_is_running_stays() {
        for text in [
            "Tocando: Pink Floyd — Time",
            "Pausado: a",
            "Ao vivo: Rádio X",
            "Parado.",
            "Convertendo...",
            "Convertendo 2 de 5...",
            "Convertendo 2 de 5... 40%",
            "Baixando... 12%",
            "Baixando 1 de 3...",
            "Processando o arquivo...",
            "Salvando a cópia... 80%",
            "AutoDJ analisando a faixa atual e as próximas opções...",
            "Verificando atualizações...",
            "Reconectando à transmissão ao vivo...",
            "Resolvendo Música & Som...",
        ] {
            assert_eq!(clear_after(text), None, "{text}");
        }
    }

    #[test]
    fn an_empty_text_stops_the_clock() {
        assert_eq!(clear_after(""), None);
    }

    #[test]
    fn a_text_only_fits_a_template_with_all_its_pieces_in_order() {
        assert!(fits("Convertendo {index} de {total}...", "Convertendo 1 de 2..."));
        assert!(!fits("Convertendo {index} de {total}...", "Convertendo 1 em 2..."));
        assert!(!fits("Convertendo {index} de {total}...", "Convertendo 1 de 2"));
        assert!(!fits("Parado.", "Parado. Agora não"));
        assert!(fits("Tocando: {name}", "Tocando: "));
        assert!(!fits("Tocando: {name}", "Tocando"));
        assert!(fits("{a}", "qualquer coisa"));
    }

    /// Cada texto vem do catálogo do Python: um erro de digitação faria a mensagem sumir em 6 segundos.
    #[test]
    fn every_template_is_in_the_python_catalog() {
        let pot = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../locale/keytune.pot")).unwrap();
        for template in STAYS.into_iter().chain(TIMED.map(|(template, _)| template)) {
            let escaped = template.replace('\\', "\\\\").replace('"', "\\\"");
            assert!(pot.contains(&format!("msgid \"{escaped}\"")), "{template}");
        }
    }
}

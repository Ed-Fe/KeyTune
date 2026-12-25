//! A ajuda rápida de atalhos (F1).
//!
//! Igual a `_keyboard_help_text` de `frames/ui.py` e a `_custom_shortcuts_help_text`
//! de `frames/keyboard.py`: o texto fixo, e depois os atalhos que a pessoa trocou.

use keytune_core::i18n::tr;
use keytune_core::shortcuts::{Scope, actions, normalize};
use keytune_core::tr;
use serde_json::{Map, Value};

/// Os blocos da ajuda rápida, na ordem em que aparecem; o último fala da personalização.
fn blocks() -> Vec<String> {
    vec![
        tr(
            "Ajuda rápida de atalhos\n\nArquivos e playlists\nCtrl+O — Abrir arquivos na playlist atual e tocar (um arquivo de playlist abre como playlist)\nCtrl+Shift+O — Abrir arquivos sem tocar: vão para o fim da playlist atual\nCtrl+V — Colar links, arquivos ou pastas copiados (inclusive no Explorador do Windows) na playlist atual e tocar\nCtrl+Shift+V — Colar sem tocar\nCtrl+E — Abrir o explorador de pastas ao lado da playlist; de novo, com o foco nele, fecha\nCtrl+T — Nova playlist (abra ou cole nela para começar outra lista)\nCtrl+C — Copiar a seleção; arquivos copiados também podem ser colados no Explorador do Windows\nCtrl+Shift+C — Copiar o caminho da mídia atual (no explorador, o caminho da seleção)\nCtrl+Shift+S — Salvar playlist atual\nCtrl+Shift+K — Converter: com o foco numa lista, a seleção; no player, a mídia atual\nCtrl+Shift+B — Baixar da internet: com o foco numa lista, a seleção; no player, a mídia atual (playlist inteira em Arquivo > Baixar da internet)\nCtrl+I — Editar tags (título, artista, álbum, número da faixa e capa): com o foco numa lista, a seleção; no player, a mídia atual\nCtrl+W — Fechar aba ou playlist atual\nCtrl+Shift+W — Fechar mídia atual\n\nReprodução\nEspaço — Play/Pause\nEnter — No player, tocar a playlist da aba à vista, de onde ela parou\nSeta esquerda / direita — Voltar ou avançar no arquivo\nShift+Seta esquerda / direita — Voltar ou avançar 1 minuto\nHome / End — Ir para o início ou para o fim\nSeta cima / baixo — Aumentar ou diminuir o volume\n] / [ — Aumentar ou diminuir a velocidade de reprodução\n\\ — Restaurar velocidade normal (1x)\nShift+] / Shift+[ — Aumentar ou diminuir o tom (pitch), em semitons, sem alterar a velocidade\nShift+\\ — Restaurar o tom original\nCtrl+Alt+S — Salvar uma cópia da mídia atual com os efeitos de som em uso\nAlt+D — Selecionar dispositivo de áudio\nCtrl+PageUp / Ctrl+PageDown — Faixa anterior ou próxima\nAlt+Seta esquerda / direita — Faixa anterior ou próxima na playlist\nAlt+Seta cima / baixo — Mover o item atual na playlist\nAlt+Home / End — Ir para o primeiro ou último item da playlist\nCtrl+L — Curtir mídia atual no YouTube Music\nCtrl+Alt+L — Alternar painel de letras\nCtrl+Alt+V — Ativar ou desativar a saída de vídeo\nCtrl+Alt+G — Ler ou deixar de ler as legendas de um arquivo local\nAlt+Enter — Tela cheia do vídeo (Esc também sai)\nCtrl+Shift+L — Marcar mídia atual como não gostei no YouTube Music\nCtrl+Shift+A — Adicionar a mídia atual a uma playlist do YouTube Music\nCtrl+Shift+M — Ver os comentários da mídia atual\nCtrl+Shift+I — Ver os detalhes da mídia atual (descrição, canal, visualizações)\nCtrl+Shift+F — Adicionar o item selecionado à fila de reprodução\nCtrl+Shift+Q — Gerenciar a fila de reprodução (ver, remover, reordenar)\nCtrl+Shift+D — Temporizador (durações prontas ou fim da faixa)\nE — Alternar modo aleatório\nR — Alternar modo de repetição\nA — Alternar conteúdo relacionado do YouTube Music (rádio automática ao fim da playlist)\nT — Anunciar tempo\nV — Anunciar volume\nS — Anunciar status\n\nExplorador de pastas\nEnter — Entrar na pasta ou tocar o arquivo, adicionando-o à playlist atual\nShift+Enter — Adicionar a seleção (arquivos ou pastas inteiras) à playlist sem tocar\nCtrl+Shift+F — Adicionar a seleção à fila de reprodução\nCtrl+Shift+K — Converter a seleção\nCtrl+I — Editar as tags da seleção\nBackspace — Voltar para a pasta acima\nCtrl+Espaço — Classificar a pasta\nF5 — Atualizar a pasta\nShift+F10 — Todas as ações da seleção\nTab / Shift+Tab — Ir para a playlist ou para o player; Esc volta para onde o foco estava\n\nNavegação\nTab — Alternar entre a lista de itens e o player (e o explorador, quando aberto)\nCtrl+B — Alternar foco entre a lista de itens e o player\nCtrl+Shift+Y — Abrir a central do KeyTube em uma aba, quando a integração estiver ativada\nCtrl+Shift+N — Abrir as rádios online em uma aba\nCtrl+Shift+P — Abrir os podcasts em uma aba\nCtrl+F — Localizar item na playlist ou pasta atual\nF3 / Shift+F3 — Próximo ou anterior resultado da busca\nCtrl+G — Buscar na biblioteca inteira (playlists, pastas e histórico)\nCtrl+D — Favoritar ou desfavoritar a seleção\nCtrl+0 a Ctrl+5 — Avaliar a seleção de zero a cinco estrelas\nCtrl+Shift+H — Histórico de reprodução\nCtrl+Shift+R — Continuar ouvindo o que ficou pela metade\nMenu Biblioteca > Playlists inteligentes — Abrir uma regra salva\nEnter — Tocar o item selecionado\nDelete — Remover item da playlist\nDigite letras ou números — Ir rapidamente para itens com esse início\nCtrl+Tab / Ctrl+Shift+Tab — Próxima ou aba anterior\nF1 — Mostrar esta ajuda",
        ),
        tr(
            "Capítulos e marcadores\nPage Up / Page Down — Capítulo anterior ou próximo\nCtrl+Alt+P — Lista de capítulos da mídia atual\nCtrl+M — Criar um marcador na posição atual\nShift+Page Up / Shift+Page Down — Marcador anterior ou próximo\nCtrl+Alt+M — Lista de marcadores da mídia atual (ir, criar, renomear e apagar)",
        ),
        tr(
            "Repetição A-B\nL — Marcar o início do trecho, depois o fim (e repetir), depois desligar\nShift+L — Repetir do marcador atual até o próximo",
        ),
        tr(
            "Personalização\nConfigurações > Personalizar teclado — Trocar, remover ou restaurar atalhos e definir atalhos globais, que funcionam com o KeyTune minimizado ou na bandeja do sistema",
        ),
    ]
}

/// O nome de uma tecla como é lido, para as que têm um nome em português.
fn key_name(key: &str) -> String {
    match key {
        "Space" => tr("Espaço"),
        "Left" => tr("Seta esquerda"),
        "Right" => tr("Seta direita"),
        "Up" => tr("Seta acima"),
        "Down" => tr("Seta abaixo"),
        "PageUp" => tr("Page Up"),
        "PageDown" => tr("Page Down"),
        "Back" => tr("Backspace"),
        "Escape" => tr("Esc"),
        other => other.to_owned(),
    }
}

/// Separa "Ctrl+Shift+Left" em os modificadores e a tecla; o próprio "+" pode ser a tecla.
fn parts(shortcut: &str) -> (Vec<&str>, &str) {
    let (head, key) = match shortcut.strip_suffix('+') {
        Some(head) => (head.strip_suffix('+').unwrap_or(""), "+"),
        None => shortcut.rsplit_once('+').unwrap_or(("", shortcut)),
    };
    (head.split('+').filter(|name| !name.is_empty()).collect(), key)
}

/// O atalho como é lido e mostrado; vazio para nenhum.
pub fn format_shortcut(shortcut: &str) -> String {
    let normalized = normalize(shortcut);
    if normalized.is_empty() {
        return String::new();
    }
    let (modifiers, key) = parts(&normalized);
    let mut names: Vec<String> = modifiers.into_iter().map(str::to_owned).collect();
    names.push(key_name(key));
    names.join("+")
}

/// As linhas com os atalhos que a pessoa mudou, ou vazio se não mudou nenhum.
pub fn custom_shortcuts_help(overrides: &Map<String, Value>) -> String {
    if overrides.is_empty() {
        return String::new();
    }
    let mut lines = vec![tr("Atalhos personalizados (substituem os acima):")];
    for action in actions(Scope::Local) {
        let Some(shortcut) = overrides.get(&action.id).and_then(Value::as_str) else { continue };
        let label = tr(&action.label);
        lines.push(if shortcut.is_empty() {
            let default = format_shortcut(&normalize(&action.default));
            tr!("{action}: sem atalho (padrão era {default})", action = label, default = default)
        } else {
            tr!("{shortcut}: {action}", shortcut = format_shortcut(shortcut), action = label)
        });
    }
    lines.join(
        "
",
    )
}

/// O texto inteiro da ajuda rápida, com os atalhos personalizados no fim.
pub fn keyboard_help_text(overrides: &Map<String, Value>) -> String {
    let mut blocks = blocks();
    let custom = custom_shortcuts_help(overrides);
    if !custom.is_empty() {
        blocks.push(custom);
    }
    blocks.join(
        "

",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn overrides(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn keys_have_the_names_people_say() {
        assert_eq!(format_shortcut("space"), "Espaço");
        assert_eq!(format_shortcut("ctrl+shift+left"), "Ctrl+Shift+Seta esquerda");
        assert_eq!(format_shortcut("Alt+Down"), "Alt+Seta abaixo");
        assert_eq!(format_shortcut("ctrl+pgup"), "Ctrl+Page Up");
        assert_eq!(format_shortcut("Shift+Back"), "Shift+Backspace");
        assert_eq!(format_shortcut("esc"), "Esc");
        assert_eq!(format_shortcut("F5"), "F5");
        assert_eq!(format_shortcut("Ctrl++"), "Ctrl++");
        assert_eq!(format_shortcut("+"), "+");
        assert_eq!(format_shortcut("nada com sentido"), "");
        assert_eq!(format_shortcut(""), "");
    }

    #[test]
    fn the_help_has_the_four_fixed_blocks() {
        let text = keyboard_help_text(&Map::new());
        assert!(text.starts_with(
            "Ajuda rápida de atalhos

Arquivos e playlists
Ctrl+O — "
        ));
        assert_eq!(
            text.matches(
                "

"
            )
            .count(),
            7
        );
        assert!(text.contains(
            "

Capítulos e marcadores
"
        ));
        assert!(text.contains(
            "

Repetição A-B
"
        ));
        assert!(text.ends_with("que funcionam com o KeyTune minimizado ou na bandeja do sistema"));
        assert!(!text.contains("Atalhos personalizados"));
    }

    #[test]
    fn changed_shortcuts_come_last_in_catalog_order() {
        let changed = overrides(json!({"stop": "Ctrl+Alt+Left", "play_pause": ""}));
        let text = keyboard_help_text(&changed);
        let custom = custom_shortcuts_help(&changed);
        assert!(text.ends_with(&format!(
            "

{custom}"
        )));
        let lines: Vec<&str> = custom.lines().collect();
        assert_eq!(lines[0], "Atalhos personalizados (substituem os acima):");
        assert_eq!(lines.len(), 3);
        // O catálogo começa por "Reproduzir ou pausar", depois "Parar".
        assert_eq!(lines[1], "Reproduzir ou pausar: sem atalho (padrão era Espaço)");
        assert_eq!(lines[2], "Ctrl+Alt+Seta esquerda: Parar");
    }

    #[test]
    fn an_unknown_action_is_ignored() {
        assert_eq!(
            custom_shortcuts_help(&overrides(json!({"nao_existe": "Ctrl+Q"}))),
            "Atalhos personalizados (substituem os acima):"
        );
    }
}

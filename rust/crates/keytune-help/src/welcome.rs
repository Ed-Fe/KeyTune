//! A tela de boas-vindas: o passo a passo das páginas e quando ela aparece sozinha.
//!
//! Igual a `welcome/dialog.py` e a `_show_welcome_screen_if_first_run` de
//! `frames/ui.py`, com os textos das páginas.

use std::time::Duration;

use keytune_core::i18n::tr;
use keytune_core::tr;

/// O mais que se espera o som de boas-vindas acabar antes de abrir a tela.
pub const MAX_SOUND_WAIT: Duration = Duration::from_secs(4);

/// Uma página do tutorial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// O título que aparece no alto da tela e no indicador.
    pub title: String,
    /// O nome do campo de leitura, falado pelo leitor de tela.
    pub name: String,
    pub text: String,
}

/// As quatro páginas do tutorial, na ordem em que aparecem.
pub fn pages() -> Vec<Page> {
    vec![
        Page {
            title: tr("Sobre o KeyTune"),
            name: tr("Sobre o KeyTune"),
            text: tr(
                "O KeyTune é um player de áudio e vídeo pensado para ser usado inteiramente pelo teclado e para funcionar bem com leitores de tela. Não é preciso usar o mouse em nenhum momento.\n\nVocê pode abrir arquivos de mídia, pastas e playlists, organizar tudo em abas e, opcionalmente, conectar sua conta do YouTube para tocar suas playlists e sua biblioteca.\n\nAs próximas páginas mostram como a interface é organizada, quais recursos estão disponíveis e onde encontrar ajuda sempre que precisar.",
            ),
        },
        Page {
            title: tr("Interface"),
            name: tr("Como a interface é organizada"),
            text: tr(
                "A janela principal é dividida em algumas áreas:\n\nAbas, na parte de cima: cada aba é uma playlist aberta. Use Ctrl+Tab e Ctrl+Shift+Tab para alternar entre elas, e Ctrl+T para criar uma nova.\n\nLista de itens, à esquerda em cada aba: mostra os arquivos da playlist atual ou os itens de uma pasta. Use as setas para navegar, Enter para tocar ou abrir, e Tab para mover o foco entre a lista e o player.\n\nÁrea do player, à direita: mostra o vídeo quando houver, ou apenas indica que o áudio está tocando. O controle de reprodução é feito por teclado: Espaço para tocar ou pausar, setas esquerda/direita para avançar ou voltar, e setas para cima/baixo para o volume.\n\nBarra de tempo e barra de status, na parte de baixo: mostram o andamento da mídia atual e mensagens rápidas sobre as ações realizadas.",
            ),
        },
        Page {
            title: tr("Recursos do player"),
            name: tr("Recursos principais do KeyTune"),
            text: tr(
                "Além de tocar arquivos locais, o KeyTune tem alguns recursos que podem ser úteis:\n\nPlaylists: crie, salve e reabra playlists em abas separadas, com embaralhar e modos de repetição configuráveis.\n\nEqualizador: ajuste a resposta de frequência da reprodução e salve seus próprios presets pelo menu Reprodução.\n\nYouTube Music (opcional): conecte sua conta para abrir suas playlists, curtir faixas e tocar conteúdo relacionado automaticamente ao fim de uma playlist.\n\nPreferências: em Configurações > Preferências é possível ajustar volume padrão, crossfade, restauração de sessão, anúncios do leitor de tela e mais.",
            ),
        },
        Page {
            title: tr("Atalhos e ajuda"),
            name: tr("Onde encontrar ajuda"),
            text: tr(
                "A qualquer momento, pressione F1 para abrir uma ajuda rápida com a lista completa de atalhos de teclado do KeyTune.\n\nPara uma explicação mais detalhada de todos os recursos, abra o manual do usuário. Os dois também estão disponíveis pelo menu Ajuda.",
            ),
        },
    ]
}

/// A tela aparece sozinha só até a primeira vez ser concluída.
pub fn shows_on_start(completed: bool) -> bool {
    !completed
}

/// Quanto esperar antes de abrir a tela, para o leitor de tela não falar por cima do som.
pub fn wait_after_sound(sound: Duration) -> Duration {
    sound.min(MAX_SOUND_WAIT)
}

/// O que o botão da direita fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Foi para outra página.
    Moved,
    /// Era a última: a tela se fecha.
    Finished,
}

/// Em que página o tutorial está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wizard {
    page: usize,
    total: usize,
}

impl Wizard {
    pub fn new(total: usize) -> Self {
        Self { page: 0, total: total.max(1) }
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn can_go_back(&self) -> bool {
        self.page > 0
    }

    pub fn is_last(&self) -> bool {
        self.page + 1 == self.total
    }

    pub fn back(&mut self) -> Step {
        self.page = self.page.saturating_sub(1);
        Step::Moved
    }

    /// Avança; na última página, conclui.
    pub fn next(&mut self) -> Step {
        if self.is_last() {
            return Step::Finished;
        }
        self.page += 1;
        Step::Moved
    }

    /// "Página 2 de 4: Interface".
    pub fn indicator(&self, title: &str) -> String {
        tr!("Página {current} de {total}: {title}", current = self.page + 1, total = self.total, title = title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_through_the_pages_and_finishes_on_the_last() {
        let mut wizard = Wizard::new(4);
        assert!(!wizard.can_go_back() && !wizard.is_last());
        assert_eq!(wizard.next(), Step::Moved);
        assert_eq!(wizard.next(), Step::Moved);
        assert_eq!(wizard.next(), Step::Moved);
        assert!(wizard.is_last() && wizard.can_go_back());
        assert_eq!(wizard.page(), 3);
        assert_eq!(wizard.next(), Step::Finished);
        assert_eq!(wizard.page(), 3);
        wizard.back();
        assert_eq!(wizard.page(), 2);
    }

    #[test]
    fn going_back_from_the_first_page_stays_there() {
        let mut wizard = Wizard::new(4);
        wizard.back();
        assert_eq!(wizard.page(), 0);
    }

    #[test]
    fn the_indicator_counts_from_one() {
        let mut wizard = Wizard::new(4);
        wizard.next();
        assert_eq!(wizard.indicator("Interface"), "Página 2 de 4: Interface");
    }

    #[test]
    fn the_tutorial_has_four_pages_with_their_names() {
        let found = pages();
        let titles: Vec<&str> = found.iter().map(|page| page.title.as_str()).collect();
        assert_eq!(titles, ["Sobre o KeyTune", "Interface", "Recursos do player", "Atalhos e ajuda"]);
        assert_eq!(found[1].name, "Como a interface é organizada");
        assert!(found[3].text.starts_with("A qualquer momento, pressione F1"));
        assert!(found.iter().all(|page| !page.name.is_empty() && !page.text.contains("  ")));
    }

    #[test]
    fn a_single_page_is_the_last_one() {
        assert!(Wizard::new(0).is_last());
    }

    #[test]
    fn appears_by_itself_only_until_it_was_completed() {
        assert!(shows_on_start(false));
        assert!(!shows_on_start(true));
    }

    #[test]
    fn a_long_sound_does_not_hold_the_screen_forever() {
        assert_eq!(wait_after_sound(Duration::ZERO), Duration::ZERO);
        assert_eq!(wait_after_sound(Duration::from_millis(1500)), Duration::from_millis(1500));
        assert_eq!(wait_after_sound(Duration::from_secs(30)), MAX_SOUND_WAIT);
    }
}

//! O que a sessão AutoDJ diz sobre si: resumo, próxima transição e o estado de
//! cada faixa da lista (`_refresh_autodj_session_ui` e vizinhas).

use keytune_autodj::{AudioAnalysis, Status, TransitionPlan};
use keytune_core::i18n::tr;
use keytune_core::tr;

/// O que se sabe da análise de uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Analysis {
    Ready,
    Failed,
    Pending,
    Unknown,
}

impl From<Status> for Analysis {
    fn from(status: Status) -> Self {
        match status {
            Status::Ready => Self::Ready,
            Status::Failed => Self::Failed,
            Status::Pending => Self::Pending,
            Status::Unknown => Self::Unknown,
        }
    }
}

fn analysis_label(analysis: Analysis) -> String {
    tr(match analysis {
        Analysis::Ready => "Analisada",
        Analysis::Failed => "Falha na análise",
        Analysis::Pending => "Análise pendente",
        Analysis::Unknown => "Na fila, análise não confirmada",
    })
}

/// A situação da próxima transição.
#[derive(Debug, Clone, Copy)]
pub enum Upcoming<'a> {
    /// Sem uma faixa na fila para onde passar.
    Waiting,
    Analyzing,
    Failed(Option<&'a str>),
    Ready {
        plan: &'a TransitionPlan,
        outgoing: Option<&'a AudioAnalysis>,
        incoming: Option<&'a AudioAnalysis>,
    },
}

/// A frase em português para o motivo, que o planejador dá em palavras curtas.
pub fn fallback_reason(reason: &str) -> String {
    use keytune_autodj::planner::{REASON_CONFIDENCE, REASON_ENTRY, REASON_GRID, REASON_TEMPO, REASON_TRUNCATED};
    match reason {
        REASON_CONFIDENCE => tr("confiança rítmica insuficiente"),
        REASON_TEMPO => tr("diferença de BPM acima do limite seguro"),
        REASON_GRID => tr("poucas batidas utilizáveis na faixa atual"),
        REASON_ENTRY => tr("nenhum ponto de entrada adequado na próxima faixa"),
        REASON_TRUNCATED => tr("a faixa é longa demais para uma análise rítmica completa"),
        _ => tr("análise incompatível"),
    }
}

/// "Análise rítmica: faixa atual 120.0 BPM, confiança 85%; próxima faixa ...".
pub fn analysis_description(outgoing: Option<&AudioAnalysis>, incoming: Option<&AudioAnalysis>) -> String {
    let (Some(outgoing), Some(incoming)) = (outgoing, incoming) else { return String::new() };
    tr("Análise rítmica: faixa atual {outgoing_bpm:.1f} BPM, confiança {outgoing_confidence:.0%}; próxima faixa {incoming_bpm:.1f} BPM, confiança {incoming_confidence:.0%}.")
        .replace("{outgoing_bpm:.1f}", &format!("{:.1}", outgoing.bpm))
        .replace("{outgoing_confidence:.0%}", &format!("{:.0}%", outgoing.confidence * 100.0))
        .replace("{incoming_bpm:.1f}", &format!("{:.1}", incoming.bpm))
        .replace("{incoming_confidence:.0%}", &format!("{:.0}%", incoming.confidence * 100.0))
}

/// Os detalhes da próxima transição e como a faixa seguinte aparece na lista.
pub fn transition_description(upcoming: Upcoming) -> (String, String) {
    match upcoming {
        Upcoming::Waiting => (tr("Próxima transição: aguardando uma faixa na fila."), tr("Na fila")),
        Upcoming::Analyzing => (tr("Próxima transição: analisando."), tr("Próxima, analisando transição")),
        Upcoming::Failed(reason) => {
            let reason = reason
                .filter(|reason| !reason.is_empty())
                .map_or_else(|| tr("falha ao analisar as faixas"), str::to_owned);
            (
                tr!(
                    "Falha na análise. Próxima transição: será usada a transição normal. Motivo: {reason}.",
                    reason = reason
                ),
                tr("Próxima, transição normal"),
            )
        }
        Upcoming::Ready { plan, outgoing, incoming } if plan.fallback_crossfade => {
            let mut details =
                tr!("Próxima transição: comum. Motivo: {reason}.", reason = fallback_reason(&plan.reason));
            let analysis = analysis_description(outgoing, incoming);
            if !analysis.is_empty() {
                details.push_str("\r\n");
                details.push_str(&analysis);
            }
            (details, tr("Próxima, transição comum"))
        }
        Upcoming::Ready { plan, outgoing, incoming } => {
            let mut details = tr!("Próxima transição: {count} batidas.", count = plan.beat_count);
            let analysis = analysis_description(outgoing, incoming);
            if !analysis.is_empty() {
                details.push_str("\r\n");
                details.push_str(&analysis);
            }
            details.push(' ');
            details.push_str(
                &tr("Ajuste de tempo: {adjustment:+.1%}.")
                    .replace("{adjustment:+.1%}", &format!("{:+.1}%", (plan.tempo_ratio - 1.0) * 100.0)),
            );
            if plan.vocal_overlap != 0.0 {
                details.push(' ');
                details.push_str(&tr("Vocais protegidos."));
            }
            if plan.incoming_gain_db < -0.1 {
                details.push(' ');
                details.push_str(
                    &tr("Volume da próxima faixa ajustado em {gain:.1f} dB.")
                        .replace("{gain:.1f}", &format!("{:.1}", plan.incoming_gain_db)),
                );
            }
            (details, tr!("Próxima, transição de {count} batidas", count = plan.beat_count))
        }
    }
}

/// Os números que o resumo conta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub paused: bool,
    pub fetching: bool,
    pub current_failed: bool,
    pub source: Option<String>,
    pub queued: usize,
    pub analyzed: usize,
    pub failed: usize,
    pub remaining: usize,
}

pub fn summary(counts: &Counts) -> String {
    let mut activity = if counts.paused {
        tr("Preparação pausada.")
    } else if counts.fetching {
        tr("Analisando próximas faixas.")
    } else {
        tr("Sessão ativa.")
    };
    if counts.current_failed {
        activity.push(' ');
        activity.push_str(&tr("A análise da faixa atual falhou."));
    } else if counts.failed > 0 {
        activity.push(' ');
        activity.push_str(&tr("Há faixas com falha na análise."));
    }
    let source = counts.source.clone().filter(|source| !source.is_empty()).unwrap_or_else(|| tr("playlist original"));
    tr!(
        "{activity} Origem: {source}. Na fila: {queued}. Analisadas na fila: {analyzed}. Com falha na fila: {failed}. Restantes: {remaining}.",
        activity = activity,
        source = source,
        queued = counts.queued,
        analyzed = counts.analyzed,
        failed = counts.failed,
        remaining = counts.remaining
    )
}

/// O texto que a lista junta ao nome de cada faixa: tocada, tocando, a próxima e as outras.
pub fn item_statuses(
    count: usize,
    current: usize,
    analysis: &dyn Fn(usize) -> Analysis,
    next_status: &str,
) -> Vec<String> {
    (0..count)
        .map(|index| match index {
            _ if index < current => tr("Tocada"),
            _ if index == current && analysis(index) == Analysis::Failed => tr("Tocando, falha na análise"),
            _ if index == current => tr("Tocando"),
            _ if index == current + 1 => format!("{next_status}. {}", analysis_label(analysis(index))),
            _ => analysis_label(analysis(index)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use keytune_autodj::planner::{REASON_GRID, REASON_TEMPO};

    fn plan(fallback: bool) -> TransitionPlan {
        TransitionPlan {
            beat_count: 16,
            outgoing_start_ms: Some(1000),
            incoming_start_ms: Some(0),
            tempo_ratio: 1.03,
            confidence: 0.9,
            fallback_crossfade: fallback,
            reason: if fallback { REASON_GRID.to_owned() } else { String::new() },
            outgoing_end_ms: Some(9000),
            incoming_beat_ms: 500.0,
            incoming_gain_db: -2.34,
            vocal_overlap: 0.7,
        }
    }

    fn analysis(bpm: f64, confidence: f64) -> AudioAnalysis {
        AudioAnalysis::new(bpm, Vec::new(), confidence, 0.5)
    }

    #[test]
    fn the_summary_counts_the_queue() {
        let counts = Counts {
            source: Some("Rock".into()),
            queued: 4,
            analyzed: 3,
            failed: 1,
            remaining: 10,
            ..Counts::default()
        };
        assert_eq!(
            summary(&counts),
            "Sessão ativa. Há faixas com falha na análise. Origem: Rock. Na fila: 4. Analisadas na fila: 3. Com falha na fila: 1. Restantes: 10."
        );
        let paused = Counts { paused: true, current_failed: true, ..Counts::default() };
        assert_eq!(
            summary(&paused),
            "Preparação pausada. A análise da faixa atual falhou. Origem: playlist original. Na fila: 0. Analisadas na fila: 0. Com falha na fila: 0. Restantes: 0."
        );
        let busy = Counts { fetching: true, ..Counts::default() };
        assert!(summary(&busy).starts_with("Analisando próximas faixas. Origem"));
    }

    #[test]
    fn the_transition_says_what_will_happen() {
        assert_eq!(transition_description(Upcoming::Waiting).1, "Na fila");
        assert_eq!(transition_description(Upcoming::Analyzing).0, "Próxima transição: analisando.");
        let (details, status) = transition_description(Upcoming::Failed(None));
        assert_eq!(
            details,
            "Falha na análise. Próxima transição: será usada a transição normal. Motivo: falha ao analisar as faixas."
        );
        assert_eq!(status, "Próxima, transição normal");
        let (details, _) = transition_description(Upcoming::Failed(Some("sem FFmpeg")));
        assert!(details.ends_with("Motivo: sem FFmpeg."));
    }

    #[test]
    fn a_ready_plan_lists_the_tempo_vocals_and_volume() {
        let (outgoing, incoming) = (analysis(120.04, 0.853), analysis(123.0, 0.5));
        let plan = plan(false);
        let upcoming = Upcoming::Ready { plan: &plan, outgoing: Some(&outgoing), incoming: Some(&incoming) };
        let (details, status) = transition_description(upcoming);
        assert_eq!(
            details,
            "Próxima transição: 16 batidas.\r\nAnálise rítmica: faixa atual 120.0 BPM, confiança 85%; próxima faixa 123.0 BPM, confiança 50%. Ajuste de tempo: +3.0%. Vocais protegidos. Volume da próxima faixa ajustado em -2.3 dB."
        );
        assert_eq!(status, "Próxima, transição de 16 batidas");
    }

    #[test]
    fn a_plan_without_beats_explains_why() {
        let mut plan = plan(true);
        plan.reason = REASON_TEMPO.to_owned();
        let (details, status) = transition_description(Upcoming::Ready { plan: &plan, outgoing: None, incoming: None });
        assert_eq!(details, "Próxima transição: comum. Motivo: diferença de BPM acima do limite seguro.");
        assert_eq!(status, "Próxima, transição comum");
        assert_eq!(fallback_reason("outro"), "análise incompatível");
    }

    #[test]
    fn the_list_marks_each_track() {
        let statuses = item_statuses(
            5,
            1,
            &|index| match index {
                1 => Analysis::Failed,
                2 => Analysis::Ready,
                3 => Analysis::Pending,
                _ => Analysis::Unknown,
            },
            "Próxima, analisando transição",
        );
        assert_eq!(
            statuses,
            [
                "Tocada",
                "Tocando, falha na análise",
                "Próxima, analisando transição. Analisada",
                "Análise pendente",
                "Na fila, análise não confirmada"
            ]
        );
        assert_eq!(item_statuses(1, 0, &|_| Analysis::Ready, "x"), ["Tocando"]);
    }
}

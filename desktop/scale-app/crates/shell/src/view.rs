use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use scale_core::answer::PauseCause;
use scale_core::engine::{ListPage, Overall, RemovalStatus, Status};
use scale_core::store::QUEUE_WARN_DAYS;
use scale_core::texts;
use serde::Serialize;

use crate::tray::{self, Health, TrayState};

pub const PAGE: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    Success,
    Info,
    Warning,
    Destructive,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CardAction {
    Pause,
    Resume,
    TryNow,
    OpenSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    pub variant: Variant,
    pub title: String,
    pub sentence: String,
    pub action: Option<CardAction>,
    pub alert: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Counters {
    pub waiting: u64,
    pub with_error: u64,
    pub incomplete: u64,
    pub ignored: u64,
    /// "Retidos (peso final)" (AC-32a): held by the final weight check, not errors.
    pub held: u64,
    /// "Excluídos na balança" (AC-56): sent tickets removed at the scale whose alert is
    /// in the system, the same set as `PresenceCounts::removed`. A ticket never sent is
    /// not counted (AC-36b, AC-57).
    pub cancelled: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusView {
    pub tray: TrayState,
    pub header: String,
    pub configured: bool,
    pub paused: bool,
    pub card: Card,
    pub notice: Option<String>,
    pub last_sent: String,
    pub last_read: String,
    pub counters: Counters,
    pub backlog: Option<String>,
    pub clock_wrong: Option<String>,
    /// Why a report to the system waits or failed (clock, no route yet), and the permission
    /// missing to read the driver and the carrier.
    pub removal_notices: Vec<String>,
    pub recreated: Option<String>,
    pub expiring: Option<String>,
    /// Inbound tickets weighed long ago still waiting for the scale's final weight.
    pub closing_overdue: Option<String>,
}

fn wait_text(until: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let seconds = (until - now).num_seconds().max(1);
    if seconds < 60 {
        format!("{seconds} segundos")
    } else {
        let minutes = (seconds + 59) / 60;
        if minutes == 1 {
            "1 minuto".into()
        } else {
            format!("{minutes} minutos")
        }
    }
}

pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// "1 ticket retido", "1.200 tickets retidos": the singular for one, thousands with a dot.
pub fn tickets(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{} {many}", thousands(n))
    }
}

fn card(health: &Health<'_>, now: DateTime<Utc>) -> Card {
    let make = |variant, title: &str, sentence: &str, action| Card {
        variant,
        title: title.into(),
        sentence: sentence.into(),
        action,
        alert: variant == Variant::Destructive,
    };
    let status = match health {
        Health::NotConfigured => {
            return make(
                Variant::Neutral,
                "Não configurado",
                "Preencha as configurações para começar.",
                Some(CardAction::OpenSettings),
            );
        }
        Health::StartFailed(reason) => {
            return make(
                Variant::Destructive,
                "Envio parado: configuração inválida",
                reason,
                Some(CardAction::OpenSettings),
            );
        }
        Health::Fault(code) => {
            return make(
                Variant::Destructive,
                "Envio parado: erro no banco local do aplicativo",
                &format!(
                    "Os tickets lidos continuam guardados. Use Copiar diagnóstico e chame o suporte. Código: {code}."
                ),
                None,
            );
        }
        Health::Running(status) => status,
    };
    match status.pause_cause {
        Some(PauseCause::KeyRejected) => {
            return make(
                Variant::Destructive,
                "Envio parado: a chave de integração não foi aceita",
                "Confira em Configurações. O envio volta sozinho depois que você salvar.",
                Some(CardAction::OpenSettings),
            );
        }
        Some(PauseCause::KeyForbidden) => {
            return make(
                Variant::Destructive,
                "Envio parado: a chave de integração não tem permissão",
                "Peça ao dono da empresa uma chave com Balanças: Ver e Tickets: Criar, troque em Configurações e o envio volta sozinho.",
                Some(CardAction::OpenSettings),
            );
        }
        Some(PauseCause::ScaleNotFound) => {
            return make(
                Variant::Destructive,
                "Envio parado: a balança não existe ou foi removida no sistema",
                "Confira o identificador em Configurações.",
                Some(CardAction::OpenSettings),
            );
        }
        _ => {}
    }
    if status.manual_pause {
        return make(
            Variant::Neutral,
            "Pausado por você",
            "Os tickets continuam sendo lidos e ficam guardados. Nada é enviado até você retomar.",
            Some(CardAction::Resume),
        );
    }
    if status.low_disk {
        return make(
            Variant::Warning,
            "Pouco espaço em disco",
            "O aplicativo parou de ler tickets novos e continua enviando os que estão na fila. Libere espaço no disco; a leitura volta sozinha.",
            None,
        );
    }
    if status.pause_cause == Some(PauseCause::ServerError) {
        return make(
            Variant::Warning,
            "Sem conexão com o sistema: o endereço não responde como esperado",
            "Os tickets ficam guardados. Confira o endereço do sistema em Configurações.",
            Some(CardAction::OpenSettings),
        );
    }
    match &status.overall {
        Overall::SourceDown(text) if text == texts::SOURCE_UNAVAILABLE => {
            return make(
                Variant::Warning,
                "Sem conexão com o banco da balança",
                "Confira se o programa da balança está aberto.",
                Some(CardAction::TryNow),
            );
        }
        Overall::SourceDown(text) => {
            return make(
                Variant::Warning,
                "Erro ao ler o banco da balança",
                text,
                Some(CardAction::TryNow),
            );
        }
        Overall::Offline => {
            return make(
                Variant::Warning,
                "Sem conexão com o sistema",
                "Os tickets ficam guardados e serão enviados quando a conexão voltar. Confira a internet.",
                Some(CardAction::TryNow),
            );
        }
        _ => {}
    }
    if status.pause_cause == Some(PauseCause::RateLimited)
        && let Some(until) = status.paused_until
    {
        return make(
            Variant::Warning,
            "Funcionando",
            &format!(
                "O sistema pediu para esperar. O envio volta sozinho em {}.",
                wait_text(until, now)
            ),
            Some(CardAction::Pause),
        );
    }
    let errors = tray::errors(status);
    if status.counts.pending > 0 {
        make(
            Variant::Info,
            "Funcionando",
            &format!(
                "Enviando {}…",
                tickets(status.counts.pending, "ticket", "tickets")
            ),
            Some(CardAction::Pause),
        )
    } else if errors > 0 {
        make(
            Variant::Warning,
            "Funcionando",
            &format!(
                "{} com erro. Veja a lista abaixo.",
                tickets(errors, "ticket", "tickets")
            ),
            Some(CardAction::Pause),
        )
    } else if status.counts.held > 0 {
        make(
            Variant::Warning,
            "Funcionando",
            &format!(
                "{}. Veja a lista abaixo.",
                tickets(status.counts.held, "ticket retido", "tickets retidos")
            ),
            Some(CardAction::Pause),
        )
    } else {
        make(
            Variant::Success,
            "Funcionando",
            texts::ALL_CLEAR,
            Some(CardAction::Pause),
        )
    }
}

pub fn status(
    status: &Status,
    configured: bool,
    start_error: Option<&str>,
    fault: Option<&str>,
    zone: Tz,
    now: DateTime<Utc>,
) -> StatusView {
    let health = health(status, configured, start_error, fault);
    let state = tray::state(&health);
    StatusView {
        tray: state,
        header: tray::header(state),
        configured,
        paused: status.manual_pause,
        card: card(&health, now),
        notice: tray::stop_notice(&health).map(|(_, text)| text),
        last_sent: status.last_sent.as_ref().map_or_else(
            || "Nenhum ticket enviado ainda.".to_string(),
            |l| {
                format!(
                    "Último ticket enviado: {} · {}",
                    l.scale_code.as_deref().unwrap_or(&l.external_id),
                    l.sent_at.with_timezone(&zone).format("%d/%m %H:%M")
                )
            },
        ),
        last_read: status.last_read_at.map_or_else(
            || "Ainda não leu o banco.".to_string(),
            |t| {
                format!(
                    "Última leitura: {}",
                    t.with_timezone(&zone).format("%H:%M:%S")
                )
            },
        ),
        counters: Counters {
            waiting: status.counts.pending,
            with_error: tray::errors(status),
            incomplete: status.counts.open,
            ignored: status.counts.skipped,
            held: status.counts.held,
            cancelled: status.cancelled.len() as u64,
        },
        backlog: status.backlog.as_ref().map(|b| {
            let date = b.since.with_timezone(&zone).format("%d/%m/%Y");
            match b.total {
                Some(total) => format!(
                    "Enviando os tickets desde {date}: {} de {}",
                    thousands(b.sent.min(total)),
                    thousands(total)
                ),
                None => format!(
                    "Enviando os tickets desde {date}: {} enviados",
                    thousands(b.sent)
                ),
            }
        }),
        clock_wrong: status
            .clock_wrong
            .then(|| texts::CLOCK_WRONG.to_string()),
        removal_notices: Vec::new(),
        expiring: status.expiring.map(|(count, at)| {
            let date = at.with_timezone(&zone).format("%d/%m/%Y");
            if count == 1 {
                format!("1 ticket espera há mais de {QUEUE_WARN_DAYS} dias. Se não for enviado até {date}, ele sai da fila e precisa de Reenviar.")
            } else {
                format!("{} tickets esperam há mais de {QUEUE_WARN_DAYS} dias. O mais antigo sai da fila em {date} se não for enviado; depois disso, use Reenviar.", thousands(count))
            }
        }),
        closing_overdue: (status.closing_overdue > 0).then(|| {
            texts::closing_overdue(
                status.closing_overdue,
                scale_core::engine::CLOSING_WARN_HOURS,
            )
        }),
        recreated: status.recreated_at.map(|t| {
            format!(
                "Base local recriada em {}.",
                t.with_timezone(&zone).format("%d/%m/%Y %H:%M")
            )
        }),
    }
}

/// Slice 3 on the status screen (ADR 0006 Decision 16): the clock against the system
/// in minutes, hours or days, and the engine's notices.
pub fn with_removal(mut view: StatusView, removal: &RemovalStatus) -> StatusView {
    if let Some(text) = &removal.clock_warning {
        view.clock_wrong = Some(text.clone());
    }
    view.removal_notices = removal.notices.iter().map(|n| n.to_string()).collect();
    view
}

pub fn health<'a>(
    status: &'a Status,
    configured: bool,
    start_error: Option<&'a str>,
    fault: Option<&'a str>,
) -> Health<'a> {
    match (configured, start_error, fault) {
        (false, _, _) => Health::NotConfigured,
        (true, Some(reason), _) => Health::StartFailed(reason),
        (true, None, Some(code)) => Health::Fault(code),
        (true, None, None) => Health::Running(status),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowView {
    pub external_id: String,
    pub code: String,
    pub title: String,
    pub detail: Option<String>,
    pub text: Option<String>,
    pub hint: Option<String>,
    pub next_try: Option<String>,
    pub corrected: bool,
    pub can_resend: bool,
    pub copy: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListView {
    pub rows: Vec<RowView>,
    pub total: u64,
    pub more: bool,
}

pub fn list(page: &ListPage, offset: u32, zone: Tz) -> ListView {
    let rows: Vec<RowView> = page
        .rows
        .iter()
        .map(|r| {
            let weighed = r.second_weighing_at.map(|t| {
                format!(
                    "pesado em {}",
                    t.with_timezone(&zone).format("%d/%m/%Y %H:%M")
                )
            });
            let detail = match r.sent_at {
                Some(sent) if r.can_resend && r.text.is_none() => Some(format!(
                    "enviado às {}",
                    sent.with_timezone(&zone).format("%d/%m %H:%M")
                )),
                _ => weighed,
            };
            let copy = r.text.as_ref().map(|t| {
                let line = if t.starts_with("Ticket ") {
                    t.clone()
                } else {
                    format!("Ticket {}: {t}", r.scale_code)
                };
                match &r.hint {
                    Some(hint) => format!("{line} {hint}"),
                    None => line,
                }
            });
            RowView {
                external_id: r.external_id.clone(),
                code: r.scale_code.clone(),
                title: format!("Ticket {}", r.scale_code),
                detail,
                text: r.text.clone(),
                hint: r.hint.clone(),
                next_try: r
                    .blocked
                    .then(|| {
                        r.next_try_at.map(|t| {
                            format!(
                                "Nova tentativa automática às {}.",
                                t.with_timezone(&zone).format("%H:%M")
                            )
                        })
                    })
                    .flatten(),
                corrected: r.corrected,
                can_resend: r.can_resend,
                copy,
            }
        })
        .collect();
    let shown = u64::from(offset) + rows.len() as u64;
    ListView {
        more: shown < page.total,
        total: page.total,
        rows,
    }
}

use chrono_tz::Tz;
use scale_core::answer::PauseCause;
use scale_core::engine::{Overall, Status};
use serde::Serialize;

use crate::view::tickets;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayState {
    Stopped,
    NotConfigured,
    Paused,
    Attention,
    Sending,
    AllClear,
}

impl TrayState {
    pub const ALL: [TrayState; 6] = [
        TrayState::Stopped,
        TrayState::NotConfigured,
        TrayState::Paused,
        TrayState::Attention,
        TrayState::Sending,
        TrayState::AllClear,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TrayState::Stopped => "Parado",
            TrayState::NotConfigured => "Não configurado",
            TrayState::Paused => "Pausado",
            TrayState::Attention => "Atenção",
            TrayState::Sending => "Enviando",
            TrayState::AllClear => "Em dia",
        }
    }
}

pub const MENU_OPEN: &str = "Abrir";
pub const MENU_SETTINGS: &str = "Configurações";
pub const MENU_PAUSE: &str = "Pausar envio";
pub const MENU_RESUME: &str = "Retomar envio";
pub const MENU_QUIT: &str = "Sair";
pub const HIDDEN_NOTICE: &str = "O aplicativo continua funcionando aqui, na bandeja do Windows.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Health<'a> {
    NotConfigured,
    StartFailed(&'a str),
    Fault(&'a str),
    Running(&'a Status),
}

pub const FAULT_REASON: &str = "erro no banco local do aplicativo";

pub fn stop_reason(status: &Status) -> Option<&'static str> {
    match status.pause_cause {
        Some(PauseCause::KeyRejected) => Some("chave de integração recusada"),
        Some(PauseCause::KeyForbidden) => Some("chave sem permissão"),
        Some(PauseCause::ScaleNotFound) => Some("balança não encontrada no sistema"),
        _ => None,
    }
}

pub fn errors(status: &Status) -> u64 {
    status.counts.failed + status.counts.blocked + status.counts.invalid
}

pub fn state(health: &Health<'_>) -> TrayState {
    let status = match health {
        Health::NotConfigured => return TrayState::NotConfigured,
        Health::StartFailed(_) | Health::Fault(_) => return TrayState::Stopped,
        Health::Running(status) => status,
    };
    if stop_reason(status).is_some() {
        TrayState::Stopped
    } else if status.manual_pause {
        TrayState::Paused
    } else if matches!(status.overall, Overall::Offline | Overall::SourceDown(_))
        || status.low_disk
        || errors(status) > 0
        || status.counts.held > 0
    {
        TrayState::Attention
    } else if status.counts.pending > 0 {
        TrayState::Sending
    } else {
        TrayState::AllClear
    }
}

pub fn tooltip(health: &Health<'_>, zone: Tz) -> String {
    let status = match health {
        Health::NotConfigured => return "Balança: não configurado".into(),
        Health::StartFailed(_) => {
            return "Balança: envio parado — configuração inválida".into();
        }
        Health::Fault(_) => return format!("Balança: envio parado — {FAULT_REASON}"),
        Health::Running(status) => status,
    };
    let head = match state(health) {
        TrayState::Stopped => format!(
            "Balança: envio parado — {}",
            stop_reason(status).unwrap_or("configuração inválida")
        ),
        TrayState::Paused => "Balança: envio pausado".into(),
        TrayState::Attention if status.low_disk => "Balança: pouco espaço em disco".into(),
        TrayState::Attention => match &status.overall {
            Overall::SourceDown(text) if text == scale_core::texts::SOURCE_UNAVAILABLE => {
                "Balança: sem conexão com o banco da balança".into()
            }
            Overall::SourceDown(_) => "Balança: erro ao ler o banco da balança".into(),
            Overall::Offline => "Balança: sem conexão com o sistema".into(),
            _ if errors(status) > 0 => format!(
                "Balança: {} com erro",
                tickets(errors(status), "ticket", "tickets")
            ),
            _ => format!(
                "Balança: {}",
                tickets(status.counts.held, "ticket retido", "tickets retidos")
            ),
        },
        TrayState::Sending => format!(
            "Balança: enviando {}",
            tickets(status.counts.pending, "ticket", "tickets")
        ),
        TrayState::AllClear => match &status.last_sent {
            Some(last) => format!(
                "Balança: tudo em dia · último ticket às {}",
                last.sent_at.with_timezone(&zone).format("%H:%M")
            ),
            None => "Balança: tudo em dia".into(),
        },
        TrayState::NotConfigured => "Balança: não configurado".into(),
    };
    format!(
        "{head}\nAguardando: {} · Com erro: {}",
        status.counts.pending,
        errors(status)
    )
}

pub fn header(state: TrayState) -> String {
    format!("Balança — {}", state.label())
}

pub fn stop_notice(health: &Health<'_>) -> Option<(String, String)> {
    let reason = match health {
        Health::StartFailed(_) => "configuração inválida".to_string(),
        Health::Fault(_) => FAULT_REASON.to_string(),
        Health::Running(status) => stop_reason(status)?.to_string(),
        Health::NotConfigured => return None,
    };
    let mut chars = reason.chars();
    let shown: String = chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    Some((
        reason,
        format!("Balança: envio parado. {shown}. Abra o aplicativo para ver o que fazer."),
    ))
}

pub fn quit_text(waiting: u64) -> String {
    let mut text =
        "Os tickets não serão enviados enquanto o aplicativo estiver fechado.".to_string();
    if waiting > 0 {
        text.push_str(&format!(
            " Há {} na fila. {} quando o aplicativo abrir de novo.",
            tickets(waiting, "ticket", "tickets"),
            if waiting == 1 {
                "Ele fica guardado e sai"
            } else {
                "Eles ficam guardados e saem"
            }
        ));
    }
    text
}

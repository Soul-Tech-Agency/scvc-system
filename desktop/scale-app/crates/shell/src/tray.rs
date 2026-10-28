use scale_core::engine::{Overall, Status};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayState {
    Ok,
    Sending,
    Paused,
    Error,
}

pub const MENU_OPEN: &str = "Abrir";
pub const MENU_SETTINGS: &str = "Configurações";
pub const MENU_PAUSE: &str = "Pausar envio";
pub const MENU_RESUME: &str = "Retomar envio";
pub const MENU_QUIT: &str = "Sair";
pub const QUIT_CONFIRM: &str =
    "Sair? Os tickets não serão enviados enquanto o aplicativo estiver fechado.";
pub const SECOND_INSTANCE: &str = "O aplicativo da balança já está aberto.";

pub fn state(status: &Status) -> TrayState {
    match &status.overall {
        Overall::Paused(_) => TrayState::Paused,
        Overall::Offline | Overall::SourceDown(_) => TrayState::Error,
        _ if status.counts.failed + status.counts.blocked + status.counts.invalid > 0 => {
            TrayState::Error
        }
        _ if status.counts.pending > 0 => TrayState::Sending,
        _ => TrayState::Ok,
    }
}

pub fn tooltip(status: &Status) -> String {
    let head = match &status.overall {
        Overall::AllClear => "Balança: tudo em dia".to_string(),
        Overall::Working => "Balança: funcionando".to_string(),
        Overall::Offline => "Balança: sem conexão com o sistema".to_string(),
        Overall::SourceDown(_) => "Balança: sem conexão com o banco da balança".to_string(),
        Overall::Paused(_) => "Balança: envio parado".to_string(),
    };
    let mut parts = vec![head];
    if status.counts.pending > 0 {
        parts.push(format!("Aguardando envio: {}", status.counts.pending));
    }
    let errors = status.counts.failed + status.counts.blocked + status.counts.invalid;
    if errors > 0 {
        parts.push(format!("Com erro: {errors}"));
    }
    parts.join(" · ")
}

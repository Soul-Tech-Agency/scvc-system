use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use scale_core::engine::{Overall, Status};
use scale_core::texts;
use serde::Serialize;

use crate::tray::{self, TrayState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub external_id: String,
    pub scale_code: Option<String>,
    pub date: Option<String>,
    pub text: String,
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusView {
    pub tray: TrayState,
    pub state: String,
    pub hint: Option<String>,
    pub last_sent: Option<String>,
    pub waiting: u64,
    pub with_error: u64,
    pub ignored: u64,
    pub cancelled_count: u64,
    pub incomplete: u64,
    pub last_read: Option<String>,
    pub backlog: Option<String>,
    pub clock_wrong: Option<&'static str>,
    pub all_clear: bool,
    pub errors: Vec<Line>,
    pub cancelled: Vec<Line>,
}

fn when(at: DateTime<Utc>, zone: Tz) -> String {
    at.with_timezone(&zone).format("%d/%m/%Y %H:%M").to_string()
}

fn thousands(n: u64) -> String {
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

pub fn status(status: &Status, zone: Tz) -> StatusView {
    let (state, hint) = match &status.overall {
        Overall::AllClear | Overall::Working => ("Funcionando".to_string(), None),
        Overall::Offline => (
            "Sem conexão com o sistema".to_string(),
            Some("Confira a internet.".to_string()),
        ),
        Overall::SourceDown(text) => (
            "Sem conexão com o banco da balança".to_string(),
            Some(text.clone()),
        ),
        Overall::Paused(reason) => (format!("Envio parado: {reason}"), None),
    };
    let with_error = status.counts.failed + status.counts.blocked + status.counts.invalid;
    StatusView {
        tray: tray::state(status),
        state,
        hint,
        last_sent: status.last_sent.as_ref().map(|l| {
            format!(
                "Último ticket enviado: {} · {}",
                l.scale_code.as_deref().unwrap_or(&l.external_id),
                when(l.sent_at, zone)
            )
        }),
        waiting: status.counts.pending,
        with_error,
        ignored: status.counts.skipped,
        cancelled_count: status.counts.cancelled,
        incomplete: status.counts.open,
        last_read: status.last_read_at.map(|t| {
            format!(
                "Última leitura: {}",
                t.with_timezone(&zone).format("%H:%M:%S")
            )
        }),
        backlog: status.backlog.as_ref().map(|b| {
            let date = b.since.with_timezone(&zone).format("%d/%m/%Y");
            match b.total {
                Some(total) => format!(
                    "Enviando tickets desde {date}: {} de {}",
                    thousands(b.sent),
                    thousands(total)
                ),
                None => format!(
                    "Enviando tickets desde {date}: {} enviados",
                    thousands(b.sent)
                ),
            }
        }),
        clock_wrong: status.clock_wrong.then_some(texts::CLOCK_WRONG),
        all_clear: status.overall == Overall::AllClear,
        errors: status
            .errors
            .iter()
            .map(|e| Line {
                external_id: e.external_id.clone(),
                scale_code: Some(e.scale_code.clone()),
                date: Some(when(e.second_weighing_at, zone)),
                text: e.text.clone(),
                blocked: e.blocked,
            })
            .collect(),
        cancelled: status
            .cancelled
            .iter()
            .map(|c| Line {
                external_id: c.external_id.clone(),
                scale_code: c.scale_code.clone(),
                date: c.second_weighing_at.map(|t| when(t, zone)),
                text: c.text.clone(),
                blocked: false,
            })
            .collect(),
    }
}

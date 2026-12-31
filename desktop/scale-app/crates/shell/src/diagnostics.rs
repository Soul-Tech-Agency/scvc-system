use chrono::{DateTime, Utc};
use scale_core::engine::change_log_diagnostics;
use scale_core::store::Store;
use scale_secrets::{SecretKey, SecretStore};

use crate::settings::{self, SettingsError};

pub const ACTIVITY_LINES: u32 = 50;

pub fn report(
    store: &Store,
    settings_path: &std::path::Path,
    secrets: &dyn SecretStore,
    version: &str,
    now: DateTime<Utc>,
) -> Result<String, SettingsError> {
    let mut out = vec![
        format!("SCVC Balança {version}"),
        format!("Gerado em: {}", now.to_rfc3339()),
    ];
    match settings::load(settings_path)? {
        Some(s) => {
            out.push(format!("Sistema: {}", redact_url(&s.api_url)));
            out.push(format!("Balança: {}", s.scale_id));
            out.push(format!("Leitor: {}", s.brand));
            out.push(format!(
                "Banco: {} {} porta {} banco {} ({:?})",
                s.source.host,
                s.source.instance.as_deref().unwrap_or("-"),
                s.source
                    .port
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "-".into()),
                s.source.database,
                s.source.auth
            ));
            out.push(format!("Início: {} ({})", s.start_date, s.time_zone.name()));
            out.push(format!("Janela de edição: {} dias", s.window_days));
            out.push(format!(
                "Tolerância do peso final: {} kg",
                crate::settings::format_final_weight_tolerance(s.final_weight_tolerance_kg)
            ));
        }
        None => out.push("Não configurado".into()),
    }
    out.push(format!(
        "Chave salva: {} · Senha do banco salva: {}",
        yes(secrets.has(SecretKey::ApiKey)?),
        yes(secrets.has(SecretKey::SqlPassword)?)
    ));
    let c = store.counts()?;
    out.push(format!(
        "Fila: aguardando {} · bloqueados {} · com erro {} · inválidos {} · retidos {} · ignorados {} · excluídos {} · incompletos {} · enviados {}",
        c.pending, c.blocked, c.failed, c.invalid, c.held, c.skipped, c.cancelled, c.open, c.sent
    ));
    let state = store.sender_state()?;
    out.push(format!(
        "Pausa: {:?} até {} · relógio {} s · última leitura {}",
        state.pause_cause,
        state
            .paused_until
            .map(|t| t.to_rfc3339())
            .unwrap_or_else(|| "-".into()),
        state
            .clock_skew_seconds
            .map(|s| s.to_string())
            .unwrap_or_else(|| "-".into()),
        state
            .last_read_at
            .map(|t| t.to_rfc3339())
            .unwrap_or_else(|| "-".into()),
    ));
    out.push(format!(
        "Erro de leitura: {}",
        state.last_read_error.as_deref().unwrap_or("-")
    ));
    let removal = store.presence_counts()?;
    out.push(format!(
        "Excluídos na balança: com alerta {} · avisos na fila {} · avisos com erro {} · fechados pelo sistema {} · relógio recusado {} · sem rota {}",
        removal.removed,
        removal.pending,
        removal.failed,
        removal.closed,
        yes(removal.clock_refused),
        yes(removal.waiting_route)
    ));
    let log = change_log_diagnostics(store)?;
    out.push(format!(
        "Log de alterações: {} · tipos desconhecidos {}{} · edição sem registro no log {} · linhas no futuro {}",
        match log.available {
            Some(true) => "sim",
            Some(false) => "não",
            None => "-",
        },
        log.other_kinds,
        log.last_other_kind
            .map(|v| format!(" (último: {v})"))
            .unwrap_or_default(),
        log.edits_without_log,
        log.future_rows
    ));
    out.push(format!("Banco local: versão {}", store.schema_version()?));
    out.push("Atividade recente:".into());
    for a in store.recent_activity(ACTIVITY_LINES)? {
        out.push(format!("{} [{}] {}", a.at.to_rfc3339(), a.kind, a.message));
    }
    Ok(out.join("\n"))
}

fn yes(v: bool) -> &'static str {
    if v { "sim" } else { "não" }
}

pub fn redact_url(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            match rest[..end].rfind('@') {
                Some(at) => format!("{scheme}://***@{}", &rest[at + 1..]),
                None => url.to_string(),
            }
        }
        None => url.to_string(),
    }
}

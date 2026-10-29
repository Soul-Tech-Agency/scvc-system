use std::sync::atomic::{AtomicBool, Ordering};

use chrono::Utc;
use scale_core::api::{HttpTicketApi, TicketApi};
use scale_core::engine::{Command, Overall, list_of};
use scale_core::store::ListKind;
use scale_secrets::{Secret, SecretKey};
use scale_shell::checks::{self, CheckResult, TEST_TIMEOUT};
use scale_shell::settings::{self, FieldError, SaveResult, SetupForm, SetupView};
use scale_shell::view::{self, ListView, PAGE};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::oneshot;

use crate::runtime::{self, AppState, AppStatus, LOCAL_DB_ERROR};

const NOT_RUNNING: &str = "Não foi possível reenviar agora. Tente de novo.";
const BUSY: &str = "Aguarde: a ação anterior ainda está em andamento.";

struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    fn take(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Busy(flag))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn today(zone: chrono_tz::Tz) -> chrono::NaiveDate {
    Utc::now().with_timezone(&zone).date_naive()
}

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> Result<AppStatus, String> {
    runtime::app_status(&state)
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListName {
    Errors,
    Sent,
    Ignored,
}

#[tauri::command]
pub fn get_list(
    state: State<'_, AppState>,
    list: ListName,
    offset: u32,
) -> Result<ListView, String> {
    let kind = match list {
        ListName::Errors => ListKind::Errors,
        ListName::Sent => ListKind::Sent,
        ListName::Ignored => ListKind::Ignored,
    };
    let snap = runtime::snapshot(&state)?;
    let store = state.reader()?;
    let page = list_of(&store, kind, offset, PAGE).map_err(|e| {
        tracing::error!(error = %e.code(), "list unreadable");
        LOCAL_DB_ERROR.to_string()
    })?;
    Ok(view::list(&page, offset, snap.zone))
}

#[tauri::command]
pub fn get_setup(state: State<'_, AppState>) -> Result<SetupView, String> {
    settings::view(&state.paths.settings, state.secrets.as_ref(), Utc::now()).map_err(|e| {
        tracing::error!(error = %e, "setup unreadable");
        settings::read_failed_text(&e)
    })
}

#[tauri::command]
pub async fn save_setup(
    app: AppHandle,
    state: State<'_, AppState>,
    form: SetupForm,
) -> Result<SaveResult, String> {
    let _busy = Busy::take(&state.saving).ok_or_else(|| BUSY.to_string())?;
    let path = &state.paths.settings;
    let secrets = state.secrets.as_ref();
    let failed = |e: settings::SettingsError| {
        tracing::error!(error = %e, "setup not saved");
        settings::save_failed_text(&e)
    };
    let zone = settings::load(path)
        .ok()
        .flatten()
        .map_or(scale_core::DEFAULT_TIME_ZONE, |s| s.time_zone);
    let reader = state.reader().or_else(|_| state.writer())?;
    let plan = match settings::check(&reader, path, secrets, &form, today(zone)).map_err(failed)? {
        settings::Checked::Answer(answer) => return Ok(answer),
        settings::Checked::Ready(plan) => plan,
    };
    drop(reader);
    runtime::stop(&app, runtime::STOP_GRACE).await;
    let result = state.writer().and_then(|mut store| {
        settings::apply(&mut store, path, secrets, &form, plan).map_err(failed)
    });
    drop(form);
    runtime::start(&app);
    runtime::push_status(&app);
    result
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TestResult {
    Checked {
        database: CheckResult,
        system: CheckResult,
    },
    Invalid {
        errors: Vec<FieldError>,
    },
}

fn failed(message: String) -> CheckResult {
    CheckResult {
        ok: false,
        message,
        todo: Some("Confira as configurações.".into()),
        scale_name: None,
    }
}

#[derive(Debug, Clone, Serialize)]
struct TestLine<'a> {
    side: &'static str,
    result: &'a CheckResult,
}

#[tauri::command]
pub async fn test_connections(
    app: AppHandle,
    state: State<'_, AppState>,
    form: SetupForm,
) -> Result<TestResult, String> {
    let _busy = Busy::take(&state.testing).ok_or_else(|| BUSY.to_string())?;
    let secrets = state.secrets.as_ref();
    let unreadable = |e: scale_secrets::SecretError| {
        tracing::error!(error = %e, "secret unreadable");
        settings::read_failed_text(&settings::SettingsError::Secret(e))
    };
    let stored_key = secrets.get(SecretKey::ApiKey).map_err(unreadable)?;
    let stored_password = secrets.get(SecretKey::SqlPassword).map_err(unreadable)?;
    let parsed = match settings::parse_for_test(
        &form,
        today(scale_core::DEFAULT_TIME_ZONE),
        stored_key.is_some(),
        stored_password.is_some(),
    ) {
        Ok(s) => s,
        Err(errors) => return Ok(TestResult::Invalid { errors }),
    };
    let key = settings::typed_key(&form).map(Secret::new).or(stored_key);
    let password = settings::typed_password(&form)
        .map(Secret::new)
        .or(stored_password);
    drop(form);
    let server = parsed.source.server();
    let database_name = parsed.source.database.clone();
    let source = scale_shell::sources::source_for(&parsed, password);
    let emit = |side: &'static str, result: CheckResult| {
        let _ = app.emit(
            "test-line",
            TestLine {
                side,
                result: &result,
            },
        );
        result
    };
    let system = async {
        let Some(key) = key else {
            return emit(
                "system",
                failed("A chave de integração não está salva.".into()),
            );
        };
        let result = match HttpTicketApi::new(&parsed.api_url, key) {
            Ok(api) => {
                match tokio::time::timeout(TEST_TIMEOUT, api.get_scale(parsed.scale_id)).await {
                    Ok(result) => checks::system(&result),
                    Err(_) => checks::timeout_system(),
                }
            }
            Err(e) => failed(e.to_string()),
        };
        emit("system", result)
    };
    let database = async {
        let result = match &source {
            Ok(source) => match tokio::time::timeout(TEST_TIMEOUT, source.check()).await {
                Ok(result) => checks::database(&result, &server, &database_name),
                Err(_) => checks::timeout_db(),
            },
            Err(message) => failed(message.clone()),
        };
        emit("database", result)
    };
    let (database, system) = tokio::join!(database, system);
    Ok(TestResult::Checked { database, system })
}

async fn ask(
    app: &AppHandle,
    make: impl FnOnce(oneshot::Sender<Result<String, String>>) -> Command,
) -> Result<String, String> {
    let tx = app
        .state::<AppState>()
        .sender()
        .ok_or_else(|| NOT_RUNNING.to_string())?;
    let (reply, answer) = oneshot::channel();
    tx.send(make(reply))
        .await
        .map_err(|_| NOT_RUNNING.to_string())?;
    let text = answer.await.map_err(|_| NOT_RUNNING.to_string())??;
    runtime::push_status(app);
    let offline = runtime::snapshot(&app.state::<AppState>())
        .map(|s| s.status.overall == Overall::Offline)
        .unwrap_or(false);
    Ok(if offline {
        "Na fila; vai sair quando a conexão voltar.".into()
    } else {
        text
    })
}

#[tauri::command]
pub async fn resend(app: AppHandle, external_id: String) -> Result<String, String> {
    ask(&app, |reply| Command::Resend { external_id, reply }).await
}

#[tauri::command]
pub async fn resend_code(app: AppHandle, scale_code: String) -> Result<String, String> {
    if scale_code.trim().is_empty() {
        return Err("Digite o número do ticket.".into());
    }
    ask(&app, |reply| Command::ResendCode { scale_code, reply }).await
}

#[tauri::command]
pub fn set_paused(app: AppHandle, paused: bool) -> Result<String, String> {
    if !runtime::set_paused(&app, paused) {
        return Err("O envio não está funcionando. Confira as Configurações.".into());
    }
    runtime::push_status(&app);
    Ok(if paused {
        "Envio pausado.".into()
    } else {
        "Envio retomado.".into()
    })
}

#[tauri::command]
pub fn try_now(app: AppHandle) -> Result<(), String> {
    if runtime::send(&app, Command::TryNow) {
        Ok(())
    } else {
        Err("O envio não está funcionando. Confira as Configurações.".into())
    }
}

#[tauri::command]
pub fn diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    let store = state.reader()?;
    scale_shell::diagnostics::report(
        &store,
        &state.paths.settings,
        state.secrets.as_ref(),
        env!("CARGO_PKG_VERSION"),
        Utc::now(),
    )
    .map_err(|_| LOCAL_DB_ERROR.to_string())
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> String {
    runtime::check_update(&app).await
}

#[tauri::command]
pub async fn restart_now(app: AppHandle) {
    runtime::install_ready(&app).await;
}

#[tauri::command]
pub async fn quit(app: AppHandle) {
    runtime::quit(&app).await;
}

#[tauri::command]
pub fn take_pending(state: State<'_, AppState>) -> runtime::Pending {
    state
        .pending
        .lock()
        .map(|mut p| std::mem::take(&mut *p))
        .unwrap_or_default()
}

use chrono::Utc;
use scale_core::ScaleSource;
use scale_core::api::{HttpTicketApi, TicketApi};
use scale_core::engine::Command;
use scale_core::store::Store;
use scale_secrets::{Secret, SecretKey};
use scale_shell::checks::{self, CheckResult};
use scale_shell::settings::{self, FieldError, SaveResult, SetupForm, SetupView};
use scale_shell::view::StatusView;
use serde::Serialize;
use tauri::{AppHandle, State};
use tokio::sync::oneshot;

use crate::runtime::{self, AppState};

const LOCAL_DB_ERROR: &str = "Erro no banco local do aplicativo.";
const NOT_RUNNING: &str = "O envio não está funcionando. Confira as Configurações.";

fn today() -> chrono::NaiveDate {
    Utc::now()
        .with_timezone(&scale_core::DEFAULT_TIME_ZONE)
        .date_naive()
}

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> Result<StatusView, String> {
    let (status, zone) = runtime::current_status(&state)?;
    Ok(scale_shell::view::status(&status, zone))
}

#[tauri::command]
pub fn get_setup(state: State<'_, AppState>) -> Result<SetupView, String> {
    let store = state
        .reader()
        .or_else(|_| Store::open(&state.paths.database).map_err(|_| LOCAL_DB_ERROR.to_string()))?;
    settings::view(&store, state.secrets.as_ref()).map_err(|_| LOCAL_DB_ERROR.to_string())
}

#[tauri::command]
pub async fn save_setup(
    app: AppHandle,
    state: State<'_, AppState>,
    form: SetupForm,
) -> Result<SaveResult, String> {
    runtime::stop(&app).await;
    let result = Store::open(&state.paths.database)
        .map_err(|_| LOCAL_DB_ERROR.to_string())
        .and_then(|mut store| {
            settings::save(&mut store, state.secrets.as_ref(), &form, today()).map_err(|e| {
                tracing::error!(error = %e, "setup not saved");
                "Não foi possível salvar a configuração.".to_string()
            })
        });
    runtime::start(&app);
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

#[tauri::command]
pub async fn test_connections(
    state: State<'_, AppState>,
    form: SetupForm,
) -> Result<TestResult, String> {
    let secrets = state.secrets.as_ref();
    let stored_key = secrets.get(SecretKey::ApiKey).map_err(|e| e.to_string())?;
    let stored_password = secrets
        .get(SecretKey::SqlPassword)
        .map_err(|e| e.to_string())?;
    let parsed = match settings::parse(
        &form,
        today(),
        stored_key.is_some(),
        stored_password.is_some(),
    ) {
        Ok(s) => s,
        Err(errors) => return Ok(TestResult::Invalid { errors }),
    };
    let key = form
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(Secret::new)
        .or(stored_key)
        .ok_or_else(|| "A chave de integração não está salva.".to_string())?;
    let password = form
        .db_password
        .as_deref()
        .filter(|p| !p.is_empty())
        .map(Secret::new)
        .or(stored_password);
    let system = match HttpTicketApi::new(&parsed.api_url, key) {
        Ok(api) => checks::system(&api.get_scale(parsed.scale_id).await),
        Err(e) => CheckResult {
            ok: false,
            message: e.to_string(),
            scale_name: None,
        },
    };
    let database = match runtime::source_for(&parsed, password) {
        Ok(source) => checks::database(&source.check().await),
        Err(message) => CheckResult {
            ok: false,
            message,
            scale_name: None,
        },
    };
    Ok(TestResult::Checked { database, system })
}

async fn ask(
    state: &AppState,
    make: impl FnOnce(oneshot::Sender<Result<String, String>>) -> Command,
) -> Result<String, String> {
    let tx = state.sender().ok_or_else(|| NOT_RUNNING.to_string())?;
    let (reply, answer) = oneshot::channel();
    tx.send(make(reply))
        .await
        .map_err(|_| NOT_RUNNING.to_string())?;
    answer.await.map_err(|_| NOT_RUNNING.to_string())?
}

#[tauri::command]
pub async fn resend(state: State<'_, AppState>, external_id: String) -> Result<String, String> {
    ask(&state, |reply| Command::Resend { external_id, reply }).await
}

#[tauri::command]
pub async fn resend_code(state: State<'_, AppState>, scale_code: String) -> Result<String, String> {
    ask(&state, |reply| Command::ResendCode { scale_code, reply }).await
}

#[tauri::command]
pub fn set_paused(app: AppHandle, paused: bool) {
    runtime::set_paused(&app, paused);
}

#[tauri::command]
pub fn diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    let store = state.reader()?;
    scale_shell::diagnostics::report(
        &store,
        state.secrets.as_ref(),
        env!("CARGO_PKG_VERSION"),
        Utc::now(),
    )
    .map_err(|_| LOCAL_DB_ERROR.to_string())
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<String, String> {
    runtime::update_now(&app).await
}

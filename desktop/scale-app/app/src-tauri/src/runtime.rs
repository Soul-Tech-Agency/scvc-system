use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use scale_core::ScaleSource;
use scale_core::api::HttpTicketApi;
use scale_core::engine::{Command, Engine, Status, status_of};
use scale_core::store::Store;
use scale_secrets::{Secret, SecretKey, SecretStore};
use scale_shell::paths::AppPaths;
use scale_shell::settings::{self, Settings};
use scale_shell::tray;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::mpsc;

type Guard = Option<scale_shell::logging::WorkerGuard>;

pub const STATUS_EVERY: Duration = Duration::from_secs(3);
pub const UPDATE_FIRST_CHECK: Duration = Duration::from_secs(120);
pub const UPDATE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

struct Running {
    tx: mpsc::Sender<Command>,
    task: JoinHandle<()>,
}

pub struct AppState {
    pub paths: AppPaths,
    pub secrets: Arc<dyn SecretStore>,
    running: Mutex<Option<Running>>,
    paused: Mutex<bool>,
    _log_guard: Guard,
}

fn secret_store() -> Arc<dyn SecretStore> {
    #[cfg(windows)]
    {
        match scale_secrets::CredentialSecretStore::windows() {
            Ok(store) => return Arc::new(store),
            Err(e) => tracing::error!(error = %e, "credential manager unavailable"),
        }
    }
    Arc::new(scale_secrets::MemorySecretStore::new())
}

impl AppState {
    pub fn new(paths: AppPaths, log_guard: Guard) -> Self {
        AppState {
            paths,
            secrets: secret_store(),
            running: Mutex::new(None),
            paused: Mutex::new(false),
            _log_guard: log_guard,
        }
    }

    pub fn sender(&self) -> Option<mpsc::Sender<Command>> {
        self.running.lock().ok()?.as_ref().map(|r| r.tx.clone())
    }

    pub fn reader(&self) -> Result<Store, String> {
        Store::open_reader(&self.paths.database).map_err(|e| {
            tracing::error!(error = %e, "local database unreadable");
            "Erro no banco local do aplicativo.".to_string()
        })
    }
}

pub fn source_for(
    settings: &Settings,
    _sql_password: Option<Secret>,
) -> Result<Box<dyn ScaleSource>, String> {
    Err(format!(
        "O leitor da balança \"{}\" não está disponível nesta versão.",
        settings.brand
    ))
}

fn build_engine(state: &AppState) -> Result<Option<Engine>, String> {
    let store = Store::open(&state.paths.database).map_err(|e| {
        tracing::error!(error = %e, "local database failed to open");
        "Erro no banco local do aplicativo.".to_string()
    })?;
    let Some(settings) = settings::load(&store).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let key = state
        .secrets
        .get(SecretKey::ApiKey)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "A chave de integração não está salva.".to_string())?;
    let password = state
        .secrets
        .get(SecretKey::SqlPassword)
        .map_err(|e| e.to_string())?;
    let api = HttpTicketApi::new(&settings.api_url, key).map_err(|e| e.to_string())?;
    let source = source_for(&settings, password)?;
    Ok(Some(Engine::new(
        store,
        source,
        Box::new(api),
        settings.engine_config(),
    )))
}

pub fn start(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    match build_engine(&state) {
        Ok(Some(engine)) => {
            let (tx, rx) = mpsc::channel(32);
            let paused = state.paused.lock().map(|p| *p).unwrap_or(false);
            let _ = tx.try_send(Command::SetPaused(paused));
            let task = tauri::async_runtime::spawn(engine.run(rx));
            if let Ok(mut running) = state.running.lock() {
                *running = Some(Running { tx, task });
            }
            tracing::info!("sender started");
            true
        }
        Ok(None) => false,
        Err(message) => {
            tracing::warn!("sender not started");
            let _ = app.emit("engine-error", message);
            true
        }
    }
}

pub async fn stop(app: &AppHandle) {
    let running = app
        .state::<AppState>()
        .running
        .lock()
        .ok()
        .and_then(|mut r| r.take());
    if let Some(running) = running {
        let _ = running.tx.send(Command::Shutdown).await;
        let _ = tokio::time::timeout(Duration::from_secs(45), running.task).await;
    }
}

pub fn shutdown(app: &AppHandle) {
    if let Some(tx) = app.state::<AppState>().sender() {
        let _ = tx.try_send(Command::Shutdown);
    }
    tracing::info!("app quitting");
}

pub fn toggle_pause(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let paused = match state.paused.lock() {
        Ok(mut p) => {
            *p = !*p;
            *p
        }
        Err(_) => false,
    };
    if let Some(tx) = state.sender() {
        let _ = tx.try_send(Command::SetPaused(paused));
    }
    paused
}

pub fn set_paused(app: &AppHandle, paused: bool) {
    let state = app.state::<AppState>();
    if let Ok(mut p) = state.paused.lock() {
        *p = paused;
    }
    if let Some(tx) = state.sender() {
        let _ = tx.try_send(Command::SetPaused(paused));
    }
}

pub fn current_status(state: &AppState) -> Result<(Status, chrono_tz::Tz), String> {
    let store = state.reader()?;
    let zone = settings::load(&store)
        .ok()
        .flatten()
        .map(|s| s.time_zone)
        .unwrap_or(scale_core::DEFAULT_TIME_ZONE);
    let status = status_of(&store, Utc::now()).map_err(|e| e.to_string())?;
    Ok((status, zone))
}

pub fn spawn_status_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            if let Ok((status, zone)) = current_status(&app.state::<AppState>()) {
                if let Some(icon) = app.tray_by_id(crate::TRAY_ID) {
                    let _ = icon.set_tooltip(Some(tray::tooltip(&status)));
                }
                let _ = app.emit("status", scale_shell::view::status(&status, zone));
            }
            tokio::time::sleep(STATUS_EVERY).await;
        }
    });
}

pub async fn update_now(app: &AppHandle) -> Result<String, String> {
    if let Ok((status, _)) = current_status(&app.state::<AppState>())
        && status.counts.pending > 0
    {
        return Ok("A atualização espera o envio dos tickets terminar.".into());
    }
    let updater = app.updater().map_err(|e| {
        tracing::warn!(error = %e, "updater unavailable");
        "Não foi possível verificar atualizações.".to_string()
    })?;
    let update = updater.check().await.map_err(|e| {
        tracing::warn!(error = %e, "update check failed");
        "Não foi possível verificar atualizações.".to_string()
    })?;
    let Some(update) = update else {
        return Ok("O aplicativo está atualizado.".into());
    };
    tracing::info!(version = %update.version, "update found");
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "update refused or failed");
            "A atualização falhou e não foi instalada.".to_string()
        })?;
    stop(app).await;
    app.restart();
}

pub fn spawn_update_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(UPDATE_FIRST_CHECK).await;
        loop {
            let _ = update_now(&app).await;
            tokio::time::sleep(UPDATE_EVERY).await;
        }
    });
}

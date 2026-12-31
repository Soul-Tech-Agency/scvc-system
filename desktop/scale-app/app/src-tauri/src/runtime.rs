use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use scale_core::api::HttpTicketApi;
use scale_core::engine::{
    CORRUPT_FAULT, Command, Engine, Fault, RemovalStatus, Status, removal_status_of, status_of,
};
use scale_core::lifecycle::{self, FileHealth};
use scale_core::store::{Store, StoreError};
use scale_secrets::{SecretKey, SecretStore};
use scale_shell::paths::AppPaths;
use scale_shell::settings;
use scale_shell::tray::{self, TrayState};
use scale_shell::view::{self, StatusView};
use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::image::Image;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::mpsc;

type Guard = Option<scale_shell::logging::WorkerGuard>;

pub const STATUS_EVERY: Duration = Duration::from_secs(3);
pub const UPDATE_FIRST_CHECK: Duration = Duration::from_secs(120);
pub const UPDATE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
pub const IDLE_INSTALL_EVERY: Duration = Duration::from_secs(60);
pub const QUIT_GRACE: Duration = Duration::from_secs(5);
pub const STOP_GRACE: Duration = Duration::from_secs(45);
pub const LOCAL_DB_ERROR: &str = "Erro no banco local do aplicativo.";
pub const MAINTENANCE_FIRST: Duration = Duration::from_secs(5 * 60);
pub const MAINTENANCE_EVERY: Duration = Duration::from_secs(60 * 60);
pub const BACKUP_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const HIDDEN_NOTICE_MARK: &str = "hidden-notice-shown";
const RECREATED_NOTICE: &str =
    "Balança: a base local foi recriada. Os tickets são lidos de novo da balança; nada se perde.";

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Pending {
    pub settings: bool,
    pub quit: bool,
}

struct Running {
    tx: mpsc::Sender<Command>,
    task: JoinHandle<()>,
    fault: Fault,
}

struct ReadyUpdate {
    update: Update,
    bytes: Vec<u8>,
}

pub struct TrayHandles {
    pub header: MenuItem<Wry>,
    pub pause: MenuItem<Wry>,
}

pub struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    pub fn take(flag: &'a AtomicBool) -> Option<Self> {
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

pub struct AppState {
    pub paths: AppPaths,
    pub secrets: Arc<dyn SecretStore>,
    pub testing: AtomicBool,
    pub saving: AtomicBool,
    running: Mutex<Option<Running>>,
    start_error: Mutex<Option<String>>,
    notified: Mutex<HashSet<String>>,
    tray_state: Mutex<Option<TrayState>>,
    ready_update: Mutex<Option<ReadyUpdate>>,
    update_error: Mutex<Option<String>>,
    downloading: AtomicBool,
    pub pending: Mutex<Pending>,
    _log_guard: Guard,
}

#[cfg(windows)]
fn secret_store() -> Arc<dyn SecretStore> {
    match scale_secrets::CredentialSecretStore::windows() {
        Ok(store) => Arc::new(store),
        Err(e) => {
            tracing::error!(error = %e, "credential manager unavailable");
            Arc::new(scale_secrets::UnavailableSecretStore)
        }
    }
}

#[cfg(not(windows))]
fn secret_store() -> Arc<dyn SecretStore> {
    Arc::new(scale_secrets::MemorySecretStore::new())
}

impl AppState {
    pub fn new(paths: AppPaths, log_guard: Guard) -> Self {
        AppState {
            paths,
            secrets: secret_store(),
            testing: AtomicBool::new(false),
            saving: AtomicBool::new(false),
            running: Mutex::new(None),
            start_error: Mutex::new(None),
            notified: Mutex::new(HashSet::new()),
            tray_state: Mutex::new(None),
            ready_update: Mutex::new(None),
            update_error: Mutex::new(None),
            downloading: AtomicBool::new(false),
            pending: Mutex::new(Pending::default()),
            _log_guard: log_guard,
        }
    }

    pub fn sender(&self) -> Option<mpsc::Sender<Command>> {
        self.running.lock().ok()?.as_ref().map(|r| r.tx.clone())
    }

    fn fault(&self) -> Option<String> {
        let running = self.running.lock().ok()?;
        let fault = running.as_ref()?.fault.lock().ok()?;
        fault.clone()
    }

    pub fn reader(&self) -> Result<Store, String> {
        Store::open_reader(&self.paths.database).map_err(|e| {
            tracing::error!(error = %e.code(), "local database unreadable");
            db_error(&e)
        })
    }

    pub fn writer(&self) -> Result<Store, String> {
        Store::open(&self.paths.database).map_err(|e| {
            tracing::error!(error = %e.code(), "local database failed to open");
            db_error(&e)
        })
    }
}

fn db_error(e: &StoreError) -> String {
    match e {
        StoreError::TooNew(_) => settings::DATA_TOO_NEW.to_string(),
        _ => LOCAL_DB_ERROR.to_string(),
    }
}

fn load_settings(state: &AppState) -> Option<settings::Settings> {
    match settings::load(&state.paths.settings) {
        Ok(saved) => saved,
        Err(e) => {
            tracing::error!(error = %e, "settings.json unreadable");
            None
        }
    }
}

fn build_engine(state: &AppState) -> Result<Option<Engine>, String> {
    let store = state.writer()?;
    let Some(settings) = load_settings(state) else {
        return Ok(None);
    };
    let key = match state.secrets.get(SecretKey::ApiKey) {
        Ok(Some(key)) => key,
        Ok(None) => return Err(settings::KEY_MISSING.into()),
        Err(e) => {
            tracing::error!(error = %e, "integration key unreadable");
            return Err(settings::CREDENTIALS_UNAVAILABLE.into());
        }
    };
    let password = state
        .secrets
        .get(SecretKey::SqlPassword)
        .map_err(|e| e.to_string())?;
    let api = HttpTicketApi::new(&settings.api_url, key).map_err(|e| e.to_string())?;
    let exact_weight_since =
        settings::exact_weight_since(&store, &state.paths.settings, &settings, Utc::now())
            .map_err(|e| {
                tracing::error!(error = %e, "start of the exact weight not saved");
                settings::save_failed_text(&e)
            })?;
    let source = scale_shell::sources::source_for(&settings, password, exact_weight_since)?;
    let data_dir = state.paths.data_dir.clone();
    Ok(Some(
        Engine::new(store, source, Box::new(api), settings.engine_config())
            .with_space_probe(Box::new(move || fs4::available_space(&data_dir).ok())),
    ))
}

fn recover_now(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    match lifecycle::recover(&state.paths.database, &state.paths.backup, Utc::now()) {
        Ok(r) => {
            tracing::warn!(from_backup = r.from_backup, "local database recreated");
            notify(app, RECREATED_NOTICE);
            true
        }
        Err(e) => {
            tracing::error!(error = %e.code(), "local database recovery failed");
            false
        }
    }
}

pub fn prepare_store(app: &AppHandle) {
    let state = app.state::<AppState>();
    let paths = &state.paths;
    let _ = scale_shell::logging::enforce_cap(&paths.logs, scale_shell::logging::MAX_TOTAL_BYTES);
    let corrupt = match lifecycle::check_file(&paths.database) {
        FileHealth::Corrupt => true,
        FileHealth::Missing => false,
        FileHealth::Ok => match Store::open(&paths.database) {
            Ok(store) => {
                if let Err(e) = settings::migrate_from_store(&paths.settings, &store) {
                    tracing::error!(error = %e, "setup not moved to settings.json");
                }
                false
            }
            Err(e) => e.is_corrupt(),
        },
    };
    if corrupt {
        tracing::error!("local database corrupt at start");
        recover_now(app);
    }
}

async fn recover_running(app: AppHandle) {
    let state = app.state::<AppState>();
    let Some(_busy) = Busy::take(&state.saving) else {
        return;
    };
    tracing::error!("local database corrupt: recreating");
    stop(&app, STOP_GRACE).await;
    recover_now(&app);
    start(&app);
    drop(_busy);
    push_status(&app);
}

fn backup_due(path: &std::path::Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_none_or(|age| age >= BACKUP_EVERY)
}

async fn maintain(app: &AppHandle) {
    let paths = app.state::<AppState>().paths.clone();
    if let Err(e) =
        scale_shell::logging::enforce_cap(&paths.logs, scale_shell::logging::MAX_TOTAL_BYTES)
    {
        tracing::warn!(error = %e, "log cap not applied");
    }
    if !backup_due(&paths.backup) {
        return;
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        let store = Store::open_reader(&paths.database)?;
        if !store.quick_check()? {
            return Ok(false);
        }
        store.backup_to(&paths.backup)?;
        Ok::<bool, StoreError>(true)
    })
    .await;
    match result {
        Ok(Ok(true)) => tracing::info!("daily backup written"),
        Ok(Ok(false)) => recover_running(app.clone()).await,
        Ok(Err(e)) if e.is_corrupt() => recover_running(app.clone()).await,
        Ok(Err(e)) => tracing::error!(error = %e.code(), "daily backup failed"),
        Err(e) => tracing::error!(error = %e, "daily backup task failed"),
    }
}

pub fn spawn_maintenance_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(MAINTENANCE_FIRST).await;
        loop {
            maintain(&app).await;
            tokio::time::sleep(MAINTENANCE_EVERY).await;
        }
    });
}

pub fn start(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    if state.running.lock().map(|r| r.is_some()).unwrap_or(true) {
        tracing::warn!("sender already running; not started twice");
        return true;
    }
    if lifecycle::check_file(&state.paths.database) == FileHealth::Corrupt {
        tracing::error!("local database corrupt at sender start");
        recover_now(app);
    }
    let result = build_engine(&state);
    let (configured, error) = match result {
        Ok(Some(engine)) => {
            let (tx, rx) = mpsc::channel(32);
            let fault = engine.fault();
            let task = tauri::async_runtime::spawn(engine.run(rx));
            if let Ok(mut running) = state.running.lock() {
                *running = Some(Running { tx, task, fault });
            }
            tracing::info!("sender started");
            (true, None)
        }
        Ok(None) => (false, None),
        Err(message) => {
            tracing::warn!("sender not started");
            (true, Some(message))
        }
    };
    if let Ok(mut slot) = state.start_error.lock() {
        *slot = error;
    }
    configured
}

pub async fn stop(app: &AppHandle, grace: Duration) {
    let running = app
        .state::<AppState>()
        .running
        .lock()
        .ok()
        .and_then(|mut r| r.take());
    if let Some(running) = running {
        let _ = running.tx.send(Command::Shutdown).await;
        let task = running.task;
        let abort = task.inner().abort_handle();
        if tokio::time::timeout(grace, task).await.is_err() {
            tracing::warn!("sender did not stop in time; aborted");
            abort.abort();
            while !abort.is_finished() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }
}

pub async fn quit(app: &AppHandle) {
    tracing::info!("app quitting");
    stop(app, QUIT_GRACE).await;
    app.exit(0);
}

pub fn send(app: &AppHandle, command: Command) -> bool {
    match app.state::<AppState>().sender() {
        Some(tx) => tx.try_send(command).is_ok(),
        None => false,
    }
}

pub fn is_paused(state: &AppState) -> bool {
    state
        .reader()
        .ok()
        .and_then(|s| s.manual_pause().ok())
        .unwrap_or(false)
}

pub fn set_paused(app: &AppHandle, paused: bool) -> bool {
    send(app, Command::SetPaused(paused))
}

pub fn toggle_pause(app: &AppHandle) {
    let paused = is_paused(&app.state::<AppState>());
    set_paused(app, !paused);
}

pub struct Snapshot {
    pub status: Status,
    pub removal: RemovalStatus,
    pub configured: bool,
    pub zone: chrono_tz::Tz,
}

pub fn snapshot(state: &AppState) -> Result<Snapshot, String> {
    let store = state.reader()?;
    let saved = load_settings(state);
    let status = status_of(&store, Utc::now()).map_err(|e| {
        tracing::error!(error = %e.code(), "status unreadable");
        LOCAL_DB_ERROR.to_string()
    })?;
    let removal = removal_status_of(&store).map_err(|e| {
        tracing::error!(error = %e.code(), "removal status unreadable");
        LOCAL_DB_ERROR.to_string()
    })?;
    Ok(Snapshot {
        status,
        removal,
        configured: saved.is_some(),
        zone: saved.map_or(scale_core::DEFAULT_TIME_ZONE, |s| s.time_zone),
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct AppStatus {
    #[serde(flatten)]
    pub view: StatusView,
    pub version: &'static str,
    pub update_ready: Option<String>,
    pub update_error: Option<String>,
    pub quit_text: String,
}

pub fn app_status(state: &AppState) -> Result<AppStatus, String> {
    let snap = snapshot(state)?;
    let start_error = state.start_error.lock().ok().and_then(|e| e.clone());
    let fault = state.fault();
    let view = view::status(
        &snap.status,
        snap.configured,
        start_error.as_deref(),
        fault.as_deref(),
        snap.zone,
        Utc::now(),
    );
    let view = view::with_removal(view, &snap.removal);
    Ok(AppStatus {
        quit_text: tray::quit_text(snap.status.counts.pending),
        view,
        version: env!("CARGO_PKG_VERSION"),
        update_ready: state
            .ready_update
            .lock()
            .ok()
            .and_then(|u| u.as_ref().map(|r| r.update.version.clone())),
        update_error: state.update_error.lock().ok().and_then(|e| e.clone()),
    })
}

fn refresh_tray(app: &AppHandle, state: &AppState) -> Option<AppStatus> {
    if state.fault().as_deref() == Some(CORRUPT_FAULT) {
        tauri::async_runtime::spawn(recover_running(app.clone()));
    }
    let status = app_status(state).ok()?;
    let snap = snapshot(state).ok()?;
    let start_error = state.start_error.lock().ok().and_then(|e| e.clone());
    let fault = state.fault();
    let health = view::health(
        &snap.status,
        snap.configured,
        start_error.as_deref(),
        fault.as_deref(),
    );
    if let Some(icon) = app.tray_by_id(crate::TRAY_ID) {
        let _ = icon.set_tooltip(Some(tray::tooltip(&health, snap.zone)));
        let changed = state
            .tray_state
            .lock()
            .map(|mut last| last.replace(status.view.tray) != Some(status.view.tray))
            .unwrap_or(true);
        if changed {
            let image = Image::new_owned(
                scale_shell::icon::rgba(status.view.tray),
                scale_shell::icon::SIZE,
                scale_shell::icon::SIZE,
            );
            let _ = icon.set_icon(Some(image));
        }
    }
    if let Some(handles) = app.try_state::<TrayHandles>() {
        let _ = handles.header.set_text(&status.view.header);
        let _ = handles.pause.set_text(if status.view.paused {
            tray::MENU_RESUME
        } else {
            tray::MENU_PAUSE
        });
        let _ = handles.pause.set_enabled(status.view.configured);
    }
    if let Some((cause, text)) = tray::stop_notice(&health) {
        let first = state
            .notified
            .lock()
            .map(|mut seen| seen.insert(cause))
            .unwrap_or(false);
        if first {
            notify(app, &text);
        }
    }
    Some(status)
}

pub fn notify(app: &AppHandle, body: &str) {
    if let Err(e) = app
        .notification()
        .builder()
        .title("SCVC Balança")
        .body(body)
        .show()
    {
        tracing::warn!(error = %e, "notification not shown");
    }
}

pub fn hidden_notice_once(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mark = state.paths.data_dir.join(HIDDEN_NOTICE_MARK);
    if mark.exists() {
        return;
    }
    notify(app, tray::HIDDEN_NOTICE);
    if let Err(e) = std::fs::write(&mark, b"1") {
        tracing::warn!(error = %e, "hidden notice mark not written");
    }
}

pub fn push_status(app: &AppHandle) {
    if let Some(status) = refresh_tray(app, &app.state::<AppState>()) {
        let _ = app.emit("status", status);
    }
}

pub fn spawn_status_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            push_status(&app);
            tokio::time::sleep(STATUS_EVERY).await;
        }
    });
}

const CHECK_FAILED: &str = "Não foi possível verificar agora. Tente de novo mais tarde.";

fn set_update_error(app: &AppHandle, text: Option<String>) {
    if let Ok(mut slot) = app.state::<AppState>().update_error.lock() {
        *slot = text;
    }
}

async fn download(app: &AppHandle, update: Update) {
    let version = update.version.clone();
    match update.download(|_, _| {}, || {}).await {
        Ok(bytes) => {
            tracing::info!(version = %version, "update downloaded");
            if let Ok(mut slot) = app.state::<AppState>().ready_update.lock() {
                *slot = Some(ReadyUpdate { update, bytes });
            }
            set_update_error(app, None);
        }
        Err(e) => {
            tracing::error!(error = %e, "update download refused or failed");
            set_update_error(
                app,
                Some(format!(
                    "Não foi possível instalar a atualização. O aplicativo continua na versão {}.",
                    env!("CARGO_PKG_VERSION")
                )),
            );
        }
    }
    push_status(app);
}

const DOWNLOADING: &str = "A nova versão está sendo baixada.";

pub async fn check_update(app: &AppHandle) -> String {
    if app.state::<AppState>().downloading.load(Ordering::Acquire) {
        return DOWNLOADING.into();
    }
    if let Some(version) = app
        .state::<AppState>()
        .ready_update
        .lock()
        .ok()
        .and_then(|u| u.as_ref().map(|r| r.update.version.clone()))
    {
        return format!("Nova versão {version} encontrada.");
    }
    let updater = match app.updater() {
        Ok(updater) => updater,
        Err(e) => {
            tracing::warn!(error = %e, "updater unavailable");
            return CHECK_FAILED.into();
        }
    };
    match updater.check().await {
        Ok(None) => "Você está na versão mais recente.".into(),
        Ok(Some(update)) => {
            let version = update.version.clone();
            let state = app.state::<AppState>();
            if state
                .downloading
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return DOWNLOADING.into();
            }
            tracing::info!(version = %version, "update found");
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                download(&handle, update).await;
                handle
                    .state::<AppState>()
                    .downloading
                    .store(false, Ordering::Release);
            });
            format!("Nova versão {version} encontrada.")
        }
        Err(e) => {
            tracing::warn!(error = %e, "update check failed");
            CHECK_FAILED.into()
        }
    }
}

pub async fn install_ready(app: &AppHandle) {
    let ready = app
        .state::<AppState>()
        .ready_update
        .lock()
        .ok()
        .and_then(|mut u| u.take());
    let Some(ready) = ready else {
        return;
    };
    tracing::info!(version = %ready.update.version, "installing update");
    stop(app, STOP_GRACE).await;
    match ready.update.install(ready.bytes) {
        Ok(()) => app.restart(),
        Err(e) => {
            tracing::error!(error = %e, "update refused or failed");
            set_update_error(
                app,
                Some(format!(
                    "Não foi possível instalar a atualização. O aplicativo continua na versão {}.",
                    env!("CARGO_PKG_VERSION")
                )),
            );
            start(app);
            push_status(app);
        }
    }
}

fn queue_idle(app: &AppHandle) -> bool {
    snapshot(&app.state::<AppState>())
        .map(|s| s.status.counts.pending == 0)
        .unwrap_or(false)
}

pub fn spawn_update_loop(app: AppHandle) {
    let checker = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(UPDATE_FIRST_CHECK).await;
        loop {
            let _ = check_update(&checker).await;
            tokio::time::sleep(UPDATE_EVERY).await;
        }
    });
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(IDLE_INSTALL_EVERY).await;
            let ready = app
                .state::<AppState>()
                .ready_update
                .lock()
                .map(|u| u.is_some())
                .unwrap_or(false);
            if ready && queue_idle(&app) {
                install_ready(&app).await;
            }
        }
    });
}

use std::path::Path;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use rust_decimal::Decimal;
use scale_core::StartPoint;
use scale_core::engine::{DEFAULT_WINDOW_DAYS, EngineConfig};
use scale_core::store::{Store, StoreError};
use scale_secrets::{Secret, SecretError, SecretKey, SecretStore};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::sources;

pub const SETUP_KEY: &str = "setup";
pub const WINDOW_DAYS_MAX: i64 = 90;
pub const BULK_WARNING_DAYS: i64 = 30;
/// AC-18a: the tolerance of the final weight check is a setting (PROVISIONAL bounds).
pub const FINAL_WEIGHT_TOLERANCE_MAX_KG: i64 = 100;
pub const FINAL_WEIGHT_TOLERANCE_ERROR: &str = "Digite de 0 a 100 kg, com até 3 casas decimais.";

pub fn default_final_weight_tolerance() -> Decimal {
    scale_source_bj::schema::FINAL_TOTAL_TOLERANCE_KG.into()
}

/// "0,5" or "0.5" kg: 0 to 100, at most 3 decimal places.
pub fn parse_final_weight_tolerance(value: &str) -> Option<Decimal> {
    let v = value.trim().replace(',', ".");
    if !v.starts_with(|c: char| c.is_ascii_digit())
        || v.ends_with('.')
        || !v.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    v.parse::<Decimal>()
        .ok()
        .filter(|d| d.scale() <= 3)
        .filter(|d| *d >= Decimal::ZERO && *d <= Decimal::from(FINAL_WEIGHT_TOLERANCE_MAX_KG))
        .map(|d| d.normalize())
}

/// The settings file is outside the app's control: a value out of the setup's rules (text that
/// is not a number, negative, above 100 kg, more than 3 places) reads as the default, never fails the file.
fn saved_final_weight_tolerance<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Decimal, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let text = match &value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    Ok(parse_final_weight_tolerance(&text).unwrap_or_else(|| {
        tracing::warn!("final weight tolerance out of range in settings; using the default");
        default_final_weight_tolerance()
    }))
}

pub fn format_final_weight_tolerance(value: Decimal) -> String {
    value.normalize().to_string().replace('.', ",")
}
pub const CONFIRM_SOURCE_CHANGE: &str =
    "Mudar a balança ou o banco muda quais tickets são enviados. Continuar?";
pub const CONFIRM_START_TEXT: &str = "O aplicativo vai enviar ao sistema todos os tickets finalizados desde essa data, do mais antigo para o mais novo. Eles entram no estoque e isso não se desfaz por aqui. Antes de continuar, confirme que o fluxo antigo (n8n) está desligado.";
pub const KEY_MISSING: &str = "Configuração inválida: informe a chave de novo.";
pub const CREDENTIALS_UNAVAILABLE: &str = "O Gerenciador de Credenciais do Windows não respondeu. Reinicie o computador; se continuar, chame o suporte.";
pub const CONFIRM_OVERWRITE: &str =
    "As configurações salvas neste computador não puderam ser lidas. Salvar estas no lugar delas?";
pub const DATA_TOO_NEW: &str =
    "Esta versão é mais antiga que os dados deste computador. Instale a versão mais recente.";
pub const QUEUE_NOT_EMPTY: &str =
    "Há tickets aguardando envio. Espere o envio terminar antes de mudar a balança ou o banco.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DbAuth {
    Windows,
    Sql,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSettings {
    pub host: String,
    pub instance: Option<String>,
    pub port: Option<u16>,
    pub database: String,
    pub auth: DbAuth,
    pub user: Option<String>,
}

impl SourceSettings {
    fn same_place(&self, other: &SourceSettings) -> bool {
        let norm = |s: &str| s.trim().to_lowercase();
        norm(&self.host) == norm(&other.host)
            && self.instance.as_deref().map(norm) == other.instance.as_deref().map(norm)
            && self.port == other.port
            && norm(&self.database) == norm(&other.database)
    }

    pub fn server(&self) -> String {
        let mut out = self.host.clone();
        if let Some(instance) = &self.instance {
            out.push('\\');
            out.push_str(instance);
        }
        if let Some(port) = self.port {
            out.push(',');
            out.push_str(&port.to_string());
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub api_url: String,
    pub scale_id: Uuid,
    pub brand: String,
    pub source: SourceSettings,
    pub start_date: NaiveDate,
    pub time_zone: Tz,
    pub window_days: i64,
    #[serde(
        default = "default_final_weight_tolerance",
        deserialize_with = "saved_final_weight_tolerance"
    )]
    pub final_weight_tolerance_kg: Decimal,
}

impl Settings {
    pub fn start(&self) -> StartPoint {
        StartPoint::new(self.start_date, self.time_zone)
    }

    pub fn engine_config(&self) -> EngineConfig {
        let mut config = EngineConfig::new(self.scale_id, self.start());
        config.window_days = self.window_days;
        config
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct FormSecret(Zeroizing<String>);

impl FormSecret {
    pub fn text(&self) -> &str {
        &self.0
    }
}

impl From<&str> for FormSecret {
    fn from(value: &str) -> Self {
        FormSecret(Zeroizing::new(value.to_string()))
    }
}

impl std::fmt::Debug for FormSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FormSecret(***)")
    }
}

impl<'de> Deserialize<'de> for FormSecret {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|s| FormSecret(Zeroizing::new(s)))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SetupForm {
    pub api_url: String,
    pub api_key: Option<FormSecret>,
    pub scale_id: String,
    pub brand: String,
    pub db_server: String,
    pub db_name: String,
    pub db_auth: Option<DbAuth>,
    pub db_user: Option<String>,
    pub db_password: Option<FormSecret>,
    pub start_date: String,
    pub time_zone: Option<String>,
    pub window_days: Option<String>,
    pub final_weight_tolerance_kg: Option<String>,
    pub confirmed_source_change: bool,
    pub confirmed_start: bool,
    pub confirmed_overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    pub field: &'static str,
    pub message: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confirm {
    SourceChange,
    Start,
    Overwrite,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SaveResult {
    Saved {
        first_run: bool,
        source_changed: bool,
    },
    NeedsConfirmation {
        confirm: Confirm,
        title: String,
        message: &'static str,
    },
    Refused {
        message: &'static str,
    },
    Invalid {
        errors: Vec<FieldError>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error("saved setup unreadable: {0}")]
    Corrupt(String),
    #[error("settings file: {0}")]
    Io(std::io::ErrorKind),
}

impl SettingsError {
    pub fn reason(&self) -> &'static str {
        match self {
            SettingsError::Secret(_) => "o Gerenciador de Credenciais do Windows não respondeu",
            SettingsError::Store(_) | SettingsError::Corrupt(_) => {
                "o banco local do aplicativo não respondeu"
            }
            SettingsError::Io(_) => "a pasta de dados do aplicativo não aceitou a gravação",
        }
    }
}

pub fn read_failed_text(error: &SettingsError) -> String {
    format!(
        "Não foi possível ler as configurações: {}. Tente de novo.",
        error.reason()
    )
}

pub fn save_failed_text(error: &SettingsError) -> String {
    format!(
        "Não foi possível salvar as configurações: {}. Tente de novo.",
        error.reason()
    )
}

pub fn load(path: &Path) -> Result<Option<Settings>, SettingsError> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SettingsError::Io(e.kind())),
    };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|e| SettingsError::Corrupt(e.to_string()))
}

pub fn write(path: &Path, settings: &Settings) -> Result<(), SettingsError> {
    let raw = serde_json::to_string_pretty(settings)
        .map_err(|e| SettingsError::Corrupt(e.to_string()))?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| SettingsError::Io(e.kind()))?;
    }
    let io = |e: std::io::Error| SettingsError::Io(e.kind());
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp).map_err(io)?;
        file.write_all(raw.as_bytes()).map_err(io)?;
        file.sync_all().map_err(io)?;
    }
    std::fs::rename(&tmp, path).map_err(io)
}

pub fn migrate_from_store(path: &Path, store: &Store) -> Result<bool, SettingsError> {
    if path.exists() {
        return Ok(false);
    }
    let Some(raw) = store.setting(SETUP_KEY)? else {
        return Ok(false);
    };
    let settings: Settings =
        serde_json::from_str(&raw).map_err(|e| SettingsError::Corrupt(e.to_string()))?;
    write(path, &settings)?;
    store.delete_setting(SETUP_KEY)?;
    tracing::info!("setup moved to settings.json");
    Ok(true)
}

fn filled(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

pub fn typed_key(form: &SetupForm) -> Option<&str> {
    form.api_key
        .as_ref()
        .map(FormSecret::text)
        .filter(|k| !k.is_empty())
}

pub fn typed_password(form: &SetupForm) -> Option<&str> {
    form.db_password
        .as_ref()
        .map(FormSecret::text)
        .filter(|p| !p.is_empty())
}

pub fn format_date(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

pub fn parse_date(value: &str) -> Option<NaiveDate> {
    let value = value.trim();
    NaiveDate::parse_from_str(value, "%d/%m/%Y")
        .or_else(|_| NaiveDate::parse_from_str(value, "%Y-%m-%d"))
        .ok()
}

pub fn parse_server(value: &str) -> Option<(String, Option<String>, Option<u16>)> {
    let value = value.trim();
    let (rest, port) = match value.rsplit_once(',') {
        Some((rest, port)) => match port.trim().parse::<u16>() {
            Ok(p) if p > 0 => (rest.trim(), Some(p)),
            _ => return None,
        },
        None => (value, None),
    };
    let (host, instance) = match rest.split_once('\\') {
        Some((host, instance)) => {
            let instance = instance.trim();
            if instance.is_empty() || instance.contains('\\') {
                return None;
            }
            (host.trim(), Some(instance.to_string()))
        }
        None => (rest, None),
    };
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    Some((host.to_string(), instance, port))
}

pub fn earliest_start() -> NaiveDate {
    NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date")
}

pub fn parse(
    form: &SetupForm,
    today: NaiveDate,
    has_key: bool,
    has_password: bool,
    locked_start: Option<NaiveDate>,
) -> Result<Settings, Vec<FieldError>> {
    let mut errors = vec![];
    let mut err = |field, message| errors.push(FieldError { field, message });

    let api_url = form.api_url.trim().trim_end_matches('/').to_string();
    if api_url.is_empty() {
        err("api_url", "Informe o endereço do sistema.");
    } else {
        match scale_core::api::parse_base_url(&api_url) {
            Ok(_) => {}
            Err(scale_core::api::ApiConfigError::Credentials) => {
                err("api_url", "O endereço não pode ter usuário ou senha.")
            }
            Err(_) => err("api_url", "O endereço deve começar com https://."),
        }
    }
    if typed_key(form).is_none() && !has_key {
        err("api_key", "Informe a chave de integração.");
    }
    if let Some(key) = typed_key(form)
        && scale_secrets::validate(SecretKey::ApiKey, &Secret::new(key)).is_err()
    {
        err("api_key", "Cole a chave inteira, como o sistema mostrou.");
    }
    let scale_id = Uuid::parse_str(form.scale_id.trim());
    if form.scale_id.trim().is_empty() {
        err("scale_id", "Informe o identificador da balança.");
    } else if scale_id.is_err() {
        err(
            "scale_id",
            "O identificador tem o formato 00000000-0000-0000-0000-000000000000.",
        );
    }
    let brand = if form.brand.trim().is_empty() {
        sources::DEFAULT_BRAND.to_string()
    } else {
        form.brand.trim().to_lowercase()
    };
    if !sources::known(&brand) {
        err(
            "brand",
            "Este programa de balança não é aceito nesta versão.",
        );
    }
    let server = parse_server(&form.db_server);
    if form.db_server.trim().is_empty() {
        err("db_server", "Informe o servidor do banco de dados.");
    } else if server.is_none() {
        err(
            "db_server",
            "Digite o servidor como localhost\\SQLEXPRESS ou servidor,1433.",
        );
    }
    if form.db_name.trim().is_empty() {
        err("db_name", "Informe o nome do banco de dados.");
    }
    let auth = form.db_auth.unwrap_or(DbAuth::Sql);
    if auth == DbAuth::Sql {
        if filled(&form.db_user).is_none() {
            err("db_user", "Informe o usuário do banco.");
        }
        if typed_password(form).is_none() && !has_password {
            err("db_password", "Informe a senha do banco.");
        }
    }
    let start_date = match locked_start {
        Some(date) => Some(date),
        None if form.start_date.trim().is_empty() => {
            err("start_date", "Escolha a data inicial.");
            None
        }
        None => match parse_date(&form.start_date) {
            None => {
                err("start_date", "Digite uma data válida, como 01/10/2026.");
                None
            }
            Some(d) if d > today => {
                err("start_date", "A data não pode ser no futuro.");
                None
            }
            Some(d) if d < earliest_start() => {
                err("start_date", "Digite uma data válida.");
                None
            }
            Some(d) => Some(d),
        },
    };
    let time_zone = match filled(&form.time_zone) {
        None => Ok(scale_core::DEFAULT_TIME_ZONE),
        Some(z) => z.parse::<Tz>(),
    };
    if time_zone.is_err() {
        err("time_zone", "Fuso horário inválido.");
    }
    let window_days = match filled(&form.window_days) {
        None => Some(DEFAULT_WINDOW_DAYS),
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|d| (1..=WINDOW_DAYS_MAX).contains(d)),
    };
    if window_days.is_none() {
        err("window_days", "Digite de 1 a 90 dias.");
    }
    let final_weight_tolerance_kg = match filled(&form.final_weight_tolerance_kg) {
        None => Some(default_final_weight_tolerance()),
        Some(v) => parse_final_weight_tolerance(v),
    };
    if final_weight_tolerance_kg.is_none() {
        err("final_weight_tolerance_kg", FINAL_WEIGHT_TOLERANCE_ERROR);
    }

    if !errors.is_empty() {
        return Err(errors);
    }
    let (host, instance, port) = server.expect("checked");
    Ok(Settings {
        api_url,
        scale_id: scale_id.expect("checked"),
        brand,
        source: SourceSettings {
            host,
            instance,
            port,
            database: form.db_name.trim().to_string(),
            auth,
            user: if auth == DbAuth::Sql {
                filled(&form.db_user).map(String::from)
            } else {
                None
            },
        },
        start_date: start_date.expect("checked"),
        time_zone: time_zone.expect("checked"),
        window_days: window_days.expect("checked"),
        final_weight_tolerance_kg: final_weight_tolerance_kg.expect("checked"),
    })
}

pub fn parse_for_test(
    form: &SetupForm,
    today: NaiveDate,
    has_key: bool,
    has_password: bool,
) -> Result<Settings, Vec<FieldError>> {
    parse(form, today, has_key, has_password, Some(today))
}

struct SecretChange {
    key: SecretKey,
    new: Option<Secret>,
    old: Option<Secret>,
}

fn apply_secrets(secrets: &dyn SecretStore, changes: &[SecretChange]) -> Result<(), SecretError> {
    for (done, change) in changes.iter().enumerate() {
        let result = match &change.new {
            Some(value) => secrets.set(change.key, value),
            None => secrets.delete(change.key),
        };
        if let Err(e) = result {
            restore_secrets(secrets, &changes[..done]);
            return Err(e);
        }
    }
    Ok(())
}

fn restore_secrets(secrets: &dyn SecretStore, changes: &[SecretChange]) {
    for change in changes {
        let result = match &change.old {
            Some(value) => secrets.set(change.key, value),
            None => secrets.delete(change.key),
        };
        if let Err(e) = result {
            tracing::error!(error = %e, "secret not restored");
        }
    }
}

pub struct Plan {
    settings: Settings,
    source_changed: bool,
    first_run: bool,
}

pub enum Checked {
    Ready(Plan),
    Answer(SaveResult),
}

pub fn check(
    store: &Store,
    path: &Path,
    secrets: &dyn SecretStore,
    form: &SetupForm,
    today: NaiveDate,
) -> Result<Checked, SettingsError> {
    let has_key = secrets.has(SecretKey::ApiKey)?;
    let has_password = secrets.has(SecretKey::SqlPassword)?;
    let previous = match load(path) {
        Ok(previous) => previous,
        Err(e) => {
            tracing::warn!(error = %e, "settings.json unreadable at save");
            if !form.confirmed_overwrite {
                return Ok(Checked::Answer(SaveResult::NeedsConfirmation {
                    confirm: Confirm::Overwrite,
                    title: CONFIRM_OVERWRITE.to_string(),
                    message: "",
                }));
            }
            None
        }
    };
    let settings = match parse(
        form,
        today,
        has_key,
        has_password,
        previous.as_ref().map(|p| p.start_date),
    ) {
        Ok(s) => s,
        Err(errors) => return Ok(Checked::Answer(SaveResult::Invalid { errors })),
    };
    let source_changed = previous.as_ref().is_some_and(|p| {
        p.scale_id != settings.scale_id
            || p.brand != settings.brand
            || !p.source.same_place(&settings.source)
    });
    if source_changed {
        if store.open_work()? > 0 {
            return Ok(Checked::Answer(SaveResult::Refused {
                message: QUEUE_NOT_EMPTY,
            }));
        }
        if !form.confirmed_source_change {
            return Ok(Checked::Answer(SaveResult::NeedsConfirmation {
                confirm: Confirm::SourceChange,
                title: CONFIRM_SOURCE_CHANGE.to_string(),
                message: "",
            }));
        }
    }
    let first_run = previous.is_none();
    if first_run && !form.confirmed_start {
        return Ok(Checked::Answer(SaveResult::NeedsConfirmation {
            confirm: Confirm::Start,
            title: format!(
                "Começar a enviar os tickets desde {}?",
                format_date(settings.start_date)
            ),
            message: CONFIRM_START_TEXT,
        }));
    }
    Ok(Checked::Ready(Plan {
        settings,
        source_changed,
        first_run,
    }))
}

pub fn save(
    store: &mut Store,
    path: &Path,
    secrets: &dyn SecretStore,
    form: &SetupForm,
    today: NaiveDate,
) -> Result<SaveResult, SettingsError> {
    match check(store, path, secrets, form, today)? {
        Checked::Answer(answer) => Ok(answer),
        Checked::Ready(plan) => apply(store, path, secrets, form, plan),
    }
}

pub fn apply(
    store: &mut Store,
    path: &Path,
    secrets: &dyn SecretStore,
    form: &SetupForm,
    plan: Plan,
) -> Result<SaveResult, SettingsError> {
    let Plan {
        settings,
        source_changed,
        first_run,
    } = plan;

    let mut changes = vec![];
    if let Some(key) = typed_key(form) {
        changes.push(SecretChange {
            key: SecretKey::ApiKey,
            new: Some(Secret::new(key)),
            old: secrets.get(SecretKey::ApiKey)?,
        });
    }
    match settings.source.auth {
        DbAuth::Sql => {
            if let Some(pw) = typed_password(form) {
                changes.push(SecretChange {
                    key: SecretKey::SqlPassword,
                    new: Some(Secret::new(pw)),
                    old: secrets.get(SecretKey::SqlPassword)?,
                });
            }
        }
        DbAuth::Windows if secrets.has(SecretKey::SqlPassword)? => changes.push(SecretChange {
            key: SecretKey::SqlPassword,
            new: None,
            old: secrets.get(SecretKey::SqlPassword)?,
        }),
        DbAuth::Windows => {}
    }
    apply_secrets(secrets, &changes)?;

    let written = (|| {
        if source_changed {
            store.reset_source()?;
        }
        store.set_pause(None, None, 0)?;
        write(path, &settings)?;
        Ok::<(), SettingsError>(())
    })();
    if let Err(e) = written {
        restore_secrets(secrets, &changes);
        return Err(e);
    }
    tracing::info!(first_run, source_changed, "setup saved");
    Ok(SaveResult::Saved {
        first_run,
        source_changed,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetupView {
    pub configured: bool,
    pub api_url: String,
    pub key_saved: bool,
    pub scale_id: String,
    pub brand: String,
    pub db_server: String,
    pub db_name: String,
    pub db_auth: DbAuth,
    pub db_user: Option<String>,
    pub password_saved: bool,
    pub start_date: Option<String>,
    pub start_locked: bool,
    pub time_zone: String,
    pub window_days: i64,
    pub final_weight_tolerance_kg: String,
    pub today: String,
    pub bulk_warning_before: String,
}

fn draft(path: &Path) -> SetupView {
    let value: serde_json::Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let text = |v: &serde_json::Value| v.as_str().map(str::to_string);
    let source = &value["source"];
    let mut server = text(&source["host"]).unwrap_or_default();
    if let Some(instance) = text(&source["instance"]) {
        server = format!("{server}\\{instance}");
    }
    if let Some(port) = source["port"].as_u64() {
        server = format!("{server},{port}");
    }
    SetupView {
        configured: false,
        api_url: text(&value["api_url"]).unwrap_or_default(),
        key_saved: false,
        scale_id: text(&value["scale_id"]).unwrap_or_default(),
        brand: text(&value["brand"]).unwrap_or_else(|| sources::DEFAULT_BRAND.into()),
        db_server: server,
        db_name: text(&source["database"]).unwrap_or_default(),
        db_auth: if text(&source["auth"]).as_deref() == Some("windows") {
            DbAuth::Windows
        } else {
            DbAuth::Sql
        },
        db_user: text(&source["user"]),
        password_saved: false,
        start_date: text(&value["start_date"])
            .and_then(|d| parse_date(&d))
            .map(format_date),
        start_locked: false,
        time_zone: text(&value["time_zone"])
            .unwrap_or_else(|| scale_core::DEFAULT_TIME_ZONE.name().to_string()),
        window_days: value["window_days"].as_i64().unwrap_or(DEFAULT_WINDOW_DAYS),
        final_weight_tolerance_kg: format_final_weight_tolerance(
            value["final_weight_tolerance_kg"]
                .as_str()
                .and_then(parse_final_weight_tolerance)
                .unwrap_or_else(default_final_weight_tolerance),
        ),
        today: String::new(),
        bulk_warning_before: String::new(),
    }
}

pub fn view(
    path: &Path,
    secrets: &dyn SecretStore,
    now: DateTime<Utc>,
) -> Result<SetupView, SettingsError> {
    let key_saved = secrets.has(SecretKey::ApiKey)?;
    let password_saved = secrets.has(SecretKey::SqlPassword)?;
    let saved = match load(path) {
        Ok(saved) => saved,
        Err(e) => {
            tracing::warn!(error = %e, "settings.json unreadable; showing what could be read");
            let today = now
                .with_timezone(&scale_core::DEFAULT_TIME_ZONE)
                .date_naive();
            return Ok(SetupView {
                key_saved,
                password_saved,
                today: format_date(today),
                bulk_warning_before: format_date(today - chrono::Duration::days(BULK_WARNING_DAYS)),
                ..draft(path)
            });
        }
    };
    let zone = saved
        .as_ref()
        .map_or(scale_core::DEFAULT_TIME_ZONE, |s| s.time_zone);
    let today = now.with_timezone(&zone).date_naive();
    let bulk = today - chrono::Duration::days(BULK_WARNING_DAYS);
    Ok(match saved {
        Some(s) => SetupView {
            configured: true,
            api_url: s.api_url,
            key_saved,
            scale_id: s.scale_id.to_string(),
            brand: s.brand,
            db_server: s.source.server(),
            db_name: s.source.database,
            db_auth: s.source.auth,
            db_user: s.source.user,
            password_saved,
            start_date: Some(format_date(s.start_date)),
            start_locked: true,
            time_zone: s.time_zone.name().to_string(),
            window_days: s.window_days,
            final_weight_tolerance_kg: format_final_weight_tolerance(s.final_weight_tolerance_kg),
            today: format_date(today),
            bulk_warning_before: format_date(bulk),
        },
        None => SetupView {
            configured: false,
            api_url: String::new(),
            key_saved,
            scale_id: String::new(),
            brand: sources::DEFAULT_BRAND.into(),
            db_server: String::new(),
            db_name: String::new(),
            db_auth: DbAuth::Sql,
            db_user: None,
            password_saved,
            start_date: None,
            start_locked: false,
            time_zone: scale_core::DEFAULT_TIME_ZONE.name().to_string(),
            window_days: DEFAULT_WINDOW_DAYS,
            final_weight_tolerance_kg: format_final_weight_tolerance(
                default_final_weight_tolerance(),
            ),
            today: format_date(today),
            bulk_warning_before: format_date(bulk),
        },
    })
}

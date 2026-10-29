use chrono::NaiveDate;
use chrono_tz::Tz;
use scale_core::StartPoint;
use scale_core::engine::{DEFAULT_WINDOW_DAYS, EngineConfig};
use scale_core::store::{Store, StoreError};
use scale_secrets::{Secret, SecretError, SecretKey, SecretStore};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const SETUP_KEY: &str = "setup";
pub const CONFIRM_SOURCE_CHANGE: &str =
    "Mudar a balança ou o banco muda quais tickets são enviados. Continuar?";
pub const CONFIRM_SAVE_FAILING: &str =
    "Salvar mesmo assim? O envio não vai funcionar até as conexões responderem.";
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupForm {
    pub api_url: String,
    pub api_key: Option<String>,
    pub scale_id: String,
    pub brand: String,
    pub db_host: String,
    pub db_instance: Option<String>,
    pub db_port: Option<String>,
    pub db_name: String,
    pub db_auth: Option<DbAuth>,
    pub db_user: Option<String>,
    pub db_password: Option<String>,
    pub start_date: String,
    pub time_zone: Option<String>,
    pub window_days: Option<i64>,
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    pub field: &'static str,
    pub message: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SaveResult {
    Saved {
        source_changed: bool,
        backlog_restarted: bool,
    },
    NeedsConfirmation {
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
}

pub fn load(store: &Store) -> Result<Option<Settings>, SettingsError> {
    store
        .setting(SETUP_KEY)?
        .map(|raw| serde_json::from_str(&raw).map_err(|e| SettingsError::Corrupt(e.to_string())))
        .transpose()
}

fn filled(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

pub fn parse(
    form: &SetupForm,
    today: NaiveDate,
    has_key: bool,
    has_password: bool,
) -> Result<Settings, Vec<FieldError>> {
    let mut errors = vec![];
    let mut err = |field, message| errors.push(FieldError { field, message });

    if scale_core::api::parse_base_url(&form.api_url).is_err() {
        err(
            "api_url",
            "Informe o endereço do sistema, começando com https://.",
        );
    }
    if filled(&form.api_key).is_none() && !has_key {
        err("api_key", "Informe a chave de integração.");
    }
    if let Some(key) = filled(&form.api_key)
        && scale_secrets::validate(SecretKey::ApiKey, &Secret::new(key)).is_err()
    {
        err(
            "api_key",
            "A chave de integração não tem o formato esperado.",
        );
    }
    let scale_id = Uuid::parse_str(form.scale_id.trim());
    if scale_id.is_err() {
        err(
            "scale_id",
            "Informe o identificador da balança copiado do sistema.",
        );
    }
    let brand = if form.brand.trim().is_empty() {
        "bj".to_string()
    } else {
        form.brand.trim().to_lowercase()
    };
    if form.db_host.trim().is_empty() {
        err("db_host", "Informe o servidor do banco de dados.");
    }
    if form.db_name.trim().is_empty() {
        err("db_name", "Informe o banco de dados.");
    }
    let port = match filled(&form.db_port) {
        None => None,
        Some(p) => match p.parse::<u16>() {
            Ok(p) if p > 0 => Some(p),
            _ => {
                err("db_port", "Porta inválida.");
                None
            }
        },
    };
    let auth = form.db_auth.unwrap_or(DbAuth::Windows);
    if auth == DbAuth::Sql {
        if filled(&form.db_user).is_none() {
            err("db_user", "Informe o usuário do banco.");
        }
        if filled(&form.db_password).is_none() && !has_password {
            err("db_password", "Informe a senha do banco.");
        }
    }
    let start_date = NaiveDate::parse_from_str(form.start_date.trim(), "%Y-%m-%d");
    match start_date {
        Err(_) => err(
            "start_date",
            "Informe a data a partir da qual os tickets serão enviados.",
        ),
        Ok(d) if d > today => err("start_date", "A data de início não pode ser no futuro."),
        Ok(_) => {}
    }
    let time_zone = match filled(&form.time_zone) {
        None => Ok(scale_core::DEFAULT_TIME_ZONE),
        Some(z) => z.parse::<Tz>(),
    };
    if time_zone.is_err() {
        err("time_zone", "Fuso horário inválido.");
    }
    let window_days = form.window_days.unwrap_or(DEFAULT_WINDOW_DAYS);
    if !(1..=365).contains(&window_days) {
        err("window_days", "Informe de 1 a 365 dias.");
    }

    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Settings {
        api_url: form.api_url.trim().to_string(),
        scale_id: scale_id.expect("checked"),
        brand,
        source: SourceSettings {
            host: form.db_host.trim().to_string(),
            instance: filled(&form.db_instance).map(String::from),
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
        window_days,
    })
}

pub fn save(
    store: &mut Store,
    secrets: &dyn SecretStore,
    form: &SetupForm,
    today: NaiveDate,
) -> Result<SaveResult, SettingsError> {
    let has_key = secrets.has(SecretKey::ApiKey)?;
    let has_password = secrets.has(SecretKey::SqlPassword)?;
    let settings = match parse(form, today, has_key, has_password) {
        Ok(s) => s,
        Err(errors) => return Ok(SaveResult::Invalid { errors }),
    };
    let previous = load(store)?;
    let source_changed = previous.as_ref().is_some_and(|p| {
        p.scale_id != settings.scale_id
            || p.brand != settings.brand
            || !p.source.same_place(&settings.source)
    });
    if source_changed {
        if store.open_work()? > 0 {
            return Ok(SaveResult::Refused {
                message: QUEUE_NOT_EMPTY,
            });
        }
        if !form.confirmed {
            return Ok(SaveResult::NeedsConfirmation {
                message: CONFIRM_SOURCE_CHANGE,
            });
        }
    }
    if let Some(key) = filled(&form.api_key) {
        secrets.set(SecretKey::ApiKey, &Secret::new(key))?;
    }
    match settings.source.auth {
        DbAuth::Sql => {
            if let Some(pw) = form.db_password.as_deref().filter(|p| !p.is_empty()) {
                secrets.set(SecretKey::SqlPassword, &Secret::new(pw))?;
            }
        }
        DbAuth::Windows => secrets.delete(SecretKey::SqlPassword)?,
    }
    let backlog_restarted = if source_changed {
        store.reset_source()?;
        true
    } else if let Some(p) = &previous
        && settings.start_date < p.start_date
    {
        store.restart_backlog()?;
        true
    } else {
        false
    };
    let raw =
        serde_json::to_string(&settings).map_err(|e| SettingsError::Corrupt(e.to_string()))?;
    store.set_setting(SETUP_KEY, &raw)?;
    tracing::info!(source_changed, backlog_restarted, "setup saved");
    Ok(SaveResult::Saved {
        source_changed,
        backlog_restarted,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetupView {
    pub configured: bool,
    pub api_url: String,
    pub key_saved: bool,
    pub scale_id: String,
    pub brand: String,
    pub db_host: String,
    pub db_instance: Option<String>,
    pub db_port: Option<u16>,
    pub db_name: String,
    pub db_auth: DbAuth,
    pub db_user: Option<String>,
    pub password_saved: bool,
    pub start_date: Option<NaiveDate>,
    pub time_zone: String,
    pub window_days: i64,
}

pub fn view(store: &Store, secrets: &dyn SecretStore) -> Result<SetupView, SettingsError> {
    let key_saved = secrets.has(SecretKey::ApiKey)?;
    let password_saved = secrets.has(SecretKey::SqlPassword)?;
    Ok(match load(store)? {
        Some(s) => SetupView {
            configured: true,
            api_url: s.api_url,
            key_saved,
            scale_id: s.scale_id.to_string(),
            brand: s.brand,
            db_host: s.source.host,
            db_instance: s.source.instance,
            db_port: s.source.port,
            db_name: s.source.database,
            db_auth: s.source.auth,
            db_user: s.source.user,
            password_saved,
            start_date: Some(s.start_date),
            time_zone: s.time_zone.name().to_string(),
            window_days: s.window_days,
        },
        None => SetupView {
            configured: false,
            api_url: String::new(),
            key_saved,
            scale_id: String::new(),
            brand: "bj".into(),
            db_host: String::new(),
            db_instance: None,
            db_port: None,
            db_name: String::new(),
            db_auth: DbAuth::Windows,
            db_user: None,
            password_saved,
            start_date: None,
            time_zone: scale_core::DEFAULT_TIME_ZONE.name().to_string(),
            window_days: DEFAULT_WINDOW_DAYS,
        },
    })
}

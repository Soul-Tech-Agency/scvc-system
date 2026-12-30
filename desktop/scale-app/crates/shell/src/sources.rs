use chrono::{DateTime, Utc};
use scale_core::ScaleSource;
use scale_secrets::Secret;
use scale_source_bj::{BjConfig, BjSource, Connection, SqlAuth, is_loopback};

use crate::settings::{DbAuth, Settings};

pub const BRANDS: &[&str] = &["bj"];
pub const DEFAULT_BRAND: &str = "bj";

pub fn known(brand: &str) -> bool {
    BRANDS.contains(&brand)
}

pub fn source_for(
    settings: &Settings,
    sql_password: Option<Secret>,
    exact_weight_since: DateTime<Utc>,
) -> Result<Box<dyn ScaleSource>, String> {
    match settings.brand.as_str() {
        "bj" => {
            let auth = match settings.source.auth {
                DbAuth::Windows => SqlAuth::Windows,
                DbAuth::Sql => SqlAuth::Sql {
                    user: settings.source.user.clone().unwrap_or_default(),
                    password: sql_password
                        .ok_or_else(|| "A senha do banco não está salva.".to_string())?,
                },
            };
            let connection = Connection {
                host: settings.source.host.clone(),
                port: settings.source.port,
                instance: settings.source.instance.clone(),
                database: settings.source.database.clone(),
                auth,
                trust_server_certificate: is_loopback(&settings.source.host),
            };
            let mut config = BjConfig::new(connection);
            config.zone = settings.time_zone;
            config.exact_weight_since = exact_weight_since;
            Ok(Box::new(BjSource::new(config)))
        }
        other => Err(format!(
            "O leitor da balança \"{other}\" não está disponível nesta versão."
        )),
    }
}

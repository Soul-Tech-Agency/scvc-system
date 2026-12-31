use std::str::FromStr;
use std::time::Duration;

use chrono::NaiveDateTime;
use rust_decimal::Decimal;
use scale_core::SourceError;
use scale_secrets::Secret;
use tiberius::{AuthMethod, Client, Config, EncryptionLevel, Row, SqlBrowser, ToSql, error::Error};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use crate::mapping::{Decoded, RawTicket};
use crate::queries;
use crate::schema::*;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone)]
pub enum SqlAuth {
    Sql { user: String, password: Secret },
    Windows,
}

impl std::fmt::Debug for SqlAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SqlAuth::Sql { user, .. } => f
                .debug_struct("Sql")
                .field("user", user)
                .field("password", &"<redacted>")
                .finish(),
            SqlAuth::Windows => f.write_str("Windows"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Connection {
    pub host: String,
    pub port: Option<u16>,
    pub instance: Option<String>,
    pub database: String,
    pub auth: SqlAuth,
    pub trust_server_certificate: bool,
}

pub struct Session {
    client: Client<Compat<TcpStream>>,
}

const LOCK_TIMEOUT_CODE: u32 = 1222;
const LOGIN_FAILED_CODE: u32 = 18456;
pub const COLUMN_DENIED_CODE: u32 = 230;
pub const COLUMN_MISSING_CODE: u32 = 207;

pub fn is_loopback(host: &str) -> bool {
    matches!(
        host.trim().to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1" | "[::1]"
    )
}

pub fn map_error(error: Error) -> SourceError {
    match error {
        Error::Server(token) if token.code() == LOCK_TIMEOUT_CODE => SourceError::LockTimeout,
        Error::Server(token) if token.code() == LOGIN_FAILED_CODE => {
            SourceError::Config("o banco recusou o usuário ou a senha".to_owned())
        }
        Error::Server(token) => {
            SourceError::Query(format!("{} ({})", token.message(), token.code()).into())
        }
        Error::Io { .. } | Error::Tls(_) | Error::Routing { .. } | Error::Protocol(_) => {
            SourceError::Unavailable(error.to_string())
        }
        other => SourceError::Query(other.to_string().into()),
    }
}

impl Connection {
    pub fn config(&self) -> Result<Config, SourceError> {
        if self.trust_server_certificate && !is_loopback(&self.host) {
            return Err(SourceError::Config(
                "confiar no certificado do servidor só é permitido para o próprio computador"
                    .to_owned(),
            ));
        }
        let mut config = Config::new();
        config.host(&self.host);
        if let Some(port) = self.port {
            config.port(port);
        }
        if let Some(instance) = &self.instance {
            config.instance_name(instance);
        }
        config.database(&self.database);
        config.encryption(EncryptionLevel::On);
        if self.trust_server_certificate {
            config.trust_cert();
        }
        match &self.auth {
            SqlAuth::Sql { user, password } => {
                config.authentication(AuthMethod::sql_server(user, password.expose()));
            }
            #[cfg(windows)]
            SqlAuth::Windows => config.authentication(AuthMethod::Integrated),
            #[cfg(not(windows))]
            SqlAuth::Windows => {
                return Err(SourceError::Config(
                    "a autenticação do Windows só existe no Windows".to_owned(),
                ));
            }
        }
        Ok(config)
    }

    pub async fn open(&self) -> Result<Session, SourceError> {
        let config = self.config()?;
        let named = self.instance.is_some();
        let connecting = async move {
            let tcp = if named {
                TcpStream::connect_named(&config).await
            } else {
                TcpStream::connect(config.get_addr())
                    .await
                    .map_err(Error::from)
            }
            .map_err(map_error)?;
            tcp.set_nodelay(true)
                .map_err(|e| SourceError::Unavailable(e.to_string()))?;
            let client = Client::connect(config, tcp.compat_write())
                .await
                .map_err(map_error)?;
            let mut session = Session { client };
            session.run(queries::SESSION_SETUP).await?;
            Ok(session)
        };
        timeout(CONNECT_TIMEOUT, connecting).await.map_err(|_| {
            SourceError::Unavailable("tempo esgotado ao conectar ao banco".to_owned())
        })?
    }
}

impl Session {
    async fn run(&mut self, sql: &str) -> Result<(), SourceError> {
        self.client
            .simple_query(sql)
            .await
            .map_err(map_error)?
            .into_results()
            .await
            .map_err(map_error)?;
        Ok(())
    }

    pub async fn rows(
        &mut self,
        sql: &str,
        params: &[&dyn ToSql],
    ) -> Result<Vec<Row>, SourceError> {
        let query = async {
            self.client
                .query(sql, params)
                .await
                .map_err(map_error)?
                .into_first_result()
                .await
                .map_err(map_error)
        };
        timeout(QUERY_TIMEOUT, query)
            .await
            .map_err(|_| SourceError::QueryTimeout)?
    }
}

pub fn any_int(row: &Row, column: &str) -> Result<Option<i64>, ()> {
    if let Ok(v) = row.try_get::<i32, _>(column) {
        return Ok(v.map(i64::from));
    }
    if let Ok(v) = row.try_get::<i64, _>(column) {
        return Ok(v);
    }
    if let Ok(v) = row.try_get::<i16, _>(column) {
        return Ok(v.map(i64::from));
    }
    if let Ok(v) = row.try_get::<u8, _>(column) {
        return Ok(v.map(i64::from));
    }
    Err(())
}

fn small(row: &Row, column: &str) -> Result<Option<i32>, ()> {
    any_int(row, column)?
        .map(i32::try_from)
        .transpose()
        .map_err(|_| ())
}

pub fn text(row: &Row, column: &str) -> Result<Option<String>, ()> {
    row.try_get::<&str, _>(column)
        .map(|v| v.map(str::to_owned))
        .map_err(|_| ())
}

pub fn moment(row: &Row, column: &str) -> Result<Option<NaiveDateTime>, ()> {
    row.try_get::<NaiveDateTime, _>(column).map_err(|_| ())
}

fn float(row: &Row, column: &str) -> Result<Option<f64>, ()> {
    if let Ok(v) = row.try_get::<f64, _>(column) {
        return Ok(v);
    }
    // SQL Server `real` (float(24)): widen through its own shortest decimal text, not through binary noise.
    row.try_get::<f32, _>(column)
        .map(|v| v.map(|f| f.to_string().parse().unwrap_or(f64::NAN)))
        .map_err(|_| ())
}

/// The shortest decimal that round-trips the float (12.7 stays 12.7), so the fingerprint is stable between cycles.
pub fn float_to_decimal(value: f64) -> Option<Decimal> {
    if !value.is_finite() {
        return None;
    }
    Decimal::from_str(&value.to_string())
        .ok()
        .map(|d| d.normalize())
}

/// A weight column (`float` in the BJ database) holding whole kg; a fraction, NaN or infinity is unreadable.
/// A weight within `WHOLE_KG_NOISE` of a whole number (31999.999999999996) is that number.
pub fn whole_kg_value(value: f64) -> Option<i32> {
    const WHOLE_KG_NOISE: f64 = 1e-6;
    if !value.is_finite() || value.abs() > f64::from(i32::MAX) {
        return None;
    }
    let rounded = value.round();
    if (value - rounded).abs() >= WHOLE_KG_NOISE {
        return None;
    }
    Some(rounded as i32)
}

pub fn whole_kg(row: &Row, column: &str) -> Result<Option<i32>, ()> {
    if let Ok(v) = float(row, column) {
        return v.map(|f| whole_kg_value(f).ok_or(())).transpose();
    }
    small(row, column)
}

/// `Codigo` is an `int` in the BJ database; text is accepted too.
pub fn code(row: &Row, column: &str) -> Result<Option<String>, ()> {
    if let Ok(v) = text(row, column) {
        return Ok(v);
    }
    any_int(row, column).map(|v| v.map(|n| n.to_string()))
}

/// A percentage column (`float` in the BJ database) as an exact decimal.
pub fn decimal(row: &Row, column: &str) -> Result<Option<Decimal>, ()> {
    if let Ok(v) = float(row, column) {
        return v.map(|f| float_to_decimal(f).ok_or(())).transpose();
    }
    row.try_get::<Decimal, _>(column).map_err(|_| ())
}

pub fn small_int(row: &Row, column: &str) -> Result<Option<i32>, ()> {
    small(row, column)
}

/// A `TicketsLog` row: the time and the id must be readable (else the whole call fails, never "no changes":
/// an unreadable `Id` could belong to a delete). A NULL id is a readable value and only costs that row.
pub fn log_row(row: &Row) -> Result<crate::changes::LogRow, ()> {
    Ok(crate::changes::LogRow {
        id: any_int(row, "LogId")?,
        operation: text(row, "Operation")?,
        at: moment(row, "ChangedAt")?.ok_or(())?,
    })
}

fn decode_fields(row: &Row, id: i64) -> Result<RawTicket, ()> {
    // AC-16a: the type is decoded first. A skipped type (3, 4) keeps only what the skip message needs, so a
    // fractional weight or a missing code in a ticket we never send cannot make the row unreadable.
    let ticket_type = small(row, TICKET_TYPE)?;
    if ticket_type.is_some_and(|t| SKIPPED_TYPES.contains(&t)) {
        return Ok(RawTicket {
            id,
            code: code(row, TICKET_CODE).ok().flatten(),
            ticket_type,
            gross: 0,
            tare: 0,
            net: 0,
            final_total: None,
            plate: None,
            trailer_1: None,
            trailer_2: None,
            producer_id: None,
            customer_id: None,
            driver_id: None,
            carrier_id: None,
            gross_at: None,
            tare_at: None,
        });
    }
    Ok(RawTicket {
        id,
        code: code(row, TICKET_CODE)?,
        ticket_type,
        gross: whole_kg(row, TICKET_GROSS)?.unwrap_or(0),
        tare: whole_kg(row, TICKET_TARE)?.unwrap_or(0),
        net: whole_kg(row, TICKET_NET)?.unwrap_or(0),
        final_total: decimal(row, TICKET_FINAL_TOTAL)?,
        plate: text(row, TICKET_PLATE)?,
        trailer_1: text(row, TICKET_TRAILER_1)?,
        trailer_2: text(row, TICKET_TRAILER_2)?,
        producer_id: any_int(row, TICKET_PRODUCER)?,
        customer_id: any_int(row, TICKET_CUSTOMER)?,
        driver_id: any_int(row, TICKET_DRIVER).ok().flatten(),
        carrier_id: any_int(row, TICKET_CARRIER).ok().flatten(),
        gross_at: moment(row, TICKET_GROSS_AT)?,
        tare_at: moment(row, TICKET_TARE_AT)?,
    })
}

pub fn ticket_row(row: &Row) -> Option<Decoded> {
    let id = any_int(row, TICKET_ID).ok().flatten()?;
    Some(match decode_fields(row, id) {
        Ok(ticket) => Decoded::Ticket(Box::new(ticket)),
        Err(()) => Decoded::Undecodable { id },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_kg_accepts_only_finite_whole_values() {
        assert_eq!(whole_kg_value(32000.0), Some(32000));
        assert_eq!(whole_kg_value(-0.0), Some(0));
        assert_eq!(whole_kg_value(31999.999999999996), Some(32000));
        assert_eq!(whole_kg_value(32000.000000000004), Some(32000));
        assert_eq!(whole_kg_value(32000.0000009), Some(32000));
        for bad in [
            32000.5,
            32000.00001,
            31999.99999,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e12,
        ] {
            assert_eq!(whole_kg_value(bad), None, "{bad}");
        }
    }

    #[test]
    fn floats_become_the_shortest_decimal_without_binary_noise() {
        let dec = |f: f64| float_to_decimal(f).unwrap().to_string();
        assert_eq!(dec(12.7), "12.7");
        assert_eq!(dec(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(dec(18.0), "18");
        assert_eq!(dec(0.777), "0.777");
        assert_eq!(float_to_decimal(f64::NAN), None);
        assert_eq!(float_to_decimal(f64::INFINITY), None);
        assert_eq!(float_to_decimal(1e300), None);
        let negative_zero = float_to_decimal(-0.0).unwrap();
        assert_eq!(negative_zero, Decimal::ZERO);
        assert!(negative_zero >= Decimal::ZERO);
    }
}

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
            SourceError::Query(format!("{} ({})", token.message(), token.code()))
        }
        Error::Io { .. } | Error::Tls(_) | Error::Routing { .. } | Error::Protocol(_) => {
            SourceError::Unavailable(error.to_string())
        }
        other => SourceError::Query(other.to_string()),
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
        timeout(QUERY_TIMEOUT, query).await.map_err(|_| {
            SourceError::Unavailable("tempo esgotado na consulta ao banco".to_owned())
        })?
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

pub fn decimal(row: &Row, column: &str) -> Result<Option<Decimal>, ()> {
    row.try_get::<Decimal, _>(column).map_err(|_| ())
}

pub fn small_int(row: &Row, column: &str) -> Result<Option<i32>, ()> {
    small(row, column)
}

fn decode_fields(row: &Row, id: i64) -> Result<RawTicket, ()> {
    Ok(RawTicket {
        id,
        code: text(row, TICKET_CODE)?,
        ticket_type: small(row, TICKET_TYPE)?.ok_or(())?,
        gross: small(row, TICKET_GROSS)?.unwrap_or(0),
        tare: small(row, TICKET_TARE)?.unwrap_or(0),
        net: small(row, TICKET_NET)?.unwrap_or(0),
        plate: text(row, TICKET_PLATE)?,
        producer_id: any_int(row, TICKET_PRODUCER)?,
        customer_id: any_int(row, TICKET_CUSTOMER)?,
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

use chrono::NaiveDateTime;
use rust_decimal::Decimal;
use scale_core::SourceError;
use scale_secrets::Secret;
use tiberius::{AuthMethod, Client, Config, EncryptionLevel, Row, SqlBrowser, ToSql, error::Error};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use crate::queries;
use crate::schema::*;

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
    fn config(&self) -> Result<Config, SourceError> {
        let mut config = Config::new();
        config.host(&self.host);
        if let Some(port) = self.port {
            config.port(port);
        }
        if let Some(instance) = &self.instance {
            config.instance_name(instance);
        }
        config.database(&self.database);
        config.encryption(EncryptionLevel::Off);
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
        let tcp = if self.instance.is_some() {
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
        session
            .client
            .simple_query(queries::SESSION_SETUP)
            .await
            .map_err(map_error)?
            .into_results()
            .await
            .map_err(map_error)?;
        Ok(session)
    }
}

impl Session {
    pub async fn rows(
        &mut self,
        sql: &str,
        params: &[&dyn ToSql],
    ) -> Result<Vec<Row>, SourceError> {
        self.client
            .query(sql, params)
            .await
            .map_err(map_error)?
            .into_first_result()
            .await
            .map_err(map_error)
    }
}

fn query_error(error: Error) -> SourceError {
    SourceError::Query(error.to_string())
}

pub fn int(row: &Row, column: &str) -> Result<Option<i32>, SourceError> {
    row.try_get::<i32, _>(column).map_err(query_error)
}

pub fn text(row: &Row, column: &str) -> Result<Option<String>, SourceError> {
    row.try_get::<&str, _>(column)
        .map(|v| v.map(str::to_owned))
        .map_err(query_error)
}

pub fn moment(row: &Row, column: &str) -> Result<Option<NaiveDateTime>, SourceError> {
    row.try_get::<NaiveDateTime, _>(column).map_err(query_error)
}

pub fn decimal(row: &Row, column: &str) -> Result<Option<Decimal>, SourceError> {
    row.try_get::<Decimal, _>(column).map_err(query_error)
}

pub fn required_int(row: &Row, column: &str) -> Result<i32, SourceError> {
    int(row, column)?.ok_or_else(|| SourceError::Query(format!("coluna {column} vazia")))
}

pub fn ticket_row(row: &Row) -> Result<crate::mapping::RawTicket, SourceError> {
    Ok(crate::mapping::RawTicket {
        id: required_int(row, TICKET_ID)?,
        code: text(row, TICKET_CODE)?,
        ticket_type: required_int(row, TICKET_TYPE)?,
        gross: int(row, TICKET_GROSS)?.unwrap_or(0),
        tare: int(row, TICKET_TARE)?.unwrap_or(0),
        net: int(row, TICKET_NET)?.unwrap_or(0),
        plate: text(row, TICKET_PLATE)?,
        producer_id: int(row, TICKET_PRODUCER)?,
        customer_id: int(row, TICKET_CUSTOMER)?,
        gross_at: moment(row, TICKET_GROSS_AT)?,
        tare_at: moment(row, TICKET_TARE_AT)?,
    })
}

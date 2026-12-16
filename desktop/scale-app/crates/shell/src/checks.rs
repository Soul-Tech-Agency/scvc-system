use std::time::Duration;

use scale_core::SourceError;
use scale_core::api::{ScaleInfo, TransportError};
use scale_core::texts::{sql_code, sql_name};
use serde::Serialize;

pub const TEST_TIMEOUT: Duration = Duration::from_secs(10);
const DB: &str = "Não foi possível conectar ao banco da balança";
const SYSTEM: &str = "Não foi possível conectar ao sistema";
const DEFAULT_TABLE: &str = "Tickets";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckResult {
    pub ok: bool,
    pub message: String,
    pub todo: Option<String>,
    pub scale_name: Option<String>,
}

fn ok(message: &str, scale_name: Option<String>) -> CheckResult {
    CheckResult {
        ok: true,
        message: message.into(),
        todo: None,
        scale_name,
    }
}

fn fail(message: String, todo: &str) -> CheckResult {
    CheckResult {
        ok: false,
        message,
        todo: Some(todo.into()),
        scale_name: None,
    }
}

pub fn database(result: &Result<(), SourceError>, server: &str, database: &str) -> CheckResult {
    let Err(error) = result else {
        return ok("Conectou ao banco da balança.", None);
    };
    match error {
        SourceError::Config(message) if message.contains("usuário ou a senha") => fail(
            format!("{DB}: usuário ou senha recusados."),
            "Confira o usuário e a senha.",
        ),
        SourceError::Config(message) => {
            fail(format!("{DB}: {message}."), "Confira as configurações.")
        }
        SourceError::Unavailable(message) if message.contains("tempo esgotado") => timeout_db(),
        SourceError::Unavailable(_) => fail(
            format!("{DB}: não encontramos o servidor {server}."),
            "Confira o nome do servidor e se o programa da balança está aberto neste computador.",
        ),
        SourceError::Query(message) => {
            let message = message.raw();
            match sql_code(message) {
                Some(4060) => fail(
                    format!("{DB}: o banco {database} não existe nesse servidor."),
                    "Confira o nome do banco.",
                ),
                Some(229) => fail(
                    format!(
                        "{DB}: o usuário não consegue ler a tabela {}.",
                        sql_name(message).unwrap_or(DEFAULT_TABLE)
                    ),
                    "Peça a quem cuida do banco para liberar leitura (SELECT) a este usuário.",
                ),
                Some(230) => fail(
                    match sql_name(message) {
                        Some(column) => {
                            format!("{DB}: o usuário não consegue ler a coluna {column}.")
                        }
                        None => format!("{DB}: o usuário não consegue ler uma coluna."),
                    },
                    "Peça a quem cuida do banco para liberar leitura (SELECT) a este usuário.",
                ),
                Some(208) => fail(
                    format!(
                        "{DB}: a tabela {} não existe nesse banco.",
                        sql_name(message).unwrap_or(DEFAULT_TABLE)
                    ),
                    "Confira se este é o banco do programa da balança.",
                ),
                Some(207) => fail(
                    match sql_name(message) {
                        Some(column) => format!("{DB}: a coluna {column} não existe nesse banco."),
                        None => format!("{DB}: uma coluna não existe nesse banco."),
                    },
                    "Confira se este é o banco do programa da balança.",
                ),
                _ => fail(
                    format!("{DB}: a consulta falhou."),
                    "Confira o banco e as permissões do usuário.",
                ),
            }
        }
        SourceError::QueryTimeout => fail(
            format!("{DB}: a consulta demorou demais para responder."),
            "Tente de novo em instantes.",
        ),
        SourceError::LockTimeout => fail(
            format!("{DB}: o banco está ocupado."),
            "Tente de novo em instantes.",
        ),
    }
}

pub fn timeout_db() -> CheckResult {
    fail(
        format!("{DB}: sem resposta em 10 segundos."),
        "Confira se o programa da balança está aberto.",
    )
}

pub fn timeout_system() -> CheckResult {
    fail(
        "Não houve resposta em 10 segundos.".into(),
        "Confira o endereço e a internet.",
    )
}

pub fn system(result: &Result<ScaleInfo, TransportError>) -> CheckResult {
    match result {
        Err(TransportError::Timeout) => timeout_system(),
        Err(_) => fail(
            format!("{SYSTEM}: o endereço não respondeu."),
            "Confira o endereço e a internet.",
        ),
        Ok(info) => match info.answer.status {
            200 => ok("Conectou ao sistema.", info.name.clone()),
            401 => fail(
                "A chave de integração não foi aceita.".into(),
                "Peça uma chave nova ao dono da companhia e use Trocar.",
            ),
            403 => fail(
                "A chave de integração não tem a permissão Balanças: Ver.".into(),
                "Peça ao dono da companhia que marque Balanças: Ver na chave de integração e teste de novo.",
            ),
            404 => fail(
                "Esta balança não existe na empresa da chave.".into(),
                "Confira o identificador da balança.",
            ),
            _ => fail(
                info.answer
                    .message
                    .clone()
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| format!("{SYSTEM}: o sistema não respondeu como esperado.")),
                "Tente de novo em instantes.",
            ),
        },
    }
}

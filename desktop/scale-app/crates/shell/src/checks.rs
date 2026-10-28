use scale_core::SourceError;
use scale_core::api::{ScaleInfo, TransportError};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckResult {
    pub ok: bool,
    pub message: String,
    pub scale_name: Option<String>,
}

pub fn database(result: &Result<(), SourceError>) -> CheckResult {
    match result {
        Ok(()) => CheckResult {
            ok: true,
            message: "Conectou ao banco da balança.".into(),
            scale_name: None,
        },
        Err(e) => {
            let reason = match e {
                SourceError::Unavailable(_) => "o servidor não respondeu",
                SourceError::LockTimeout => "o banco está ocupado",
                SourceError::Query(_) => {
                    "a consulta falhou (confira o banco e as permissões do usuário)"
                }
                SourceError::Config(_) => "a configuração está incompleta ou errada",
            };
            CheckResult {
                ok: false,
                message: format!("Não foi possível conectar ao banco da balança: {reason}."),
                scale_name: None,
            }
        }
    }
}

pub fn system(result: &Result<ScaleInfo, TransportError>) -> CheckResult {
    let fail = |message: String| CheckResult {
        ok: false,
        message,
        scale_name: None,
    };
    match result {
        Err(TransportError::Timeout) => {
            fail("Não foi possível conectar ao sistema: o sistema não respondeu a tempo.".into())
        }
        Err(_) => {
            fail("Não foi possível conectar ao sistema. Confira o endereço e a internet.".into())
        }
        Ok(info) => match info.answer.status {
            200 => CheckResult {
                ok: true,
                message: "Conectou ao sistema.".into(),
                scale_name: info.name.clone(),
            },
            401 => fail("A chave de integração não foi aceita.".into()),
            403 => fail("A chave não tem permissão para ver a balança (scale:read).".into()),
            404 => fail("Esta balança não existe na empresa da chave.".into()),
            s if s >= 500 => {
                fail("O sistema está com problema agora. Tente de novo em instantes.".into())
            }
            _ => fail("Não foi possível conectar ao sistema. Confira o endereço.".into()),
        },
    }
}

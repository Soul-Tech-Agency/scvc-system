use crate::answer::PauseCause;
use crate::source::{ReadNote, SkipReason, SourceError, TicketProblem};

fn code_or(scale_code: Option<&str>, external_id: &str) -> String {
    scale_code
        .filter(|c| !c.trim().is_empty())
        .unwrap_or(external_id)
        .to_string()
}

pub fn problem(problem: &TicketProblem, scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    match problem {
        TicketProblem::NetMismatch { .. } => {
            format!("Ticket {code}: o peso líquido não bate com bruto menos tara.")
        }
        TicketProblem::UnknownDirection { value } => {
            format!("Ticket {code}: tipo de ticket desconhecido ({value}).")
        }
        TicketProblem::DiscountsExceedNet => {
            format!("Ticket {code}: os descontos passam do peso líquido.")
        }
        TicketProblem::DiscountWithoutWeight { discount_id } => {
            format!("Ticket {code}: o desconto {discount_id} não tem peso válido.")
        }
        TicketProblem::DiscountOutOfRange { discount_id } => {
            format!(
                "Ticket {code}: o desconto {discount_id} tem peso ou percentual fora do permitido."
            )
        }
        TicketProblem::DiscountTooPrecise { discount_id } => {
            format!("Ticket {code}: o desconto {discount_id} tem mais de 3 casas decimais.")
        }
        TicketProblem::DiscountOnOutbound => {
            format!("Ticket {code}: ticket de saída com desconto.")
        }
        TicketProblem::SecondBeforeFirst => {
            format!("Ticket {code}: a segunda pesagem é anterior à primeira.")
        }
        TicketProblem::WeightOutOfRange => format!("Ticket {code}: peso inválido."),
        TicketProblem::Other { message } => format!("Ticket {code}: {message}"),
    }
}

pub fn skipped(reason: &SkipReason, scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    match reason {
        SkipReason::ExcludedProduct { product_id } => {
            format!("Ticket {code}: produto {product_id}, não enviado.")
        }
        SkipReason::Cancelled => cancelled(scale_code, external_id),
        SkipReason::UnsupportedTicketType { ticket_type } => {
            format!("Ticket {code}: tipo de ticket {ticket_type}, não enviado.")
        }
    }
}

pub fn note(note: &ReadNote, scale_code: &str) -> String {
    match note {
        ReadNote::ProductIgnored { product_id } => {
            format!("Ticket {scale_code}: linha do produto {product_id} ignorada.")
        }
        ReadNote::DiscountNotSent { discount_id } => {
            format!("Ticket {scale_code}: desconto {discount_id} não é enviado.")
        }
        ReadNote::DiscountRounded {
            discount_id,
            computed_kg,
            sent_kg,
        } => format!(
            "Ticket {scale_code}: desconto {discount_id} arredondado de {computed_kg} kg para {sent_kg} kg."
        ),
    }
}

pub fn answer(status: u16, code: Option<&str>, message: Option<&str>, scale_code: &str) -> String {
    let message = message.unwrap_or("sem mensagem");
    match (status, code) {
        (0, Some(crate::store::EXPIRED_CODE)) => format!(
            "Ticket {scale_code}: ficou mais de 90 dias sem ser enviado e saiu da fila. Use Reenviar."
        ),
        (409, Some("ticket_in_stock")) => format!(
            "Ticket {scale_code}: já está lançado no estoque. Peça para desfazer o lançamento no sistema e use Reenviar."
        ),
        (409, Some("ticket_conflict")) => {
            format!("Ticket {scale_code}: foi removido do sistema e não pode ser recebido de novo.")
        }
        (409, Some("event_id_reused")) => {
            format!(
                "Ticket {scale_code}: o sistema recusou o envio repetido ({message}). Use Reenviar."
            )
        }
        _ => format!("Ticket {scale_code}: o sistema recusou ({message})."),
    }
}

pub fn pause(cause: PauseCause) -> &'static str {
    match cause {
        PauseCause::KeyRejected => {
            "A chave de integração não foi aceita. Confira em Configurações."
        }
        PauseCause::KeyForbidden => {
            "A chave não tem permissão para enviar tickets. Confira em Configurações."
        }
        PauseCause::ScaleNotFound => {
            "A balança não existe ou foi removida no sistema. Confira o identificador em Configurações."
        }
        PauseCause::RateLimited => "O sistema pediu para esperar. O envio continua em instantes.",
        PauseCause::Offline => {
            "Sem conexão com o sistema. Os tickets ficam guardados e serão enviados quando a conexão voltar."
        }
        PauseCause::ServerError => {
            "O sistema respondeu de um jeito inesperado. Os tickets ficam guardados; confira o endereço do sistema em Configurações."
        }
        PauseCause::Manual => "Envio pausado.",
    }
}

pub fn source_error(error: &SourceError) -> &'static str {
    match error {
        SourceError::Unavailable(_) => {
            "Sem conexão com o banco da balança. Confira se o programa da balança está aberto."
        }
        SourceError::LockTimeout => {
            "O banco da balança está ocupado. A leitura tenta de novo em instantes."
        }
        SourceError::Query(_) => "Erro ao ler o banco da balança.",
        SourceError::Config(_) => {
            "A conexão com o banco da balança está configurada errada. Confira em Configurações."
        }
    }
}

pub const CANCELLED_KEPT: &str = "Este ticket foi excluído ou cancelado na balança e continua no sistema. Para remover, um usuário precisa excluí-lo na tela de tickets do sistema.";

pub fn cancelled(scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    format!("Ticket {code}: excluído ou cancelado na balança, não enviado.")
}

pub const CANCELLED_NOT_SENT: &str = "Cancelado na balança — não enviado.";
pub const ALREADY_QUEUED: &str = "Este ticket já está na fila.";
pub const LOW_DISK: &str = "Pouco espaço em disco: o aplicativo parou de ler tickets novos e continua enviando os que estão na fila.";
pub const ALL_CLEAR: &str = "Tudo em dia.";
pub const CLOCK_WRONG: &str = "O relógio do computador está errado.";

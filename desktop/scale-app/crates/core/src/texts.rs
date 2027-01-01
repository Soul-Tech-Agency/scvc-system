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
        TicketProblem::FinalWeightMismatch {
            system_kg,
            scale_kg,
        } => format!(
            "Ticket {code}: o peso final não bate com o da balança (sistema {} kg, balança {} kg).",
            system_kg.normalize(),
            scale_kg.normalize()
        ),
        TicketProblem::FinalWeightNegative { scale_kg } => format!(
            "Ticket {code}: peso final negativo na balança ({} kg).",
            scale_kg.normalize()
        ),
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
        ReadNote::DiscountNotSent { discount_id, .. } => {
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
            "Ticket {scale_code}: ficou mais de {} dias sem ser enviado e saiu da fila. Use Reenviar.",
            crate::store::QUEUE_MAX_DAYS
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
            "A chave de integração não tem as permissões necessárias (Balanças: Ver e Tickets: Criar). Confira em Configurações."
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

pub const SOURCE_UNAVAILABLE: &str =
    "Sem conexão com o banco da balança. Confira se o programa da balança está aberto.";

/// The change log failed after the tickets were read (a query error, a series above the cap):
/// tickets still flow, deletes are found later by absence (ADR 0006 Decision 16).
pub const CHANGE_LOG_FAILED: &str = "Erro ao ler o histórico de alterações da balança. Os tickets continuam sendo enviados, mas uma exclusão na balança só será notada mais tarde. Use Copiar diagnóstico e chame o suporte.";

pub fn change_log_error(error: &SourceError) -> String {
    match error {
        SourceError::Query(_) | SourceError::Config(_) => CHANGE_LOG_FAILED.into(),
        other => source_error(other),
    }
}

pub const READ_FAILED: &str = "Erro ao ler o banco da balança.";

pub fn source_error(error: &SourceError) -> String {
    match error {
        SourceError::Unavailable(_) => SOURCE_UNAVAILABLE.into(),
        SourceError::LockTimeout => {
            "O banco da balança está ocupado. A leitura tenta de novo em instantes.".into()
        }
        SourceError::QueryTimeout => {
            "O banco da balança demorou demais para responder à leitura. A leitura tenta de novo em instantes.".into()
        }
        SourceError::Query(message) => query_error(message.raw()),
        SourceError::Config(_) => {
            "A conexão com o banco da balança está configurada errada. Confira em Configurações."
                .into()
        }
    }
}

/// Summarizes a SQL Server error by its number; only object and column names are quoted,
/// never the rest of the message, which may carry ticket values.
fn query_error(message: &str) -> String {
    let name = |kind: &str| match sql_name(message) {
        Some(name) => format!("a {kind} {name}"),
        None => format!("uma {kind}"),
    };
    match sql_code(message) {
        Some(229) => format!(
            "O usuário do banco não tem permissão para ler {}. Peça a quem cuida do banco para liberar leitura (SELECT).",
            name("tabela")
        ),
        Some(230) => format!(
            "O usuário do banco não tem permissão para ler {}. Peça a quem cuida do banco para liberar leitura (SELECT).",
            name("coluna")
        ),
        Some(207) => capitalized(format!(
            "{} não existe no banco da balança. Confira se este é o banco do programa da balança e chame o suporte.",
            name("coluna")
        )),
        Some(208) => capitalized(format!(
            "{} não existe no banco da balança. Confira se este é o banco do programa da balança e chame o suporte.",
            name("tabela")
        )),
        Some(code) => format!(
            "Não foi possível ler o banco da balança (erro {code} do SQL Server). Use Copiar diagnóstico e chame o suporte."
        ),
        None => READ_FAILED.into(),
    }
}

fn capitalized(text: String) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The SQL Server error number, appended as `(N)` to the message by the source.
pub fn sql_code(message: &str) -> Option<u32> {
    let open = message.rfind('(')?;
    message[open + 1..].strip_suffix(')')?.parse().ok()
}

/// The first quoted name of a SQL Server message, without its schema.
pub fn sql_name(message: &str) -> Option<&str> {
    let start = message.find('\'')? + 1;
    let len = message[start..].find('\'')?;
    let name = &message[start..start + len];
    let name = name.rsplit('.').next().unwrap_or(name);
    (!name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ' ' | '#' | '$' | '@')))
    .then_some(name)
}

pub fn cancelled(scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    format!("Ticket {code}: excluído ou cancelado na balança, não enviado.")
}

/// Under a held ticket (#179).
pub const HELD: &str = "Não entra no sistema enquanto o peso não for igual ao da balança. Corrija o ticket na balança: o aplicativo confere de novo sozinho. Se ele não sair desta lista, use Reenviar o ticket nº.";

/// The same, when the system already has the ticket as it was before a change at the scale.
pub const HELD_CHANGE: &str = "O sistema continua com o que já recebeu deste ticket: a mudança só entra quando o peso for igual ao da balança. Corrija o ticket na balança: o aplicativo confere de novo sozinho. Se ele não sair desta lista, use Reenviar o ticket nº.";

/// The problem of a ticket held at the start (`Store::hold_sent_anyway`), until the scale is read
/// again and the weights are known.
pub fn held_in_queue(scale_code: &str) -> String {
    format!("Ticket {scale_code}: o peso final não bate com o da balança.")
}

/// Under a ticket held by a discount the app does not know (#179, AC-6): the scale is right.
pub fn unknown_discount(discount_id: &str) -> String {
    format!(
        "A balança usa um desconto que o aplicativo ainda não conhece (código {discount_id}). Antes de mudar o ticket, fale com o suporte."
    )
}

pub const ALREADY_QUEUED: &str = "Este ticket já está na fila.";
pub const LOW_DISK: &str = "Pouco espaço em disco: o aplicativo parou de ler tickets novos e continua enviando os que estão na fila.";
pub const ALL_CLEAR: &str = "Tudo em dia.";
pub const CLOCK_WRONG: &str = "O relógio deste computador está errado.";

/// AC-56: the line of a sent ticket removed at the scale.
pub const REMOVED_AT_SCALE: &str = "Este ticket foi excluído na balança e continua no sistema. O alerta está na tela de tickets do sistema.";

pub fn removed_at_scale(scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    format!(
        "Ticket {code}: excluído na balança. O sistema mostra um alerta e o ticket continua nele."
    )
}

pub fn back_at_scale(scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    format!("Ticket {code}: voltou na balança.")
}

pub fn presence_reported(present: bool, scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    if present {
        format!("Ticket {code}: o sistema foi avisado de que o ticket voltou na balança.")
    } else {
        format!("Ticket {code}: o sistema foi avisado de que o ticket foi excluído na balança.")
    }
}

pub fn presence_closed(scale_code: Option<&str>, external_id: &str) -> String {
    let code = code_or(scale_code, external_id);
    format!("Ticket {code}: foi removido do sistema; o aplicativo deixou de acompanhá-lo.")
}

pub fn presence_failed(
    field: Option<&str>,
    message: Option<&str>,
    scale_code: Option<&str>,
    external_id: &str,
) -> String {
    let code = code_or(scale_code, external_id);
    let message = message
        .map(|m| crate::store::clip_message(m.trim().trim_end_matches('.')))
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "sem detalhe".to_string());
    let text =
        format!("Ticket {code}: o sistema recusou o aviso de exclusão na balança ({message}).");
    if field == Some("observed_at") {
        format!("{text} {CLOCK_SLOW}")
    } else {
        text
    }
}

pub const CLOCK_SLOW: &str =
    "O relógio deste computador pode estar atrasado. Acerte a data e a hora do Windows.";
pub const CLOCK_FAST_REFUSED: &str = "O sistema recusou um aviso porque o relógio deste computador está adiantado. Acerte a data e a hora do Windows; depois disso o aplicativo reenvia o aviso em até 1 hora.";
/// Neutral (ADR 0008 amended 2026-10-30 and 2026-12-10): 404 `not_found` or `route_not_found`
/// means a system without the route or a scale that no longer exists, which the import cannot
/// reveal when nothing is left to send.
pub const PRESENCE_ROUTE_MISSING: &str = "O sistema não aceitou os avisos de exclusão na balança: ele ainda não recebe esses avisos ou não encontrou esta balança. Confira o identificador em Configurações. O aplicativo tenta de novo a cada hora.";

pub const TRANSPORT_NOT_ALLOWED: &str = "O motorista e a transportadora ainda não são enviados: falta uma permissão no banco da balança. Fale com o suporte.";

/// Below the error list: tickets weighed but still waiting for the scale to close them.
pub fn closing_overdue(count: u64, hours: i64) -> String {
    if count == 1 {
        format!(
            "1 ticket de entrada espera o peso final da balança há mais de {hours} horas. Confira se ele foi encerrado no programa da balança."
        )
    } else {
        format!(
            "{} tickets de entrada esperam o peso final da balança há mais de {hours} horas. Confira se eles foram encerrados no programa da balança.",
            thousands(count)
        )
    }
}

/// ADR 0006 Decision 16: the PC's clock against the API's `Date` header. `skew_seconds` is
/// the PC minus the server; `None` within 5 minutes.
pub fn clock_skew(skew_seconds: i64) -> Option<String> {
    let seconds = skew_seconds.unsigned_abs();
    if seconds <= 5 * 60 {
        return None;
    }
    let minutes = (seconds + 30) / 60;
    let amount = if minutes <= 120 {
        format!("{minutes} minutos")
    } else if minutes <= 48 * 60 {
        format!("{} horas", (minutes + 30) / 60)
    } else {
        let days = (minutes + 12 * 60) / (24 * 60);
        format!("{} dias", thousands(days))
    };
    let way = if skew_seconds > 0 {
        "adiantado"
    } else {
        "atrasado"
    };
    Some(format!(
        "O relógio deste computador está {amount} {way} em relação ao sistema. Acerte a data e a hora do Windows."
    ))
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

use std::fmt;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};

use super::account_change::AccountChange;
use super::awaiting_link::{MissingProducer, MissingProduct, Personal, SummaryReason};
use super::code::Code;
use super::payment_method::PaymentMethod;
use super::template::Template;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginWith {
    EmailOrPhone,
    Email,
    Phone,
}

impl LoginWith {
    fn text(self) -> &'static str {
        match self {
            LoginWith::EmailOrPhone => "e-mail ou telefone",
            LoginWith::Email => "e-mail",
            LoginWith::Phone => "telefone",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    LoginCode(Code),
    SignUpCode(Code),
    ContactChangeCode(Code),
    CompanyPurgeCode(Code),
    TicketsAwaitingStock {
        scale_name: String,
        ticket_count: i64,
    },
    TicketAwaitingLink {
        scale_name: String,
        scale_code: String,
        second_weighing_at: DateTime<Utc>,
        producer_name: Option<Personal>,
        missing_product: Option<MissingProduct>,
        missing_producer: Option<MissingProducer>,
        held: bool,
        link: String,
    },
    TicketsAwaitingLinkSummary {
        scale_name: String,
        reason: SummaryReason,
        ticket_count: i64,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        product_codes: Vec<MissingProduct>,
        product_code_count: i64,
        producer_code_count: i64,
        ceiling_window_start: Option<DateTime<Utc>>,
        sent_at: DateTime<Utc>,
        link: String,
    },
    TicketRemovedAtScale {
        scale_name: String,
        scale_code: String,
    },
    TicketChangedAtScale {
        scale_name: String,
        scale_code: String,
    },
    ScaleAutoReversalCapReached {
        scale_name: String,
        daily_cap: i64,
    },
    ScaleAutoReversalsSummary {
        scale_name: String,
        day: NaiveDate,
        ticket_count: i64,
        scale_codes: Vec<String>,
    },
    CertificateExpiring {
        company_name: String,
        days_left: i64,
        expires_at: DateTime<Utc>,
    },
    MemberAdded {
        company_name: String,
        login_with: LoginWith,
        app_url: Option<String>,
    },
    CompanyPurgeScheduled {
        company_name: String,
        requester_name: String,
        purge_at: DateTime<Utc>,
    },
    CompanyPurgeCanceled {
        company_name: String,
        canceled_by_name: Option<String>,
    },
    CompanyExportReady {
        company_name: String,
        expires_at: DateTime<Utc>,
    },
    CompanyPurgedNotice {
        company_name: String,
        requester_name: String,
        expires_at: Option<DateTime<Utc>>,
    },
    PaymentAccountChanged {
        company_name: String,
        partner_name: String,
        changed_by_name: String,
        method: PaymentMethod,
        change: AccountChange,
        primary: bool,
    },
    WithholdingTaxPaymentChanged {
        company_name: Option<String>,
        tax_name: String,
        changed_by_name: String,
        previous_payee_name: Option<String>,
        payee_name: Option<String>,
        previous_due_day: i16,
        due_day: i16,
        previous_due_day_adjustment: Option<String>,
        due_day_adjustment: Option<String>,
    },
    AccountPeriodReopened {
        account_name: Option<String>,
        reopened_by_name: String,
        months: Vec<NaiveDate>,
        company_months: Vec<NaiveDate>,
        reason: Personal,
    },
}

const REMOVED_PAYEE: &str = "um parceiro removido";

#[derive(Clone, PartialEq, Eq)]
pub struct Text {
    pub subject: Option<String>,
    pub body: String,
}

impl fmt::Debug for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Text").finish_non_exhaustive()
    }
}

impl Content {
    pub fn code(purpose: LoginCodePurpose, code: Code) -> Self {
        match purpose {
            LoginCodePurpose::Login => Content::LoginCode(code),
            LoginCodePurpose::SignUp => Content::SignUpCode(code),
            LoginCodePurpose::ContactChange => Content::ContactChangeCode(code),
            LoginCodePurpose::CompanyPurge => Content::CompanyPurgeCode(code),
        }
    }

    pub fn template(&self) -> Template {
        match self {
            Content::LoginCode(_) => Template::LoginCode,
            Content::SignUpCode(_) => Template::SignUpCode,
            Content::ContactChangeCode(_) => Template::ContactChangeCode,
            Content::CompanyPurgeCode(_) => Template::CompanyPurgeCode,
            Content::TicketsAwaitingStock { .. } => Template::TicketsAwaitingStock,
            Content::TicketAwaitingLink { .. } => Template::TicketAwaitingLink,
            Content::TicketsAwaitingLinkSummary { .. } => Template::TicketsAwaitingLinkSummary,
            Content::TicketRemovedAtScale { .. } => Template::TicketRemovedAtScale,
            Content::TicketChangedAtScale { .. } => Template::TicketChangedAtScale,
            Content::ScaleAutoReversalCapReached { .. } => Template::ScaleAutoReversalCapReached,
            Content::ScaleAutoReversalsSummary { .. } => Template::ScaleAutoReversalsSummary,
            Content::CertificateExpiring { .. } => Template::CertificateExpiring,
            Content::MemberAdded { .. } => Template::MemberAdded,
            Content::CompanyPurgeScheduled { .. } => Template::CompanyPurgeScheduled,
            Content::CompanyPurgeCanceled { .. } => Template::CompanyPurgeCanceled,
            Content::CompanyExportReady { .. } => Template::CompanyExportReady,
            Content::CompanyPurgedNotice { .. } => Template::CompanyPurgedNotice,
            Content::PaymentAccountChanged { .. } => Template::PaymentAccountChanged,
            Content::WithholdingTaxPaymentChanged { .. } => Template::WithholdingTaxPaymentChanged,
            Content::AccountPeriodReopened { .. } => Template::AccountPeriodReopened,
        }
    }

    pub fn render(&self, channel: Channel, app_name: &str) -> Result<Text, DomainError> {
        if !self.template().supports(channel) {
            return Err(invalid(
                "channel",
                "Canal inválido para este modelo de mensagem.",
            ));
        }

        let (subject, body) = match (self, channel) {
            (Content::LoginCode(code), Channel::Email) => {
                let code = code.as_str();
                (
                    format!("Seu código de acesso: {code}"),
                    format!(
                        "Use o código {code} para entrar no {app_name}. Ele vale por 10 minutos. Se você não pediu este código, ignore esta mensagem."
                    ),
                )
            }
            (Content::LoginCode(code), Channel::WhatsApp) => whatsapp(format!(
                "{} é o seu código de acesso ao {app_name}. Vale por 10 minutos. Não compartilhe este código.",
                code.as_str()
            )),
            (Content::SignUpCode(code), Channel::Email) => {
                let code = code.as_str();
                (
                    format!("Confirme seu cadastro: {code}"),
                    format!(
                        "Use o código {code} para confirmar seu cadastro no {app_name}. Ele vale por 10 minutos. Se você não se cadastrou, ignore esta mensagem."
                    ),
                )
            }
            (Content::SignUpCode(code), Channel::WhatsApp) => whatsapp(format!(
                "{} é o seu código para confirmar o cadastro no {app_name}. Vale por 10 minutos. Não compartilhe este código.",
                code.as_str()
            )),
            (Content::ContactChangeCode(code), Channel::Email) => {
                let code = code.as_str();
                (
                    format!("Confirme seu novo e-mail: {code}"),
                    format!(
                        "Use o código {code} para confirmar este e-mail na sua conta do {app_name}. Ele vale por 10 minutos. Se você não pediu esta alteração, ignore esta mensagem."
                    ),
                )
            }
            (Content::ContactChangeCode(code), Channel::WhatsApp) => whatsapp(format!(
                "{} é o seu código para confirmar este número na sua conta do {app_name}. Vale por 10 minutos. Não compartilhe este código.",
                code.as_str()
            )),
            (Content::CompanyPurgeCode(code), Channel::Email) => {
                let code = code.as_str();
                (
                    format!("Código para apagar a companhia: {code}"),
                    format!(
                        "Use o código {code} para confirmar o pedido para apagar a companhia no {app_name}. Ele vale por 10 minutos. Depois de confirmado, o pedido ainda pode ser cancelado por 24 horas. Se você não fez esse pedido, ignore esta mensagem."
                    ),
                )
            }
            (Content::CompanyPurgeCode(code), Channel::WhatsApp) => whatsapp(format!(
                "{} é o seu código para confirmar o pedido para apagar a companhia no {app_name}. Vale por 10 minutos. Não compartilhe este código.",
                code.as_str()
            )),
            (
                Content::TicketsAwaitingStock {
                    scale_name,
                    ticket_count,
                },
                _,
            ) => whatsapp(tickets_awaiting_stock(scale_name, *ticket_count, app_name)?),
            (
                Content::TicketAwaitingLink {
                    scale_name,
                    scale_code,
                    second_weighing_at,
                    producer_name,
                    missing_product,
                    missing_producer,
                    held,
                    link,
                },
                _,
            ) => whatsapp(ticket_awaiting_link(
                scale_name,
                scale_code,
                second_weighing_at,
                producer_name.as_ref(),
                missing_product.as_ref(),
                missing_producer.as_ref(),
                *held,
                link,
            )?),
            (
                Content::TicketsAwaitingLinkSummary {
                    scale_name,
                    reason,
                    ticket_count,
                    from,
                    to,
                    product_codes,
                    product_code_count,
                    producer_code_count,
                    ceiling_window_start,
                    sent_at,
                    link,
                },
                _,
            ) => whatsapp(tickets_awaiting_link_summary(
                scale_name,
                *reason,
                *ticket_count,
                (from, to),
                ceiling_since(ceiling_window_start.as_ref().unwrap_or(from), sent_at),
                product_codes,
                (*product_code_count, *producer_code_count),
                link,
            )?),
            (
                Content::TicketRemovedAtScale {
                    scale_name,
                    scale_code,
                },
                _,
            ) => whatsapp(format!(
                "O ticket {} da balança {} foi excluído na balança e precisa de revisão em Balança: para revisar.",
                scale_text(scale_code),
                scale_text(scale_name)
            )),
            (
                Content::TicketChangedAtScale {
                    scale_name,
                    scale_code,
                },
                _,
            ) => whatsapp(format!(
                "O ticket {} da balança {} foi alterado na balança e precisa de revisão em Balança: para revisar.",
                scale_text(scale_code),
                scale_text(scale_name)
            )),
            (
                Content::ScaleAutoReversalCapReached {
                    scale_name,
                    daily_cap,
                },
                _,
            ) => whatsapp(scale_auto_reversal_cap_reached(scale_name, *daily_cap)?),
            (
                Content::ScaleAutoReversalsSummary {
                    scale_name,
                    day,
                    ticket_count,
                    scale_codes,
                },
                _,
            ) => whatsapp(scale_auto_reversals_summary(
                scale_name,
                *day,
                *ticket_count,
                scale_codes,
            )?),
            (
                Content::CertificateExpiring {
                    company_name,
                    days_left,
                    expires_at,
                },
                _,
            ) => {
                let when = when(*days_left)?;
                (
                    format!("Certificado digital vence {when}"),
                    format!(
                        "O certificado digital A1 da companhia {company_name} vence {when} ({}). Sem um certificado válido, não é possível emitir notas fiscais. Envie o novo certificado no {app_name}.",
                        date(expires_at)
                    ),
                )
            }
            (
                Content::MemberAdded {
                    company_name,
                    login_with,
                    app_url,
                },
                _,
            ) => (
                format!("Você foi adicionado à companhia {company_name}"),
                format!(
                    "Você foi adicionado à companhia {company_name} no {app_name}. Para acessar, entre com o seu {}{}.",
                    login_with.text(),
                    app_url
                        .as_ref()
                        .map(|url| format!(" em {url}"))
                        .unwrap_or_default()
                ),
            ),
            (
                Content::CompanyPurgeScheduled {
                    company_name,
                    requester_name,
                    purge_at,
                },
                _,
            ) => {
                let purge_on = date(purge_at);
                (
                    format!("A companhia {company_name} será apagada em {purge_on}"),
                    format!(
                        "{requester_name} pediu para apagar a companhia {company_name} do {app_name}. Ela será apagada em {purge_on} às {}. Até lá, qualquer dono pode cancelar o pedido no {app_name}. Depois, os dados serão exportados para os donos e apagados.",
                        time(purge_at)
                    ),
                )
            }
            (
                Content::CompanyPurgeCanceled {
                    company_name,
                    canceled_by_name,
                },
                _,
            ) => (
                format!("Pedido para apagar a companhia {company_name} cancelado"),
                match canceled_by_name {
                    Some(canceled_by_name) => format!(
                        "{canceled_by_name} cancelou o pedido para apagar a companhia {company_name}. Nada foi apagado."
                    ),
                    None => format!(
                        "O pedido para apagar a companhia {company_name} foi cancelado, porque quem pediu não é mais dono dela. Nada foi apagado."
                    ),
                },
            ),
            (
                Content::CompanyExportReady {
                    company_name,
                    expires_at,
                },
                _,
            ) => (
                format!("Os dados da companhia {company_name} estão prontos"),
                format!(
                    "A companhia {company_name} foi apagada do {app_name}. Os dados dela estão em um arquivo .zip que você pode baixar no {app_name} até {}. Guarde os XMLs das notas fiscais por 5 anos: é uma obrigação legal da empresa.",
                    date(expires_at)
                ),
            ),
            (
                Content::CompanyPurgedNotice {
                    company_name,
                    requester_name,
                    expires_at,
                },
                _,
            ) => (
                format!("A companhia {company_name} foi apagada"),
                match expires_at {
                    Some(expires_at) => format!(
                        "A companhia {company_name} foi apagada do {app_name} a pedido de {requester_name}. O arquivo com os dados dela fica disponível para você baixar por 30 dias, até {}.",
                        date(expires_at)
                    ),
                    None => format!(
                        "A companhia {company_name} foi apagada do {app_name} a pedido de {requester_name}. O arquivo com os dados dela ficou com quem pediu."
                    ),
                },
            ),
            (
                Content::PaymentAccountChanged {
                    company_name,
                    partner_name,
                    changed_by_name,
                    method,
                    change,
                    primary,
                },
                _,
            ) => (
                format!("Forma de pagamento de {partner_name} {}", change.done()),
                format!(
                    "{changed_by_name} {} uma forma de pagamento ({}) do parceiro {partner_name} na companhia {company_name}.{} Se você não reconhece essa alteração, confira no {app_name} antes de pagar esse parceiro.",
                    change.action(),
                    method.label(),
                    if *primary {
                        " Ela é a forma de pagamento principal desse parceiro."
                    } else {
                        ""
                    }
                ),
            ),
            (
                Content::WithholdingTaxPaymentChanged {
                    company_name,
                    tax_name,
                    changed_by_name,
                    previous_payee_name,
                    payee_name,
                    previous_due_day,
                    due_day,
                    previous_due_day_adjustment,
                    due_day_adjustment,
                },
                _,
            ) => {
                let (previous_adjustment, adjustment) = match (
                    previous_due_day_adjustment.as_deref(),
                    due_day_adjustment.as_deref(),
                ) {
                    (Some(previous), Some(current)) => {
                        (adjustment_text(previous)?, adjustment_text(current)?)
                    }
                    _ => ("", ""),
                };
                let at_company = company_name
                    .as_ref()
                    .map(|name| format!(" na companhia {name}"))
                    .unwrap_or_default();
                (
                    format!("Pagamento do imposto {tax_name} alterado"),
                    format!(
                        "{changed_by_name} alterou o pagamento do imposto {tax_name}{at_company}. Antes, ele era pago a {}, com vencimento no dia {}{previous_adjustment}. Agora, é pago a {}, com vencimento no dia {}{adjustment}. Se você não reconhece essa alteração, confira no {app_name} antes de pagar esse imposto.",
                        payee(previous_payee_name.as_deref()),
                        checked_due_day(*previous_due_day)?,
                        payee(payee_name.as_deref()),
                        checked_due_day(*due_day)?
                    ),
                )
            }
            (
                Content::AccountPeriodReopened {
                    account_name,
                    reopened_by_name,
                    months,
                    company_months,
                    reason,
                },
                _,
            ) => account_period_reopened(
                account_name.as_deref(),
                reopened_by_name,
                months,
                company_months,
                reason,
                app_name,
            )?,
        };

        Ok(Text {
            subject: (channel == Channel::Email).then_some(subject),
            body,
        })
    }
}

fn whatsapp(body: String) -> (String, String) {
    (String::new(), body)
}

fn tickets_awaiting_stock(
    scale_name: &str,
    ticket_count: i64,
    app_name: &str,
) -> Result<String, DomainError> {
    match ticket_count {
        1 => Ok(format!(
            "Balança {scale_name}: 1 ticket está há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no {app_name}."
        )),
        count if count > 1 => Ok(format!(
            "Balança {scale_name}: {count} tickets estão há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no {app_name}."
        )),
        _ => Err(invalid("ticket_count", "Quantidade de tickets inválida.")),
    }
}

const SUMMARY_PRODUCTS_SHOWN: usize = 5;
const SCALE_TEXT_MAX_CHARS: usize = 80;
const REASON_MAX_CHARS: usize = 200;

fn scale_text(value: &str) -> String {
    cleaned_text(value, SCALE_TEXT_MAX_CHARS)
}

const FORMAT_CHARACTERS: [(char, char); 21] = [
    ('\u{AD}', '\u{AD}'),
    ('\u{600}', '\u{605}'),
    ('\u{61C}', '\u{61C}'),
    ('\u{6DD}', '\u{6DD}'),
    ('\u{70F}', '\u{70F}'),
    ('\u{890}', '\u{891}'),
    ('\u{8E2}', '\u{8E2}'),
    ('\u{180E}', '\u{180E}'),
    ('\u{200B}', '\u{200F}'),
    ('\u{202A}', '\u{202E}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206F}'),
    ('\u{FEFF}', '\u{FEFF}'),
    ('\u{FFF9}', '\u{FFFB}'),
    ('\u{110BD}', '\u{110BD}'),
    ('\u{110CD}', '\u{110CD}'),
    ('\u{13430}', '\u{1343F}'),
    ('\u{1BCA0}', '\u{1BCA3}'),
    ('\u{1D173}', '\u{1D17A}'),
    ('\u{E0001}', '\u{E0001}'),
    ('\u{E0020}', '\u{E007F}'),
];

fn is_format(character: char) -> bool {
    FORMAT_CHARACTERS
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&character))
}

fn cleaned_text(value: &str, max_chars: usize) -> String {
    let without_format: String = value
        .chars()
        .filter(|character| !is_format(*character))
        .collect();
    let cleaned = without_format
        .split(|character: char| character.is_control() || character.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.chars().count() > max_chars {
        let kept: String = cleaned.chars().take(max_chars - 1).collect();
        format!("{}…", kept.trim_end())
    } else {
        cleaned
    }
}

fn account_period_reopened(
    account_name: Option<&str>,
    reopened_by_name: &str,
    months: &[NaiveDate],
    company_months: &[NaiveDate],
    reason: &Personal,
    app_name: &str,
) -> Result<(String, String), DomainError> {
    let months = month_list(months);
    let Some(first_month) = months.first() else {
        return Err(invalid("months", "Informe os meses reabertos."));
    };
    let (subject, account) = match account_name.map(scale_text) {
        Some(name) if !name.is_empty() => (
            format!("Conta {name} reaberta em {first_month}"),
            format!("a conta {name}"),
        ),
        _ => (
            format!("Conta reaberta em {first_month}"),
            "uma conta".to_string(),
        ),
    };
    let company_months = month_list(company_months);
    let company_sentence = match company_months.as_slice() {
        [] => String::new(),
        [month] => format!(" Com isso, o mês {month} também foi reaberto no financeiro."),
        many => format!(
            " Com isso, os meses {} também foram reabertos no financeiro.",
            joined(many)
        ),
    };
    let body = format!(
        "{reopened_by_name} reabriu {account} em {}.{company_sentence} Motivo: «{}». Se você não reconhece essa reabertura, confira no {app_name}.",
        joined(&months),
        cleaned_text(reason.as_str(), REASON_MAX_CHARS)
    );
    Ok((subject, body))
}

fn month_list(months: &[NaiveDate]) -> Vec<String> {
    let mut sorted = months.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut formatted: Vec<String> = sorted
        .iter()
        .map(|month| month.format("%m/%Y").to_string())
        .collect();
    formatted.dedup();
    formatted
}

fn joined(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} e {last}", rest.join(", ")),
    }
}

fn scale_auto_reversal_cap_reached(
    scale_name: &str,
    daily_cap: i64,
) -> Result<String, DomainError> {
    if daily_cap < 1 {
        return Err(invalid("daily_cap", "Limite diário inválido."));
    }
    Ok(format!(
        "A balança {} atingiu o limite de {daily_cap} estornos automáticos nas últimas 24 horas. Os próximos tickets excluídos ou alterados nesta balança vão para revisão em Balança: para revisar.",
        scale_text(scale_name)
    ))
}

fn scale_auto_reversals_summary(
    scale_name: &str,
    day: NaiveDate,
    ticket_count: i64,
    scale_codes: &[String],
) -> Result<String, DomainError> {
    let scale_name = scale_text(scale_name);
    let day = day.format("%d/%m");
    let codes = scale_codes
        .iter()
        .map(|code| scale_text(code))
        .collect::<Vec<_>>()
        .join(", ");
    match ticket_count {
        1 => Ok(format!(
            "Ontem, {day}, 1 ticket da balança {scale_name} foi estornado automaticamente porque foi excluído na balança: {codes}. Veja em Tickets, no filtro «Excluídos na balança»."
        )),
        count if count > 1 => Ok(format!(
            "Ontem, {day}, {count} tickets da balança {scale_name} foram estornados automaticamente porque foram excluídos na balança: {codes}. Veja em Tickets, no filtro «Excluídos na balança»."
        )),
        _ => Err(invalid("ticket_count", "Quantidade de tickets inválida.")),
    }
}

#[allow(clippy::too_many_arguments)]
fn ticket_awaiting_link(
    scale_name: &str,
    scale_code: &str,
    second_weighing_at: &DateTime<Utc>,
    producer_name: Option<&Personal>,
    missing_product: Option<&MissingProduct>,
    missing_producer: Option<&MissingProducer>,
    held: bool,
    link: &str,
) -> Result<String, DomainError> {
    let missing = match (missing_product, missing_producer) {
        (Some(product), Some(producer)) => {
            format!("{} e {}", product_text(product), producer_text(producer))
        }
        (Some(product), None) => product_text(product),
        (None, Some(producer)) => producer_text(producer),
        (None, None) => {
            return Err(invalid("missing", "Nenhum vínculo faltando."));
        }
    };
    let scale_name = scale_text(scale_name);
    let scale_code = scale_text(scale_code);
    let producer = match producer_name {
        Some(name) => format!(", produtor {}", scale_text(name.as_str())),
        None => String::new(),
    };
    let night = if held {
        " Ele chegou durante a noite."
    } else {
        ""
    };
    Ok(format!(
        "Balança {scale_name}: o ticket nº {scale_code} de {} às {}{producer}, está aguardando vínculo.{night} Falta vincular: {missing}. Vincule em: {link}",
        date(second_weighing_at),
        time(second_weighing_at)
    ))
}

fn product_text(product: &MissingProduct) -> String {
    let code = scale_text(&product.code);
    match &product.name {
        Some(name) => format!("produto «{}» (código {code})", scale_text(name)),
        None => format!("produto (código {code})"),
    }
}

fn producer_text(producer: &MissingProducer) -> String {
    match &producer.code {
        Some(code) => format!("produtor (código {})", producer_code_text(code.as_str())),
        None => "produtor (o ticket veio sem produtor)".to_string(),
    }
}

fn producer_code_text(code: &str) -> String {
    let cleaned = scale_text(code);
    let digits: String = cleaned
        .chars()
        .filter(|character| !matches!(character, '.' | '-' | '/' | ' '))
        .collect();
    if matches!(digits.len(), 11 | 14) && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        format!("***{}", &digits[digits.len() - 4..])
    } else {
        cleaned
    }
}

#[allow(clippy::too_many_arguments)]
fn tickets_awaiting_link_summary(
    scale_name: &str,
    reason: SummaryReason,
    ticket_count: i64,
    (from, to): (&DateTime<Utc>, &DateTime<Utc>),
    ceiling_since: String,
    product_codes: &[MissingProduct],
    (product_code_count, producer_code_count): (i64, i64),
    link: &str,
) -> Result<String, DomainError> {
    if ticket_count < 1 {
        return Err(invalid("ticket_count", "Quantidade de tickets inválida."));
    }
    if product_code_count < 0 || producer_code_count < 0 {
        return Err(invalid("code_count", "Quantidade de códigos inválida."));
    }
    let scale_name = scale_text(scale_name);
    let single = ticket_count == 1;
    let tickets = if single {
        "1 ticket".to_string()
    } else {
        format!("{ticket_count} tickets")
    };
    let intro = match reason {
        SummaryReason::CatchUp => {
            let range = if date(from) == date(to) {
                format!("em {}", date(from))
            } else {
                format!("entre {} e {}", date(from), date(to))
            };
            if single {
                format!("{tickets} enviado {range} aguarda vínculo.")
            } else {
                format!("{tickets} enviados {range} aguardam vínculo.")
            }
        }
        SummaryReason::Night => {
            if single {
                format!("{tickets} chegou entre 22h e 6h e aguarda vínculo.")
            } else {
                format!("{tickets} chegaram entre 22h e 6h e aguardam vínculo.")
            }
        }
        SummaryReason::Ceiling => {
            let rest = "passamos de 20 avisos nesta hora e juntamos o restante aqui.";
            if single {
                format!("mais {tickets} aguarda vínculo desde {ceiling_since}; {rest}")
            } else {
                format!("mais {tickets} aguardam vínculo desde {ceiling_since}; {rest}")
            }
        }
    };
    let products = if product_code_count > 0 {
        let shown: Vec<String> = product_codes
            .iter()
            .take(SUMMARY_PRODUCTS_SHOWN)
            .map(|product| match &product.name {
                Some(name) => format!("{} ({})", scale_text(name), scale_text(&product.code)),
                None => scale_text(&product.code),
            })
            .collect();
        let more = product_code_count - shown.len() as i64;
        let more = if more > 0 {
            format!(" e mais {more}")
        } else {
            String::new()
        };
        let noun = if product_code_count == 1 {
            "código de produto"
        } else {
            "códigos de produto"
        };
        Some(format!(
            "{product_code_count} {noun}: {}{more}",
            shown.join(", ")
        ))
    } else {
        None
    };
    let producers = (producer_code_count > 0).then(|| {
        let noun = if producer_code_count == 1 {
            "código de produtor"
        } else {
            "códigos de produtor"
        };
        format!("{producer_code_count} {noun}")
    });
    let missing = match (products, producers) {
        (Some(products), Some(producers)) => format!(" Faltam {products} e {producers}."),
        (Some(only), None) | (None, Some(only)) => format!(" Faltam {only}."),
        (None, None) => String::new(),
    };
    Ok(format!(
        "Balança {scale_name}: {intro}{missing} Vincule em: {link}"
    ))
}

fn ceiling_since(start: &DateTime<Utc>, sent_at: &DateTime<Utc>) -> String {
    if date(start) == date(sent_at) {
        time(start)
    } else {
        start
            .with_timezone(&Sao_Paulo)
            .format("%d/%m %H:%M")
            .to_string()
    }
}

fn when(days_left: i64) -> Result<String, DomainError> {
    match days_left {
        0 => Ok("hoje".to_string()),
        1 => Ok("amanhã".to_string()),
        days if days >= 2 => Ok(format!("em {days} dias")),
        _ => Err(invalid("days_left", "Dias restantes inválidos.")),
    }
}

fn payee(name: Option<&str>) -> &str {
    name.unwrap_or(REMOVED_PAYEE)
}

fn adjustment_text(adjustment: &str) -> Result<&'static str, DomainError> {
    match adjustment {
        "previous_business_day" => {
            Ok(", antecipado para o dia útil anterior quando não há expediente")
        }
        "none" => Ok(", mantido mesmo quando não há expediente"),
        _ => Err(invalid(
            "due_day_adjustment",
            "Ajuste do vencimento inválido.",
        )),
    }
}

fn checked_due_day(day: i16) -> Result<i16, DomainError> {
    if (1..=31).contains(&day) {
        Ok(day)
    } else {
        Err(invalid("due_day", "Dia de vencimento inválido."))
    }
}

fn date(at: &DateTime<Utc>) -> String {
    at.with_timezone(&Sao_Paulo).format("%d/%m/%Y").to_string()
}

fn time(at: &DateTime<Utc>) -> String {
    at.with_timezone(&Sao_Paulo).format("%H:%M").to_string()
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    const APP: &str = "Safra";

    fn code() -> Code {
        Code::new("123456").unwrap()
    }

    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
            .unwrap()
    }

    fn email(content: &Content) -> (String, String) {
        let text = content.render(Channel::Email, APP).unwrap();
        (text.subject.unwrap(), text.body)
    }

    fn whatsapp_text(content: &Content) -> String {
        let text = content.render(Channel::WhatsApp, APP).unwrap();
        assert_eq!(text.subject, None);
        text.body
    }

    const LINK: &str =
        "https://app.example.com/balanca/tickets?situacao=awaiting_links&balanca=S&periodo=todos";

    fn product(code: &str, name: Option<&str>) -> MissingProduct {
        MissingProduct {
            code: code.to_string(),
            name: name.map(str::to_string),
        }
    }

    fn single(
        missing_product: Option<MissingProduct>,
        missing_producer: Option<MissingProducer>,
        held: bool,
    ) -> Content {
        Content::TicketAwaitingLink {
            scale_name: "Entrada".to_string(),
            scale_code: "1234".to_string(),
            second_weighing_at: at(2026, 10, 30, 15, 5),
            producer_name: Some(Personal::new("João da Silva")),
            missing_product,
            missing_producer,
            held,
            link: LINK.to_string(),
        }
    }

    fn summary(
        reason: SummaryReason,
        ticket_count: i64,
        products: usize,
        producers: i64,
    ) -> Content {
        Content::TicketsAwaitingLinkSummary {
            scale_name: "Entrada".to_string(),
            reason,
            ticket_count,
            from: at(2026, 10, 28, 13, 0),
            to: at(2026, 10, 30, 15, 0),
            product_codes: (1..=products.min(10))
                .map(|n| product(&format!("P{n}"), Some(&format!("Soja {n}"))))
                .collect(),
            product_code_count: products as i64,
            producer_code_count: producers,
            ceiling_window_start: (reason == SummaryReason::Ceiling)
                .then(|| at(2026, 10, 30, 14, 0)),
            sent_at: at(2026, 10, 30, 15, 1),
            link: LINK.to_string(),
        }
    }

    #[test]
    fn the_single_alert_names_ticket_producer_product_and_link() {
        let content = single(Some(product("P1", Some("Soja"))), None, false);

        assert_eq!(content.template(), Template::TicketAwaitingLink);
        assert_eq!(
            whatsapp_text(&content),
            format!(
                "Balança Entrada: o ticket nº 1234 de 30/10/2026 às 12:05, produtor João da Silva, está aguardando vínculo. Falta vincular: produto «Soja» (código P1). Vincule em: {LINK}"
            )
        );
    }

    #[test]
    fn the_single_alert_names_a_missing_producer_and_both_when_both_miss() {
        let producer = MissingProducer {
            code: Some(Personal::new("777")),
        };

        let only = whatsapp_text(&single(None, Some(producer.clone()), false));
        let both = whatsapp_text(&single(Some(product("P1", None)), Some(producer), false));

        assert!(
            only.contains("Falta vincular: produtor (código 777)."),
            "{only}"
        );
        assert!(
            both.contains("Falta vincular: produto (código P1) e produtor (código 777)."),
            "{both}"
        );
    }

    #[test]
    fn the_single_alert_masks_a_producer_code_that_looks_like_a_cpf_or_a_cnpj() {
        let text = |code: &str| {
            whatsapp_text(&single(
                None,
                Some(MissingProducer {
                    code: Some(Personal::new(code)),
                }),
                false,
            ))
        };

        let cpf = text("123.456.789-09");
        let cnpj = text("12.345.678/0001-95");
        let bare_cpf = text("12345678909");
        let bare_cnpj = text("12345678000195");
        let common = text("PROD-0042");

        assert!(cpf.contains("produtor (código ***8909)."), "{cpf}");
        assert!(!cpf.contains("123.456"), "{cpf}");
        assert!(cnpj.contains("produtor (código ***0195)."), "{cnpj}");
        assert!(
            bare_cpf.contains("produtor (código ***8909)."),
            "{bare_cpf}"
        );
        assert!(
            bare_cnpj.contains("produtor (código ***0195)."),
            "{bare_cnpj}"
        );
        assert!(!bare_cnpj.contains("12345678"), "{bare_cnpj}");
        assert!(common.contains("produtor (código PROD-0042)."), "{common}");
        assert!(text("1234567890").contains("(código 1234567890)."));
        assert!(text("1234567890A").contains("(código 1234567890A)."));
    }

    #[test]
    fn the_single_alert_says_when_the_ticket_has_no_producer_and_leaves_out_a_missing_name() {
        let mut content = single(None, Some(MissingProducer { code: None }), false);
        if let Content::TicketAwaitingLink { producer_name, .. } = &mut content {
            *producer_name = None;
        }

        let body = whatsapp_text(&content);

        assert!(body.contains("às 12:05, está aguardando"), "{body}");
        assert!(
            body.contains("produtor (o ticket veio sem produtor)"),
            "{body}"
        );
        assert!(!body.contains("produtor ,"), "{body}");
    }

    #[test]
    fn a_held_single_alert_mentions_the_night() {
        let body = whatsapp_text(&single(Some(product("P1", None)), None, true));

        assert!(body.contains("Ele chegou durante a noite."), "{body}");
    }

    #[test]
    fn the_single_alert_needs_something_missing() {
        assert!(matches!(
            single(None, None, false).render(Channel::WhatsApp, APP),
            Err(DomainError::Invalid {
                field: "missing",
                ..
            })
        ));
    }

    #[test]
    fn the_awaiting_link_alerts_do_not_go_by_email() {
        for content in [
            single(Some(product("P1", None)), None, false),
            summary(SummaryReason::Night, 4, 1, 1),
        ] {
            assert!(matches!(
                content.render(Channel::Email, APP),
                Err(DomainError::Invalid {
                    field: "channel",
                    ..
                })
            ));
        }
    }

    #[test]
    fn the_catch_up_summary_counts_tickets_dates_and_codes() {
        assert_eq!(
            whatsapp_text(&summary(SummaryReason::CatchUp, 42, 2, 3)),
            format!(
                "Balança Entrada: 42 tickets enviados entre 28/10/2026 e 30/10/2026 aguardam vínculo. Faltam 2 códigos de produto: Soja 1 (P1), Soja 2 (P2) e 3 códigos de produtor. Vincule em: {LINK}"
            )
        );
    }

    #[test]
    fn the_summaries_use_the_singular() {
        let catch_up = whatsapp_text(&summary(SummaryReason::CatchUp, 1, 1, 1));
        let night = whatsapp_text(&summary(SummaryReason::Night, 1, 0, 1));

        assert!(
            catch_up.contains(
                "1 ticket enviado entre 28/10/2026 e 30/10/2026 aguarda vínculo. Faltam 1 código de produto: Soja 1 (P1) e 1 código de produtor."
            ),
            "{catch_up}"
        );
        assert!(
            night.contains(
                "1 ticket chegou entre 22h e 6h e aguarda vínculo. Faltam 1 código de produtor."
            ),
            "{night}"
        );
    }

    #[test]
    fn the_night_and_ceiling_summaries_have_their_own_reason() {
        let night = whatsapp_text(&summary(SummaryReason::Night, 4, 1, 0));
        let ceiling = whatsapp_text(&summary(SummaryReason::Ceiling, 7, 1, 0));

        assert!(
            night.contains("4 tickets chegaram entre 22h e 6h e aguardam vínculo. Faltam 1 código de produto: Soja 1 (P1)."),
            "{night}"
        );
        assert!(
            ceiling.contains(
                "mais 7 tickets aguardam vínculo desde 11:00; passamos de 20 avisos nesta hora e juntamos o restante aqui."
            ),
            "{ceiling}"
        );
    }

    #[test]
    fn the_ceiling_summary_starts_at_its_hour_and_dates_it_when_it_is_not_today() {
        let since = |window: Option<DateTime<Utc>>, sent_at: DateTime<Utc>| {
            let mut content = summary(SummaryReason::Ceiling, 1, 0, 1);
            if let Content::TicketsAwaitingLinkSummary {
                ceiling_window_start,
                sent_at: sent,
                ..
            } = &mut content
            {
                *ceiling_window_start = window;
                *sent = sent_at;
            }
            whatsapp_text(&content)
        };

        let today = since(Some(at(2026, 10, 30, 20, 0)), at(2026, 10, 30, 21, 0));
        let yesterday = since(Some(at(2026, 10, 30, 0, 0)), at(2026, 10, 30, 12, 0));
        let without_window = since(None, at(2026, 10, 28, 14, 0));

        assert!(today.contains("aguarda vínculo desde 17:00;"), "{today}");
        assert!(
            yesterday.contains("aguarda vínculo desde 29/10 21:00;"),
            "{yesterday}"
        );
        assert!(
            without_window.contains("aguarda vínculo desde 10:00;"),
            "{without_window}"
        );
    }

    #[test]
    fn the_summary_cuts_the_product_list_at_five() {
        let body = whatsapp_text(&summary(SummaryReason::Night, 9, 8, 0));

        assert!(body.contains("Soja 5 (P5) e mais 3."), "{body}");
        assert!(!body.contains("Soja 6"), "{body}");
    }

    #[test]
    fn the_summary_rejects_invalid_counts() {
        for content in [
            summary(SummaryReason::Night, 0, 1, 0),
            summary(SummaryReason::Night, 2, 1, -1),
        ] {
            assert!(matches!(
                content.render(Channel::WhatsApp, APP),
                Err(DomainError::Invalid { .. })
            ));
        }
    }

    #[test]
    fn the_debug_of_the_alert_does_not_show_the_producer() {
        let content = single(
            None,
            Some(MissingProducer {
                code: Some(Personal::new("12345678901")),
            }),
            false,
        );

        let debug = format!("{content:?}");

        assert!(!debug.contains("João"), "{debug}");
        assert!(!debug.contains("12345678901"), "{debug}");
    }

    #[test]
    fn a_ticket_removed_at_scale_asks_for_its_review() {
        let content = Content::TicketRemovedAtScale {
            scale_name: "Entrada".to_string(),
            scale_code: "2148".to_string(),
        };

        assert_eq!(
            whatsapp_text(&content),
            "O ticket 2148 da balança Entrada foi excluído na balança e precisa de revisão em Balança: para revisar."
        );
    }

    #[test]
    fn a_ticket_changed_at_scale_asks_for_its_review() {
        let content = Content::TicketChangedAtScale {
            scale_name: "Entrada".to_string(),
            scale_code: "2148".to_string(),
        };

        assert_eq!(
            whatsapp_text(&content),
            "O ticket 2148 da balança Entrada foi alterado na balança e precisa de revisão em Balança: para revisar."
        );
    }

    #[test]
    fn the_cap_notice_names_the_scale_and_its_limit() {
        let content = Content::ScaleAutoReversalCapReached {
            scale_name: "Entrada".to_string(),
            daily_cap: 3,
        };

        assert_eq!(
            whatsapp_text(&content),
            "A balança Entrada atingiu o limite de 3 estornos automáticos nas últimas 24 horas. Os próximos tickets excluídos ou alterados nesta balança vão para revisão em Balança: para revisar."
        );
    }

    #[test]
    fn the_cap_notice_rejects_a_limit_below_one() {
        let content = Content::ScaleAutoReversalCapReached {
            scale_name: "Entrada".to_string(),
            daily_cap: 0,
        };

        assert!(matches!(
            content.render(Channel::WhatsApp, APP),
            Err(DomainError::Invalid {
                field: "daily_cap",
                ..
            })
        ));
    }

    fn auto_reversals(ticket_count: i64, codes: &[&str]) -> Content {
        Content::ScaleAutoReversalsSummary {
            scale_name: "Entrada".to_string(),
            day: NaiveDate::from_ymd_opt(2026, 12, 13).unwrap(),
            ticket_count,
            scale_codes: codes.iter().map(|code| code.to_string()).collect(),
        }
    }

    #[test]
    fn the_auto_reversal_summary_lists_yesterdays_codes() {
        assert_eq!(
            whatsapp_text(&auto_reversals(3, &["2148", "2149", "2150"])),
            "Ontem, 13/12, 3 tickets da balança Entrada foram estornados automaticamente porque foram excluídos na balança: 2148, 2149, 2150. Veja em Tickets, no filtro «Excluídos na balança»."
        );
    }

    #[test]
    fn the_auto_reversal_summary_uses_the_singular_for_one_ticket() {
        assert_eq!(
            whatsapp_text(&auto_reversals(1, &["2148"])),
            "Ontem, 13/12, 1 ticket da balança Entrada foi estornado automaticamente porque foi excluído na balança: 2148. Veja em Tickets, no filtro «Excluídos na balança»."
        );
    }

    #[test]
    fn the_auto_reversal_summary_rejects_an_empty_count() {
        assert!(matches!(
            auto_reversals(0, &[]).render(Channel::WhatsApp, APP),
            Err(DomainError::Invalid {
                field: "ticket_count",
                ..
            })
        ));
    }

    #[test]
    fn the_scale_notices_clean_the_texts_from_the_scale() {
        let content = Content::TicketRemovedAtScale {
            scale_name: "Entrada\n\nFALSO".to_string(),
            scale_code: "21\u{202e}48".to_string(),
        };

        let body = whatsapp_text(&content);

        assert!(
            body.starts_with("O ticket 2148 da balança Entrada FALSO foi"),
            "{body}"
        );
    }

    #[test]
    fn texts_from_the_scale_lose_control_characters_and_line_breaks() {
        let mut content = single(
            Some(product("P\n1", Some("Soja\r\nGrão\t\u{7}x"))),
            Some(MissingProducer {
                code: Some(Personal::new("12\n34")),
            }),
            false,
        );
        if let Content::TicketAwaitingLink {
            producer_name,
            scale_name,
            ..
        } = &mut content
        {
            *producer_name = Some(Personal::new("João\nda\u{0}Silva\u{202e}"));
            *scale_name = "Entrada\n\nFALSO".to_string();
        }

        let body = whatsapp_text(&content);

        assert!(!body.contains('\r') && !body.contains('\t') && !body.contains('\u{7}'));
        assert_eq!(body.matches('\n').count(), 0, "{body}");
        assert!(body.contains("Balança Entrada FALSO:"), "{body}");
        assert!(body.contains("produtor João da Silva,"), "{body}");
        assert!(
            body.contains("produto «Soja Grão x» (código P 1)"),
            "{body}"
        );
        assert!(body.contains("produtor (código 12 34)"), "{body}");
    }

    #[test]
    fn long_texts_from_the_scale_are_cut_with_an_ellipsis() {
        let long = "a".repeat(200);
        let mut content = single(Some(product("P1", Some(&long))), None, false);
        if let Content::TicketAwaitingLink { producer_name, .. } = &mut content {
            *producer_name = Some(Personal::new(long.clone()));
        }

        let body = whatsapp_text(&content);

        let cut = format!("{}…", "a".repeat(79));
        assert!(body.contains(&format!("produtor {cut},")), "{body}");
        assert!(body.contains(&format!("«{cut}»")), "{body}");
        assert!(!body.contains(&"a".repeat(80)), "{body}");
    }

    #[test]
    fn the_summary_cleans_the_scale_and_product_texts_too() {
        let mut content = summary(SummaryReason::Night, 4, 1, 0);
        if let Content::TicketsAwaitingLinkSummary {
            scale_name,
            product_codes,
            ..
        } = &mut content
        {
            *scale_name = "En\ntrada".to_string();
            product_codes[0].name = Some(format!("So\nja{}", "b".repeat(100)));
        }

        let body = whatsapp_text(&content);

        assert!(body.contains("Balança En trada:"), "{body}");
        assert!(!body.contains('\n'), "{body}");
        assert!(body.contains('…'), "{body}");
    }

    #[test]
    fn each_code_purpose_has_its_own_template() {
        assert_eq!(
            Content::code(LoginCodePurpose::Login, code()).template(),
            Template::LoginCode
        );
        assert_eq!(
            Content::code(LoginCodePurpose::SignUp, code()).template(),
            Template::SignUpCode
        );
        assert_eq!(
            Content::code(LoginCodePurpose::ContactChange, code()).template(),
            Template::ContactChangeCode
        );
        assert_eq!(
            Content::code(LoginCodePurpose::CompanyPurge, code()).template(),
            Template::CompanyPurgeCode
        );
    }

    #[test]
    fn renders_the_login_code() {
        let content = Content::LoginCode(code());

        assert_eq!(
            email(&content),
            (
                "Seu código de acesso: 123456".to_string(),
                "Use o código 123456 para entrar no Safra. Ele vale por 10 minutos. Se você não pediu este código, ignore esta mensagem.".to_string()
            )
        );
        assert_eq!(
            whatsapp_text(&content),
            "123456 é o seu código de acesso ao Safra. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn renders_the_sign_up_code() {
        let content = Content::SignUpCode(code());

        assert_eq!(
            email(&content),
            (
                "Confirme seu cadastro: 123456".to_string(),
                "Use o código 123456 para confirmar seu cadastro no Safra. Ele vale por 10 minutos. Se você não se cadastrou, ignore esta mensagem.".to_string()
            )
        );
        assert_eq!(
            whatsapp_text(&content),
            "123456 é o seu código para confirmar o cadastro no Safra. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn renders_the_contact_change_code() {
        let content = Content::ContactChangeCode(code());

        assert_eq!(
            email(&content),
            (
                "Confirme seu novo e-mail: 123456".to_string(),
                "Use o código 123456 para confirmar este e-mail na sua conta do Safra. Ele vale por 10 minutos. Se você não pediu esta alteração, ignore esta mensagem.".to_string()
            )
        );
        assert_eq!(
            whatsapp_text(&content),
            "123456 é o seu código para confirmar este número na sua conta do Safra. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn renders_the_company_purge_code() {
        let content = Content::CompanyPurgeCode(code());

        assert_eq!(
            email(&content),
            (
                "Código para apagar a companhia: 123456".to_string(),
                "Use o código 123456 para confirmar o pedido para apagar a companhia no Safra. Ele vale por 10 minutos. Depois de confirmado, o pedido ainda pode ser cancelado por 24 horas. Se você não fez esse pedido, ignore esta mensagem.".to_string()
            )
        );
        assert_eq!(
            whatsapp_text(&content),
            "123456 é o seu código para confirmar o pedido para apagar a companhia no Safra. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn renders_the_alert_of_one_ticket_in_the_singular() {
        let content = Content::TicketsAwaitingStock {
            scale_name: "Balança 1".to_string(),
            ticket_count: 1,
        };

        assert_eq!(
            whatsapp_text(&content),
            "Balança Balança 1: 1 ticket está há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Safra."
        );
    }

    #[test]
    fn renders_the_alert_of_several_tickets_in_the_plural() {
        let content = Content::TicketsAwaitingStock {
            scale_name: "Entrada".to_string(),
            ticket_count: 3,
        };

        assert_eq!(
            whatsapp_text(&content),
            "Balança Entrada: 3 tickets estão há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Safra."
        );
    }

    #[test]
    fn the_tickets_alert_is_not_rendered_for_email() {
        let content = Content::TicketsAwaitingStock {
            scale_name: "Entrada".to_string(),
            ticket_count: 3,
        };

        assert!(matches!(
            content.render(Channel::Email, APP),
            Err(DomainError::Invalid {
                field: "channel",
                ..
            })
        ));
    }

    #[test]
    fn rejects_an_alert_without_tickets() {
        let content = Content::TicketsAwaitingStock {
            scale_name: "Entrada".to_string(),
            ticket_count: 0,
        };

        assert!(matches!(
            content.render(Channel::WhatsApp, APP),
            Err(DomainError::Invalid {
                field: "ticket_count",
                ..
            })
        ));
    }

    fn certificate(days_left: i64) -> Content {
        Content::CertificateExpiring {
            company_name: "Cerealista Boa Safra".to_string(),
            days_left,
            expires_at: at(2026, 11, 13, 12, 0),
        }
    }

    #[test]
    fn renders_the_certificate_warning_days_ahead() {
        assert_eq!(
            email(&certificate(30)),
            (
                "Certificado digital vence em 30 dias".to_string(),
                "O certificado digital A1 da companhia Cerealista Boa Safra vence em 30 dias (13/11/2026). Sem um certificado válido, não é possível emitir notas fiscais. Envie o novo certificado no Safra.".to_string()
            )
        );
        assert_eq!(
            whatsapp_text(&certificate(2)),
            "O certificado digital A1 da companhia Cerealista Boa Safra vence em 2 dias (13/11/2026). Sem um certificado válido, não é possível emitir notas fiscais. Envie o novo certificado no Safra."
        );
    }

    #[test]
    fn the_certificate_expires_tomorrow_with_one_day_left() {
        assert_eq!(email(&certificate(1)).0, "Certificado digital vence amanhã");
    }

    #[test]
    fn the_certificate_expires_today_with_zero_days_left() {
        let (subject, body) = email(&certificate(0));

        assert_eq!(subject, "Certificado digital vence hoje");
        assert!(body.contains("vence hoje (13/11/2026)"));
    }

    #[test]
    fn rejects_a_certificate_warning_after_it_expired() {
        assert!(matches!(
            certificate(-1).render(Channel::Email, APP),
            Err(DomainError::Invalid {
                field: "days_left",
                ..
            })
        ));
    }

    #[test]
    fn dates_are_in_brasilia_time() {
        let content = Content::CertificateExpiring {
            company_name: "Fazenda".to_string(),
            days_left: 7,
            expires_at: at(2026, 11, 14, 1, 30),
        };

        assert!(email(&content).1.contains("(13/11/2026)"));
    }

    #[test]
    fn renders_the_member_added_notice() {
        let content = Content::MemberAdded {
            company_name: "Cerealista Boa Safra".to_string(),
            login_with: LoginWith::EmailOrPhone,
            app_url: None,
        };
        let expected_body = "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu e-mail ou telefone.";

        assert_eq!(
            email(&content),
            (
                "Você foi adicionado à companhia Cerealista Boa Safra".to_string(),
                expected_body.to_string()
            )
        );
        assert_eq!(whatsapp_text(&content), expected_body);
    }

    #[test]
    fn ac30_the_member_added_notice_names_the_way_in_that_the_recipient_has() {
        let body = |login_with| {
            whatsapp_text(&Content::MemberAdded {
                company_name: "Cerealista Boa Safra".to_string(),
                login_with,
                app_url: Some("https://app.example.com".to_string()),
            })
        };

        assert_eq!(
            body(LoginWith::Phone),
            "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu telefone em https://app.example.com."
        );
        assert_eq!(
            body(LoginWith::EmailOrPhone),
            "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu e-mail ou telefone em https://app.example.com."
        );
        assert_eq!(
            body(LoginWith::Email),
            "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu e-mail em https://app.example.com."
        );
    }

    #[test]
    fn renders_the_purge_scheduled_notice_with_the_brasilia_date_and_time() {
        let content = Content::CompanyPurgeScheduled {
            company_name: "Fazenda Santa Rita".to_string(),
            requester_name: "Ana".to_string(),
            purge_at: at(2026, 10, 16, 1, 5),
        };

        assert_eq!(
            email(&content),
            (
                "A companhia Fazenda Santa Rita será apagada em 15/10/2026".to_string(),
                "Ana pediu para apagar a companhia Fazenda Santa Rita do Safra. Ela será apagada em 15/10/2026 às 22:05. Até lá, qualquer dono pode cancelar o pedido no Safra. Depois, os dados serão exportados para os donos e apagados.".to_string()
            )
        );
    }

    #[test]
    fn renders_the_purge_canceled_notice_with_who_canceled() {
        let content = Content::CompanyPurgeCanceled {
            company_name: "Fazenda Santa Rita".to_string(),
            canceled_by_name: Some("Bruno".to_string()),
        };

        assert_eq!(
            email(&content),
            (
                "Pedido para apagar a companhia Fazenda Santa Rita cancelado".to_string(),
                "Bruno cancelou o pedido para apagar a companhia Fazenda Santa Rita. Nada foi apagado.".to_string()
            )
        );
    }

    #[test]
    fn renders_the_purge_canceled_notice_when_the_requester_is_no_longer_an_owner() {
        let content = Content::CompanyPurgeCanceled {
            company_name: "Fazenda Santa Rita".to_string(),
            canceled_by_name: None,
        };

        assert_eq!(
            whatsapp_text(&content),
            "O pedido para apagar a companhia Fazenda Santa Rita foi cancelado, porque quem pediu não é mais dono dela. Nada foi apagado."
        );
    }

    #[test]
    fn renders_the_export_ready_notice() {
        let content = Content::CompanyExportReady {
            company_name: "Fazenda Santa Rita".to_string(),
            expires_at: at(2026, 11, 15, 2, 0),
        };

        assert_eq!(
            email(&content),
            (
                "Os dados da companhia Fazenda Santa Rita estão prontos".to_string(),
                "A companhia Fazenda Santa Rita foi apagada do Safra. Os dados dela estão em um arquivo .zip que você pode baixar no Safra até 14/11/2026. Guarde os XMLs das notas fiscais por 5 anos: é uma obrigação legal da empresa.".to_string()
            )
        );
    }

    #[test]
    fn renders_the_company_purged_notice_with_the_last_day_of_the_file() {
        let content = Content::CompanyPurgedNotice {
            company_name: "Fazenda Santa Rita".to_string(),
            requester_name: "Ana".to_string(),
            expires_at: Some(at(2026, 11, 15, 2, 0)),
        };

        assert_eq!(
            email(&content),
            (
                "A companhia Fazenda Santa Rita foi apagada".to_string(),
                "A companhia Fazenda Santa Rita foi apagada do Safra a pedido de Ana. O arquivo com os dados dela fica disponível para você baixar por 30 dias, até 14/11/2026.".to_string()
            )
        );
    }

    #[test]
    fn renders_the_company_purged_notice_of_a_file_only_the_requester_can_download() {
        let content = Content::CompanyPurgedNotice {
            company_name: "Fazenda Santa Rita".to_string(),
            requester_name: "Ana".to_string(),
            expires_at: None,
        };

        assert_eq!(
            email(&content),
            (
                "A companhia Fazenda Santa Rita foi apagada".to_string(),
                "A companhia Fazenda Santa Rita foi apagada do Safra a pedido de Ana. O arquivo com os dados dela ficou com quem pediu.".to_string()
            )
        );
    }

    fn payment_account(change: AccountChange, method: PaymentMethod, primary: bool) -> Content {
        Content::PaymentAccountChanged {
            company_name: "Fazenda Santa Rita".to_string(),
            partner_name: "João".to_string(),
            changed_by_name: "Ana".to_string(),
            method,
            change,
            primary,
        }
    }

    #[test]
    fn renders_the_payment_account_added_notice_of_the_primary_account() {
        let content = payment_account(AccountChange::Added, PaymentMethod::Pix, true);
        let expected_body = "Ana cadastrou uma forma de pagamento (PIX) do parceiro João na companhia Fazenda Santa Rita. Ela é a forma de pagamento principal desse parceiro. Se você não reconhece essa alteração, confira no Safra antes de pagar esse parceiro.";

        assert_eq!(
            email(&content),
            (
                "Forma de pagamento de João cadastrada".to_string(),
                expected_body.to_string()
            )
        );
        assert_eq!(whatsapp_text(&content), expected_body);
    }

    #[test]
    fn renders_the_payment_account_changed_notice_of_an_account_that_is_not_the_primary() {
        let content = payment_account(AccountChange::Updated, PaymentMethod::BankAccount, false);

        assert_eq!(
            email(&content),
            (
                "Forma de pagamento de João alterada".to_string(),
                "Ana alterou uma forma de pagamento (conta bancária) do parceiro João na companhia Fazenda Santa Rita. Se você não reconhece essa alteração, confira no Safra antes de pagar esse parceiro.".to_string()
            )
        );
    }

    #[test]
    fn renders_the_notice_of_an_account_made_primary_as_changed_and_primary() {
        let content = payment_account(AccountChange::Updated, PaymentMethod::Cash, true);
        let expected_body = "Ana alterou uma forma de pagamento (dinheiro) do parceiro João na companhia Fazenda Santa Rita. Ela é a forma de pagamento principal desse parceiro. Se você não reconhece essa alteração, confira no Safra antes de pagar esse parceiro.";

        assert_eq!(
            email(&content),
            (
                "Forma de pagamento de João alterada".to_string(),
                expected_body.to_string()
            )
        );
        assert_eq!(whatsapp_text(&content), expected_body);
    }

    #[test]
    fn the_payment_account_notice_only_mentions_the_primary_when_it_is() {
        for change in [AccountChange::Added, AccountChange::Updated] {
            let primary = whatsapp_text(&payment_account(change, PaymentMethod::Pix, true));
            let other = whatsapp_text(&payment_account(change, PaymentMethod::Pix, false));

            assert!(primary.contains("principal"), "{primary}");
            assert!(!other.contains("principal"), "{other}");
        }
    }

    #[test]
    fn the_payment_account_notice_names_each_method_in_portuguese() {
        for (method, label) in [
            (PaymentMethod::Pix, "(PIX)"),
            (PaymentMethod::BankAccount, "(conta bancária)"),
            (PaymentMethod::Boleto, "(boleto)"),
            (PaymentMethod::Check, "(cheque)"),
            (PaymentMethod::Cash, "(dinheiro)"),
        ] {
            let body = whatsapp_text(&payment_account(AccountChange::Added, method, false));

            assert!(body.contains(label), "{body}");
        }
    }

    fn withholding_tax_payment(
        previous_payee_name: Option<&str>,
        payee_name: Option<&str>,
        previous_due_day: i16,
        due_day: i16,
    ) -> Content {
        Content::WithholdingTaxPaymentChanged {
            company_name: Some("Cerealista Boa Safra".to_string()),
            tax_name: "Funrural".to_string(),
            changed_by_name: "Ana".to_string(),
            previous_payee_name: previous_payee_name.map(String::from),
            payee_name: payee_name.map(String::from),
            previous_due_day,
            due_day,
            previous_due_day_adjustment: None,
            due_day_adjustment: None,
        }
    }

    #[test]
    fn a_due_day_adjustment_change_names_the_old_and_the_new_rule() {
        let content = Content::WithholdingTaxPaymentChanged {
            company_name: None,
            tax_name: "Funrural".to_string(),
            changed_by_name: "Ana".to_string(),
            previous_payee_name: Some("Receita Federal".to_string()),
            payee_name: Some("Receita Federal".to_string()),
            previous_due_day: 20,
            due_day: 20,
            previous_due_day_adjustment: Some("previous_business_day".to_string()),
            due_day_adjustment: Some("none".to_string()),
        };
        let expected_body = "Ana alterou o pagamento do imposto Funrural. Antes, ele era pago a Receita Federal, com vencimento no dia 20, antecipado para o dia útil anterior quando não há expediente. Agora, é pago a Receita Federal, com vencimento no dia 20, mantido mesmo quando não há expediente. Se você não reconhece essa alteração, confira no Safra antes de pagar esse imposto.";

        assert_eq!(whatsapp_text(&content), expected_body);
        assert_eq!(email(&content).1, expected_body);
    }

    #[test]
    fn rejects_an_unknown_due_day_adjustment() {
        let content = Content::WithholdingTaxPaymentChanged {
            company_name: None,
            tax_name: "Funrural".to_string(),
            changed_by_name: "Ana".to_string(),
            previous_payee_name: Some("A".to_string()),
            payee_name: Some("B".to_string()),
            previous_due_day: 20,
            due_day: 20,
            previous_due_day_adjustment: Some("previous_business_day".to_string()),
            due_day_adjustment: Some("next_business_day".to_string()),
        };

        assert!(matches!(
            content.render(Channel::Email, APP),
            Err(DomainError::Invalid {
                field: "due_day_adjustment",
                ..
            })
        ));
    }

    #[test]
    fn renders_the_withholding_tax_payment_notice_with_the_old_and_new_payee_and_day() {
        let content =
            withholding_tax_payment(Some("Receita Federal"), Some("Posto Estrada"), 20, 25);
        let expected_body = "Ana alterou o pagamento do imposto Funrural na companhia Cerealista Boa Safra. Antes, ele era pago a Receita Federal, com vencimento no dia 20. Agora, é pago a Posto Estrada, com vencimento no dia 25. Se você não reconhece essa alteração, confira no Safra antes de pagar esse imposto.";

        assert_eq!(content.template(), Template::WithholdingTaxPaymentChanged);
        assert_eq!(
            email(&content),
            (
                "Pagamento do imposto Funrural alterado".to_string(),
                expected_body.to_string()
            )
        );
        assert_eq!(whatsapp_text(&content), expected_body);
    }

    #[test]
    fn a_payee_without_a_name_is_told_as_a_removed_partner() {
        let body = whatsapp_text(&withholding_tax_payment(
            None,
            Some("Receita Federal"),
            20,
            20,
        ));

        assert!(
            body.contains("Antes, ele era pago a um parceiro removido, com vencimento no dia 20."),
            "{body}"
        );
    }

    #[test]
    fn rejects_a_withholding_tax_due_day_outside_1_to_31() {
        for (previous, current) in [(0, 20), (20, 32)] {
            assert!(matches!(
                withholding_tax_payment(Some("A"), Some("B"), previous, current)
                    .render(Channel::Email, APP),
                Err(DomainError::Invalid {
                    field: "due_day",
                    ..
                })
            ));
        }
    }

    #[test]
    fn the_rendered_text_never_shows_in_debug_output() {
        let text = Content::LoginCode(code())
            .render(Channel::Email, APP)
            .unwrap();

        assert!(!format!("{text:?}").contains("123456"));
        assert!(!format!("{:?}", Content::LoginCode(code())).contains("123456"));
    }

    fn month(year: i32, month: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, 1).unwrap()
    }

    fn reopened(
        account_name: Option<&str>,
        months: Vec<NaiveDate>,
        company_months: Vec<NaiveDate>,
    ) -> Content {
        Content::AccountPeriodReopened {
            account_name: account_name.map(String::from),
            reopened_by_name: "Ana".to_string(),
            months,
            company_months,
            reason: Personal::new("Nota de energia lançada na conta errada"),
        }
    }

    #[test]
    fn renders_the_account_reopen_notice_with_who_the_account_the_month_and_the_reason() {
        let content = reopened(Some("Caixa"), vec![month(2026, 10)], Vec::new());

        assert_eq!(
            email(&content),
            (
                "Conta Caixa reaberta em 10/2026".to_string(),
                "Ana reabriu a conta Caixa em 10/2026. Motivo: «Nota de energia lançada na conta errada». Se você não reconhece essa reabertura, confira no Safra.".to_string()
            )
        );
        assert_eq!(whatsapp_text(&content), email(&content).1);
    }

    #[test]
    fn the_reopen_notice_lists_every_account_month_in_order_and_the_company_months() {
        let content = reopened(
            Some("Caixa"),
            vec![
                month(2026, 12),
                month(2026, 10),
                month(2026, 11),
                month(2026, 10),
            ],
            vec![month(2026, 11), month(2026, 10)],
        );

        let (subject, body) = email(&content);

        assert_eq!(subject, "Conta Caixa reaberta em 10/2026");
        assert!(
            body.starts_with("Ana reabriu a conta Caixa em 10/2026, 11/2026 e 12/2026. Com isso, os meses 10/2026 e 11/2026 também foram reabertos no financeiro. Motivo:"),
            "{body}"
        );
    }

    #[test]
    fn the_reopen_notice_names_one_company_month_in_the_singular() {
        let body = whatsapp_text(&reopened(
            Some("Caixa"),
            vec![month(2026, 10)],
            vec![month(2026, 10)],
        ));

        assert!(
            body.contains(
                "em 10/2026. Com isso, o mês 10/2026 também foi reaberto no financeiro. Motivo:"
            ),
            "{body}"
        );
    }

    #[test]
    fn the_reopen_notice_without_an_account_name_says_an_account() {
        let (subject, body) = email(&reopened(None, vec![month(2026, 10)], Vec::new()));

        assert_eq!(subject, "Conta reaberta em 10/2026");
        assert!(
            body.starts_with("Ana reabriu uma conta em 10/2026."),
            "{body}"
        );
    }

    #[test]
    fn the_reopen_reason_loses_control_and_format_characters() {
        let content = Content::AccountPeriodReopened {
            account_name: Some("Caixa\u{202e}".to_string()),
            reopened_by_name: "Ana".to_string(),
            months: vec![month(2026, 10)],
            company_months: Vec::new(),
            reason: Personal::new("Nota\nlançada\u{202e} \t errada\u{0007}"),
        };

        let body = whatsapp_text(&content);

        assert!(body.contains("a conta Caixa em"), "{body}");
        assert!(body.contains("Motivo: «Nota lançada errada»."), "{body}");
    }

    #[test]
    fn rejects_a_reopen_notice_without_months() {
        let result = reopened(Some("Caixa"), Vec::new(), Vec::new()).render(Channel::Email, APP);

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "months",
                ..
            })
        ));
    }

    #[test]
    fn the_debug_of_the_reopen_notice_does_not_show_the_reason() {
        let content = reopened(Some("Caixa"), vec![month(2026, 10)], Vec::new());

        assert!(!format!("{content:?}").contains("energia"));
    }

    #[test]
    fn the_reopen_reason_is_cut_at_200_characters_with_an_ellipsis() {
        let at_limit = "a".repeat(200);
        let over_limit = "b".repeat(201);
        let build = |reason: &str| Content::AccountPeriodReopened {
            account_name: None,
            reopened_by_name: "Ana".to_string(),
            months: vec![month(2026, 10)],
            company_months: Vec::new(),
            reason: Personal::new(reason),
        };

        let kept = whatsapp_text(&build(&at_limit));
        let cut = whatsapp_text(&build(&over_limit));

        assert!(kept.contains(&format!("«{at_limit}»")), "{kept}");
        let expected = format!("«{}…»", "b".repeat(199));
        assert!(cut.contains(&expected), "{cut}");
    }

    #[test]
    fn the_reopen_reason_collapses_whitespace_and_drops_zero_width_characters() {
        let content = Content::AccountPeriodReopened {
            account_name: Some("  Caixa \n geral ".to_string()),
            reopened_by_name: "Ana".to_string(),
            months: vec![month(2026, 10)],
            company_months: Vec::new(),
            reason: Personal::new("  Nota\u{200b}   lançada \u{2066}errada  "),
        };

        let (subject, body) = email(&content);

        assert_eq!(subject, "Conta Caixa geral reaberta em 10/2026");
        assert!(body.contains("Motivo: «Nota lançada errada»."), "{body}");
    }

    #[test]
    fn the_reopen_notice_with_a_blank_account_name_says_an_account() {
        let (subject, body) = email(&reopened(
            Some(" \u{200b} "),
            vec![month(2026, 10)],
            Vec::new(),
        ));

        assert_eq!(subject, "Conta reaberta em 10/2026");
        assert!(body.starts_with("Ana reabriu uma conta em"), "{body}");
    }

    #[test]
    fn the_reopen_notice_does_not_repeat_months_across_a_year_change() {
        let (_, body) = email(&reopened(
            None,
            vec![month(2027, 1), month(2026, 12)],
            vec![month(2027, 1), month(2026, 12), month(2026, 12)],
        ));

        assert!(
            body.contains(
                "em 12/2026 e 01/2027. Com isso, os meses 12/2026 e 01/2027 também foram reabertos"
            ),
            "{body}"
        );
    }

    #[test]
    fn cleaned_texts_lose_every_unicode_format_character() {
        let content = Content::AccountPeriodReopened {
            account_name: Some("Ca\u{00AD}i\u{061C}x\u{2060}a\u{2064}\u{E0041}".to_string()),
            reopened_by_name: "Ana".to_string(),
            months: vec![month(2026, 10)],
            company_months: Vec::new(),
            reason: Personal::new("Nota\u{2061} lan\u{00AD}çada\u{FFF9} \u{2063}errada\u{200E}"),
        };

        let body = whatsapp_text(&content);

        assert!(body.contains("a conta Caixa em 10/2026."), "{body}");
        assert!(body.contains("Motivo: «Nota lançada errada»."), "{body}");
    }

    #[test]
    fn the_reopen_notice_names_each_month_once_even_on_different_days() {
        let content = reopened(
            Some("Caixa"),
            vec![
                NaiveDate::from_ymd_opt(2026, 11, 15).unwrap(),
                month(2026, 10),
                month(2026, 11),
                NaiveDate::from_ymd_opt(2026, 10, 31).unwrap(),
            ],
            vec![
                month(2026, 10),
                NaiveDate::from_ymd_opt(2026, 10, 2).unwrap(),
            ],
        );

        let body = whatsapp_text(&content);

        assert!(
            body.starts_with("Ana reabriu a conta Caixa em 10/2026 e 11/2026. Com isso, o mês 10/2026 também foi reaberto no financeiro."),
            "{body}"
        );
    }
}

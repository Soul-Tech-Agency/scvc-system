use std::fmt;

use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};

use super::account_change::AccountChange;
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
    TicketRemovedAtScale {
        scale_name: String,
        scale_code: String,
    },
    CertificateExpiring {
        company_name: String,
        days_left: i64,
        expires_at: DateTime<Utc>,
    },
    MemberAdded {
        company_name: String,
        login_with: LoginWith,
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
        tax_name: String,
        changed_by_name: String,
        previous_payee_name: Option<String>,
        payee_name: Option<String>,
        previous_due_day: i16,
        due_day: i16,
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
            Content::TicketRemovedAtScale { .. } => Template::TicketRemovedAtScale,
            Content::CertificateExpiring { .. } => Template::CertificateExpiring,
            Content::MemberAdded { .. } => Template::MemberAdded,
            Content::CompanyPurgeScheduled { .. } => Template::CompanyPurgeScheduled,
            Content::CompanyPurgeCanceled { .. } => Template::CompanyPurgeCanceled,
            Content::CompanyExportReady { .. } => Template::CompanyExportReady,
            Content::CompanyPurgedNotice { .. } => Template::CompanyPurgedNotice,
            Content::PaymentAccountChanged { .. } => Template::PaymentAccountChanged,
            Content::WithholdingTaxPaymentChanged { .. } => Template::WithholdingTaxPaymentChanged,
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
                Content::TicketRemovedAtScale {
                    scale_name,
                    scale_code,
                },
                _,
            ) => whatsapp(format!(
                "O ticket {scale_code} da balança {scale_name} foi excluído na balança e continua no sistema."
            )),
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
                },
                _,
            ) => (
                format!("Você foi adicionado à companhia {company_name}"),
                format!(
                    "Você foi adicionado à companhia {company_name} no {app_name}. Para acessar, entre com o seu {}.",
                    login_with.text()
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
                        "{requester_name} pediu para apagar a companhia {company_name} do {app_name}. Ela será apagada em {purge_on} às {}. Até lá, qualquer dono pode cancelar o pedido no {app_name}. Depois, os dados serão exportados para quem pediu e apagados.",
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
                },
                _,
            ) => (
                format!("A companhia {company_name} foi apagada"),
                format!(
                    "A companhia {company_name} foi apagada do {app_name} a pedido de {requester_name}. O arquivo com os dados dela ficou com quem pediu."
                ),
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
                    tax_name,
                    changed_by_name,
                    previous_payee_name,
                    payee_name,
                    previous_due_day,
                    due_day,
                },
                _,
            ) => (
                format!("Pagamento do imposto {tax_name} alterado"),
                format!(
                    "{changed_by_name} alterou o pagamento do imposto {tax_name}. Antes, ele era pago a {}, com vencimento no dia {}. Agora, é pago a {}, com vencimento no dia {}. Se você não reconhece essa alteração, confira no {app_name} antes de pagar esse imposto.",
                    payee(previous_payee_name.as_deref()),
                    checked_due_day(*previous_due_day)?,
                    payee(payee_name.as_deref()),
                    checked_due_day(*due_day)?
                ),
            ),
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
            })
        };

        assert_eq!(
            body(LoginWith::Phone),
            "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu telefone."
        );
        assert_eq!(
            body(LoginWith::Email),
            "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu e-mail."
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
                "Ana pediu para apagar a companhia Fazenda Santa Rita do Safra. Ela será apagada em 15/10/2026 às 22:05. Até lá, qualquer dono pode cancelar o pedido no Safra. Depois, os dados serão exportados para quem pediu e apagados.".to_string()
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
    fn renders_the_company_purged_notice() {
        let content = Content::CompanyPurgedNotice {
            company_name: "Fazenda Santa Rita".to_string(),
            requester_name: "Ana".to_string(),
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
            tax_name: "Funrural".to_string(),
            changed_by_name: "Ana".to_string(),
            previous_payee_name: previous_payee_name.map(String::from),
            payee_name: payee_name.map(String::from),
            previous_due_day,
            due_day,
        }
    }

    #[test]
    fn renders_the_withholding_tax_payment_notice_with_the_old_and_new_payee_and_day() {
        let content =
            withholding_tax_payment(Some("Receita Federal"), Some("Posto Estrada"), 20, 25);
        let expected_body = "Ana alterou o pagamento do imposto Funrural. Antes, ele era pago a Receita Federal, com vencimento no dia 20. Agora, é pago a Posto Estrada, com vencimento no dia 25. Se você não reconhece essa alteração, confira no Safra antes de pagar esse imposto.";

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
}

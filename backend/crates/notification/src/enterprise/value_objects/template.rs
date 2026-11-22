use std::fmt;
use std::str::FromStr;

use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Template {
    LoginCode,
    SignUpCode,
    ContactChangeCode,
    CompanyPurgeCode,
    UserPurgeCode,
    TicketsAwaitingStock,
    CertificateExpiring,
    MemberAdded,
    CompanyPurgeScheduled,
    CompanyPurgeCanceled,
    CompanyExportReady,
    CompanyPurgedNotice,
}

const ALL: [(Template, &str); 12] = [
    (Template::LoginCode, "login_code"),
    (Template::SignUpCode, "sign_up_code"),
    (Template::ContactChangeCode, "contact_change_code"),
    (Template::CompanyPurgeCode, "company_purge_code"),
    (Template::UserPurgeCode, "user_purge_code"),
    (Template::TicketsAwaitingStock, "tickets_awaiting_stock"),
    (Template::CertificateExpiring, "certificate_expiring"),
    (Template::MemberAdded, "member_added"),
    (Template::CompanyPurgeScheduled, "company_purge_scheduled"),
    (Template::CompanyPurgeCanceled, "company_purge_canceled"),
    (Template::CompanyExportReady, "company_export_ready"),
    (Template::CompanyPurgedNotice, "company_purged_notice"),
];

impl Template {
    pub fn as_str(&self) -> &'static str {
        ALL.iter()
            .find(|(template, _)| template == self)
            .map_or("", |(_, text)| text)
    }

    pub(crate) fn for_code(purpose: LoginCodePurpose) -> Self {
        match purpose {
            LoginCodePurpose::Login => Self::LoginCode,
            LoginCodePurpose::SignUp => Self::SignUpCode,
            LoginCodePurpose::ContactChange => Self::ContactChangeCode,
            LoginCodePurpose::CompanyPurge => Self::CompanyPurgeCode,
            LoginCodePurpose::UserPurge => Self::UserPurgeCode,
        }
    }
}

impl FromStr for Template {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        ALL.iter()
            .find(|(_, text)| *text == value)
            .map(|(template, _)| *template)
            .ok_or_else(|| DomainError::invalid("template", "Modelo de mensagem inválido."))
    }
}

impl fmt::Display for Template {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Content {
    Code {
        purpose: LoginCodePurpose,
        code: String,
    },
    MemberAdded {
        company_name: String,
    },
    TicketsAwaitingStock {
        scale_name: String,
        ticket_count: i64,
    },
}

impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Content")
            .field("template", &self.template())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Rendered {
    pub(crate) subject: Option<String>,
    pub(crate) body: String,
}

impl fmt::Debug for Rendered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Rendered").finish_non_exhaustive()
    }
}

impl Content {
    pub(crate) fn template(&self) -> Template {
        match self {
            Self::Code { purpose, .. } => Template::for_code(*purpose),
            Self::MemberAdded { .. } => Template::MemberAdded,
            Self::TicketsAwaitingStock { .. } => Template::TicketsAwaitingStock,
        }
    }

    pub(crate) fn render(&self, channel: Channel, app_name: &str) -> Rendered {
        let (subject, body) = match self {
            Self::Code { purpose, code } => code_texts(*purpose, channel, code, app_name),
            Self::MemberAdded { company_name } => (
                Some(format!("Você foi adicionado à empresa {company_name}")),
                format!(
                    "Você foi adicionado à empresa {company_name} no {app_name}. Para acessar, entre com o seu e-mail ou telefone."
                ),
            ),
            Self::TicketsAwaitingStock {
                scale_name,
                ticket_count,
            } => (
                None,
                tickets_awaiting_stock(scale_name, *ticket_count, app_name),
            ),
        };
        Rendered {
            subject: subject.filter(|_| channel == Channel::Email),
            body,
        }
    }
}

fn tickets_awaiting_stock(scale_name: &str, ticket_count: i64, app_name: &str) -> String {
    let tickets = if ticket_count == 1 {
        "1 ticket está".to_string()
    } else {
        format!("{ticket_count} tickets estão")
    };
    format!(
        "Balança {scale_name}: {tickets} há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no {app_name}."
    )
}

fn code_texts(
    purpose: LoginCodePurpose,
    channel: Channel,
    code: &str,
    app_name: &str,
) -> (Option<String>, String) {
    match (purpose, channel) {
        (LoginCodePurpose::Login, Channel::Email) => (
            Some(format!("Seu código de acesso: {code}")),
            format!(
                "Use o código {code} para entrar no {app_name}. Ele vale por 10 minutos. Se você não pediu este código, ignore esta mensagem."
            ),
        ),
        (LoginCodePurpose::Login, Channel::WhatsApp) => (
            None,
            format!(
                "{code} é o seu código de acesso ao {app_name}. Vale por 10 minutos. Não compartilhe este código."
            ),
        ),
        (LoginCodePurpose::SignUp, Channel::Email) => (
            Some(format!("Confirme seu cadastro: {code}")),
            format!(
                "Use o código {code} para confirmar seu cadastro no {app_name}. Ele vale por 10 minutos. Se você não se cadastrou, ignore esta mensagem."
            ),
        ),
        (LoginCodePurpose::SignUp, Channel::WhatsApp) => (
            None,
            format!(
                "{code} é o seu código para confirmar o cadastro no {app_name}. Vale por 10 minutos. Não compartilhe este código."
            ),
        ),
        (LoginCodePurpose::ContactChange, Channel::Email) => (
            Some(format!("Confirme seu novo e-mail: {code}")),
            format!(
                "Use o código {code} para confirmar este e-mail na sua conta do {app_name}. Ele vale por 10 minutos. Se você não pediu esta alteração, ignore esta mensagem."
            ),
        ),
        (LoginCodePurpose::ContactChange, Channel::WhatsApp) => (
            None,
            format!(
                "{code} é o seu código para confirmar este número na sua conta do {app_name}. Vale por 10 minutos. Não compartilhe este código."
            ),
        ),
        (LoginCodePurpose::CompanyPurge, Channel::Email) => (
            Some(format!("Código para apagar a empresa: {code}")),
            format!(
                "Use o código {code} para confirmar o pedido para apagar a empresa no {app_name}. Ele vale por 10 minutos. Depois de confirmado, o pedido ainda pode ser cancelado por 24 horas. Se você não fez esse pedido, ignore esta mensagem."
            ),
        ),
        (LoginCodePurpose::CompanyPurge, Channel::WhatsApp) => (
            None,
            format!(
                "{code} é o seu código para confirmar o pedido para apagar a empresa no {app_name}. Vale por 10 minutos. Não compartilhe este código."
            ),
        ),
        (LoginCodePurpose::UserPurge, Channel::Email) => (
            Some(format!("Código para apagar sua conta: {code}")),
            format!(
                "Use o código {code} para confirmar o pedido para apagar sua conta no {app_name}. Ele vale por 10 minutos. Depois de confirmado, sua conta será apagada em 24 horas, e até lá você pode cancelar o pedido no {app_name}. Se você não fez esse pedido, ignore esta mensagem: sua conta continua como está."
            ),
        ),
        (LoginCodePurpose::UserPurge, Channel::WhatsApp) => (
            None,
            format!(
                "{code} é o seu código para confirmar o pedido para apagar sua conta no {app_name}. Vale por 10 minutos. Não compartilhe este código."
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(purpose: LoginCodePurpose) -> Content {
        Content::Code {
            purpose,
            code: "123456".into(),
        }
    }

    #[test]
    fn as_str_and_from_str_round_trip_every_template() {
        for (template, text) in ALL {
            assert_eq!(template.as_str(), text);
            assert_eq!(text.parse::<Template>().unwrap(), template);
            assert_eq!(template.to_string(), text);
        }
    }

    #[test]
    fn from_str_rejects_an_unknown_template() {
        assert!(matches!(
            "sms_code".parse::<Template>(),
            Err(DomainError::Invalid {
                field: "template",
                ..
            })
        ));
    }

    #[test]
    fn each_purpose_has_its_code_template() {
        assert_eq!(
            Template::for_code(LoginCodePurpose::Login),
            Template::LoginCode
        );
        assert_eq!(
            Template::for_code(LoginCodePurpose::SignUp),
            Template::SignUpCode
        );
        assert_eq!(
            Template::for_code(LoginCodePurpose::ContactChange),
            Template::ContactChangeCode
        );
        assert_eq!(
            Template::for_code(LoginCodePurpose::CompanyPurge),
            Template::CompanyPurgeCode
        );
        assert_eq!(
            Template::for_code(LoginCodePurpose::UserPurge),
            Template::UserPurgeCode
        );
    }

    #[test]
    fn login_code_by_email_has_subject_and_body() {
        let rendered = code(LoginCodePurpose::Login).render(Channel::Email, "Armazém");

        assert_eq!(
            rendered.subject.as_deref(),
            Some("Seu código de acesso: 123456")
        );
        assert_eq!(
            rendered.body,
            "Use o código 123456 para entrar no Armazém. Ele vale por 10 minutos. Se você não pediu este código, ignore esta mensagem."
        );
    }

    #[test]
    fn login_code_by_whatsapp_has_no_subject() {
        let rendered = code(LoginCodePurpose::Login).render(Channel::WhatsApp, "Armazém");

        assert_eq!(rendered.subject, None);
        assert_eq!(
            rendered.body,
            "123456 é o seu código de acesso ao Armazém. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn sign_up_code_texts() {
        let email = code(LoginCodePurpose::SignUp).render(Channel::Email, "Armazém");
        let whatsapp = code(LoginCodePurpose::SignUp).render(Channel::WhatsApp, "Armazém");

        assert_eq!(
            email.subject.as_deref(),
            Some("Confirme seu cadastro: 123456")
        );
        assert_eq!(
            email.body,
            "Use o código 123456 para confirmar seu cadastro no Armazém. Ele vale por 10 minutos. Se você não se cadastrou, ignore esta mensagem."
        );
        assert_eq!(
            whatsapp.body,
            "123456 é o seu código para confirmar o cadastro no Armazém. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn contact_change_code_texts() {
        let email = code(LoginCodePurpose::ContactChange).render(Channel::Email, "Armazém");
        let whatsapp = code(LoginCodePurpose::ContactChange).render(Channel::WhatsApp, "Armazém");

        assert_eq!(
            email.subject.as_deref(),
            Some("Confirme seu novo e-mail: 123456")
        );
        assert_eq!(
            email.body,
            "Use o código 123456 para confirmar este e-mail na sua conta do Armazém. Ele vale por 10 minutos. Se você não pediu esta alteração, ignore esta mensagem."
        );
        assert_eq!(
            whatsapp.body,
            "123456 é o seu código para confirmar este número na sua conta do Armazém. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn user_purge_code_texts() {
        let email = code(LoginCodePurpose::UserPurge).render(Channel::Email, "Armazém");
        let whatsapp = code(LoginCodePurpose::UserPurge).render(Channel::WhatsApp, "Armazém");

        assert_eq!(
            email.subject.as_deref(),
            Some("Código para apagar sua conta: 123456")
        );
        assert_eq!(
            email.body,
            "Use o código 123456 para confirmar o pedido para apagar sua conta no Armazém. Ele vale por 10 minutos. Depois de confirmado, sua conta será apagada em 24 horas, e até lá você pode cancelar o pedido no Armazém. Se você não fez esse pedido, ignore esta mensagem: sua conta continua como está."
        );
        assert_eq!(whatsapp.subject, None);
        assert_eq!(
            whatsapp.body,
            "123456 é o seu código para confirmar o pedido para apagar sua conta no Armazém. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn company_purge_code_texts() {
        let email = code(LoginCodePurpose::CompanyPurge).render(Channel::Email, "Armazém");
        let whatsapp = code(LoginCodePurpose::CompanyPurge).render(Channel::WhatsApp, "Armazém");

        assert_eq!(
            email.subject.as_deref(),
            Some("Código para apagar a empresa: 123456")
        );
        assert_eq!(
            email.body,
            "Use o código 123456 para confirmar o pedido para apagar a empresa no Armazém. Ele vale por 10 minutos. Depois de confirmado, o pedido ainda pode ser cancelado por 24 horas. Se você não fez esse pedido, ignore esta mensagem."
        );
        assert_eq!(
            whatsapp.body,
            "123456 é o seu código para confirmar o pedido para apagar a empresa no Armazém. Vale por 10 minutos. Não compartilhe este código."
        );
    }

    #[test]
    fn member_added_uses_the_same_body_on_both_channels() {
        let content = Content::MemberAdded {
            company_name: "Fazenda Boa Vista".into(),
        };

        let email = content.render(Channel::Email, "Armazém");
        let whatsapp = content.render(Channel::WhatsApp, "Armazém");

        assert_eq!(content.template(), Template::MemberAdded);
        assert_eq!(
            email.subject.as_deref(),
            Some("Você foi adicionado à empresa Fazenda Boa Vista")
        );
        assert_eq!(
            email.body,
            "Você foi adicionado à empresa Fazenda Boa Vista no Armazém. Para acessar, entre com o seu e-mail ou telefone."
        );
        assert_eq!(whatsapp.subject, None);
        assert_eq!(whatsapp.body, email.body);
    }

    #[test]
    fn tickets_awaiting_stock_with_one_ticket_is_singular() {
        let content = Content::TicketsAwaitingStock {
            scale_name: "Balança 1".into(),
            ticket_count: 1,
        };

        let rendered = content.render(Channel::WhatsApp, "Armazém");

        assert_eq!(content.template(), Template::TicketsAwaitingStock);
        assert_eq!(rendered.subject, None);
        assert_eq!(
            rendered.body,
            "Balança Balança 1: 1 ticket está há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Armazém."
        );
    }

    #[test]
    fn tickets_awaiting_stock_with_more_tickets_is_plural() {
        let rendered = Content::TicketsAwaitingStock {
            scale_name: "Entrada".into(),
            ticket_count: 3,
        }
        .render(Channel::WhatsApp, "Armazém");

        assert_eq!(
            rendered.body,
            "Balança Entrada: 3 tickets estão há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Armazém."
        );
    }

    #[test]
    fn debug_never_shows_the_code_or_the_text() {
        let content = code(LoginCodePurpose::Login);
        let rendered = content.render(Channel::Email, "Armazém");

        assert!(!format!("{content:?}").contains("123456"));
        assert!(!format!("{rendered:?}").contains("123456"));
    }
}

use std::fmt;
use std::str::FromStr;

use shared_kernel::DomainError;
use shared_kernel::value_objects::Channel;

const EMAIL_AND_WHATSAPP: &[Channel] = &[Channel::Email, Channel::WhatsApp];
const WHATSAPP_ONLY: &[Channel] = &[Channel::WhatsApp];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Template {
    LoginCode,
    SignUpCode,
    ContactChangeCode,
    CompanyPurgeCode,
    TicketsAwaitingStock,
    CertificateExpiring,
    MemberAdded,
    CompanyPurgeScheduled,
    CompanyPurgeCanceled,
    CompanyExportReady,
    CompanyPurgedNotice,
    PaymentAccountChanged,
    WithholdingTaxPaymentChanged,
    TicketRemovedAtScale,
}

impl Template {
    pub const ALL: &'static [Template] = &[
        Template::LoginCode,
        Template::SignUpCode,
        Template::ContactChangeCode,
        Template::CompanyPurgeCode,
        Template::TicketsAwaitingStock,
        Template::CertificateExpiring,
        Template::MemberAdded,
        Template::CompanyPurgeScheduled,
        Template::CompanyPurgeCanceled,
        Template::CompanyExportReady,
        Template::CompanyPurgedNotice,
        Template::PaymentAccountChanged,
        Template::WithholdingTaxPaymentChanged,
        Template::TicketRemovedAtScale,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Template::LoginCode => "login_code",
            Template::SignUpCode => "sign_up_code",
            Template::ContactChangeCode => "contact_change_code",
            Template::CompanyPurgeCode => "company_purge_code",
            Template::TicketsAwaitingStock => "tickets_awaiting_stock",
            Template::CertificateExpiring => "certificate_expiring",
            Template::MemberAdded => "member_added",
            Template::CompanyPurgeScheduled => "company_purge_scheduled",
            Template::CompanyPurgeCanceled => "company_purge_canceled",
            Template::CompanyExportReady => "company_export_ready",
            Template::CompanyPurgedNotice => "company_purged_notice",
            Template::PaymentAccountChanged => "payment_account_changed",
            Template::WithholdingTaxPaymentChanged => "withholding_tax_payment_changed",
            Template::TicketRemovedAtScale => "ticket_removed_at_scale",
        }
    }

    pub fn channels(&self) -> &'static [Channel] {
        match self {
            Template::TicketsAwaitingStock | Template::TicketRemovedAtScale => WHATSAPP_ONLY,
            _ => EMAIL_AND_WHATSAPP,
        }
    }

    pub fn supports(&self, channel: Channel) -> bool {
        self.channels().contains(&channel)
    }
}

impl FromStr for Template {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Template::ALL
            .iter()
            .find(|template| template.as_str() == value)
            .copied()
            .ok_or_else(|| DomainError::Invalid {
                field: "template",
                message: "Modelo de mensagem inválido.".to_string(),
            })
    }
}

impl fmt::Display for Template {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_exactly_the_templates_the_module_doc_lists() {
        let texts: Vec<&str> = Template::ALL.iter().map(Template::as_str).collect();

        assert_eq!(
            texts,
            [
                "login_code",
                "sign_up_code",
                "contact_change_code",
                "company_purge_code",
                "tickets_awaiting_stock",
                "certificate_expiring",
                "member_added",
                "company_purge_scheduled",
                "company_purge_canceled",
                "company_export_ready",
                "company_purged_notice",
                "payment_account_changed",
                "withholding_tax_payment_changed",
                "ticket_removed_at_scale",
            ]
        );
    }

    #[test]
    fn every_template_round_trips_through_its_text() {
        for template in Template::ALL {
            assert_eq!(template.as_str().parse::<Template>().unwrap(), *template);
            assert_eq!(template.to_string(), template.as_str());
        }
    }

    #[test]
    fn rejects_an_unknown_text() {
        for value in ["unknown", "LoginCode", "login_code ", ""] {
            assert!(matches!(
                value.parse::<Template>(),
                Err(DomainError::Invalid {
                    field: "template",
                    ..
                })
            ));
        }
    }

    #[test]
    fn the_tickets_alert_goes_only_by_whatsapp() {
        assert!(Template::TicketsAwaitingStock.supports(Channel::WhatsApp));
        assert!(!Template::TicketsAwaitingStock.supports(Channel::Email));
    }

    #[test]
    fn every_other_template_goes_by_email_and_whatsapp() {
        for template in Template::ALL.iter().filter(|template| {
            !matches!(
                template,
                Template::TicketsAwaitingStock | Template::TicketRemovedAtScale
            )
        }) {
            assert!(template.supports(Channel::Email), "{template}");
            assert!(template.supports(Channel::WhatsApp), "{template}");
        }
    }
}

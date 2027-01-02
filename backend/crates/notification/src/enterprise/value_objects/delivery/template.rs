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
    TicketAwaitingLink,
    TicketsAwaitingLinkSummary,
    TicketRemovedAtScale,
    TicketChangedAtScale,
    ScaleAutoReversalCapReached,
    ScaleAutoReversalsSummary,
    CertificateExpiring,
    MemberAdded,
    CompanyPurgeScheduled,
    CompanyPurgeCanceled,
    CompanyExportReady,
    CompanyPurgedNotice,
    PaymentAccountChanged,
    WithholdingTaxPaymentChanged,
    AccountPeriodReopened,
    LoginTries,
}

impl Template {
    pub const ALL: &'static [Template] = &[
        Template::LoginCode,
        Template::SignUpCode,
        Template::ContactChangeCode,
        Template::CompanyPurgeCode,
        Template::TicketsAwaitingStock,
        Template::TicketAwaitingLink,
        Template::TicketsAwaitingLinkSummary,
        Template::TicketRemovedAtScale,
        Template::TicketChangedAtScale,
        Template::ScaleAutoReversalCapReached,
        Template::ScaleAutoReversalsSummary,
        Template::CertificateExpiring,
        Template::MemberAdded,
        Template::CompanyPurgeScheduled,
        Template::CompanyPurgeCanceled,
        Template::CompanyExportReady,
        Template::CompanyPurgedNotice,
        Template::PaymentAccountChanged,
        Template::WithholdingTaxPaymentChanged,
        Template::AccountPeriodReopened,
        Template::LoginTries,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Template::LoginCode => "login_code",
            Template::SignUpCode => "sign_up_code",
            Template::ContactChangeCode => "contact_change_code",
            Template::CompanyPurgeCode => "company_purge_code",
            Template::TicketsAwaitingStock => "tickets_awaiting_stock",
            Template::TicketAwaitingLink => "ticket_awaiting_link",
            Template::TicketsAwaitingLinkSummary => "tickets_awaiting_link_summary",
            Template::TicketRemovedAtScale => "ticket_removed_at_scale",
            Template::TicketChangedAtScale => "ticket_changed_at_scale",
            Template::ScaleAutoReversalCapReached => "scale_auto_reversal_cap_reached",
            Template::ScaleAutoReversalsSummary => "scale_auto_reversals_summary",
            Template::CertificateExpiring => "certificate_expiring",
            Template::MemberAdded => "member_added",
            Template::CompanyPurgeScheduled => "company_purge_scheduled",
            Template::CompanyPurgeCanceled => "company_purge_canceled",
            Template::CompanyExportReady => "company_export_ready",
            Template::CompanyPurgedNotice => "company_purged_notice",
            Template::PaymentAccountChanged => "payment_account_changed",
            Template::WithholdingTaxPaymentChanged => "withholding_tax_payment_changed",
            Template::AccountPeriodReopened => "account_period_reopened",
            Template::LoginTries => "login_tries",
        }
    }

    pub fn channels(&self) -> &'static [Channel] {
        match self {
            Template::TicketsAwaitingStock
            | Template::TicketAwaitingLink
            | Template::TicketsAwaitingLinkSummary
            | Template::TicketRemovedAtScale
            | Template::TicketChangedAtScale
            | Template::ScaleAutoReversalCapReached
            | Template::ScaleAutoReversalsSummary => WHATSAPP_ONLY,
            _ => EMAIL_AND_WHATSAPP,
        }
    }

    pub fn supports(&self, channel: Channel) -> bool {
        self.channels().contains(&channel)
    }

    /// How many of this notice one person gets by one channel in 24 hours.
    pub fn daily_limit(&self) -> Option<i64> {
        match self {
            Template::LoginCode
            | Template::SignUpCode
            | Template::ContactChangeCode
            | Template::CompanyPurgeCode
            | Template::CompanyPurgeScheduled
            | Template::CompanyExportReady
            | Template::CompanyPurgedNotice => None,
            Template::TicketsAwaitingStock
            | Template::TicketAwaitingLink
            | Template::TicketsAwaitingLinkSummary
            | Template::TicketRemovedAtScale
            | Template::TicketChangedAtScale
            | Template::PaymentAccountChanged => Some(50),
            Template::ScaleAutoReversalCapReached
            | Template::ScaleAutoReversalsSummary
            | Template::CertificateExpiring
            | Template::MemberAdded
            | Template::CompanyPurgeCanceled
            | Template::WithholdingTaxPaymentChanged
            | Template::AccountPeriodReopened
            | Template::LoginTries => Some(5),
        }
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
                "ticket_awaiting_link",
                "tickets_awaiting_link_summary",
                "ticket_removed_at_scale",
                "ticket_changed_at_scale",
                "scale_auto_reversal_cap_reached",
                "scale_auto_reversals_summary",
                "certificate_expiring",
                "member_added",
                "company_purge_scheduled",
                "company_purge_canceled",
                "company_export_ready",
                "company_purged_notice",
                "payment_account_changed",
                "withholding_tax_payment_changed",
                "account_period_reopened",
                "login_tries",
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
    fn the_tickets_alerts_go_only_by_whatsapp() {
        for template in [
            Template::TicketsAwaitingStock,
            Template::TicketAwaitingLink,
            Template::TicketsAwaitingLinkSummary,
            Template::TicketRemovedAtScale,
            Template::TicketChangedAtScale,
            Template::ScaleAutoReversalCapReached,
            Template::ScaleAutoReversalsSummary,
        ] {
            assert!(template.supports(Channel::WhatsApp), "{template}");
            assert!(!template.supports(Channel::Email), "{template}");
        }
    }

    #[test]
    fn every_other_template_goes_by_email_and_whatsapp() {
        for template in Template::ALL.iter().filter(|template| {
            !matches!(
                template,
                Template::TicketsAwaitingStock
                    | Template::TicketAwaitingLink
                    | Template::TicketsAwaitingLinkSummary
                    | Template::TicketRemovedAtScale
                    | Template::TicketChangedAtScale
                    | Template::ScaleAutoReversalCapReached
                    | Template::ScaleAutoReversalsSummary
            )
        }) {
            assert!(template.supports(Channel::Email), "{template}");
            assert!(template.supports(Channel::WhatsApp), "{template}");
        }
    }

    #[test]
    fn a_code_and_a_notice_of_a_scheduled_purge_or_an_export_have_no_daily_limit() {
        for template in [
            Template::LoginCode,
            Template::SignUpCode,
            Template::ContactChangeCode,
            Template::CompanyPurgeCode,
            Template::CompanyPurgeScheduled,
            Template::CompanyExportReady,
            Template::CompanyPurgedNotice,
        ] {
            assert_eq!(template.daily_limit(), None, "{template}");
        }
    }

    #[test]
    fn a_notice_of_one_ticket_or_payment_account_goes_50_times_a_day_and_the_others_5() {
        let limits: Vec<(&str, i64)> = Template::ALL
            .iter()
            .filter_map(|template| Some((template.as_str(), template.daily_limit()?)))
            .collect();

        assert_eq!(
            limits,
            [
                ("tickets_awaiting_stock", 50),
                ("ticket_awaiting_link", 50),
                ("tickets_awaiting_link_summary", 50),
                ("ticket_removed_at_scale", 50),
                ("ticket_changed_at_scale", 50),
                ("scale_auto_reversal_cap_reached", 5),
                ("scale_auto_reversals_summary", 5),
                ("certificate_expiring", 5),
                ("member_added", 5),
                ("company_purge_canceled", 5),
                ("payment_account_changed", 50),
                ("withholding_tax_payment_changed", 5),
                ("account_period_reopened", 5),
                ("login_tries", 5),
            ]
        );
    }
}

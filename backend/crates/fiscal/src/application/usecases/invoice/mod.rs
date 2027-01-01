pub mod attach;
pub mod cancel;
pub mod check_corrections;
pub mod check_processing;
pub mod correct;
pub mod correction_file;
pub mod correction_preview;
pub mod detail;
pub mod download;
pub mod file_content;
pub mod future_delivery;
pub mod get;
pub mod hand_restore;
pub mod input_purchase_draft;
pub mod issue;
pub mod issuing;
pub mod link_purchase;
pub mod list;
pub mod maintenance;
pub mod partner_draft;
pub mod payroll;
pub mod preview;
pub mod purchase_draft;
pub mod purge;
pub mod received_xml;
pub mod recipients;
pub mod remove;
pub mod retry;
pub mod ticket;
pub mod update;
pub mod xml_depth;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use self::issuing::document_sent_to;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::invoice_repository::{
    FileInfo, InvoiceRepository, ReceivedDetails,
};
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::application::usecases::partner_tax_profile::partners;
use crate::application::usecases::unique;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{InvoiceDirection, InvoiceOperation};

pub const PERSONAL_FIELDS: [&str; 6] = [
    "/issuer_document",
    "/issuer_name",
    "/recipient_document",
    "/issue/additional_info",
    "/issue/cancellation/reason",
    "/issue/unanswered_cancellation/reason",
];

pub fn today_brasilia() -> chrono::NaiveDate {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
}

pub fn retained_message(until: chrono::NaiveDate) -> String {
    format!(
        "Esta nota fica guardada até {} (prazo de guarda). Ela já está removida das telas.",
        until.format("%d/%m/%Y")
    )
}

pub fn invoice_json(invoice: &Invoice) -> Value {
    json!({
        "id": invoice.id(),
        "company_id": invoice.company_id(),
        "direction": invoice.direction().as_str(),
        "kind": invoice.kind().as_str(),
        "access_key": invoice.access_key().map(|key| key.as_str()),
        "number": invoice.number(),
        "series": invoice.series(),
        "issuer_document": invoice.issuer_document().as_str(),
        "issuer_name": invoice.issuer_name(),
        "recipient_document": invoice.recipient_document().map(|document| document.as_str()),
        "issued_on": invoice.issued_on(),
        "total": invoice.total(),
        "operation": invoice.operation().map(|operation| operation.kind().as_str()),
        "operation_id": invoice.operation().map(|operation| operation.id()),
        "issue": invoice.issue().map(|issue| json!({
            "status": issue.status.as_str(),
            "environment": issue.environment.as_str(),
            "tax_rule_id": issue.tax_rule_id,
            "additional_info": issue.additional_info,
            "answers": issue.answers.iter().map(|answer| json!({
                "step": answer.step.as_str(),
                "result": answer.result.as_str(),
                "code": answer.code,
                "message": answer.message,
                "reference": answer.reference,
                "answered_at": answer.answered_at,
            })).collect::<Vec<_>>(),
            "cancellation": issue.cancellation.as_ref().map(|cancellation| json!({
                "reason": cancellation.reason(),
                "protocol": cancellation.protocol(),
                "canceled_at": cancellation.canceled_at(),
            })),
            "unanswered_cancellation": issue.unanswered_cancellation.as_ref().map(|mark| json!({
                "reason": mark.reason,
                "sent_at": mark.sent_at,
                "failed_queries": mark.failed_queries,
                "queried_at": mark.queried_at,
            })),
        })),
        "created_at": invoice.created_at(),
        "deleted_at": invoice.deleted_at(),
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceLabels {
    pub tax_rules: HashMap<Uuid, String>,
    pub recipients: HashMap<Uuid, (Uuid, String)>,
    pub recipient_units: HashMap<Uuid, String>,
    pub files: HashMap<Uuid, Vec<FileInfo>>,
    pub details: HashMap<Uuid, ReceivedDetails>,
    pub late_remarks: HashMap<Uuid, String>,
}

impl InvoiceLabels {
    pub fn tax_rule(&self, invoice: &Invoice) -> Option<&str> {
        let id = invoice.issue()?.tax_rule_id;
        self.tax_rules.get(&id).map(String::as_str)
    }

    pub fn late_remark(&self, invoice: &Invoice) -> Option<&str> {
        self.late_remarks.get(&invoice.id()).map(String::as_str)
    }

    pub fn recipient(&self, invoice: &Invoice) -> Option<&str> {
        self.recipients
            .get(&invoice.id())
            .map(|(_, name)| name.as_str())
    }

    pub fn recipient_id(&self, invoice: &Invoice) -> Option<Uuid> {
        self.recipients.get(&invoice.id()).map(|(id, _)| *id)
    }

    /// The branch of the sale's buyer that the note went to (#139).
    pub fn recipient_unit(&self, invoice: &Invoice) -> Option<&str> {
        self.recipient_units.get(&invoice.id()).map(String::as_str)
    }

    pub fn details(&self, invoice: &Invoice) -> Option<&ReceivedDetails> {
        self.details.get(&invoice.id())
    }

    pub fn source(&self, invoice: &Invoice) -> Option<&str> {
        self.details(invoice).map(|details| details.source.as_str())
    }

    pub fn signature(&self, invoice: &Invoice) -> Option<&str> {
        match invoice.direction() {
            InvoiceDirection::Issued => None,
            InvoiceDirection::Received => Some(
                self.details(invoice)
                    .map(|details| details.signature.as_str())
                    .unwrap_or("not_checked"),
            ),
        }
    }

    pub fn company_role(&self, invoice: &Invoice) -> Option<&str> {
        self.details(invoice)
            .map(|details| details.company_role.as_str())
    }

    pub fn retained_until(&self, invoice: &Invoice) -> Option<chrono::NaiveDate> {
        invoice
            .is_received()
            .then(|| shared_kernel::retention::retained_until(invoice.issued_on()))
    }

    pub fn retention_ended(&self, invoice: &Invoice) -> Option<bool> {
        self.retained_until(invoice)
            .map(|until| until < today_brasilia())
    }

    pub fn files(&self, invoice: &Invoice) -> &[FileInfo] {
        self.files
            .get(&invoice.id())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

pub struct LabelSources<'a> {
    pub invoices: &'a dyn InvoiceRepository,
    pub tax_rules: &'a dyn TaxRuleRepository,
    pub finance: &'a dyn FinanceDirectory,
    pub partners: &'a dyn PartnerDirectory,
}

pub async fn load_labels(
    sources: LabelSources<'_>,
    actor: &Actor,
    invoices: &[Invoice],
) -> Result<InvoiceLabels, UseCaseError> {
    if invoices.is_empty() {
        return Ok(InvoiceLabels::default());
    }
    let company_id = actor.company_id();
    let ids: Vec<Uuid> = invoices.iter().map(Invoice::id).collect();
    let files = sources.invoices.files(company_id, &ids).await?;
    let received: Vec<Uuid> = invoices
        .iter()
        .filter(|invoice| invoice.is_received())
        .map(Invoice::id)
        .collect();
    let details = sources.invoices.details(company_id, &received).await?;
    let late_remarks = sources.invoices.late_remarks(company_id, &received).await?;

    let rule_ids = unique(
        invoices
            .iter()
            .filter_map(|invoice| invoice.issue().map(|issue| issue.tax_rule_id))
            .collect(),
    );
    let tax_rules = if rule_ids.is_empty() {
        HashMap::new()
    } else {
        sources
            .tax_rules
            .find_many(company_id, &rule_ids, today_brasilia())
            .await?
            .into_iter()
            .map(|rule| (rule.id(), rule.name().to_string()))
            .collect()
    };

    let sale_of: Vec<(&Invoice, Uuid)> = invoices
        .iter()
        .filter_map(|invoice| match invoice.operation() {
            Some(InvoiceOperation::Sale(sale_id)) => Some((invoice, sale_id)),
            _ => None,
        })
        .collect();
    let mut recipients = HashMap::new();
    let mut recipient_units = HashMap::new();
    if !sale_of.is_empty() {
        let sale_ids = unique(sale_of.iter().map(|(_, sale_id)| *sale_id).collect());
        let buyers: HashMap<Uuid, Uuid> = sources
            .finance
            .sales(company_id, &sale_ids)
            .await?
            .into_iter()
            .filter_map(|sale| sale.buyer_id.map(|buyer| (sale.id, buyer)))
            .collect();
        let buyer_ids = unique(buyers.values().copied().collect());
        let names = partners(sources.partners, company_id, buyer_ids.clone()).await?;
        let documents = if actor.has("partner:read") {
            sources.partners.documents(company_id, &buyer_ids).await?
        } else {
            Vec::new()
        };
        for (invoice, sale_id) in sale_of {
            let Some(buyer) = buyers.get(&sale_id) else {
                continue;
            };
            if let Some(partner) = names.get(buyer).filter(|_| invoice.issue().is_some()) {
                recipients.insert(invoice.id(), (*buyer, partner.name.clone()));
            }
            if let Some(unit) = document_sent_to(&documents, *buyer, invoice.recipient_document())
                .and_then(|document| document.unit_name.clone())
            {
                recipient_units.insert(invoice.id(), unit);
            }
        }
    }

    Ok(InvoiceLabels {
        tax_rules,
        recipients,
        recipient_units,
        files,
        details,
        late_remarks,
    })
}

#[cfg(test)]
mod hotfix_xml_qa_tests;

#[cfg(test)]
mod numbering_tests;
#[cfg(test)]
mod partner_incomplete_qa_tests;
#[cfg(test)]
mod recipients_tests;
#[cfg(test)]
mod vehicles_tests;
#[cfg(test)]
mod version_tests;

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, access_key, date, document, received,
    };
    use crate::enterprise::entities::invoice::{Cancellation, IssuedDraft, SefazAnswer};
    use crate::enterprise::value_objects::invoice::{IssueStatus, SefazStep};
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

    #[test]
    fn the_audited_invoice_names_its_personal_fields() {
        let json = invoice_json(&received(Uuid::now_v7(), None));

        for path in &PERSONAL_FIELDS[..3] {
            assert!(json.pointer(path).is_some(), "{path}");
        }
        assert_eq!(json["direction"], "received");
        assert_eq!(json["issue"], Value::Null);
    }

    #[test]
    fn the_users_text_and_the_cancellation_reason_of_an_issued_note_are_personal() {
        let mut invoice = Invoice::issued(IssuedDraft {
            company_id: Uuid::now_v7(),
            number: 1,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 6_500_000,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: Uuid::now_v7(),
            additional_info: Some("Pedido do João".to_string()),
        })
        .unwrap();
        invoice.sign(access_key(1)).unwrap();
        invoice
            .record_answer(SefazAnswer {
                step: SefazStep::Transmission,
                result: IssueStatus::Authorized,
                code: "100".to_string(),
                message: "Autorizado o uso da NF-e".to_string(),
                reference: Some("141260000000001".to_string()),
                answered_at: Utc::now(),
            })
            .unwrap();
        invoice
            .mark_cancellation_unanswered("Venda desfeita a pedido do João", Utc::now())
            .unwrap();
        let marked = invoice_json(&invoice);
        invoice
            .cancel(
                Cancellation::new(
                    "Venda desfeita a pedido do João",
                    "141260000000002",
                    Utc::now(),
                )
                .unwrap(),
            )
            .unwrap();

        let json = invoice_json(&invoice);

        for path in PERSONAL_FIELDS {
            assert!(
                [&json, &marked]
                    .iter()
                    .any(|json| json.pointer(path).is_some_and(|value| !value.is_null())),
                "{path}"
            );
        }
        assert_eq!(
            marked["issue"]["unanswered_cancellation"]["reason"],
            "Venda desfeita a pedido do João"
        );
    }
}

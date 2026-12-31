use chrono::{DateTime, NaiveDate, SubsecRound, TimeDelta, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

use crate::enterprise::entities::number_voiding::NumberRange;
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::invoice::{
    InvoiceDirection, InvoiceKind, InvoiceOperation, IssueStatus, SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::text::{ISSUER_NAME, NUMBER, REASON, SERIES};
use crate::enterprise::value_objects::vehicle::NoteVehicle;

const MIN_REASON: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SefazAnswer {
    pub step: SefazStep,
    pub result: IssueStatus,
    pub code: String,
    pub message: String,
    pub reference: Option<String>,
    pub answered_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cancellation {
    reason: String,
    protocol: String,
    canceled_at: DateTime<Utc>,
}

impl Cancellation {
    pub fn check_reason(input: &str) -> Result<String, DomainError> {
        let reason = REASON.required(input)?;
        if reason.chars().count() < MIN_REASON {
            return Err(DomainError::Invalid {
                field: "reason",
                message: "O motivo deve ter de 15 a 255 caracteres.".to_string(),
            });
        }
        Ok(reason)
    }

    pub fn new(
        reason: &str,
        protocol: &str,
        canceled_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            reason: Self::check_reason(reason)?,
            protocol: protocol.to_string(),
            canceled_at,
        })
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn protocol(&self) -> &str {
        &self.protocol
    }

    pub fn canceled_at(&self) -> DateTime<Utc> {
        self.canceled_at
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnansweredCancellation {
    pub reason: String,
    pub sent_at: DateTime<Utc>,
    pub failed_queries: i32,
    pub queried_at: Option<DateTime<Utc>>,
}

pub const MARK_WAIT: TimeDelta = TimeDelta::minutes(3);
pub const FREQUENT_QUERIES: i32 = 6;
pub const SLOW_QUERY_INTERVAL: TimeDelta = TimeDelta::hours(1);

impl UnansweredCancellation {
    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        self.sent_at < now - MARK_WAIT
            && (self.failed_queries < FREQUENT_QUERIES
                || self
                    .queried_at
                    .is_none_or(|queried_at| queried_at <= now - SLOW_QUERY_INTERVAL))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueData {
    pub status: IssueStatus,
    pub environment: NfeEnvironment,
    pub tax_rule_id: Uuid,
    pub tax_rule_version_id: Uuid,
    pub processing_since: DateTime<Utc>,
    pub answers: Vec<SefazAnswer>,
    pub cancellation: Option<Cancellation>,
    pub additional_info: Option<String>,
    pub unanswered_cancellation: Option<UnansweredCancellation>,
    pub vehicles: Vec<NoteVehicle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedData {
    pub kind: InvoiceKind,
    pub access_key: Option<AccessKey>,
    pub number: String,
    pub series: Option<String>,
    pub issuer_document: Document,
    pub issuer_name: String,
    pub recipient_document: Option<Document>,
    pub issued_on: NaiveDate,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedDraft {
    pub company_id: Uuid,
    pub number: i64,
    pub series: i32,
    pub issuer_document: Document,
    pub issuer_name: String,
    pub recipient_document: Document,
    pub issued_on: NaiveDate,
    pub total: i64,
    pub sale_id: Uuid,
    pub environment: NfeEnvironment,
    pub tax_rule_id: Uuid,
    pub additional_info: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invoice {
    id: Uuid,
    company_id: Uuid,
    direction: InvoiceDirection,
    kind: InvoiceKind,
    access_key: Option<AccessKey>,
    number: String,
    series: Option<String>,
    issuer_document: Document,
    issuer_name: String,
    recipient_document: Option<Document>,
    issued_on: NaiveDate,
    total: i64,
    operation: Option<InvoiceOperation>,
    issue: Option<IssueData>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    rule_revision: Option<i64>,
}

pub struct InvoiceRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub direction: InvoiceDirection,
    pub kind: InvoiceKind,
    pub access_key: Option<AccessKey>,
    pub number: String,
    pub series: Option<String>,
    pub issuer_document: Document,
    pub issuer_name: String,
    pub recipient_document: Option<Document>,
    pub issued_on: NaiveDate,
    pub total: i64,
    pub operation: Option<InvoiceOperation>,
    pub issue: Option<IssueData>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

pub fn issued_locked() -> DomainError {
    rule(
        "invoice_issued",
        "Uma nota emitida não muda nem é removida. Para desfazê-la, cancele-a.",
    )
}

fn check_received(data: ReceivedData) -> Result<ReceivedData, DomainError> {
    if data.kind.needs_access_key() && data.access_key.is_none() {
        return Err(DomainError::Invalid {
            field: "access_key",
            message: "Informe a chave de acesso.".to_string(),
        });
    }
    if data.total < 0 {
        return Err(DomainError::Invalid {
            field: "total",
            message: "O valor total não pode ser negativo.".to_string(),
        });
    }
    Ok(ReceivedData {
        number: NUMBER.required(&data.number)?,
        series: SERIES.optional(data.series.as_deref())?,
        issuer_name: ISSUER_NAME.required(&data.issuer_name)?,
        ..data
    })
}

impl Invoice {
    pub fn received(
        company_id: Uuid,
        data: ReceivedData,
        operation: Option<InvoiceOperation>,
    ) -> Result<Self, DomainError> {
        let data = check_received(data)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            direction: InvoiceDirection::Received,
            kind: data.kind,
            access_key: data.access_key,
            number: data.number,
            series: data.series,
            issuer_document: data.issuer_document,
            issuer_name: data.issuer_name,
            recipient_document: data.recipient_document,
            issued_on: data.issued_on,
            total: data.total,
            operation,
            issue: None,
            created_at: Utc::now(),
            deleted_at: None,
            rule_revision: None,
        })
    }

    pub fn issued(draft: IssuedDraft) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            direction: InvoiceDirection::Issued,
            kind: InvoiceKind::Nfe,
            access_key: None,
            number: draft.number.to_string(),
            series: Some(draft.series.to_string()),
            issuer_document: draft.issuer_document,
            issuer_name: ISSUER_NAME.required(&draft.issuer_name)?,
            recipient_document: Some(draft.recipient_document),
            issued_on: draft.issued_on,
            total: draft.total,
            operation: Some(InvoiceOperation::Sale(draft.sale_id)),
            issue: Some(IssueData {
                status: IssueStatus::Processing,
                environment: draft.environment,
                tax_rule_id: draft.tax_rule_id,
                tax_rule_version_id: draft.tax_rule_id,
                processing_since: Utc::now(),
                answers: Vec::new(),
                cancellation: None,
                additional_info: draft.additional_info,
                unanswered_cancellation: None,
                vehicles: Vec::new(),
            }),
            created_at: Utc::now(),
            deleted_at: None,
            rule_revision: None,
        })
    }

    pub fn with_vehicles(mut self, vehicles: Vec<NoteVehicle>) -> Self {
        if let Some(issue) = self.issue.as_mut() {
            issue.vehicles = vehicles;
        }
        self
    }

    pub fn restore(record: InvoiceRecord) -> Result<Self, DomainError> {
        let issued = record.direction == InvoiceDirection::Issued;
        if issued != record.issue.is_some() {
            return Err(DomainError::Invalid {
                field: "issue",
                message: "Só uma nota emitida tem dados de emissão.".to_string(),
            });
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            direction: record.direction,
            kind: record.kind,
            access_key: record.access_key,
            number: record.number,
            series: record.series,
            issuer_document: record.issuer_document,
            issuer_name: record.issuer_name,
            recipient_document: record.recipient_document,
            issued_on: record.issued_on,
            total: record.total,
            operation: record.operation,
            issue: record.issue,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            rule_revision: None,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn direction(&self) -> InvoiceDirection {
        self.direction
    }

    pub fn kind(&self) -> InvoiceKind {
        self.kind
    }

    pub fn access_key(&self) -> Option<&AccessKey> {
        self.access_key.as_ref()
    }

    pub fn number(&self) -> &str {
        &self.number
    }

    pub fn series(&self) -> Option<&str> {
        self.series.as_deref()
    }

    pub fn issuer_document(&self) -> &Document {
        &self.issuer_document
    }

    pub fn issuer_name(&self) -> &str {
        &self.issuer_name
    }

    pub fn recipient_document(&self) -> Option<&Document> {
        self.recipient_document.as_ref()
    }

    pub fn issued_on(&self) -> NaiveDate {
        self.issued_on
    }

    pub fn total(&self) -> i64 {
        self.total
    }

    pub fn operation(&self) -> Option<InvoiceOperation> {
        self.operation
    }

    pub fn issue(&self) -> Option<&IssueData> {
        self.issue.as_ref()
    }

    pub fn status(&self) -> Option<IssueStatus> {
        self.issue.as_ref().map(|issue| issue.status)
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn is_received(&self) -> bool {
        self.direction == InvoiceDirection::Received
    }

    fn issue_mut(&mut self) -> Result<&mut IssueData, DomainError> {
        self.issue.as_mut().ok_or_else(|| {
            rule(
                "invoice_not_issued",
                "Esta nota foi recebida: a companhia só guarda os arquivos e os dados.",
            )
        })
    }

    pub fn sign(&mut self, access_key: AccessKey) -> Result<(), DomainError> {
        let issue = self.issue_mut()?;
        if issue.status != IssueStatus::Processing {
            return Err(rule(
                "invoice_not_processing",
                "Só uma nota em processamento é assinada.",
            ));
        }
        self.access_key = Some(access_key);
        Ok(())
    }

    pub fn record_answer(&mut self, answer: SefazAnswer) -> Result<(), DomainError> {
        let issue = self.issue_mut()?;
        match answer.step {
            SefazStep::Transmission | SefazStep::Query => {
                if issue.status != IssueStatus::Processing {
                    return Err(rule(
                        "invoice_not_processing",
                        "A SEFAZ já respondeu sobre esta nota.",
                    ));
                }
                issue.status = answer.result;
            }
            SefazStep::Cancellation => {
                if issue.status != IssueStatus::Authorized {
                    return Err(not_authorized());
                }
            }
        }
        issue.answers.push(answer);
        Ok(())
    }

    pub fn cancel(&mut self, cancellation: Cancellation) -> Result<(), DomainError> {
        let issue = self.issue_mut()?;
        if issue.status != IssueStatus::Authorized {
            return Err(not_authorized());
        }
        issue.status = IssueStatus::Canceled;
        issue.cancellation = Some(cancellation);
        issue.unanswered_cancellation = None;
        Ok(())
    }

    pub fn unanswered_cancellation(&self) -> Option<&UnansweredCancellation> {
        self.issue
            .as_ref()
            .and_then(|issue| issue.unanswered_cancellation.as_ref())
    }

    pub fn mark_cancellation_unanswered(
        &mut self,
        reason: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let reason = Cancellation::check_reason(reason)?;
        let issue = self.issue_mut()?;
        if issue.status != IssueStatus::Authorized {
            return Err(not_authorized());
        }
        issue.unanswered_cancellation = Some(UnansweredCancellation {
            reason,
            sent_at: sent_at.trunc_subsecs(6),
            failed_queries: 0,
            queried_at: None,
        });
        Ok(())
    }

    pub fn record_failed_status_query(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        let issue = self.issue_mut()?;
        if let Some(mark) = issue.unanswered_cancellation.as_mut() {
            mark.failed_queries = mark.failed_queries.saturating_add(1);
            mark.queried_at = Some(now.trunc_subsecs(6));
        }
        Ok(())
    }

    pub fn clear_unanswered_cancellation(&mut self) -> Result<(), DomainError> {
        self.issue_mut()?.unanswered_cancellation = None;
        Ok(())
    }

    pub fn with_rule_version(mut self, version_id: Uuid, revision: i64) -> Self {
        if let Some(issue) = self.issue.as_mut() {
            issue.tax_rule_version_id = version_id;
        }
        self.rule_revision = Some(revision);
        self
    }

    /// The total of the sale the note is built from again.
    pub fn with_total(mut self, total: i64) -> Self {
        self.total = total;
        self
    }

    /// The document of the customer the note is built for again: it may have been corrected.
    pub fn with_recipient(mut self, document: Document) -> Self {
        self.recipient_document = Some(document);
        self
    }

    pub fn rule_revision(&self) -> Option<i64> {
        self.rule_revision
    }

    pub fn retry(
        &mut self,
        tax_rule_id: Uuid,
        tax_rule_version_id: Uuid,
        rule_revision: i64,
        issued_on: NaiveDate,
        now: DateTime<Utc>,
        additional_info: Option<String>,
    ) -> Result<(), DomainError> {
        let issue = self.issue_mut()?;
        if issue.status != IssueStatus::Rejected {
            return Err(rule(
                "invoice_not_rejected",
                "Só uma nota rejeitada pela SEFAZ pode ser enviada de novo. Uma nota denegada mantém o número e não é reenviada.",
            ));
        }
        issue.status = IssueStatus::Processing;
        issue.tax_rule_id = tax_rule_id;
        issue.tax_rule_version_id = tax_rule_version_id;
        issue.processing_since = now;
        issue.additional_info = additional_info;
        self.access_key = None;
        self.issued_on = issued_on;
        self.rule_revision = Some(rule_revision);
        Ok(())
    }

    /// The number an issued note holds in its environment and series.
    pub fn number_range(&self) -> Option<NumberRange> {
        let number = self.number.parse().ok()?;
        Some(NumberRange {
            environment: self.issue()?.environment,
            series: self.series()?.parse().ok()?,
            first: number,
            last: number,
        })
    }

    pub fn void(&mut self) -> Result<(), DomainError> {
        let issue = self.issue_mut()?;
        if issue.status != IssueStatus::Rejected {
            return Err(rule(
                "invoice_not_rejected",
                "Só o número de uma nota rejeitada pela SEFAZ pode ser inutilizado.",
            ));
        }
        issue.status = IssueStatus::Voided;
        Ok(())
    }

    pub fn require_received(&self) -> Result<(), DomainError> {
        if self.is_received() {
            Ok(())
        } else {
            Err(issued_locked())
        }
    }

    pub fn link(&mut self, operation: Option<InvoiceOperation>) -> Result<(), DomainError> {
        self.require_received()?;
        self.operation = operation;
        Ok(())
    }

    pub fn received_data(&self) -> ReceivedData {
        ReceivedData {
            kind: self.kind,
            access_key: self.access_key.clone(),
            number: self.number.clone(),
            series: self.series.clone(),
            issuer_document: self.issuer_document.clone(),
            issuer_name: self.issuer_name.clone(),
            recipient_document: self.recipient_document.clone(),
            issued_on: self.issued_on,
            total: self.total,
        }
    }

    pub fn retype(&mut self, data: ReceivedData) -> Result<(), DomainError> {
        self.require_received()?;
        let data = check_received(data)?;
        self.kind = data.kind;
        self.access_key = data.access_key;
        self.number = data.number;
        self.series = data.series;
        self.issuer_document = data.issuer_document;
        self.issuer_name = data.issuer_name;
        self.recipient_document = data.recipient_document;
        self.issued_on = data.issued_on;
        self.total = data.total;
        Ok(())
    }

    pub fn remove(&mut self) -> Result<(), DomainError> {
        self.require_received()?;
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
        Ok(())
    }
}

fn not_authorized() -> DomainError {
    rule(
        "invoice_not_authorized",
        "Só uma nota autorizada pela SEFAZ pode ser cancelada.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "35260512345678000199550010000000011123456784";

    fn document(value: &str) -> Document {
        Document::new(value).unwrap()
    }

    fn received_data() -> ReceivedData {
        ReceivedData {
            kind: InvoiceKind::Nfe,
            access_key: Some(AccessKey::new(KEY).unwrap()),
            number: "123".to_string(),
            series: Some("1".to_string()),
            issuer_document: document("52998224725"),
            issuer_name: "João da Silva".to_string(),
            recipient_document: None,
            issued_on: "2026-10-01".parse().unwrap(),
            total: 2_196_000,
        }
    }

    fn issued() -> Invoice {
        Invoice::issued(IssuedDraft {
            company_id: Uuid::now_v7(),
            number: 42,
            series: 1,
            issuer_document: document("11222333000181"),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: document("52998224725"),
            issued_on: "2026-10-15".parse().unwrap(),
            total: 6_500_000,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: Uuid::now_v7(),
            additional_info: None,
        })
        .unwrap()
    }

    fn answer(step: SefazStep, result: IssueStatus, reference: Option<&str>) -> SefazAnswer {
        SefazAnswer {
            step,
            result,
            code: "100".to_string(),
            message: "Autorizado o uso da NF-e".to_string(),
            reference: reference.map(str::to_string),
            answered_at: Utc::now(),
        }
    }

    #[test]
    fn an_nfe_or_cte_received_needs_its_access_key_and_another_note_does_not() {
        assert!(matches!(
            Invoice::received(
                Uuid::now_v7(),
                ReceivedData {
                    access_key: None,
                    ..received_data()
                },
                None
            ),
            Err(DomainError::Invalid {
                field: "access_key",
                ..
            })
        ));
        assert!(
            Invoice::received(
                Uuid::now_v7(),
                ReceivedData {
                    kind: InvoiceKind::Other,
                    access_key: None,
                    ..received_data()
                },
                None
            )
            .is_ok()
        );
    }

    #[test]
    fn a_received_note_has_no_issue_data_and_an_issued_one_starts_processing() {
        let received = Invoice::received(Uuid::now_v7(), received_data(), None).unwrap();
        let issued = issued();

        assert!(received.issue().is_none());
        assert_eq!(issued.status(), Some(IssueStatus::Processing));
        assert_eq!(issued.number(), "42");
        assert_eq!(issued.series(), Some("1"));
        assert_eq!(issued.kind(), InvoiceKind::Nfe);
        assert!(matches!(
            issued.operation(),
            Some(InvoiceOperation::Sale(_))
        ));
        assert!(issued.access_key().is_none());
    }

    #[test]
    fn an_authorization_sets_the_status_and_keeps_the_answer_in_order() {
        let mut invoice = issued();
        invoice.sign(AccessKey::new(KEY).unwrap()).unwrap();

        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Processing,
                Some("411000000000001"),
            ))
            .unwrap();
        invoice
            .record_answer(answer(
                SefazStep::Query,
                IssueStatus::Authorized,
                Some("141260000000001"),
            ))
            .unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
        assert_eq!(invoice.issue().unwrap().answers.len(), 2);
        assert_eq!(
            invoice.issue().unwrap().answers[1].reference.as_deref(),
            Some("141260000000001")
        );
    }

    #[test]
    fn a_refused_cancellation_keeps_the_note_authorized_with_the_refusal_in_its_answers() {
        let mut invoice = issued();
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                Some("1"),
            ))
            .unwrap();

        invoice
            .record_answer(answer(SefazStep::Cancellation, IssueStatus::Rejected, None))
            .unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
        assert_eq!(invoice.issue().unwrap().answers.len(), 2);
    }

    #[test]
    fn only_an_authorized_note_is_canceled() {
        let mut invoice = issued();
        let cancellation = Cancellation::new(
            "Venda desfeita pelo comprador",
            "135260000000001",
            Utc::now(),
        )
        .unwrap();

        assert!(matches!(
            invoice.cancel(cancellation.clone()),
            Err(DomainError::Rule {
                code: "invoice_not_authorized",
                ..
            })
        ));
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                Some("1"),
            ))
            .unwrap();
        invoice.cancel(cancellation).unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Canceled));
        assert_eq!(
            invoice
                .issue()
                .unwrap()
                .cancellation
                .as_ref()
                .unwrap()
                .protocol(),
            "135260000000001"
        );
    }

    #[test]
    fn only_an_authorized_note_keeps_the_mark_of_an_unanswered_cancellation() {
        let mut invoice = issued();
        let sent_at = Utc::now();

        assert!(matches!(
            invoice.mark_cancellation_unanswered("Venda desfeita pelo comprador", sent_at),
            Err(DomainError::Rule {
                code: "invoice_not_authorized",
                ..
            })
        ));
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                Some("1"),
            ))
            .unwrap();
        invoice
            .mark_cancellation_unanswered("Venda desfeita pelo comprador", sent_at)
            .unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Authorized));
        assert_eq!(
            invoice.unanswered_cancellation(),
            Some(&UnansweredCancellation {
                reason: "Venda desfeita pelo comprador".to_string(),
                sent_at: sent_at.trunc_subsecs(6),
                failed_queries: 0,
                queried_at: None,
            })
        );
        invoice.clear_unanswered_cancellation().unwrap();
        assert!(invoice.unanswered_cancellation().is_none());
    }

    #[test]
    fn a_cancellation_clears_the_mark_of_an_unanswered_one() {
        let mut invoice = issued();
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                Some("1"),
            ))
            .unwrap();
        invoice
            .mark_cancellation_unanswered("Venda desfeita pelo comprador", Utc::now())
            .unwrap();

        invoice
            .cancel(
                Cancellation::new(
                    "Venda desfeita pelo comprador",
                    "135260000000001",
                    Utc::now(),
                )
                .unwrap(),
            )
            .unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Canceled));
        assert!(invoice.unanswered_cancellation().is_none());
    }

    #[test]
    fn the_reason_of_a_cancellation_has_fifteen_to_two_hundred_fifty_five_characters() {
        assert!(Cancellation::check_reason("curto demais").is_err());
        assert!(Cancellation::check_reason(&"a".repeat(15)).is_ok());
        assert!(Cancellation::check_reason(&"a".repeat(255)).is_ok());
        assert!(Cancellation::check_reason(&"a".repeat(256)).is_err());
    }

    #[test]
    fn only_a_rejected_note_is_sent_again_and_it_keeps_its_number() {
        let vehicles = vec![NoteVehicle {
            role: crate::enterprise::value_objects::vehicle::VehicleRole::Tractor,
            plate: "ABC1D23".to_string(),
            uf: crate::enterprise::value_objects::vehicle::VehicleUf::new("ABC1D23", "SP").unwrap(),
        }];
        let mut invoice = issued().with_vehicles(vehicles.clone());
        invoice.sign(AccessKey::new(KEY).unwrap()).unwrap();
        invoice
            .record_answer(answer(SefazStep::Transmission, IssueStatus::Rejected, None))
            .unwrap();
        let rule_id = Uuid::now_v7();
        let version_id = Uuid::now_v7();

        invoice
            .retry(
                rule_id,
                version_id,
                3,
                "2026-10-16".parse().unwrap(),
                Utc::now(),
                Some("Pedido 9".to_string()),
            )
            .unwrap();

        assert_eq!(invoice.status(), Some(IssueStatus::Processing));
        assert_eq!(invoice.number(), "42");
        assert_eq!(invoice.issue().unwrap().tax_rule_id, rule_id);
        assert_eq!(invoice.issue().unwrap().tax_rule_version_id, version_id);
        assert_eq!(invoice.rule_revision(), Some(3));
        assert_eq!(invoice.issue().unwrap().vehicles, vehicles);
        assert!(invoice.access_key().is_none());
    }

    #[test]
    fn a_denied_note_is_never_sent_again() {
        let mut invoice = issued();
        invoice
            .record_answer(answer(SefazStep::Transmission, IssueStatus::Denied, None))
            .unwrap();

        assert!(matches!(
            invoice.retry(
                Uuid::now_v7(),
                Uuid::now_v7(),
                0,
                "2026-10-16".parse().unwrap(),
                Utc::now(),
                None
            ),
            Err(DomainError::Rule {
                code: "invoice_not_rejected",
                ..
            })
        ));
    }

    #[test]
    fn an_issued_note_is_never_changed_or_removed_as_a_received_one() {
        let mut invoice = issued();

        assert!(matches!(
            invoice.remove(),
            Err(DomainError::Rule {
                code: "invoice_issued",
                ..
            })
        ));
        assert!(invoice.link(None).is_err());
        assert!(invoice.retype(received_data()).is_err());
    }

    #[test]
    fn a_received_note_is_relinked_retyped_and_removed() {
        let mut invoice = Invoice::received(Uuid::now_v7(), received_data(), None).unwrap();
        let purchase = InvoiceOperation::Purchase(Uuid::now_v7());

        invoice.link(Some(purchase)).unwrap();
        invoice
            .retype(ReceivedData {
                total: 100,
                ..received_data()
            })
            .unwrap();
        invoice.remove().unwrap();

        assert_eq!(invoice.operation(), Some(purchase));
        assert_eq!(invoice.total(), 100);
        assert!(invoice.is_removed());
    }

    fn mark(
        sent_at: DateTime<Utc>,
        failed_queries: i32,
        queried_at: Option<DateTime<Utc>>,
    ) -> UnansweredCancellation {
        UnansweredCancellation {
            reason: "Venda desfeita pelo comprador".to_string(),
            sent_at,
            failed_queries,
            queried_at,
        }
    }

    #[test]
    fn a_mark_is_queried_only_after_the_wait_and_hourly_after_six_failed_queries() {
        let now = Utc::now();
        let old = now - TimeDelta::hours(5);

        assert!(!mark(now - TimeDelta::minutes(2), 0, None).is_due(now));
        assert!(mark(now - TimeDelta::minutes(4), 0, None).is_due(now));
        assert!(mark(old, 5, Some(now - TimeDelta::minutes(5))).is_due(now));
        assert!(!mark(old, 6, Some(now - TimeDelta::minutes(59))).is_due(now));
        assert!(mark(old, 6, Some(now - TimeDelta::minutes(60))).is_due(now));
    }

    #[test]
    fn a_failed_status_query_is_counted_on_the_mark() {
        let mut invoice = issued();
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                Some("1"),
            ))
            .unwrap();
        invoice
            .mark_cancellation_unanswered("Venda desfeita pelo comprador", Utc::now())
            .unwrap();
        let now = Utc::now();

        invoice.record_failed_status_query(now).unwrap();
        invoice.record_failed_status_query(now).unwrap();

        let stored = invoice.unanswered_cancellation().unwrap();
        assert_eq!(stored.failed_queries, 2);
        assert_eq!(stored.queried_at, Some(now.trunc_subsecs(6)));
    }
}

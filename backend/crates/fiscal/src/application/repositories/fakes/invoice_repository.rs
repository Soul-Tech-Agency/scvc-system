use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::nfe::Duplicata;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::fiscal_profile_repository::FakeFiscalProfileRepository;
use super::paginate;
use crate::application::repositories::traits::import_repository::TitleGuard;
use crate::application::repositories::traits::invoice_repository::{
    ACTIVE_SALE_CONFLICT, FileContent, FileInfo, InvoiceFilter, InvoiceRepository, NewFile,
    NoteTicket, RULE_CHANGED_CONFLICT, ReceivedDetails, StoredFile, check_expected_link,
    ticket_has_invoice,
};
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::enterprise::entities::correction::{InvoiceCorrection, check_correctable};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::entities::number_voiding::{NumberRange, NumberVoiding, VoidingStatus};
use crate::enterprise::value_objects::correction_status::CorrectionStatus;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceOperation, IssueStatus, OperationKind,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::vehicle::{VehicleUf, plate_key};

fn counter_name(environment: NfeEnvironment) -> String {
    match environment {
        NfeEnvironment::Homologation => "fiscal.profiles.next_number".to_string(),
        NfeEnvironment::Production => "fiscal.profiles.next_production_number".to_string(),
    }
}

fn environment_of(invoice: &Invoice) -> NfeEnvironment {
    invoice
        .issue()
        .map_or(NfeEnvironment::Homologation, |issue| issue.environment)
}

#[derive(Default)]
pub struct FakeInvoiceRepository {
    invoices: Mutex<Vec<Invoice>>,
    files: Mutex<Vec<(Uuid, FileKind, Vec<u8>)>>,
    stored: Mutex<Vec<(Uuid, String, FileInfo)>>,
    number_conflicts: Mutex<usize>,
    rival: Mutex<Option<Invoice>>,
    profiles: Mutex<Option<Arc<FakeFiscalProfileRepository>>>,
    actions: Mutex<Vec<ActionPerformed>>,
    details: Mutex<HashMap<Uuid, ReceivedDetails>>,
    rules: Mutex<Option<Arc<super::tax_rule_repository::FakeTaxRuleRepository>>>,
    edit_rule_on_register: Mutex<Option<Uuid>>,
    register_attempts: Mutex<usize>,
    series_change: Mutex<Option<i32>>,
    key_lookups: Mutex<Vec<Option<Stored>>>,
    corrections: Mutex<Vec<(InvoiceCorrection, Option<String>)>>,
    voidings: Mutex<Vec<(NumberVoiding, Option<String>)>>,
    tickets: Mutex<HashMap<Uuid, NoteTicket>>,
    duplicatas: Mutex<HashMap<Uuid, Vec<Duplicata>>>,
}

fn in_range(note: &Invoice, company_id: Uuid, range: &NumberRange) -> bool {
    note.company_id() == company_id && note.number_range().is_some_and(|held| held.overlaps(range))
}

fn is_live(voiding: &NumberVoiding, company_id: Uuid, range: &NumberRange) -> bool {
    voiding.company_id == company_id
        && voiding.status != VoidingStatus::Rejected
        && voiding.range.overlaps(range)
}

fn info(kind: FileKind, bytes: &[u8]) -> FileInfo {
    FileInfo {
        kind,
        content_type: kind.content_type().to_string(),
        size: bytes.len() as i64,
        sha256: Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    }
}

impl FakeInvoiceRepository {
    pub fn with(invoices: Vec<Invoice>) -> Self {
        Self {
            invoices: Mutex::new(invoices),
            ..Self::default()
        }
    }

    pub fn with_details(self, invoice_id: Uuid, details: ReceivedDetails) -> Self {
        self.details.lock().unwrap().insert(invoice_id, details);
        self
    }

    pub fn with_duplicatas(self, invoice_id: Uuid, duplicatas: Vec<Duplicata>) -> Self {
        self.duplicatas
            .lock()
            .unwrap()
            .insert(invoice_id, duplicatas);
        self
    }

    pub fn with_ticket(self, invoice_id: Uuid, ticket: NoteTicket) -> Self {
        self.tickets.lock().unwrap().insert(invoice_id, ticket);
        self
    }

    pub fn with_file(self, invoice_id: Uuid, kind: FileKind, bytes: &[u8]) -> Self {
        self.files
            .lock()
            .unwrap()
            .push((invoice_id, kind, bytes.to_vec()));
        self
    }

    pub fn with_stored_file(
        self,
        invoice_id: Uuid,
        kind: FileKind,
        key: &str,
        bytes: &[u8],
    ) -> Self {
        self.stored
            .lock()
            .unwrap()
            .push((invoice_id, key.to_string(), info(kind, bytes)));
        self
    }

    pub fn put_correction(&self, correction: InvoiceCorrection) {
        let mut stored = self.corrections.lock().unwrap();
        stored.retain(|(kept, _)| kept.id != correction.id);
        let xml = (correction.status == CorrectionStatus::Registered)
            .then(|| "<procEventoNFe/>".to_string());
        stored.push((correction, xml));
    }

    pub fn stored_voidings(&self) -> Vec<NumberVoiding> {
        self.voidings
            .lock()
            .unwrap()
            .iter()
            .map(|(voiding, _)| voiding.clone())
            .collect()
    }

    pub fn numbering(&self, profiles: Arc<FakeFiscalProfileRepository>) {
        *self.profiles.lock().unwrap() = Some(profiles);
    }

    pub fn checking_rules(&self, rules: Arc<super::tax_rule_repository::FakeTaxRuleRepository>) {
        *self.rules.lock().unwrap() = Some(rules);
    }

    pub fn rule_edited_during_the_issue(&self, rule_id: Uuid) {
        *self.edit_rule_on_register.lock().unwrap() = Some(rule_id);
    }

    /// The next lookup of a key finds nothing, and the one after it finds `stored`.
    pub fn save_key_meanwhile(&self, stored: Stored) {
        *self.key_lookups.lock().unwrap() = vec![Some(stored), None];
    }

    pub fn register_attempts(&self) -> usize {
        *self.register_attempts.lock().unwrap()
    }

    async fn rule_revision_holds(&self, invoice: &Invoice) -> Result<(), RepositoryError> {
        let Some(rules) = self.rules.lock().unwrap().clone() else {
            return Ok(());
        };
        let (Some(expected), Some(issue)) = (invoice.rule_revision(), invoice.issue()) else {
            return Err(RepositoryError::Unexpected(
                "an issued note is saved with the revision of the rule it read".into(),
            ));
        };
        if let Some(rule_id) = self.edit_rule_on_register.lock().unwrap().take() {
            rules.bump_revision(rule_id);
        }
        let stored = rules
            .find_any(
                invoice.company_id(),
                issue.tax_rule_id,
                chrono::Utc::now().date_naive(),
            )
            .await?;
        if stored.map(|rule| rule.revision()) != Some(expected) {
            return Err(RepositoryError::Conflict(RULE_CHANGED_CONFLICT.to_string()));
        }
        Ok(())
    }

    pub fn losing_the_number(self, times: usize) -> Self {
        *self.number_conflicts.lock().unwrap() = times;
        self
    }

    pub fn series_changed_during_the_issue(&self, series: i32) {
        *self.series_change.lock().unwrap() = Some(series);
    }

    pub fn losing_the_number_to(self, rival: Invoice) -> Self {
        *self.rival.lock().unwrap() = Some(rival);
        self
    }

    pub fn stored(&self, id: Uuid) -> Option<Invoice> {
        self.all().into_iter().find(|invoice| invoice.id() == id)
    }

    pub fn all(&self) -> Vec<Invoice> {
        self.invoices.lock().unwrap().clone()
    }

    pub fn file_kinds(&self, id: Uuid) -> Vec<FileKind> {
        let mut kinds: Vec<FileKind> = self
            .files
            .lock()
            .unwrap()
            .iter()
            .filter(|(invoice_id, _, _)| *invoice_id == id)
            .map(|(_, kind, _)| *kind)
            .collect();
        kinds.sort_by_key(|kind| kind.as_str());
        kinds
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn key_conflict(invoices: &[Invoice], invoice: &Invoice) -> bool {
        invoices.iter().any(|stored| {
            stored.id() != invoice.id()
                && stored.company_id() == invoice.company_id()
                && !stored.is_removed()
                && !invoice.is_removed()
                && invoice.access_key().is_some()
                && stored.access_key() == invoice.access_key()
        })
    }

    fn active_sale_conflict(invoices: &[Invoice], invoice: &Invoice) -> bool {
        let active = |status: Option<IssueStatus>| {
            matches!(
                status,
                Some(IssueStatus::Processing | IssueStatus::Authorized)
            )
        };
        let Some(InvoiceOperation::Sale(sale_id)) = invoice.operation() else {
            return false;
        };
        active(invoice.status())
            && invoices.iter().any(|stored| {
                stored.id() != invoice.id()
                    && stored.company_id() == invoice.company_id()
                    && stored.direction() == InvoiceDirection::Issued
                    && stored.operation() == Some(InvoiceOperation::Sale(sale_id))
                    && active(stored.status())
            })
    }

    fn store_files(&self, invoice_id: Uuid, files: &[NewFile]) {
        let mut stored = self.files.lock().unwrap();
        for file in files {
            stored.retain(|(id, kind, _)| !(*id == invoice_id && *kind == file.kind));
            stored.push((invoice_id, file.kind, file.bytes.clone()));
        }
    }
}

#[async_trait]
impl InvoiceRepository for FakeInvoiceRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invoice>, RepositoryError> {
        Ok(self
            .find_any(company_id, id)
            .await?
            .filter(|invoice| !invoice.is_removed()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invoice>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|invoice| invoice.company_id() == company_id && invoice.id() == id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InvoiceFilter,
        page: &PageRequest,
    ) -> Result<Page<Invoice>, RepositoryError> {
        let tickets = self.tickets.lock().unwrap().clone();
        let mut invoices: Vec<Invoice> = self
            .all()
            .into_iter()
            .filter(|invoice| invoice.company_id() == company_id)
            .filter(|invoice| filter.with_removed || !invoice.is_removed())
            .filter(|invoice| {
                filter
                    .direction
                    .is_none_or(|value| invoice.direction() == value)
            })
            .filter(|invoice| filter.kind.is_none_or(|value| invoice.kind() == value))
            .filter(|invoice| {
                filter
                    .status
                    .is_none_or(|value| invoice.status() == Some(value))
            })
            .filter(|invoice| {
                filter
                    .operation
                    .is_none_or(|value| invoice.operation().map(|op| op.kind()) == Some(value))
            })
            .filter(|invoice| {
                filter
                    .operation_id
                    .is_none_or(|value| invoice.operation().map(|op| op.id()) == Some(value))
            })
            .filter(|invoice| {
                filter.document.as_deref().is_none_or(|value| {
                    invoice.issuer_document().as_str() == value
                        || invoice.recipient_document().map(|doc| doc.as_str()) == Some(value)
                })
            })
            .filter(|invoice| filter.from.is_none_or(|value| invoice.issued_on() >= value))
            .filter(|invoice| filter.to.is_none_or(|value| invoice.issued_on() <= value))
            .filter(|invoice| {
                filter.ticket_id.is_none_or(|value| {
                    tickets.get(&invoice.id()).map(|tied| tied.id) == Some(value)
                })
            })
            .collect();
        invoices.sort_by_key(|invoice| std::cmp::Reverse((invoice.created_at(), invoice.id())));
        Ok(paginate(invoices, page))
    }

    async fn issued_for(
        &self,
        company_id: Uuid,
        operation: InvoiceOperation,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|invoice| {
                invoice.company_id() == company_id
                    && invoice.direction() == InvoiceDirection::Issued
                    && invoice.operation() == Some(operation)
            })
            .collect())
    }

    async fn processing(
        &self,
        company_id: Uuid,
        processing_before: DateTime<Utc>,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|invoice| {
                invoice.company_id() == company_id
                    && invoice.status() == Some(IssueStatus::Processing)
                    && invoice
                        .issue()
                        .is_some_and(|issue| issue.processing_since < processing_before)
            })
            .collect())
    }

    async fn notes_by_keys(
        &self,
        company_id: Uuid,
        keys: &[shared_kernel::nfe::AccessKey],
    ) -> Result<
        Vec<crate::application::repositories::traits::import_repository::KeyedNote>,
        RepositoryError,
    > {
        let files = self.files.lock().unwrap().clone();
        Ok(self
            .all()
            .into_iter()
            .filter(|invoice| invoice.company_id() == company_id)
            .filter_map(|invoice| {
                let key = invoice.access_key()?.clone();
                keys.contains(&key).then(|| {
                    let has = |kind: FileKind| {
                        files
                            .iter()
                            .any(|(id, file_kind, _)| *id == invoice.id() && *file_kind == kind)
                    };
                    crate::application::repositories::traits::import_repository::KeyedNote {
                        invoice_id: invoice.id(),
                        access_key: key,
                        direction: invoice.direction(),
                        deleted_at: invoice.deleted_at(),
                        xml_sha256: has(FileKind::ReceivedXml).then(|| "0".repeat(64)),
                        has_superseded: false,
                        has_pdf: has(FileKind::ReceivedPdf),
                        signature: None,
                        signed_digest: None,
                        source: None,
                        purchase_id: match invoice.operation() {
                            Some(InvoiceOperation::Purchase(id)) => Some(id),
                            _ => None,
                        },
                    }
                })
            })
            .collect())
    }

    async fn restore_received(
        &self,
        _company_id: Uuid,
        _write: &crate::application::repositories::traits::import_repository::NoteWrite,
        _guard: &dyn crate::application::repositories::traits::import_repository::TitleGuard,
        _actions: &[ActionPerformed],
        _claim: Option<(&Attempt, Uuid)>,
    ) -> Result<
        crate::application::repositories::traits::import_repository::NoteOutcome,
        shared_kernel::UseCaseError,
    > {
        Ok(crate::application::repositories::traits::import_repository::NoteOutcome::Gone)
    }

    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ReceivedDetails>, RepositoryError> {
        let invoices = self.all();
        Ok(self
            .details
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| {
                ids.contains(id)
                    && invoices
                        .iter()
                        .any(|invoice| invoice.id() == **id && invoice.company_id() == company_id)
            })
            .map(|(id, details)| (*id, details.clone()))
            .collect())
    }

    async fn linked_operations(
        &self,
        company_id: Uuid,
        operations: &[(OperationKind, Uuid)],
    ) -> Result<Vec<(OperationKind, Uuid)>, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .filter(|invoice| invoice.company_id() == company_id && !invoice.is_removed())
            .filter_map(|invoice| invoice.operation())
            .map(|operation| (operation.kind(), operation.id()))
            .filter(|pair| operations.contains(pair))
            .collect())
    }

    async fn unlinked(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .filter(|invoice| invoice.company_id() == company_id && !invoice.is_removed())
            .filter(|invoice| invoice.operation().is_none() && ids.contains(&invoice.id()))
            .map(|invoice| invoice.id())
            .collect())
    }

    async fn unanswered_cancellations(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        let mut marked: Vec<Invoice> = self
            .all()
            .into_iter()
            .filter(|invoice| {
                invoice.company_id() == company_id
                    && invoice.status() == Some(IssueStatus::Authorized)
                    && invoice
                        .unanswered_cancellation()
                        .is_some_and(|mark| mark.sent_at < sent_before)
            })
            .collect();
        marked.sort_by_key(|invoice| {
            (
                invoice.unanswered_cancellation().map(|mark| mark.sent_at),
                invoice.id(),
            )
        });
        Ok(marked)
    }

    async fn corrections(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Vec<InvoiceCorrection>, RepositoryError> {
        let mut letters: Vec<InvoiceCorrection> = self
            .corrections
            .lock()
            .unwrap()
            .iter()
            .map(|(letter, _)| letter.clone())
            .filter(|letter| letter.company_id == company_id && letter.invoice_id == invoice_id)
            .collect();
        letters.sort_by_key(|letter| std::cmp::Reverse(letter.sequence));
        Ok(letters)
    }

    async fn sending_corrections(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<InvoiceCorrection>, RepositoryError> {
        Ok(self
            .corrections
            .lock()
            .unwrap()
            .iter()
            .map(|(letter, _)| letter.clone())
            .filter(|letter| {
                letter.company_id == company_id
                    && letter.status == CorrectionStatus::Sending
                    && letter.sent_at < sent_before
            })
            .collect())
    }

    async fn correction_xml(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        sequence: i16,
    ) -> Result<Option<Vec<u8>>, RepositoryError> {
        Ok(self
            .corrections
            .lock()
            .unwrap()
            .iter()
            .find(|(letter, _)| {
                letter.company_id == company_id
                    && letter.invoice_id == invoice_id
                    && letter.sequence == sequence
            })
            .and_then(|(_, xml)| xml.clone())
            .map(String::into_bytes))
    }

    async fn register_correction(
        &self,
        correction: &InvoiceCorrection,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let note = self
            .find_by_id(correction.company_id, correction.invoice_id)
            .await?;
        let mut stored = self.corrections.lock().unwrap();
        let taken = stored.iter().any(|(kept, _)| {
            kept.invoice_id == correction.invoice_id
                && kept.status != CorrectionStatus::Rejected
                && (kept.sequence == correction.sequence
                    || kept.status == CorrectionStatus::Sending)
        });
        if taken || !note.is_some_and(|note| check_correctable(&note).is_ok()) {
            return Err(RepositoryError::Conflict(
                "fiscal.invoice_corrections".to_string(),
            ));
        }
        stored.push((correction.clone(), None));
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save_correction(
        &self,
        correction: &InvoiceCorrection,
        event_xml: Option<&str>,
        action: Option<&ActionPerformed>,
    ) -> Result<(), RepositoryError> {
        let mut stored = self.corrections.lock().unwrap();
        let Some(kept) = stored
            .iter_mut()
            .find(|(kept, _)| kept.id == correction.id && kept.status == CorrectionStatus::Sending)
        else {
            return Err(RepositoryError::Conflict(
                "fiscal.invoice_corrections".to_string(),
            ));
        };
        *kept = (correction.clone(), event_xml.map(str::to_string));
        self.actions.lock().unwrap().extend(action.cloned());
        Ok(())
    }

    async fn rejected_in_range(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        let mut notes: Vec<Invoice> = self
            .all()
            .into_iter()
            .filter(|note| in_range(note, company_id, range))
            .filter(|note| note.status() == Some(IssueStatus::Rejected))
            .collect();
        notes.sort_by_key(|note| note.number_range().map(|held| held.first));
        Ok(notes)
    }

    async fn number_in_use(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Option<(i64, IssueStatus)>, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .filter(|note| in_range(note, company_id, range))
            .filter_map(|note| Some((note.number_range()?.first, note.status()?)))
            .filter(|(_, status)| *status != IssueStatus::Rejected)
            .min_by_key(|(number, _)| *number))
    }

    async fn overlapping_voiding(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Option<NumberVoiding>, RepositoryError> {
        Ok(self
            .stored_voidings()
            .into_iter()
            .find(|kept| is_live(kept, company_id, range)))
    }

    async fn voidings(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<NumberVoiding>, RepositoryError> {
        let mut kept: Vec<NumberVoiding> = self
            .stored_voidings()
            .into_iter()
            .filter(|kept| kept.company_id == company_id)
            .collect();
        kept.reverse();
        Ok(paginate(kept, page))
    }

    async fn find_voiding(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<NumberVoiding>, RepositoryError> {
        Ok(self
            .stored_voidings()
            .into_iter()
            .find(|kept| kept.company_id == company_id && kept.id == id))
    }

    async fn sending_voidings(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<NumberVoiding>, RepositoryError> {
        Ok(self
            .stored_voidings()
            .into_iter()
            .filter(|kept| {
                kept.company_id == company_id
                    && kept.status == VoidingStatus::Sending
                    && kept.sent_at < sent_before
            })
            .collect())
    }

    async fn voiding_xml(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Vec<u8>>, RepositoryError> {
        Ok(self
            .voidings
            .lock()
            .unwrap()
            .iter()
            .find(|(kept, _)| kept.company_id == company_id && kept.id == id)
            .and_then(|(_, xml)| xml.clone())
            .map(String::into_bytes))
    }

    async fn register_voiding(
        &self,
        voiding: &NumberVoiding,
        _state: &str,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let used = self
            .number_in_use(voiding.company_id, &voiding.range)
            .await?;
        let mut stored = self.voidings.lock().unwrap();
        if used.is_some()
            || stored
                .iter()
                .any(|(kept, _)| is_live(kept, voiding.company_id, &voiding.range))
        {
            return Err(RepositoryError::Conflict(
                "fiscal.number_voidings".to_string(),
            ));
        }
        stored.push((voiding.clone(), None));
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save_voiding(
        &self,
        voiding: &NumberVoiding,
        xml: Option<&str>,
        action: Option<&ActionPerformed>,
        voided: &[(Invoice, ActionPerformed)],
    ) -> Result<(), RepositoryError> {
        let mut stored = self.voidings.lock().unwrap();
        let Some(kept) = stored
            .iter_mut()
            .find(|(kept, _)| kept.id == voiding.id && kept.status == VoidingStatus::Sending)
        else {
            return Err(RepositoryError::Conflict(
                "fiscal.number_voidings".to_string(),
            ));
        };
        *kept = (voiding.clone(), xml.map(str::to_string));
        let mut actions = self.actions.lock().unwrap();
        actions.extend(action.cloned());
        let mut notes = self.invoices.lock().unwrap();
        for (voided, action) in voided {
            if let Some(note) = notes.iter_mut().find(|note| note.id() == voided.id()) {
                *note = voided.clone();
            }
            actions.push(action.clone());
        }
        Ok(())
    }

    async fn last_vehicle_ufs(
        &self,
        company_id: Uuid,
        plate_keys: &[String],
    ) -> Result<HashMap<String, VehicleUf>, RepositoryError> {
        let mut notes: Vec<Invoice> = self
            .all()
            .into_iter()
            .filter(|invoice| {
                invoice.company_id() == company_id
                    && matches!(
                        invoice.status(),
                        Some(IssueStatus::Authorized | IssueStatus::Canceled)
                    )
            })
            .collect();
        notes.sort_by_key(|invoice| (invoice.created_at(), invoice.id()));
        let mut found = HashMap::new();
        for invoice in notes.iter().rev() {
            for vehicle in invoice
                .issue()
                .map(|issue| issue.vehicles.as_slice())
                .unwrap_or_default()
            {
                let key = plate_key(&vehicle.plate);
                if plate_keys.contains(&key) {
                    found.entry(key).or_insert_with(|| vehicle.uf.clone());
                }
            }
        }
        Ok(found)
    }

    async fn has_issued(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
    ) -> Result<bool, RepositoryError> {
        let series = series.to_string();
        Ok(self.all().iter().any(|invoice| {
            invoice.company_id() == company_id
                && invoice.issue().map(|issue| issue.environment) == Some(environment)
                && invoice.series() == Some(series.as_str())
        }))
    }

    async fn highest_issued_number(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        let series = series.to_string();
        Ok(self
            .all()
            .iter()
            .filter(|invoice| {
                invoice.company_id() == company_id
                    && invoice.issue().map(|issue| issue.environment) == Some(environment)
                    && invoice.series() == Some(series.as_str())
            })
            .filter_map(|invoice| invoice.number().parse().ok())
            .max())
    }

    async fn next_free_number(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
        number: i64,
    ) -> Result<i64, RepositoryError> {
        let voidings = self.stored_voidings();
        let mut free = number;
        while let Some(voiding) = voidings.iter().find(|voiding| {
            let range = NumberRange {
                environment,
                series,
                first: free,
                last: free,
            };
            is_live(voiding, company_id, &range)
        }) {
            free = voiding.range.last + 1;
        }
        Ok(free)
    }

    async fn files(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<FileInfo>>, RepositoryError> {
        let owned: Vec<Uuid> = self
            .all()
            .iter()
            .filter(|invoice| invoice.company_id() == company_id && ids.contains(&invoice.id()))
            .map(Invoice::id)
            .collect();
        let mut files: HashMap<Uuid, Vec<FileInfo>> = HashMap::new();
        for (id, kind, bytes) in self.files.lock().unwrap().iter() {
            if owned.contains(id) {
                files.entry(*id).or_default().push(info(*kind, bytes));
            }
        }
        for infos in files.values_mut() {
            infos.sort_by_key(|info| info.kind.as_str());
        }
        Ok(files)
    }

    async fn file(
        &self,
        company_id: Uuid,
        id: Uuid,
        kind: FileKind,
    ) -> Result<Option<StoredFile>, RepositoryError> {
        if self.find_any(company_id, id).await?.is_none() {
            return Ok(None);
        }
        if let Some((_, key, stored)) = self
            .stored
            .lock()
            .unwrap()
            .iter()
            .find(|(stored, _, info)| *stored == id && info.kind == kind)
        {
            return Ok(Some(StoredFile {
                info: stored.clone(),
                content: FileContent::Stored { key: key.clone() },
            }));
        }
        Ok(self
            .files
            .lock()
            .unwrap()
            .iter()
            .find(|(stored, stored_kind, _)| *stored == id && *stored_kind == kind)
            .map(|(_, kind, bytes)| StoredFile {
                info: info(*kind, bytes),
                content: FileContent::Inline(bytes.clone()),
            }))
    }

    async fn check_month(&self, _: Uuid, _: Uuid) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn saved_by(&self, _attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self.key_lookups.lock().unwrap().pop().flatten())
    }

    async fn register_received(
        &self,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
        _attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let mut invoices = self.invoices.lock().unwrap();
        if Self::key_conflict(&invoices, invoice) {
            return Err(RepositoryError::Conflict(
                "invoices_access_key_key".to_string(),
            ));
        }
        invoices.push(invoice.clone());
        drop(invoices);
        self.store_files(invoice.id(), files);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn register_issued(
        &self,
        invoice: &Invoice,
        number: i64,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        *self.register_attempts.lock().unwrap() += 1;
        self.rule_revision_holds(invoice).await?;
        let mut conflicts = self.number_conflicts.lock().unwrap();
        if *conflicts > 0 {
            *conflicts -= 1;
            return Err(RepositoryError::Conflict(counter_name(environment_of(
                invoice,
            ))));
        }
        drop(conflicts);
        let profiles = self.profiles.lock().unwrap().clone();
        if let (Some(series), Some(profiles)) =
            (self.series_change.lock().unwrap().take(), &profiles)
        {
            profiles.change_series(invoice.company_id(), series);
        }
        let rival = self.rival.lock().unwrap().take();
        if let Some(rival) = rival {
            if let Some(profiles) = &profiles {
                profiles.advance(
                    rival.company_id(),
                    environment_of(&rival),
                    rival.series(),
                    number,
                );
            }
            self.invoices.lock().unwrap().push(rival);
            return Err(RepositoryError::Conflict(counter_name(environment_of(
                invoice,
            ))));
        }
        let mut invoices = self.invoices.lock().unwrap();
        if invoices.iter().any(|stored| {
            stored.company_id() == invoice.company_id()
                && stored.direction() == InvoiceDirection::Issued
                && environment_of(stored) == environment_of(invoice)
                && stored.series() == invoice.series()
                && stored.number() == invoice.number()
        }) {
            return Err(RepositoryError::Conflict(
                "invoices_environment_number_key".to_string(),
            ));
        }
        if Self::active_sale_conflict(&invoices, invoice) {
            return Err(RepositoryError::Conflict(ACTIVE_SALE_CONFLICT.to_string()));
        }
        if let Some(profiles) = profiles
            && !profiles.advance(
                invoice.company_id(),
                environment_of(invoice),
                invoice.series(),
                number,
            )
        {
            return Err(RepositoryError::Conflict(counter_name(environment_of(
                invoice,
            ))));
        }
        invoices.push(invoice.clone());
        drop(invoices);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if previous == Some(IssueStatus::Rejected) {
            self.rule_revision_holds(invoice).await?;
        }
        let mut invoices = self.invoices.lock().unwrap();
        let Some(index) = invoices.iter().position(|stored| {
            stored.id() == invoice.id() && stored.company_id() == invoice.company_id()
        }) else {
            return Err(RepositoryError::Conflict("fiscal.invoices".to_string()));
        };
        if invoices[index].status() != previous || Self::key_conflict(&invoices, invoice) {
            return Err(RepositoryError::Conflict("fiscal.invoices".to_string()));
        }
        if Self::active_sale_conflict(&invoices, invoice) {
            return Err(RepositoryError::Conflict(ACTIVE_SALE_CONFLICT.to_string()));
        }
        invoices[index] = invoice.clone();
        drop(invoices);
        if invoice.is_removed() {
            self.tickets.lock().unwrap().remove(&invoice.id());
        }
        self.store_files(invoice.id(), files);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save_unsent(
        &self,
        read: &Invoice,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let attempt = |note: &Invoice| {
            (
                note.access_key().cloned(),
                note.issue().map(|issue| issue.processing_since),
            )
        };
        if self.stored(read.id()).as_ref().map(attempt) != Some(attempt(read)) {
            return Err(RepositoryError::Conflict("fiscal.invoices".to_string()));
        }
        self.save(invoice, read.status(), files, action).await
    }

    async fn save_with_mark(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        marked_at: Option<DateTime<Utc>>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let stored = self
            .invoices
            .lock()
            .unwrap()
            .iter()
            .find(|stored| stored.id() == invoice.id())
            .and_then(|stored| stored.unanswered_cancellation().map(|mark| mark.sent_at));
        if stored != marked_at {
            return Err(RepositoryError::Conflict("fiscal.invoices".to_string()));
        }
        self.save(invoice, previous, files, action).await
    }

    async fn save_received(
        &self,
        invoice: &Invoice,
        typed: bool,
        guard: Option<&dyn crate::application::repositories::traits::import_repository::TitleGuard>,
        expected: Option<Option<Uuid>>,
        action: &ActionPerformed,
    ) -> Result<(), shared_kernel::UseCaseError> {
        if let Some(guard) = guard {
            let tied = self.ticket(invoice.company_id(), invoice.id()).await?;
            guard
                .check_link(invoice.id(), invoice.operation(), tied.as_ref())
                .await?;
        }
        let stored = self
            .stored(invoice.id())
            .ok_or_else(|| RepositoryError::Conflict("fiscal.invoices".to_string()))?;
        let linked = stored.operation().map(|operation| operation.id());
        check_expected_link(expected, linked)?;
        let mut saved = invoice.clone();
        if !typed {
            saved.retype(stored.received_data())?;
        }
        if guard.is_none() {
            saved.link(stored.operation())?;
        }
        self.save(&saved, None, &[], action).await?;
        Ok(())
    }

    async fn link_purchase(
        &self,
        invoice: &Invoice,
        previous: Option<Uuid>,
        _entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, shared_kernel::UseCaseError> {
        let stored = self.stored(invoice.id());
        let linked = stored.and_then(|note| note.operation().map(|operation| operation.id()));
        check_expected_link(Some(previous), linked)?;
        self.save(invoice, None, &[], action).await?;
        Ok(true)
    }

    async fn duplicatas(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Vec<Duplicata>, RepositoryError> {
        let kept = self.duplicatas.lock().unwrap().get(&invoice_id).cloned();
        Ok(kept
            .filter(|_| {
                self.stored(invoice_id)
                    .is_some_and(|invoice| invoice.company_id() == company_id)
            })
            .unwrap_or_default())
    }

    async fn ticket(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteTicket>, RepositoryError> {
        let tied = self.tickets.lock().unwrap().get(&invoice_id).cloned();
        Ok(tied.filter(|_| {
            self.stored(invoice_id)
                .is_some_and(|invoice| invoice.company_id() == company_id)
        }))
    }

    async fn save_ticket(
        &self,
        invoice: &Invoice,
        previous: Option<Uuid>,
        ticket: Option<&NoteTicket>,
        guard: Option<&dyn TitleGuard>,
        action: &ActionPerformed,
    ) -> Result<(), shared_kernel::UseCaseError> {
        if let (Some(ticket), Some(guard)) = (ticket, guard) {
            let linked = self
                .stored(invoice.id())
                .and_then(|note| match note.operation() {
                    Some(InvoiceOperation::InputPurchase(id)) => Some(id),
                    _ => None,
                });
            guard.check_tie(invoice.id(), ticket.id, linked).await?;
        }
        let notes: Vec<Invoice> = self
            .all()
            .into_iter()
            .filter(|note| note.company_id() == invoice.company_id() && !note.is_removed())
            .collect();
        let mut tickets = self.tickets.lock().unwrap();
        let tied = tickets.get(&invoice.id()).map(|tied| tied.id);
        if tied != previous || !notes.iter().any(|note| note.id() == invoice.id()) {
            return Err(RepositoryError::Conflict("fiscal.invoice_tickets".to_string()).into());
        }
        if let Some(ticket) = ticket
            && let Some(other) = notes.iter().find(|note| {
                note.id() != invoice.id()
                    && tickets
                        .get(&note.id())
                        .is_some_and(|tied| tied.id == ticket.id)
            })
        {
            return Err(ticket_has_invoice(other.number()));
        }
        tickets.remove(&invoice.id());
        if let Some(ticket) = ticket {
            tickets.insert(invoice.id(), ticket.clone());
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn purge(
        &self,
        invoice: &Invoice,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut invoices = self.invoices.lock().unwrap();
        let before = invoices.len();
        invoices.retain(|stored| {
            stored.id() != invoice.id() || stored.company_id() != invoice.company_id()
        });
        if invoices.len() == before {
            return Err(RepositoryError::Conflict("fiscal.invoices".to_string()));
        }
        drop(invoices);
        self.files
            .lock()
            .unwrap()
            .retain(|(id, _, _)| *id != invoice.id());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}

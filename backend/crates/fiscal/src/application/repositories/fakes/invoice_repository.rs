use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::fiscal_profile_repository::FakeFiscalProfileRepository;
use super::paginate;
use crate::application::repositories::traits::invoice_repository::{
    ACTIVE_SALE_CONFLICT, FileContent, FileInfo, InvoiceFilter, InvoiceRepository, NewFile,
    StoredFile,
};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceOperation, IssueStatus,
};

#[derive(Default)]
pub struct FakeInvoiceRepository {
    invoices: Mutex<Vec<Invoice>>,
    files: Mutex<Vec<(Uuid, FileKind, Vec<u8>)>>,
    stored: Mutex<Vec<(Uuid, String, FileInfo)>>,
    number_conflicts: Mutex<usize>,
    rival: Mutex<Option<Invoice>>,
    profiles: Mutex<Option<Arc<FakeFiscalProfileRepository>>>,
    actions: Mutex<Vec<ActionPerformed>>,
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

    pub fn numbering(&self, profiles: Arc<FakeFiscalProfileRepository>) {
        *self.profiles.lock().unwrap() = Some(profiles);
    }

    pub fn losing_the_number(self, times: usize) -> Self {
        *self.number_conflicts.lock().unwrap() = times;
        self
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
        let mut invoices: Vec<Invoice> = self
            .all()
            .into_iter()
            .filter(|invoice| invoice.company_id() == company_id && !invoice.is_removed())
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

    async fn has_issued(&self, company_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|invoice| {
            invoice.company_id() == company_id && invoice.direction() == InvoiceDirection::Issued
        }))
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

    async fn register_received(
        &self,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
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
        let mut conflicts = self.number_conflicts.lock().unwrap();
        if *conflicts > 0 {
            *conflicts -= 1;
            return Err(RepositoryError::Conflict(
                "fiscal.profiles.next_number".to_string(),
            ));
        }
        drop(conflicts);
        let profiles = self.profiles.lock().unwrap().clone();
        let rival = self.rival.lock().unwrap().take();
        if let Some(rival) = rival {
            if let Some(profiles) = &profiles {
                profiles.advance(rival.company_id(), number);
            }
            self.invoices.lock().unwrap().push(rival);
            return Err(RepositoryError::Conflict(
                "fiscal.profiles.next_number".to_string(),
            ));
        }
        let mut invoices = self.invoices.lock().unwrap();
        if invoices.iter().any(|stored| {
            stored.company_id() == invoice.company_id()
                && stored.direction() == InvoiceDirection::Issued
                && stored.series() == invoice.series()
                && stored.number() == invoice.number()
        }) {
            return Err(RepositoryError::Conflict("invoices_number_key".to_string()));
        }
        if Self::active_sale_conflict(&invoices, invoice) {
            return Err(RepositoryError::Conflict(ACTIVE_SALE_CONFLICT.to_string()));
        }
        if let Some(profiles) = profiles
            && !profiles.advance(invoice.company_id(), number)
        {
            return Err(RepositoryError::Conflict(
                "fiscal.profiles.next_number".to_string(),
            ));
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
        self.store_files(invoice.id(), files);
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

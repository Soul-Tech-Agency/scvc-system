use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};

use async_trait::async_trait;
use shared_kernel::export::ExportEntry;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::company_data_source::{CompanyDataSource, ExportBatch};

pub struct FakeCompanyDataSource {
    folder: &'static str,
    pages: Vec<Vec<ExportEntry>>,
    failing: AtomicBool,
    failing_from_page: AtomicU32,
    rows: AtomicI64,
    calls: Mutex<Vec<(Uuid, u32)>>,
}

impl FakeCompanyDataSource {
    pub fn new(folder: &'static str, files: &[(&str, &[u8])]) -> Self {
        Self::paged(folder, &[files])
    }

    pub fn paged(folder: &'static str, pages: &[&[(&str, &[u8])]]) -> Self {
        Self::with_entries(
            folder,
            pages
                .iter()
                .map(|files| {
                    files
                        .iter()
                        .map(|(path, bytes)| ExportEntry::new(*path, bytes.to_vec()).unwrap())
                        .collect()
                })
                .collect(),
        )
    }

    pub fn with_entries(folder: &'static str, pages: Vec<Vec<ExportEntry>>) -> Self {
        Self {
            folder,
            pages,
            failing: AtomicBool::new(false),
            failing_from_page: AtomicU32::new(0),
            rows: AtomicI64::new(0),
            calls: Mutex::default(),
        }
    }

    pub fn fail(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }

    pub fn fail_from_page(&self, page: u32) {
        self.failing_from_page.store(page, Ordering::SeqCst);
    }

    pub fn hold_rows(&self, rows: i64) {
        self.rows.store(rows, Ordering::SeqCst);
    }

    pub fn calls(&self) -> Vec<(Uuid, u32)> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl CompanyDataSource for FakeCompanyDataSource {
    fn folder(&self) -> &'static str {
        self.folder
    }

    async fn count_rows(&self, _company_id: Uuid) -> Result<i64, UseCaseError> {
        Ok(self.rows.load(Ordering::SeqCst))
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        self.calls.lock().unwrap().push((company_id, page));
        let failing_from_page = self.failing_from_page.load(Ordering::SeqCst);
        if self.failing.load(Ordering::SeqCst)
            || (failing_from_page > 0 && page >= failing_from_page)
        {
            return Err(UseCaseError::Repository(RepositoryError::Unexpected(
                "the module's database is down".into(),
            )));
        }
        let index = usize::try_from(page.saturating_sub(1)).unwrap();
        Ok(ExportBatch {
            entries: self.pages.get(index).cloned().unwrap_or_default(),
            has_more: index + 1 < self.pages.len(),
        })
    }
}

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{RepositoryError, UseCaseError};

use sha2::{Digest, Sha256};

use crate::application::ports::pdf_store::{PdfStore, StoredPdf};

#[derive(Debug, Default)]
pub struct FakePdfStore {
    pub objects: Mutex<BTreeMap<String, Vec<u8>>>,
    pub failing: Mutex<bool>,
}

impl FakePdfStore {
    pub fn failing() -> Self {
        let store = FakePdfStore::default();
        *store.failing.lock().unwrap() = true;
        store
    }

    pub fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }
}

#[async_trait]
impl PdfStore for FakePdfStore {
    async fn put(&self, key: &str, pdf: Vec<u8>) -> Result<StoredPdf, UseCaseError> {
        if *self.failing.lock().unwrap() {
            return Err(RepositoryError::Unexpected(Box::new(std::io::Error::other(
                "storage down",
            )))
            .into());
        }
        let stored = StoredPdf {
            sha256: Sha256::digest(&pdf).to_vec(),
            size: pdf.len() as i64,
        };
        self.objects.lock().unwrap().insert(key.to_string(), pdf);
        Ok(stored)
    }

    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        Ok(self.objects.lock().unwrap().get(key).cloned())
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        let mut objects = self.objects.lock().unwrap();
        let before = objects.len();
        objects.retain(|key, _| !key.starts_with(prefix));
        Ok((before - objects.len()) as u64)
    }
}

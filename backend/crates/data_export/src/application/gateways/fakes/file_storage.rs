use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::StreamExt;
use shared_kernel::UseCaseError;

use crate::application::gateways::file_storage::{ByteStream, FileStorage, StoredFile};

const CHUNK: usize = 1024;

#[derive(Default)]
pub struct FakeFileStorage {
    objects: Mutex<BTreeMap<String, Vec<u8>>>,
    deleted: Mutex<Vec<String>>,
    aborted: Mutex<Vec<String>>,
    failing_put: AtomicBool,
    failing_get: AtomicBool,
    failing_delete: AtomicBool,
    failing_delete_keys: Mutex<BTreeSet<String>>,
}

impl FakeFileStorage {
    pub fn with(key: &str, bytes: &[u8]) -> Self {
        let storage = Self::default();
        storage.insert(key, bytes);
        storage
    }

    pub fn insert(&self, key: &str, bytes: &[u8]) {
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_string(), bytes.to_vec());
    }

    pub fn fail_puts(&self, failing: bool) {
        self.failing_put.store(failing, Ordering::SeqCst);
    }

    pub fn fail_deletes(&self, failing: bool) {
        self.failing_delete.store(failing, Ordering::SeqCst);
    }

    pub fn fail_gets(&self, failing: bool) {
        self.failing_get.store(failing, Ordering::SeqCst);
    }

    pub fn fail_deletes_of(&self, key: &str, failing: bool) {
        let mut keys = self.failing_delete_keys.lock().unwrap();
        if failing {
            keys.insert(key.to_string());
        } else {
            keys.remove(key);
        }
    }

    pub fn object(&self, key: &str) -> Option<Vec<u8>> {
        self.objects.lock().unwrap().get(key).cloned()
    }

    pub fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }

    pub fn deleted(&self) -> Vec<String> {
        self.deleted.lock().unwrap().clone()
    }

    pub fn aborted(&self) -> Vec<String> {
        self.aborted.lock().unwrap().clone()
    }
}

fn down() -> UseCaseError {
    UseCaseError::Gateway {
        service: "fake_storage",
        source: "the storage is down".into(),
    }
}

#[async_trait]
impl FileStorage for FakeFileStorage {
    async fn put(&self, key: &str, mut body: ByteStream) -> Result<(), UseCaseError> {
        if self.failing_put.load(Ordering::SeqCst) {
            return Err(down());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            match chunk {
                Ok(chunk) => bytes.extend_from_slice(&chunk),
                Err(error) => {
                    self.aborted.lock().unwrap().push(key.to_string());
                    return Err(error);
                }
            }
        }
        self.objects.lock().unwrap().insert(key.to_string(), bytes);
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
        if self.failing_get.load(Ordering::SeqCst) {
            return Err(down());
        }
        Ok(self.object(key).map(|bytes| {
            let size_bytes = Some(bytes.len() as u64);
            let chunks: Vec<Result<Bytes, UseCaseError>> = bytes
                .chunks(CHUNK)
                .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
                .collect();
            StoredFile {
                size_bytes,
                body: futures_util::stream::iter(chunks).boxed(),
            }
        }))
    }

    async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
        if self.failing_delete.load(Ordering::SeqCst)
            || self.failing_delete_keys.lock().unwrap().contains(key)
        {
            return Err(down());
        }
        self.objects.lock().unwrap().remove(key);
        self.deleted.lock().unwrap().push(key.to_string());
        Ok(())
    }
}

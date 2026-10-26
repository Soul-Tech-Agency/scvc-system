use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::StreamExt;

use super::{ByteStream, FileStorage, StoredFile, check_company_folder};
use crate::error::UseCaseError;

const CHUNK: usize = 1024;

#[derive(Default)]
pub struct InMemoryFileStorage {
    objects: Mutex<BTreeMap<String, Vec<u8>>>,
    deleted: Mutex<Vec<String>>,
    aborted: Mutex<Vec<String>>,
    failing_put: AtomicBool,
    failing_get: AtomicBool,
    failing_delete: AtomicBool,
    failing_delete_keys: Mutex<BTreeSet<String>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn down() -> UseCaseError {
    UseCaseError::Gateway {
        service: "file_storage",
        source: "the storage is down".into(),
    }
}

impl InMemoryFileStorage {
    pub fn with(key: &str, bytes: &[u8]) -> Self {
        let storage = Self::default();
        storage.insert(key, bytes);
        storage
    }

    pub fn insert(&self, key: &str, bytes: &[u8]) {
        locked(&self.objects).insert(key.to_string(), bytes.to_vec());
    }

    pub fn fail_puts(&self, failing: bool) {
        self.failing_put.store(failing, Ordering::SeqCst);
    }

    pub fn fail_gets(&self, failing: bool) {
        self.failing_get.store(failing, Ordering::SeqCst);
    }

    pub fn fail_deletes(&self, failing: bool) {
        self.failing_delete.store(failing, Ordering::SeqCst);
    }

    pub fn fail_deletes_of(&self, key: &str, failing: bool) {
        let mut keys = locked(&self.failing_delete_keys);
        if failing {
            keys.insert(key.to_string());
        } else {
            keys.remove(key);
        }
    }

    pub fn object(&self, key: &str) -> Option<Vec<u8>> {
        locked(&self.objects).get(key).cloned()
    }

    pub fn keys(&self) -> Vec<String> {
        locked(&self.objects).keys().cloned().collect()
    }

    pub fn deleted(&self) -> Vec<String> {
        locked(&self.deleted).clone()
    }

    pub fn aborted(&self) -> Vec<String> {
        locked(&self.aborted).clone()
    }
}

#[async_trait]
impl FileStorage for InMemoryFileStorage {
    async fn put(&self, key: &str, mut body: ByteStream) -> Result<(), UseCaseError> {
        if self.failing_put.load(Ordering::SeqCst) {
            return Err(down());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            match chunk {
                Ok(chunk) => bytes.extend_from_slice(&chunk),
                Err(error) => {
                    locked(&self.aborted).push(key.to_string());
                    return Err(error);
                }
            }
        }
        self.insert(key, &bytes);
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
            || locked(&self.failing_delete_keys).contains(key)
        {
            return Err(down());
        }
        locked(&self.objects).remove(key);
        locked(&self.deleted).push(key.to_string());
        Ok(())
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        check_company_folder(prefix)?;
        if self.failing_delete.load(Ordering::SeqCst) {
            return Err(down());
        }
        let mut objects = locked(&self.objects);
        let keys: Vec<String> = objects
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect();
        for key in &keys {
            objects.remove(key);
        }
        locked(&self.deleted).extend(keys.iter().cloned());
        Ok(keys.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/";

    fn body(bytes: &'static [u8]) -> ByteStream {
        futures_util::stream::iter([Ok(Bytes::from_static(bytes))]).boxed()
    }

    async fn read(file: StoredFile) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut body = file.body;
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk.unwrap());
        }
        bytes
    }

    #[tokio::test]
    async fn stores_gets_and_deletes_an_object() {
        let storage = InMemoryFileStorage::default();

        storage.put("a/b", body(b"photo")).await.unwrap();
        let file = storage.get("a/b").await.unwrap().unwrap();

        assert_eq!(file.size_bytes, Some(5));
        assert_eq!(read(file).await, b"photo");
        storage.delete("a/b").await.unwrap();
        storage.delete("a/b").await.unwrap();
        assert!(storage.get("a/b").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_body_that_fails_stores_nothing_and_is_aborted() {
        let storage = InMemoryFileStorage::default();
        let failing =
            futures_util::stream::iter([Ok(Bytes::from_static(b"half")), Err(down())]).boxed();

        assert!(storage.put("a/b", failing).await.is_err());
        assert!(storage.object("a/b").is_none());
        assert_eq!(storage.aborted(), ["a/b"]);
    }

    #[tokio::test]
    async fn deletes_only_the_company_folder_and_answers_how_many() {
        let other =
            "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b6/0192f1c2-7a3b-7c4d-8e5f-60718293a4b7";
        let storage = InMemoryFileStorage::with(other, b"other");
        storage.insert(&format!("{FOLDER}1"), b"1");
        storage.insert(&format!("{FOLDER}1.preview"), b"1");

        assert_eq!(storage.delete_prefix(FOLDER).await.unwrap(), 2);
        assert_eq!(storage.delete_prefix(FOLDER).await.unwrap(), 0);
        assert_eq!(storage.keys(), [other]);
    }

    #[tokio::test]
    async fn refuses_a_prefix_shorter_than_a_company_folder() {
        let storage = InMemoryFileStorage::with(&format!("{FOLDER}1"), b"1");

        for prefix in ["", "tasks/", "tasks/0192"] {
            assert!(storage.delete_prefix(prefix).await.is_err());
        }
        assert_eq!(storage.keys().len(), 1);
    }

    #[tokio::test]
    async fn a_failing_delete_keeps_the_objects_for_the_retry() {
        let storage = InMemoryFileStorage::with(&format!("{FOLDER}1"), b"1");
        storage.fail_deletes(true);

        assert!(storage.delete_prefix(FOLDER).await.is_err());
        storage.fail_deletes(false);
        assert_eq!(storage.delete_prefix(FOLDER).await.unwrap(), 1);
    }
}

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use futures_util::StreamExt;
use shared_kernel::UseCaseError;
use shared_kernel::storage::{
    ByteStream, FileStorage, StoredFile, check_company_folder, check_key,
};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

const SERVICE: &str = "file_storage";

pub struct LocalFileStorage {
    root: PathBuf,
}

impl LocalFileStorage {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn path_of(&self, key: &str) -> Result<PathBuf, UseCaseError> {
        check_key(key)?;
        Ok(self.root.join(key))
    }
}

fn failure(error: std::io::Error) -> UseCaseError {
    UseCaseError::Gateway {
        service: SERVICE,
        source: Box::new(error),
    }
}

async fn write(path: &Path, body: &mut ByteStream) -> Result<(), UseCaseError> {
    let mut file = tokio::fs::File::create(path).await.map_err(failure)?;
    while let Some(chunk) = body.next().await {
        file.write_all(&chunk?).await.map_err(failure)?;
    }
    file.sync_all().await.map_err(failure)
}

struct Partial {
    path: PathBuf,
    renamed: bool,
}

impl Drop for Partial {
    fn drop(&mut self) {
        if !self.renamed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[async_trait]
impl FileStorage for LocalFileStorage {
    async fn put(&self, key: &str, mut body: ByteStream) -> Result<(), UseCaseError> {
        let path = self.path_of(key)?;
        let folder = path.parent().unwrap_or(&self.root).to_path_buf();
        tokio::fs::create_dir_all(&folder).await.map_err(failure)?;
        let mut partial = Partial {
            path: folder.join(format!(".{}.partial", Uuid::now_v7())),
            renamed: false,
        };

        write(&partial.path, &mut body).await?;
        tokio::fs::rename(&partial.path, &path)
            .await
            .map_err(failure)?;
        partial.renamed = true;
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
        let path = self.path_of(key)?;
        let file = match tokio::fs::File::open(&path).await {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failure(error)),
        };
        let size_bytes = file.metadata().await.map_err(failure)?.len();

        Ok(Some(StoredFile {
            size_bytes: Some(size_bytes),
            body: ReaderStream::new(file)
                .map(|chunk| chunk.map_err(failure))
                .boxed(),
        }))
    }

    async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
        let path = self.path_of(key)?;
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(failure(error)),
        }
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        check_company_folder(prefix)?;
        let folder = self.path_of(prefix.trim_end_matches('/'))?;
        let mut entries = match tokio::fs::read_dir(&folder).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(failure(error)),
        };
        let mut deleted = 0;
        while let Some(entry) = entries.next_entry().await.map_err(failure)? {
            if !entry.file_name().to_string_lossy().starts_with('.') {
                deleted += 1;
            }
        }
        tokio::fs::remove_dir_all(&folder).await.map_err(failure)?;
        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use futures_util::stream;
    use shared_kernel::RepositoryError;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("local-file-storage-{}", Uuid::now_v7())))
        }

        fn storage(&self) -> LocalFileStorage {
            LocalFileStorage::new(self.0.clone())
        }

        fn files(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(self.0.join("company-exports"))
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .map(|entry| entry.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn body(chunks: Vec<Result<Bytes, UseCaseError>>) -> ByteStream {
        stream::iter(chunks).boxed()
    }

    async fn read(file: StoredFile) -> Vec<u8> {
        let chunks: Vec<Bytes> = file
            .body
            .map(|chunk| chunk.unwrap())
            .collect::<Vec<_>>()
            .await;
        chunks.concat()
    }

    #[tokio::test]
    async fn delete_prefix_removes_the_company_folder_of_the_module_only() {
        let folder = Folder::new();
        let storage = folder.storage();
        let company = Uuid::now_v7();
        let ours = format!("tasks/{company}/{}", Uuid::now_v7());
        let other = format!("tasks/{}/{}", Uuid::now_v7(), Uuid::now_v7());
        for key in [ours.clone(), format!("{ours}.preview"), other.clone()] {
            storage
                .put(&key, body(vec![Ok(Bytes::from_static(b"photo"))]))
                .await
                .unwrap();
        }

        assert_eq!(
            storage
                .delete_prefix(&format!("tasks/{company}/"))
                .await
                .unwrap(),
            2
        );
        assert_eq!(
            storage
                .delete_prefix(&format!("tasks/{company}/"))
                .await
                .unwrap(),
            0
        );
        assert!(storage.get(&ours).await.unwrap().is_none());
        assert!(storage.get(&other).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn delete_prefix_refuses_anything_shorter_than_a_company_folder() {
        let folder = Folder::new();
        let storage = folder.storage();
        let key = format!("tasks/{}/{}", Uuid::now_v7(), Uuid::now_v7());
        storage
            .put(&key, body(vec![Ok(Bytes::from_static(b"photo"))]))
            .await
            .unwrap();

        for prefix in ["", "tasks/", "tasks", "../"] {
            assert!(storage.delete_prefix(prefix).await.is_err(), "{prefix}");
        }
        assert!(storage.get(&key).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn puts_a_file_and_gets_it_back_with_its_size() {
        let folder = Folder::new();
        let storage = folder.storage();

        storage
            .put(
                "company-exports/one.zip",
                body(vec![
                    Ok(Bytes::from_static(b"PK")),
                    Ok(Bytes::from_static(b"zip")),
                ]),
            )
            .await
            .unwrap();
        let file = storage
            .get("company-exports/one.zip")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(file.size_bytes, Some(5));
        assert_eq!(read(file).await, b"PKzip");
        assert_eq!(folder.files(), ["one.zip"]);
    }

    #[tokio::test]
    async fn an_error_in_the_body_aborts_the_put_returns_it_and_leaves_no_file() {
        let folder = Folder::new();
        let storage = folder.storage();

        let result = storage
            .put(
                "company-exports/broken.zip",
                body(vec![
                    Ok(Bytes::from_static(b"PK")),
                    Err(UseCaseError::NotFound("file")),
                ]),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("file"))));
        assert!(
            storage
                .get("company-exports/broken.zip")
                .await
                .unwrap()
                .is_none()
        );
        assert!(folder.files().is_empty());
    }

    #[tokio::test]
    async fn a_put_dropped_midway_leaves_no_partial_file() {
        let folder = Folder::new();
        let storage = folder.storage();
        let stalled = futures_util::stream::iter([Ok(Bytes::from_static(b"PK"))])
            .chain(futures_util::stream::pending())
            .boxed();

        let cut = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            storage.put("company-exports/cut.zip", stalled),
        )
        .await;

        assert!(cut.is_err());
        assert!(folder.files().is_empty());
    }

    #[tokio::test]
    async fn a_missing_file_is_none_and_deleting_it_succeeds() {
        let folder = Folder::new();
        let storage = folder.storage();

        assert!(
            storage
                .get("company-exports/missing.zip")
                .await
                .unwrap()
                .is_none()
        );
        assert!(storage.delete("company-exports/missing.zip").await.is_ok());
    }

    #[tokio::test]
    async fn delete_removes_the_file() {
        let folder = Folder::new();
        let storage = folder.storage();
        storage
            .put(
                "company-exports/gone.zip",
                body(vec![Ok(Bytes::from_static(b"PK"))]),
            )
            .await
            .unwrap();

        storage.delete("company-exports/gone.zip").await.unwrap();

        assert!(
            storage
                .get("company-exports/gone.zip")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn refuses_a_key_that_could_leave_its_folder() {
        let folder = Folder::new();
        let storage = folder.storage();

        for key in [
            "",
            "../outside.zip",
            "company-exports/../../outside.zip",
            "/etc/passwd",
            "company-exports//one.zip",
            "company-exports/./one.zip",
            "company-exports\\one.zip",
        ] {
            assert!(
                matches!(
                    storage.get(key).await,
                    Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
                ),
                "{key}"
            );
            assert!(storage.delete(key).await.is_err(), "{key}");
        }
    }
}

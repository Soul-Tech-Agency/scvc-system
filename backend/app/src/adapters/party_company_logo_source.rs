use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::TryStreamExt;
use printable_forms::{CompanyLogo, CompanyLogoSource, FoundLogo, ImageFile};
use shared_kernel::UseCaseError;
use shared_kernel::print_image::PrintFormat;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;
use uuid::Uuid;

const READS: usize = 3;

pub struct PartyCompanyLogoSource {
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
}

impl PartyCompanyLogoSource {
    pub fn new(pool: PgPool, file_storage: Arc<dyn FileStorage>) -> Self {
        Self { pool, file_storage }
    }
}

#[async_trait]
impl CompanyLogoSource for PartyCompanyLogoSource {
    async fn current(&self, company_id: Uuid, file: ImageFile) -> Result<FoundLogo, UseCaseError> {
        for _ in 0..READS {
            let Some(logo) = party::find_company_logo(&self.pool, company_id).await? else {
                return Ok(FoundLogo::None);
            };
            let key = match file {
                ImageFile::Print => logo.file_key,
                ImageFile::Preview => format!("{}.preview", logo.file_key),
            };
            let Some(stored) = self.file_storage.get(&key).await? else {
                continue;
            };
            let chunks: Vec<Bytes> = stored.body.try_collect().await?;
            let format = if logo.media_type == PrintFormat::Png.mime() {
                PrintFormat::Png
            } else {
                PrintFormat::Jpeg
            };
            return Ok(FoundLogo::Found(CompanyLogo {
                format,
                width_px: logo.width_px,
                height_px: logo.height_px,
                sha256: logo.sha256,
                file: chunks.concat().into(),
            }));
        }
        tracing::error!(%company_id, "the company's logo has no file");
        Ok(FoundLogo::WithoutFile)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use futures_util::StreamExt;
    use shared_kernel::storage::{InMemoryFileStorage, StoredFile};

    use super::*;
    use crate::adapters::testing::{company_of, sign_up};

    async fn put(storage: &InMemoryFileStorage, key: &str, content: &'static [u8]) {
        let body = futures_util::stream::once(async move { Ok(Bytes::from_static(content)) });
        storage.put(key, body.boxed()).await.unwrap();
    }

    async fn record(pool: &PgPool, company_id: Uuid, file_id: Uuid) {
        sqlx::query(
            "INSERT INTO party.company_logos
               (company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
                updated_by, updated_at)
             VALUES ($1, $2, 'image/png', 600, 300, 5, sha256(uuid_send($2)), $1, $3)
             ON CONFLICT (company_id) DO UPDATE SET file_id = $2",
        )
        .bind(company_id)
        .bind(file_id)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
    }

    fn found(logo: FoundLogo) -> Bytes {
        match logo {
            FoundLogo::Found(logo) => {
                assert_eq!((logo.width_px, logo.height_px), (600, 300));
                logo.file
            }
            other => panic!("{other:?}"),
        }
    }

    /// Replaces the logo while its old file is being read.
    struct Replaced {
        pool: PgPool,
        company_id: Uuid,
        new_file: Uuid,
        inner: Arc<InMemoryFileStorage>,
    }

    #[async_trait]
    impl FileStorage for Replaced {
        async fn put(
            &self,
            key: &str,
            body: shared_kernel::storage::ByteStream,
        ) -> Result<(), UseCaseError> {
            self.inner.put(key, body).await
        }

        async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
            let found = self.inner.get(key).await?;
            if found.is_none() {
                record(&self.pool, self.company_id, self.new_file).await;
            }
            Ok(found)
        }

        async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
            self.inner.delete(key).await
        }

        async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
            self.inner.delete_prefix(prefix).await
        }
    }

    #[sqlx::test]
    async fn the_logo_of_the_company_comes_with_the_file_asked_and_a_removed_company_has_none(
        pool: PgPool,
    ) {
        party::migrate(&pool).await.unwrap();
        let owner = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, owner, "11.222.333/0001-81").await;
        let storage = Arc::new(InMemoryFileStorage::default());
        let source = PartyCompanyLogoSource::new(pool.clone(), storage.clone());
        assert_eq!(
            source.current(company_id, ImageFile::Print).await.unwrap(),
            FoundLogo::None
        );

        let file_id = Uuid::now_v7();
        let key = format!("party/{company_id}/{file_id}");
        record(&pool, company_id, file_id).await;
        assert_eq!(
            source.current(company_id, ImageFile::Print).await.unwrap(),
            FoundLogo::WithoutFile
        );
        put(&storage, &key, b"print").await;
        put(&storage, &format!("{key}.preview"), b"small").await;
        for (file, content) in [(ImageFile::Print, "print"), (ImageFile::Preview, "small")] {
            let logo = source.current(company_id, file).await.unwrap();
            assert_eq!(found(logo), content);
        }
        assert_eq!(
            source
                .current(Uuid::now_v7(), ImageFile::Print)
                .await
                .unwrap(),
            FoundLogo::None
        );

        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            source.current(company_id, ImageFile::Print).await.unwrap(),
            FoundLogo::None
        );
    }

    #[sqlx::test]
    async fn a_logo_replaced_during_the_read_is_read_again(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let owner = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, owner, "11.222.333/0001-81").await;
        record(&pool, company_id, Uuid::now_v7()).await;
        let new_file = Uuid::now_v7();
        let inner = Arc::new(InMemoryFileStorage::default());
        put(&inner, &format!("party/{company_id}/{new_file}"), b"new").await;
        let storage = Replaced {
            pool: pool.clone(),
            company_id,
            new_file,
            inner,
        };

        let logo = PartyCompanyLogoSource::new(pool, Arc::new(storage))
            .current(company_id, ImageFile::Print)
            .await
            .unwrap();

        assert_eq!(found(logo), "new");
    }
}

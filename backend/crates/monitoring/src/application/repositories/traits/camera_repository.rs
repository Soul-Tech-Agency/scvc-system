use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::camera::Camera;
use crate::enterprise::value_objects::publish_secret::PublishSecretHash;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraCredential {
    pub id: Uuid,
    pub company_id: Uuid,
    pub publish_secret_hash: PublishSecretHash,
    pub removed: bool,
}

impl CameraCredential {
    pub fn matches(&self, presented: &str) -> bool {
        self.publish_secret_hash.matches(presented)
    }
}

pub type CompanyRemovedAction<'a> = dyn Fn(u64) -> ActionPerformed + Send + Sync + 'a;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyCounts {
    pub cameras: i64,
    pub stream_events: i64,
}

#[async_trait]
pub trait CameraRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Camera>, RepositoryError>;

    async fn find_credential(&self, id: Uuid) -> Result<Option<CameraCredential>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Camera>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn update(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn rotate_key(
        &self,
        camera: &Camera,
        previous_hash: &PublishSecretHash,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn remove(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn active_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError>;

    async fn remove_all(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        removed_at: DateTime<Utc>,
        action: &CompanyRemovedAction<'_>,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError>;

    async fn counts_of_company(&self, company_id: Uuid) -> Result<CompanyCounts, RepositoryError>;

    async fn purge_company(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError>;
}

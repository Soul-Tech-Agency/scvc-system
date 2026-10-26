use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::area::Area;

#[async_trait]
pub trait AreaRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Area>, RepositoryError>;

    async fn find_many(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<Area>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        include_removed: bool,
        page: &PageRequest,
    ) -> Result<Page<Area>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;
}

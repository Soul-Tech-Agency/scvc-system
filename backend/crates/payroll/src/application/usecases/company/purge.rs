use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::purge_repository::{PurgeCounts, PurgeRepository};
use crate::application::usecases::require_system;
use crate::enterprise::entities::document::company_folder;

pub struct PurgeCompanyPayrollRequest {
    pub inbox: Option<InboxEntry>,
}

pub struct PurgeCompanyPayrollResponse {
    pub data: Option<PurgeCounts>,
    pub files: u64,
}

pub struct PurgeCompanyPayrollUseCase {
    purge_repository: Arc<dyn PurgeRepository>,
    storage: Arc<dyn FileStorage>,
}

impl PurgeCompanyPayrollUseCase {
    pub fn new(purge_repository: Arc<dyn PurgeRepository>, storage: Arc<dyn FileStorage>) -> Self {
        Self {
            purge_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyPayrollRequest,
    ) -> Result<PurgeCompanyPayrollResponse, UseCaseError> {
        require_system(actor)?;

        let company_id = actor.company_id();
        let files = self
            .storage
            .delete_prefix(&company_folder(company_id))
            .await?;
        let action = |counts: &PurgeCounts| {
            ActionPerformed::new(actor, "payroll.company_purged", "company", company_id)
                .after(json!({ "rows": counts, "files": files }))
        };
        let data = self
            .purge_repository
            .purge(company_id, request.inbox, &action)
            .await?;
        Ok(PurgeCompanyPayrollResponse { data, files })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::storage::InMemoryFileStorage;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, folha, owner, system};
    use crate::enterprise::entities::cost_center::CostCenter;

    #[tokio::test]
    async fn deletes_the_company_files_first_then_its_rows_once_per_event() {
        let world = World::farm();
        world
            .store
            .put_cost_center(CostCenter::administrative(world.company_id, Utc::now()));
        let other = Uuid::now_v7();
        world
            .store
            .put_cost_center(CostCenter::administrative(other, Utc::now()));
        let storage = Arc::new(InMemoryFileStorage::default());
        storage.insert(
            &format!("payroll/{}/{}", world.company_id, Uuid::now_v7()),
            b"pdf",
        );
        storage.insert(&format!("payroll/{other}/{}", Uuid::now_v7()), b"pdf");
        let usecase = PurgeCompanyPayrollUseCase::new(world.store.clone(), storage.clone());
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "payroll.company_purged",
        };

        let first = usecase
            .handle(
                &system(world.company_id),
                PurgeCompanyPayrollRequest { inbox: Some(entry) },
            )
            .await
            .unwrap();
        let second = usecase
            .handle(
                &system(world.company_id),
                PurgeCompanyPayrollRequest { inbox: Some(entry) },
            )
            .await
            .unwrap();

        assert_eq!(first.files, 1);
        assert_eq!(first.data.unwrap()["cost_centers"], 1);
        assert_eq!(second.data, None);
        assert_eq!(storage.keys().len(), 1);
        assert_eq!(world.store.cost_centers.lock().unwrap().len(), 1);
        assert_eq!(world.store.action_names(), ["payroll.company_purged"]);
        for actor in [folha(world.company_id), owner(world.company_id)] {
            assert!(matches!(
                usecase
                    .handle(&actor, PurgeCompanyPayrollRequest { inbox: None })
                    .await,
                Err(UseCaseError::Forbidden("system"))
            ));
        }
    }
}

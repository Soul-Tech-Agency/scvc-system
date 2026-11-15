use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmployeeNames(HashMap<Uuid, String>);

impl EmployeeNames {
    pub fn name(&self, partner_id: Uuid) -> Option<String> {
        self.0.get(&partner_id).cloned()
    }

    pub fn purged(&self, partner_id: Uuid) -> bool {
        !self.0.contains_key(&partner_id)
    }
}

pub struct ResolveEmployeeNamesUseCase {
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl ResolveEmployeeNamesUseCase {
    pub fn new(partner_directory: Arc<dyn PartnerDirectory>) -> Self {
        Self { partner_directory }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        partner_ids: impl IntoIterator<Item = Uuid>,
    ) -> Result<EmployeeNames, UseCaseError> {
        let mut ids: Vec<Uuid> = partner_ids.into_iter().collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return Ok(EmployeeNames::default());
        }
        Ok(EmployeeNames(
            self.partner_directory
                .names(actor.company_id(), &ids)
                .await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, folha};

    #[tokio::test]
    async fn names_come_from_the_partner_directory_and_an_absent_partner_is_purged() {
        let mut world = World::farm();
        let (kept, purged) = (Uuid::now_v7(), Uuid::now_v7());
        world.directories = world.directories.clone().partner(
            world.company_id,
            kept,
            "39053344705",
            "João da Silva",
        );
        let usecase = ResolveEmployeeNamesUseCase::new(world.directories());

        let names = usecase
            .handle(&folha(world.company_id), [kept, purged, kept])
            .await
            .unwrap();

        assert_eq!(names.name(kept).as_deref(), Some("João da Silva"));
        assert!(!names.purged(kept));
        assert_eq!(names.name(purged), None);
        assert!(names.purged(purged));
        assert_eq!(
            usecase.handle(&folha(world.company_id), []).await.unwrap(),
            EmployeeNames::default()
        );
    }
}

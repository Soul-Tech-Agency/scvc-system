use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::rubric_repository::{RubricRepository, RubricUsage};
use crate::application::usecases::PAYROLL_READ;

pub struct ListRubricsRequest {
    pub include_inactive: bool,
}

pub struct ListRubricsResponse {
    pub data: Vec<RubricUsage>,
}

pub struct ListRubricsUseCase {
    rubric_repository: Arc<dyn RubricRepository>,
}

impl ListRubricsUseCase {
    pub fn new(rubric_repository: Arc<dyn RubricRepository>) -> Self {
        Self { rubric_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRubricsRequest,
    ) -> Result<ListRubricsResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;

        let data = self
            .rubric_repository
            .list(actor.company_id())
            .await?
            .into_iter()
            .filter(|usage| request.include_inactive || usage.rubric.active())
            .collect();
        Ok(ListRubricsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, forbidden, member};
    use crate::enterprise::entities::rubric::farm_october_2026;

    #[tokio::test]
    async fn lists_the_company_catalog_by_code_with_inactive_on_request() {
        let world = World::farm();
        let mut catalog = farm_october_2026(world.company_id, Utc::now());
        catalog[0].set_active(false).unwrap();
        for rubric in catalog {
            world.store.put_rubric(rubric);
        }
        for rubric in farm_october_2026(uuid::Uuid::now_v7(), Utc::now()) {
            world.store.put_rubric(rubric);
        }
        let usecase = ListRubricsUseCase::new(world.store.clone());
        let actor = member(world.company_id, &["payroll:read"]);

        let active = usecase
            .handle(
                &actor,
                ListRubricsRequest {
                    include_inactive: false,
                },
            )
            .await
            .unwrap();
        let all = usecase
            .handle(
                &actor,
                ListRubricsRequest {
                    include_inactive: true,
                },
            )
            .await
            .unwrap();

        assert_eq!(active.data.len(), 10);
        assert_eq!(all.data.len(), 11);
        assert_eq!(all.data[0].rubric.code(), "150");
        assert!(all.data.iter().all(|usage| usage.usage_count == 0));
        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["payroll_summary:read"]),
                        ListRubricsRequest {
                            include_inactive: true
                        }
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:read"
        );
    }
}

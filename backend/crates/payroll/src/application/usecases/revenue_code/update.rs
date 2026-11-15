use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::code_json;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::usecases::{PAYROLL_UPDATE, require_write};
use crate::enterprise::entities::revenue_code::RevenueCode;

pub struct UpdateRevenueCodeRequest {
    pub id: Uuid,
    pub version: i64,
    pub description: String,
    pub component: String,
}

pub struct UpdateRevenueCodeResponse {
    pub data: RevenueCode,
}

pub struct UpdateRevenueCodeUseCase {
    revenue_code_repository: Arc<dyn RevenueCodeRepository>,
}

impl UpdateRevenueCodeUseCase {
    pub fn new(revenue_code_repository: Arc<dyn RevenueCodeRepository>) -> Self {
        Self {
            revenue_code_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateRevenueCodeRequest,
    ) -> Result<UpdateRevenueCodeResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;
        let mut code = self
            .revenue_code_repository
            .find_many(actor.company_id(), &[request.id])
            .await?
            .into_iter()
            .find(|code| code.deleted_at().is_none())
            .ok_or(UseCaseError::NotFound("revenue_code"))?;
        if code.version() != request.version {
            return Err(RepositoryError::Conflict("payroll.revenue_codes".to_string()).into());
        }
        let before = code_json(&code);
        code.change(&request.description, request.component.parse()?)?;
        let action = ActionPerformed::new(
            actor,
            "payroll.revenue_code.update",
            "revenue_code",
            code.id(),
        )
        .before(before)
        .after(code_json(&code));
        self.revenue_code_repository.save(&code, &action).await?;
        code.mark_saved();
        Ok(UpdateRevenueCodeResponse { data: code })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, conflict_code, folha, forbidden, member};
    use crate::application::usecases::revenue_code::list::{
        ListRevenueCodesRequest, ListRevenueCodesUseCase,
    };
    use crate::application::usecases::revenue_code::register::{
        RegisterRevenueCodeRequest, RegisterRevenueCodeUseCase,
    };

    #[tokio::test]
    async fn registers_lists_and_remaps_a_revenue_code() {
        let world = World::farm();
        let actor = folha(world.company_id);
        let request = || RegisterRevenueCodeRequest {
            code: "1082".to_string(),
            description: "Código fictício de terceiros".to_string(),
            component: "third_parties".to_string(),
        };
        let created = RegisterRevenueCodeUseCase::new(world.store.clone())
            .handle(&actor, request())
            .await
            .unwrap();
        assert_eq!(
            conflict_code(
                RegisterRevenueCodeUseCase::new(world.store.clone())
                    .handle(&actor, request())
                    .await
                    .map(|response| response.data)
            ),
            "revenue_code_exists"
        );

        let updated = UpdateRevenueCodeUseCase::new(world.store.clone())
            .handle(
                &actor,
                UpdateRevenueCodeRequest {
                    id: created.data.id(),
                    version: 1,
                    description: "Remapeado".to_string(),
                    component: "employee_inss".to_string(),
                },
            )
            .await
            .unwrap();

        assert_eq!(updated.data.component().as_str(), "employee_inss");
        let listed = ListRevenueCodesUseCase::new(world.store.clone())
            .handle(
                &member(world.company_id, &["payroll:read"]),
                ListRevenueCodesRequest,
            )
            .await
            .unwrap();
        assert_eq!(listed.data.len(), 1);
        assert_eq!(listed.data[0].version(), 2);
        assert_eq!(
            forbidden(
                ListRevenueCodesUseCase::new(world.store.clone())
                    .handle(
                        &member(world.company_id, &["payroll_summary:read"]),
                        ListRevenueCodesRequest
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:read"
        );
        assert_eq!(
            world.store.action_names(),
            ["payroll.revenue_code.create", "payroll.revenue_code.update"]
        );
    }
}

use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{CompanyWithdrawalView, TypedAnswer, changed, views};
use crate::application::repositories::traits::company_withdrawal_repository::CompanyWithdrawalFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories, conflict};

pub struct UpdateCompanyWithdrawalRequest {
    pub id: Uuid,
    pub version: i64,
    pub answer: TypedAnswer,
}

pub struct UpdateCompanyWithdrawalResponse {
    pub data: CompanyWithdrawalView,
    pub labels: Labels,
}

/// The first answer and its corrections. No quantity, value or date changes, so it asks no closed
/// month nor harvest (AC-10, AC-19).
pub struct UpdateCompanyWithdrawalUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn already_answered() -> UseCaseError {
    conflict("conflict", "Outra pessoa já respondeu. Atualize a página.")
}

impl UpdateCompanyWithdrawalUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCompanyWithdrawalRequest,
    ) -> Result<UpdateCompanyWithdrawalResponse, UseCaseError> {
        actor.require("sale:update")?;

        let stored = self
            .repositories
            .company_withdrawals
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("company_withdrawal"))?;
        stored.check_standing()?;
        if stored.version != request.version {
            return Err(already_answered());
        }
        let mut withdrawal = stored.clone();
        withdrawal.answer(request.answer.check(actor, &self.ports).await?)?;

        let mut changes = Changes::audited(changed(
            actor,
            "finance.company_withdrawal.update",
            &stored,
            &withdrawal,
        ));
        changes
            .company_withdrawals
            .push(Stored::Changed(withdrawal.clone()));
        match self.repositories.unit_of_work.commit(changes).await {
            Err(RepositoryError::Conflict(name)) if name == "finance.company_withdrawals" => {
                return Err(already_answered());
            }
            result => result?,
        };
        withdrawal.version += 1;

        let groups = self
            .repositories
            .company_withdrawals
            .groups(
                actor.company_id(),
                &CompanyWithdrawalFilter {
                    movement_id: Some(withdrawal.movement_id),
                    ..CompanyWithdrawalFilter::default()
                },
            )
            .await?;
        let (mut data, labels) = views(
            &self.repositories,
            &self.ports,
            actor,
            vec![withdrawal],
            &groups,
        )
        .await?;
        Ok(UpdateCompanyWithdrawalResponse {
            data: data
                .pop()
                .ok_or(UseCaseError::NotFound("company_withdrawal"))?,
            labels,
        })
    }
}

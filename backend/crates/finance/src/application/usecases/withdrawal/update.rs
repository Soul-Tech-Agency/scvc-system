use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::FinancePorts;
use crate::application::repositories::{
    CategoryRepository, Changes, OperationWriter, TitleRepository, WithdrawalRepository, Write,
};
use crate::application::usecases::operations::withdrawal_title_change;
use crate::application::usecases::{accepted, product_name, snapshot, system_category};
use crate::enterprise::entities::Withdrawal;
use crate::enterprise::value_objects::{SystemCategory, TitleOrigin};

pub(crate) struct UpdateWithdrawalRequest {
    pub(crate) id: Uuid,
    pub(crate) fee_per_sack: i64,
}

pub(crate) struct UpdateWithdrawalResponse {
    pub(crate) data: Withdrawal,
}

pub(crate) struct UpdateWithdrawalUseCase {
    withdrawals: Arc<dyn WithdrawalRepository>,
    titles: Arc<dyn TitleRepository>,
    writer: Arc<dyn OperationWriter>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl UpdateWithdrawalUseCase {
    pub(crate) fn new(
        withdrawals: Arc<dyn WithdrawalRepository>,
        titles: Arc<dyn TitleRepository>,
        writer: Arc<dyn OperationWriter>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            withdrawals,
            titles,
            writer,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateWithdrawalRequest,
    ) -> Result<UpdateWithdrawalResponse, UseCaseError> {
        actor.require("withdrawal:update")?;

        let company_id = actor.company_id();
        let mut withdrawal = self
            .withdrawals
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withdrawal"))?;
        let expected = withdrawal.status();
        let before = snapshot::withdrawal(&withdrawal);
        withdrawal.charge_fee(request.fee_per_sack)?;
        let existing = self
            .titles
            .find_by_origin(company_id, TitleOrigin::Withdrawal(withdrawal.id()))
            .await?;
        let name = product_name(
            self.ports.products.as_ref(),
            company_id,
            withdrawal.product_id(),
        )
        .await?;
        let category_id = system_category(
            self.categories.as_ref(),
            company_id,
            SystemCategory::DryingCleaningFee,
        )
        .await?;
        let change =
            withdrawal_title_change(&withdrawal, existing, &name, category_id, Utc::now())?;

        let action = ActionPerformed::new(
            actor,
            "finance.withdrawal.update",
            "withdrawal",
            withdrawal.id(),
        )
        .before(before)
        .after(snapshot::withdrawal(&withdrawal))
        .subject_ids([withdrawal.producer_id()]);
        accepted(
            self.writer
                .commit(Changes {
                    withdrawals: vec![Write::Update(withdrawal.clone(), expected)],
                    titles: change.into_iter().collect(),
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(UpdateWithdrawalResponse { data: withdrawal })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::enterprise::entities::withdrawal::tests::withdrawal;
    use crate::enterprise::value_objects::CommercialStatus;

    #[tokio::test]
    async fn the_fee_values_the_withdrawal_and_its_receivable_follows() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let taken = withdrawal(company_id, 18_000_000);
        fake.add_withdrawal(taken.clone());
        let usecase = UpdateWithdrawalUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );
        let request = |fee| UpdateWithdrawalRequest {
            id: taken.id(),
            fee_per_sack: fee,
        };

        let priced = usecase
            .handle(&owner(company_id), request(250))
            .await
            .unwrap()
            .data;
        assert_eq!(priced.status(), CommercialStatus::Priced);
        assert_eq!(
            fake.title_of(TitleOrigin::Withdrawal(taken.id()))
                .map(|t| t.amount()),
            Some(75_000)
        );

        usecase
            .handle(&owner(company_id), request(100))
            .await
            .unwrap();
        assert_eq!(
            fake.title_of(TitleOrigin::Withdrawal(taken.id()))
                .map(|t| t.amount()),
            Some(30_000)
        );

        usecase
            .handle(&owner(company_id), request(0))
            .await
            .unwrap();
        assert!(fake.title_of(TitleOrigin::Withdrawal(taken.id())).is_none());
    }

    #[tokio::test]
    async fn a_settled_receivable_keeps_its_fee() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let taken = withdrawal(company_id, 18_000_000);
        fake.add_withdrawal(taken.clone());
        let usecase = UpdateWithdrawalUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );
        usecase
            .handle(
                &owner(company_id),
                UpdateWithdrawalRequest {
                    id: taken.id(),
                    fee_per_sack: 250,
                },
            )
            .await
            .unwrap();
        let mut title = fake.title_of(TitleOrigin::Withdrawal(taken.id())).unwrap();
        title.settle(1, 1).unwrap();
        fake.state().titles.retain(|t| t.id() != title.id());
        fake.add_title(title);

        let result = usecase
            .handle(
                &owner(company_id),
                UpdateWithdrawalRequest {
                    id: taken.id(),
                    fee_per_sack: 100,
                },
            )
            .await;

        assert_eq!(rule_code(&result), Some("title_has_settlements"));
    }
}

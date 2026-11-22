use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{
    Changes, OperationWriter, TitleChange, TitleRepository, WithdrawalRepository, Write,
};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Withdrawal;
use crate::enterprise::value_objects::TitleOrigin;

pub(crate) struct CancelWithdrawalRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct CancelWithdrawalResponse {
    pub(crate) data: Withdrawal,
}

pub(crate) struct CancelWithdrawalUseCase {
    withdrawals: Arc<dyn WithdrawalRepository>,
    titles: Arc<dyn TitleRepository>,
    writer: Arc<dyn OperationWriter>,
}

impl CancelWithdrawalUseCase {
    pub(crate) fn new(
        withdrawals: Arc<dyn WithdrawalRepository>,
        titles: Arc<dyn TitleRepository>,
        writer: Arc<dyn OperationWriter>,
    ) -> Self {
        Self {
            withdrawals,
            titles,
            writer,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: CancelWithdrawalRequest,
    ) -> Result<CancelWithdrawalResponse, UseCaseError> {
        actor.require("withdrawal:update")?;

        let company_id = actor.company_id();
        let mut withdrawal = self
            .withdrawals
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withdrawal"))?;
        let expected = withdrawal.status();
        let before = snapshot::withdrawal(&withdrawal);
        withdrawal.cancel()?;
        let mut titles = Vec::new();
        if let Some(mut title) = self
            .titles
            .find_by_origin(company_id, TitleOrigin::Withdrawal(withdrawal.id()))
            .await?
        {
            title.discard(Utc::now())?;
            titles.push(TitleChange::Remove(title));
        }

        let action = ActionPerformed::new(
            actor,
            "finance.withdrawal.cancel",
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
                    titles,
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(CancelWithdrawalResponse { data: withdrawal })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::entities::withdrawal::tests::withdrawal;
    use crate::enterprise::value_objects::CommercialStatus;

    #[tokio::test]
    async fn cancels_and_removes_the_receivable_once() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let taken = withdrawal(company_id, 1_000);
        fake.add_withdrawal(taken.clone());
        stored_title(
            &fake,
            company_id,
            TitleOrigin::Withdrawal(taken.id()),
            &[("2026-02-01", 10)],
        )
        .await;
        let usecase = CancelWithdrawalUseCase::new(fake.clone(), fake.clone(), fake.clone());

        let canceled = usecase
            .handle(
                &owner(company_id),
                CancelWithdrawalRequest { id: taken.id() },
            )
            .await;
        let again = usecase
            .handle(
                &owner(company_id),
                CancelWithdrawalRequest { id: taken.id() },
            )
            .await;

        assert_eq!(canceled.unwrap().data.status(), CommercialStatus::Canceled);
        assert!(fake.title_of(TitleOrigin::Withdrawal(taken.id())).is_none());
        assert_eq!(rule_code(&again), Some("withdrawal_not_open"));
    }
}

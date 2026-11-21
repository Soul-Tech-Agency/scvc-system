use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{
    SettlementRepository, TitleRepository, TransactionRepository,
};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Settlement;
use crate::enterprise::value_objects::TransactionOrigin;

pub(crate) struct RemoveSettlementRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveSettlementResponse {
    pub(crate) data: Settlement,
}

pub(crate) struct RemoveSettlementUseCase {
    settlement_repository: Arc<dyn SettlementRepository>,
    title_repository: Arc<dyn TitleRepository>,
    transaction_repository: Arc<dyn TransactionRepository>,
}

impl RemoveSettlementUseCase {
    pub(crate) fn new(
        settlement_repository: Arc<dyn SettlementRepository>,
        title_repository: Arc<dyn TitleRepository>,
        transaction_repository: Arc<dyn TransactionRepository>,
    ) -> Self {
        Self {
            settlement_repository,
            title_repository,
            transaction_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveSettlementRequest,
    ) -> Result<RemoveSettlementResponse, UseCaseError> {
        actor.require("settlement:delete")?;

        let mut settlement = self
            .settlement_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        let mut title = self
            .title_repository
            .find_including_removed(actor.company_id(), settlement.title_id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let mut transaction = self
            .transaction_repository
            .find_by_origin(
                actor.company_id(),
                TransactionOrigin::Settlement(settlement.id()),
            )
            .await?
            .into_iter()
            .next();
        let before = snapshot::settlement(&settlement);
        let now = Utc::now();
        title.unsettle(settlement.installment_number(), settlement.amount())?;
        settlement.remove(now);
        if let Some(transaction) = transaction.as_mut() {
            transaction.remove(now);
        }

        let action = ActionPerformed::new(
            actor,
            "finance.settlement.remove",
            "settlement",
            settlement.id(),
        )
        .before(before)
        .after(serde_json::json!({
            "settlement": snapshot::settlement(&settlement),
            "title": snapshot::title(&title),
        }))
        .personal_fields(["/title/description"])
        .subject_ids([title.partner_id()]);
        accepted(
            self.settlement_repository
                .remove(&settlement, transaction.as_ref(), &title, &action)
                .await?,
        )?;

        Ok(RemoveSettlementResponse { data: settlement })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::support::{is_not_found, owner};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::TitleOrigin;

    #[tokio::test]
    async fn the_estorno_gives_the_amount_back_and_removes_the_transaction() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());
        let title = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2026-02-01", 1_000)],
        )
        .await;
        let settlement = RegisterSettlementUseCase::new(fake.clone(), fake.clone(), fake.clone())
            .handle(
                &owner(company_id),
                RegisterSettlementRequest {
                    title_id: title.id(),
                    installment_number: 1,
                    account_id: account.id(),
                    amount: 1_000,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-02-01"),
                },
            )
            .await
            .unwrap()
            .data;
        let usecase = RemoveSettlementUseCase::new(fake.clone(), fake.clone(), fake.clone());

        let removed = usecase
            .handle(
                &owner(company_id),
                RemoveSettlementRequest {
                    id: settlement.id(),
                },
            )
            .await;
        let again = usecase
            .handle(
                &owner(company_id),
                RemoveSettlementRequest {
                    id: settlement.id(),
                },
            )
            .await;

        assert!(removed.unwrap().data.deleted_at().is_some());
        let stored = fake.title(title.id()).unwrap();
        assert_eq!(stored.settled(), 0);
        assert_eq!(stored.version(), 2);
        assert!(fake.transactions()[0].deleted_at().is_some());
        assert!(is_not_found(&again));
        assert_eq!(
            fake.actions()
                .into_iter()
                .find(|a| a.action == "finance.settlement.remove")
                .map(|a| a.personal_fields),
            Some(vec!["/title/description".to_string()])
        );
    }
}

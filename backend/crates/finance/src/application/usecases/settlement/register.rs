use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::description;
use crate::application::repositories::{AccountRepository, SettlementRepository, TitleRepository};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::{Settlement, Transaction, TransactionDraft};
use crate::enterprise::value_objects::TransactionOrigin;
use crate::enterprise::value_objects::rules::transaction_before_opening;

pub(crate) struct RegisterSettlementRequest {
    pub(crate) title_id: Uuid,
    pub(crate) installment_number: i16,
    pub(crate) account_id: Uuid,
    pub(crate) amount: i64,
    pub(crate) interest: i64,
    pub(crate) discount: i64,
    pub(crate) settled_on: NaiveDate,
}

pub(crate) struct RegisterSettlementResponse {
    pub(crate) data: Settlement,
}

pub(crate) struct RegisterSettlementUseCase {
    settlement_repository: Arc<dyn SettlementRepository>,
    title_repository: Arc<dyn TitleRepository>,
    account_repository: Arc<dyn AccountRepository>,
}

impl RegisterSettlementUseCase {
    pub(crate) fn new(
        settlement_repository: Arc<dyn SettlementRepository>,
        title_repository: Arc<dyn TitleRepository>,
        account_repository: Arc<dyn AccountRepository>,
    ) -> Self {
        Self {
            settlement_repository,
            title_repository,
            account_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterSettlementRequest,
    ) -> Result<RegisterSettlementResponse, UseCaseError> {
        actor.require("settlement:create")?;

        let now = Utc::now();
        let mut title = self
            .title_repository
            .find(actor.company_id(), request.title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let settlement = Settlement::new(
            actor.company_id(),
            request.title_id,
            title.kind().cash_direction(),
            request.installment_number,
            request.account_id,
            request.amount,
            request.interest,
            request.discount,
            request.settled_on,
            now,
        )?;
        let account = self
            .account_repository
            .find(actor.company_id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if request.settled_on < account.account.opening_on() {
            return Err(transaction_before_opening().into());
        }
        let before = snapshot::title(&title);
        title.settle(request.installment_number, request.amount)?;
        let transaction = Transaction::new(
            actor.company_id(),
            TransactionDraft {
                account_id: request.account_id,
                direction: title.kind().cash_direction(),
                amount: settlement.total(),
                occurred_on: request.settled_on,
                description: description(&title, request.installment_number),
                origin: TransactionOrigin::Settlement(settlement.id()),
            },
            now,
        )?;

        let action = ActionPerformed::new(
            actor,
            "finance.settlement.register",
            "settlement",
            settlement.id(),
        )
        .before(before)
        .after(serde_json::json!({
            "settlement": snapshot::settlement(&settlement),
            "title": snapshot::title(&title),
            "transaction": snapshot::transaction(&transaction),
        }))
        .personal_fields([
            "/description",
            "/title/description",
            "/transaction/description",
        ])
        .subject_ids([title.partner_id()]);
        accepted(
            self.settlement_repository
                .register(&settlement, &transaction, &title, &action)
                .await?,
        )?;

        Ok(RegisterSettlementResponse { data: settlement })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, is_not_found, owner, rule_code};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::{CashDirection, TitleOrigin};

    fn request(
        title_id: Uuid,
        account_id: Uuid,
        number: i16,
        amount: i64,
        interest: i64,
        discount: i64,
    ) -> RegisterSettlementRequest {
        RegisterSettlementRequest {
            title_id,
            installment_number: number,
            account_id,
            amount,
            interest,
            discount,
            settled_on: date("2026-02-05"),
        }
    }

    #[tokio::test]
    async fn settles_an_installment_and_moves_the_money() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());
        let title = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2026-02-01", 1_000), ("2026-03-01", 1_000)],
        )
        .await;
        let usecase = RegisterSettlementUseCase::new(fake.clone(), fake.clone(), fake.clone());

        let settlement = usecase
            .handle(
                &owner(company_id),
                request(title.id(), account.id(), 1, 1_000, 30, 10),
            )
            .await
            .unwrap()
            .data;

        let stored = fake.title(title.id()).unwrap();
        assert_eq!(stored.installment(1).map(|i| i.settled()), Some(1_000));
        assert_eq!(stored.version(), 1);
        assert_eq!(stored.next_due_on(), Some(date("2026-03-01")));
        let transaction = &fake.transactions()[0];
        assert_eq!(transaction.amount(), 1_020);
        assert_eq!(transaction.direction(), CashDirection::Out);
        assert_eq!(settlement.direction(), CashDirection::Out);
        assert_eq!(
            transaction.origin(),
            TransactionOrigin::Settlement(settlement.id())
        );
        assert_eq!(
            fake.actions()
                .into_iter()
                .find(|a| a.action == "finance.settlement.register")
                .map(|a| a.personal_fields),
            Some(vec![
                "/description".to_string(),
                "/title/description".to_string(),
                "/transaction/description".to_string()
            ])
        );
    }

    #[tokio::test]
    async fn refuses_more_than_owed_a_bad_total_an_unknown_installment_and_account() {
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
        let usecase = RegisterSettlementUseCase::new(fake.clone(), fake.clone(), fake.clone());

        let exceeds = usecase
            .handle(
                &owner(company_id),
                request(title.id(), account.id(), 1, 1_001, 0, 0),
            )
            .await;
        let total = usecase
            .handle(
                &owner(company_id),
                request(title.id(), account.id(), 1, 100, 0, 100),
            )
            .await;
        let number = usecase
            .handle(
                &owner(company_id),
                request(title.id(), account.id(), 2, 100, 0, 0),
            )
            .await;
        let unknown = usecase
            .handle(
                &owner(company_id),
                request(title.id(), Uuid::now_v7(), 1, 100, 0, 0),
            )
            .await;

        assert_eq!(rule_code(&exceeds), Some("settlement_exceeds_installment"));
        assert_eq!(rule_code(&total), Some("settlement_total_not_positive"));
        assert_eq!(invalid_field(&number), Some("installment_number"));
        assert!(is_not_found(&unknown));
        assert!(fake.transactions().is_empty());
    }
    #[tokio::test]
    async fn a_receivable_baixa_brings_the_money_in() {
        use crate::application::usecases::system_category;
        use crate::enterprise::entities::{Title, TitleDraft};
        use crate::enterprise::value_objects::{SystemCategory, TitleKind};

        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());
        let category_id = system_category(
            fake.as_ref(),
            &shared_kernel::Actor::system(None, company_id),
            SystemCategory::GrainSale,
        )
        .await
        .unwrap();
        let title = Title::new(
            company_id,
            TitleDraft {
                kind: TitleKind::Receivable,
                partner_id: Uuid::now_v7(),
                description: "Venda".into(),
                category_id,
                origin: TitleOrigin::Manual,
                installments: vec![(date("2026-02-01"), 1_000)],
            },
            Utc::now(),
        )
        .unwrap();
        fake.add_title(title.clone());

        let settlement = RegisterSettlementUseCase::new(fake.clone(), fake.clone(), fake.clone())
            .handle(
                &owner(company_id),
                request(title.id(), account.id(), 1, 1_000, 0, 0),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(settlement.direction(), CashDirection::In);
        assert_eq!(fake.transactions()[0].direction(), CashDirection::In);
    }

    #[tokio::test]
    async fn a_bad_amount_is_invalid_on_a_title_and_not_found_without_one() {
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
        let usecase = RegisterSettlementUseCase::new(fake.clone(), fake.clone(), fake.clone());

        let on_title = usecase
            .handle(
                &owner(company_id),
                request(title.id(), account.id(), 1, 0, 0, 0),
            )
            .await;
        let without_title = usecase
            .handle(
                &owner(company_id),
                request(Uuid::now_v7(), account.id(), 1, 0, 0, 0),
            )
            .await;

        assert_eq!(invalid_field(&on_title), Some("amount"));
        assert!(is_not_found(&without_title));
        assert!(fake.transactions().is_empty());
    }
}

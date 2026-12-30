use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{card_race, check_card, label_ids, settlement_json};
use crate::application::repositories::traits::unit_of_work::{CardMark, Changes, Stored};
use crate::application::usecases::commercial::payment_month;
use crate::application::usecases::intercompany::settlement_of_refund;
use crate::application::usecases::not_charged::reverse::offset_is_intercompany;
use crate::application::usecases::paid_by_other::{check_reversal, settlement_paid_by_other};
use crate::application::usecases::period_lock;
use crate::application::usecases::title::check_version;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::offset::{Offset, reversal_is_final};
use crate::enterprise::entities::settlement::{Settlement, SettlementCorrection};
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const NOT_CHARGED_NOT_EDITABLE: &str =
    "Este Não cobrado não pode ser editado. Estorne-o e registre de novo.";

pub const ON_CARD_NOT_EDITABLE: &str =
    "Esta baixa foi feita no cartão e não pode ser editada. Estorne e registre de novo.";

const MARKS_NOT_EDITABLE: &str =
    "Esta baixa marcou comissões. Para mudar o valor, estorne e registre de novo.";

pub struct UpdateSettlementRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub account_id: Option<Uuid>,
    /// Absent keeps the card, `Some(None)` clears it; another account without it clears it too.
    pub card_id: Option<Option<Uuid>>,
    pub amount: Option<i64>,
    pub interest: Option<i64>,
    pub discount: Option<i64>,
    pub settled_on: Option<NaiveDate>,
}

pub struct UpdateSettlementResponse {
    pub data: Settlement,
    pub labels: Labels,
}

pub struct UpdateSettlementUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateSettlementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSettlementRequest,
    ) -> Result<UpdateSettlementResponse, UseCaseError> {
        actor.require("settlement:update")?;

        let first = self
            .repositories
            .settlements
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        if let Some(offset_id) = first.offset_id() {
            let offsets = self
                .repositories
                .settlements
                .offsets(actor.company_id(), &[offset_id])
                .await?;
            if offsets.iter().any(Offset::is_reversal) {
                return Err(reversal_is_final().into());
            }
            if offsets.iter().any(Offset::is_not_charged) {
                return Err(rule("settlement_is_offset", NOT_CHARGED_NOT_EDITABLE));
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::PaidByOther)
            {
                return Err(settlement_paid_by_other());
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::IntercompanyRefund)
            {
                return Err(settlement_of_refund());
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::IntercompanyNotCharged)
            {
                return Err(offset_is_intercompany());
            }
        }
        first.check_correctable()?;
        if self
            .repositories
            .cards
            .of_settlements(actor.company_id(), &[first.id()])
            .await?
            .values()
            .any(|card| card.kind == CardKind::Credit)
        {
            return Err(rule("settlement_on_card", ON_CARD_NOT_EDITABLE));
        }
        let mut title = self
            .repositories
            .titles
            .find_any(actor.company_id(), first.title_id())
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        check_version(&title, request.version)?;
        let stored = self
            .repositories
            .settlements
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        for (field, value) in [
            ("amount", request.amount),
            ("interest", request.interest),
            ("discount", request.discount),
        ] {
            if let Some(value) = value {
                capped_money(field, value)?;
            }
        }

        let mut settlement = stored.clone();
        let changed = settlement.correct(SettlementCorrection {
            account_id: request
                .account_id
                .or(stored.account_id())
                .ok_or(UseCaseError::NotFound("account"))?,
            amount: request.amount.unwrap_or(stored.amount()),
            interest: request.interest.unwrap_or(stored.interest()),
            discount: request.discount.unwrap_or(stored.discount()),
            settled_on: request.settled_on.unwrap_or(stored.settled_on()),
        })?;
        let account = self.resulting_account(actor, &stored, &settlement).await?;
        // C5(a): a legacy settlement dated before its account's opening can
        // still have its amount, interest or discount corrected; the opening
        // is re-checked only when the date or the resulting account moves
        // (the infra writer does the same for the settlement's transaction).
        if Some(account.id()) != stored.account_id()
            || settlement.settled_on() != stored.settled_on()
        {
            account.check_date(settlement.settled_on(), "settled_on")?;
        }
        if settlement.amount() != stored.amount() {
            if let TitleOrigin::Brokerage(brokerage_id) = title.origin()
                && self
                    .repositories
                    .commissions
                    .paid_marks(actor.company_id(), &[brokerage_id])
                    .await?
                    .iter()
                    .any(|mark| mark.settlement_id == stored.id())
            {
                return Err(rule("settlement_marks_commissions", MARKS_NOT_EDITABLE));
            }
            check_reversal(&self.repositories, &self.ports, actor, &title, &stored).await?;
        }
        title.resettle(
            stored.installment_number(),
            stored.amount(),
            settlement.amount(),
        )?;

        let saved_card = self
            .repositories
            .cards
            .of_settlements(actor.company_id(), &[stored.id()])
            .await?
            .get(&stored.id())
            .map(|card| card.id);
        let moved = Some(account.id()) != stored.account_id();
        let card_id = match request.card_id {
            Some(card_id) => card_id,
            None if moved => None,
            None => saved_card,
        };
        let card_changed = card_id != saved_card;
        if let Some(card_id) = card_id
            && (moved || card_changed)
        {
            check_card(
                &self.repositories,
                actor.company_id(),
                card_id,
                account.id(),
            )
            .await?;
        }

        if !changed && !card_changed {
            return self.answer(actor, stored).await;
        }

        let transaction = self
            .repositories
            .transactions
            .of_settlement(actor.company_id(), stored.id())
            .await?;
        let mut corrected = transaction.clone();
        if let Some(corrected) = corrected.as_mut() {
            corrected.follow_settlement(account.id(), settlement.net(), settlement.settled_on())?;
        }

        let mut before = json!({
            "settlement": settlement_json(&stored),
            "transaction": transaction.as_ref().map(transaction_json),
        });
        let mut after = json!({
            "settlement": settlement_json(&settlement),
            "transaction": corrected.as_ref().map(transaction_json),
        });
        if card_changed {
            before["card_id"] = json!(saved_card);
            after["card_id"] = json!(card_id);
        }
        let action = ActionPerformed::new(
            actor,
            "finance.settlement.update",
            "settlement",
            settlement.id(),
        )
        .before(before)
        .after(after)
        .personal_fields(["/transaction/description"])
        .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        if (moved || card_changed)
            && let Some(transaction) = &transaction
        {
            changes.card_marks.push(CardMark {
                transaction_id: transaction.id(),
                company_id: actor.company_id(),
                account_id: account.id(),
                card_id,
            });
        }
        changes.periods.extend(
            [stored.settled_on(), settlement.settled_on()]
                .into_iter()
                .filter_map(|on| payment_month(&title, on)),
        );
        changes.titles.push(Stored::Changed(title));
        changes
            .settlements
            .push(Stored::Changed(settlement.clone()));
        changes.transactions.extend(corrected.map(Stored::Changed));
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(card_race)?;

        self.answer(actor, settlement).await
    }

    async fn resulting_account(
        &self,
        actor: &Actor,
        stored: &Settlement,
        settlement: &Settlement,
    ) -> Result<Account, UseCaseError> {
        let account_id = settlement
            .account_id()
            .ok_or(UseCaseError::NotFound("account"))?;
        if let Some(saved_id) = stored.account_id()
            && let Some(saved) = self
                .repositories
                .accounts
                .find_any(actor.company_id(), saved_id)
                .await?
            && saved.is_removed()
        {
            saved.check_balance_kept(
                account_id != saved_id
                    || settlement.amount() != stored.amount()
                    || settlement.net() != stored.net(),
            )?;
            return Ok(saved);
        }
        self.repositories
            .accounts
            .find(actor.company_id(), account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))
    }

    async fn answer(
        &self,
        actor: &Actor,
        settlement: Settlement,
    ) -> Result<UpdateSettlementResponse, UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&settlement)),
        )
        .await?;
        Ok(UpdateSettlementResponse {
            data: settlement,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, PARTNER_NAMES, assert_text_is_absent, assert_typed_text_sits_on_personal_paths, date,
    };
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::entities::settlement::SettlementRecord;
    use crate::enterprise::entities::title::Title;
    use crate::enterprise::value_objects::account_kind::AccountKind;
    use crate::enterprise::value_objects::calendar::{AFTER_TODAY, today};
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn change(id: Uuid) -> UpdateSettlementRequest {
        UpdateSettlementRequest {
            card_id: None,
            id,
            version: None,
            account_id: None,
            amount: None,
            interest: None,
            discount: None,
            settled_on: None,
        }
    }

    struct Example {
        kit: Kit,
        title: Title,
        brasil: Account,
        sicredi: Account,
        settlement: Settlement,
    }

    async fn example() -> Example {
        let kit = Kit::new();
        let brasil = kit.account("Banco do Brasil PF", 0);
        let sicredi = kit.account("Sicredi PJ", 0);
        let title = kit.manual_title(TitleKind::Receivable, "2026-09-30", 5_000_000);
        let settlement =
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id: title.id(),
                        version: Some(0),
                        installment_number: 1,
                        account_id: brasil.id(),
                        amount: 4_800_000,
                        interest: 0,
                        discount: 0,
                        settled_on: date("2026-09-25"),
                    },
                )
                .await
                .unwrap()
                .data;
        Example {
            kit,
            title,
            brasil,
            sicredi,
            settlement,
        }
    }

    impl Example {
        fn usecase(&self) -> UpdateSettlementUseCase {
            UpdateSettlementUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
        }

        fn balance(&self, account: &Account) -> i64 {
            account.opening_balance()
                + self
                    .kit
                    .store
                    .state()
                    .transactions
                    .iter()
                    .filter(|transaction| {
                        transaction.account_id() == account.id()
                            && transaction.deleted_at().is_none()
                    })
                    .map(|transaction| transaction.signed_amount())
                    .sum::<i64>()
        }
    }

    #[tokio::test]
    async fn ac_12_corrects_the_date_the_account_and_the_amount_and_the_transaction_follows() {
        let example = example().await;
        let before = example.kit.store.state().transactions[0].clone();

        let response = example
            .usecase()
            .handle(
                &example.kit.member(&["settlement:update"]),
                UpdateSettlementRequest {
                    version: Some(1),
                    account_id: Some(example.sicredi.id()),
                    amount: Some(5_000_000),
                    settled_on: Some(date("2026-10-03")),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.id(), example.settlement.id());
        assert_eq!(response.data.amount(), 5_000_000);
        assert_eq!(response.data.settled_on(), date("2026-10-03"));
        assert_eq!(
            response.labels.account(example.sicredi.id()),
            Some("Sicredi PJ")
        );
        let state = example.kit.store.state();
        assert_eq!(state.settlements.len(), 1);
        assert_eq!(
            state.settlements[0].account_id(),
            Some(example.sicredi.id())
        );
        assert_eq!(state.transactions.len(), 1);
        let transaction = &state.transactions[0];
        assert_eq!(transaction.id(), before.id());
        assert_eq!(transaction.account_id(), example.sicredi.id());
        assert_eq!(transaction.amount(), 5_000_000);
        assert_eq!(transaction.occurred_on(), date("2026-10-03"));
        assert_eq!(transaction.direction(), CashDirection::In);
        assert_eq!(transaction.description(), before.description());
        let title = &state.titles[0];
        assert_eq!(title.status(), InstallmentStatus::Settled);
        assert_eq!(title.open_amount(), 0);
        assert!(!title.is_overdue(date("2026-10-10")));
        assert_eq!(title.version(), 2);
        drop(state);
        assert_eq!(example.balance(&example.brasil), 0);
        assert_eq!(example.balance(&example.sicredi), 5_000_000);
    }

    #[tokio::test]
    async fn ac_13_interest_and_discount_are_corrected_and_the_net_stays_positive() {
        let example = example().await;

        example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    interest: Some(10_000),
                    discount: Some(2_000),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(
            example.kit.store.state().transactions[0].amount(),
            4_808_000
        );

        for (request, field) in [
            (
                UpdateSettlementRequest {
                    interest: Some(0),
                    discount: Some(4_800_000),
                    ..change(example.settlement.id())
                },
                "discount",
            ),
            (
                UpdateSettlementRequest {
                    interest: Some(-1),
                    ..change(example.settlement.id())
                },
                "interest",
            ),
            (
                UpdateSettlementRequest {
                    discount: Some(-1),
                    ..change(example.settlement.id())
                },
                "discount",
            ),
            (
                UpdateSettlementRequest {
                    amount: Some(0),
                    ..change(example.settlement.id())
                },
                "amount",
            ),
            (
                UpdateSettlementRequest {
                    amount: Some(10_000_000_000_001),
                    ..change(example.settlement.id())
                },
                "amount",
            ),
            (
                UpdateSettlementRequest {
                    interest: Some(10_000_000_000_001),
                    ..change(example.settlement.id())
                },
                "interest",
            ),
        ] {
            match example
                .usecase()
                .handle(&example.kit.owner(), request)
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) => {
                    assert_eq!(got, field)
                }
                Err(other) => panic!("expected invalid {field}, got {other:?}"),
                Ok(_) => panic!("expected invalid {field}"),
            }
        }
        assert_eq!(example.kit.store.commits(), 2);
    }

    #[tokio::test]
    async fn ac_14_never_more_than_the_installment_owes_without_this_settlement() {
        let example = example().await;

        assert!(matches!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        amount: Some(5_200_000),
                        ..change(example.settlement.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "settlement_exceeds_installment",
                ..
            }))
        ));
        assert_eq!(example.kit.store.commits(), 1);
        assert_eq!(example.kit.store.state().settlements[0].amount(), 4_800_000);

        example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    amount: Some(3_000_000),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();
        let state = example.kit.store.state();
        assert_eq!(state.titles[0].status(), InstallmentStatus::Partial);
        assert_eq!(state.titles[0].open_amount(), 2_000_000);
        assert!(state.titles[0].is_overdue(date("2026-10-01")));
    }

    #[tokio::test]
    async fn ac_16_the_date_and_the_account_follow_the_resulting_account() {
        let example = example().await;
        let late = Account::new(
            example.kit.company_id,
            "Conta nova",
            AccountKind::Cash,
            None,
            0,
            date("2026-10-01"),
        )
        .unwrap();
        example
            .kit
            .store
            .seed(|state| state.accounts.push(late.clone()));
        let other = Kit::new().account("Outra empresa", 0);

        assert!(matches!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        account_id: Some(late.id()),
                        ..change(example.settlement.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "settled_on",
                ..
            }))
        ));
        assert!(matches!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        settled_on: Some(date("2025-12-31")),
                        ..change(example.settlement.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "settled_on",
                ..
            }))
        ));
        assert!(matches!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        account_id: Some(other.id()),
                        ..change(example.settlement.id())
                    },
                )
                .await,
            Err(UseCaseError::NotFound("account"))
        ));
        let mut removed = example.sicredi.clone();
        removed.remove();
        example.kit.store.seed(|state| {
            state.accounts.retain(|stored| stored.id() != removed.id());
            state.accounts.push(removed.clone());
        });
        assert!(matches!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        account_id: Some(removed.id()),
                        ..change(example.settlement.id())
                    },
                )
                .await,
            Err(UseCaseError::NotFound("account"))
        ));
        assert_eq!(example.kit.store.commits(), 1);

        example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    account_id: Some(late.id()),
                    settled_on: Some(date("2026-10-01")),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(
            example.kit.store.state().transactions[0].account_id(),
            late.id()
        );
    }

    /// Moves the stored opening of an account past its settlements, as
    /// legacy data written before the opening rule can be.
    fn reopen(example: &Example, account: &Account, opening_on: &str) {
        let mut legacy = account.clone();
        legacy
            .reshape(
                legacy.kind(),
                legacy.bank().cloned(),
                legacy.opening_balance(),
                date(opening_on),
            )
            .unwrap();
        example.kit.store.seed(|state| {
            state.accounts.retain(|stored| stored.id() != legacy.id());
            state.accounts.push(legacy.clone());
        });
    }

    fn invalid_settled_on(result: Result<UpdateSettlementResponse, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "settled_on",
                message,
            })) => message,
            Ok(_) => panic!("expected settled_on invalid, got Ok"),
            Err(other) => panic!("expected settled_on invalid, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_legacy_settlement_after_today_is_corrected_and_reversed_but_takes_no_other_future_date()
     {
        let example = example().await;
        let kit = &example.kit;
        let future = today() + Duration::days(30);
        let stored = example.settlement.clone();
        let legacy = Settlement::restore(SettlementRecord {
            id: stored.id(),
            company_id: stored.company_id(),
            title_id: stored.title_id(),
            installment_number: stored.installment_number(),
            account_id: stored.account_id(),
            offset_id: None,
            intercompany_payment_id: None,
            amount: stored.amount(),
            interest: 0,
            discount: 0,
            settled_on: future,
            created_at: stored.created_at(),
            deleted_at: None,
            reversal_reason: None,
            adjustment_reason: None,
        })
        .unwrap();
        kit.store.seed(|state| state.settlements = vec![legacy]);

        let corrected = example
            .usecase()
            .handle(
                &kit.owner(),
                UpdateSettlementRequest {
                    amount: Some(4_900_000),
                    ..change(stored.id())
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(corrected.settled_on(), future);
        let message = invalid_settled_on(
            example
                .usecase()
                .handle(
                    &kit.owner(),
                    UpdateSettlementRequest {
                        settled_on: Some(future + Duration::days(1)),
                        ..change(stored.id())
                    },
                )
                .await,
        );
        assert_eq!(message, AFTER_TODAY);

        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: stored.id(),
                    reason: "Data errada.".to_string(),
                },
            )
            .await
            .unwrap();
        assert!(kit.store.state().settlements[0].is_removed());
    }

    #[tokio::test]
    async fn c5_a_a_legacy_settlement_before_the_opening_keeps_its_date_while_other_fields_change()
    {
        let example = example().await;
        reopen(&example, &example.brasil, "2026-10-01");

        let response = example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    amount: Some(4_900_000),
                    interest: Some(10_000),
                    discount: Some(5_000),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(response.data.amount(), 4_900_000);
        assert_eq!(response.data.settled_on(), date("2026-09-25"));
        let transaction = example.kit.store.state().transactions[0].clone();
        assert_eq!(transaction.account_id(), example.brasil.id());
        assert_eq!(transaction.amount(), 4_905_000);
        assert_eq!(transaction.occurred_on(), date("2026-09-25"));
        assert_eq!(example.kit.store.commits(), 2);

        let message = invalid_settled_on(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        settled_on: Some(date("2026-09-26")),
                        ..change(example.settlement.id())
                    },
                )
                .await,
        );
        assert!(message.contains("(01/10/2026)"), "{message}");
        assert_eq!(example.kit.store.commits(), 2);

        example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    account_id: Some(example.sicredi.id()),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(
            example.kit.store.state().transactions[0].account_id(),
            example.sicredi.id()
        );
        invalid_settled_on(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        account_id: Some(example.brasil.id()),
                        ..change(example.settlement.id())
                    },
                )
                .await,
        );
        assert_eq!(example.kit.store.commits(), 3);
    }

    #[tokio::test]
    async fn ac_17_a_generated_title_keeps_its_installments() {
        let example = example().await;
        let generated = example.kit.store.state().titles[0].clone();

        example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    settled_on: Some(date("2026-10-03")),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();

        let state = example.kit.store.state();
        assert_eq!(
            state.titles[0]
                .installments()
                .iter()
                .map(|installment| (installment.due_on(), installment.amount()))
                .collect::<Vec<_>>(),
            generated
                .installments()
                .iter()
                .map(|installment| (installment.due_on(), installment.amount()))
                .collect::<Vec<_>>()
        );
        assert_eq!(state.titles[0].settled(), 4_800_000);
        assert_eq!(state.titles[0].version(), generated.version() + 1);
    }

    #[tokio::test]
    async fn ac_18_a_barter_offset_is_never_corrected() {
        let kit = Kit::new();
        let offset = Settlement::offset(
            kit.company_id,
            Uuid::now_v7(),
            Uuid::now_v7(),
            1,
            7_200_000,
            date("2026-03-10"),
        )
        .unwrap();
        kit.store
            .seed(|state| state.settlements.push(offset.clone()));

        assert!(matches!(
            UpdateSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSettlementRequest {
                        version: Some(99),
                        settled_on: Some(date("2026-03-11")),
                        ..change(offset.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "settlement_is_offset",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn ac_19_a_stale_title_version_is_a_conflict_and_nothing_changes() {
        let example = example().await;

        assert!(matches!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        version: Some(0),
                        amount: Some(0),
                        ..change(example.settlement.id())
                    },
                )
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(example.kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn ac_21_a_reversed_or_unknown_or_foreign_settlement_is_not_found() {
        let example = example().await;
        let other = Kit::new();
        let mut reversed = example.settlement.clone();
        reversed.remove("Lançada em duplicidade.");
        example.kit.store.seed(|state| {
            state
                .settlements
                .retain(|stored| stored.id() != reversed.id());
            state.settlements.push(reversed.clone());
        });

        for (kit, id) in [
            (&example.kit, reversed.id()),
            (&example.kit, Uuid::now_v7()),
            (&other, example.settlement.id()),
        ] {
            assert!(matches!(
                UpdateSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        UpdateSettlementRequest {
                            amount: Some(1),
                            ..change(id)
                        },
                    )
                    .await,
                Err(UseCaseError::NotFound("settlement"))
            ));
        }
    }

    #[tokio::test]
    async fn ac_22_requires_settlement_update_before_anything_else() {
        let example = example().await;

        for granted in [
            &["settlement:create"][..],
            &["settlement:delete"][..],
            &["settlement:read", "title:update"][..],
        ] {
            assert!(matches!(
                example
                    .usecase()
                    .handle(
                        &example.kit.member(granted),
                        UpdateSettlementRequest {
                            amount: Some(1),
                            ..change(Uuid::now_v7())
                        },
                    )
                    .await,
                Err(UseCaseError::Forbidden("settlement:update"))
            ));
        }
        assert!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        amount: Some(1),
                        ..change(example.settlement.id())
                    },
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn ac_23_the_audit_has_both_snapshots_the_partner_and_the_description_as_personal() {
        let example = example().await;

        example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    account_id: Some(example.sicredi.id()),
                    settled_on: Some(date("2026-10-03")),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();

        let actions = example.kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.settlement.update")
            .unwrap();
        assert_eq!(action.entity, "settlement");
        assert_eq!(action.entity_id, example.settlement.id());
        assert_eq!(action.subject_ids, [example.kit.buyer]);
        assert_eq!(action.personal_fields, ["/transaction/description"]);
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["settlement"]["settled_on"], "2026-09-25");
        assert_eq!(after["settlement"]["settled_on"], "2026-10-03");
        assert_eq!(
            before["transaction"]["account_id"],
            json!(example.brasil.id())
        );
        assert_eq!(
            after["transaction"]["account_id"],
            json!(example.sicredi.id())
        );
        assert_typed_text_sits_on_personal_paths(action, &["Conta manual"]);
        assert_text_is_absent(action, &["Sicredi PJ", "Banco do Brasil PF"]);
        assert_text_is_absent(action, &PARTNER_NAMES);
    }

    #[tokio::test]
    async fn a_payee_less_title_has_no_subject() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.payee_less_title("2026-10-10", 85_000);
        let settlement =
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id: title.id(),
                        version: None,
                        installment_number: 1,
                        account_id: account.id(),
                        amount: 85_000,
                        interest: 0,
                        discount: 0,
                        settled_on: date("2026-10-10"),
                    },
                )
                .await
                .unwrap()
                .data;

        UpdateSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSettlementRequest {
                    settled_on: Some(date("2026-10-11")),
                    ..change(settlement.id())
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.settlement.update")
            .unwrap();
        assert!(action.subject_ids.is_empty());
        assert_eq!(
            kit.store.state().transactions[0].direction(),
            CashDirection::Out
        );
    }

    #[tokio::test]
    async fn q_1_a_settlement_on_a_removed_account_keeps_that_account_balance() {
        let example = example().await;
        let mut removed = example.brasil.clone();
        removed.remove();
        example.kit.store.seed(|state| {
            state.accounts.retain(|stored| stored.id() != removed.id());
            state.accounts.push(removed.clone());
        });

        for request in [
            UpdateSettlementRequest {
                account_id: Some(example.sicredi.id()),
                ..change(example.settlement.id())
            },
            UpdateSettlementRequest {
                amount: Some(4_900_000),
                ..change(example.settlement.id())
            },
            UpdateSettlementRequest {
                interest: Some(100),
                ..change(example.settlement.id())
            },
            UpdateSettlementRequest {
                amount: Some(4_700_000),
                interest: Some(100_000),
                ..change(example.settlement.id())
            },
        ] {
            match example
                .usecase()
                .handle(&example.kit.owner(), request)
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "account_id");
                    assert_eq!(
                        message,
                        "A conta Banco do Brasil PF foi removida. Para mudar o valor ou a conta, \
                         restaure a conta antes."
                    );
                }
                Err(other) => panic!("expected invalid account_id, got {other:?}"),
                Ok(_) => panic!("expected invalid account_id"),
            }
        }
        assert_eq!(example.kit.store.commits(), 1);

        let response = example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    settled_on: Some(date("2026-10-03")),
                    interest: Some(500),
                    discount: Some(500),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(
            response.labels.account(example.brasil.id()),
            Some("Banco do Brasil PF")
        );
        {
            let state = example.kit.store.state();
            assert_eq!(state.transactions[0].account_id(), example.brasil.id());
            assert_eq!(state.transactions[0].amount(), 4_800_000);
            assert_eq!(state.transactions[0].occurred_on(), date("2026-10-03"));
        }
        assert!(matches!(
            example
                .usecase()
                .handle(
                    &example.kit.owner(),
                    UpdateSettlementRequest {
                        settled_on: Some(date("2025-12-31")),
                        ..change(example.settlement.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "settled_on",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_body_that_changes_nothing_writes_nothing() {
        let example = example().await;

        let response = example
            .usecase()
            .handle(
                &example.kit.owner(),
                UpdateSettlementRequest {
                    version: Some(1),
                    account_id: Some(example.brasil.id()),
                    amount: Some(4_800_000),
                    settled_on: Some(date("2026-09-25")),
                    ..change(example.settlement.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, example.settlement);
        assert_eq!(example.kit.store.commits(), 1);
        assert_eq!(example.kit.store.state().titles[0].version(), 1);
        let _ = example.title;
    }
}

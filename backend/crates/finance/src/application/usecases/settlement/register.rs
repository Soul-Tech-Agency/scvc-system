use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{account_changed, card_race, check_card, label_ids, settlement_json};
use crate::application::repositories::traits::credit_card_repository::CreditCardLock;
use crate::application::repositories::traits::unit_of_work::{CardMark, Changes, Stored};
use crate::application::usecases::card::{
    before_start, bill_touches, bills_of, credit_lock, has_bills,
};
use crate::application::usecases::period_lock;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, invalid, load_labels, record_removed,
};
use crate::enterprise::entities::credit_card::{CardEntry, CreditCard};
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterSettlementRequest {
    pub title_id: Uuid,
    pub version: Option<i64>,
    pub installment_number: i16,
    pub account_id: Uuid,
    pub card_id: Option<Uuid>,
    /// On a credit card only: how many bills the payment falls in, one when absent.
    pub installments: Option<i16>,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
    pub settled_on: NaiveDate,
    pub retry: Option<RequestKey>,
}

impl RegisterSettlementRequest {
    fn draft(&self, company_id: Uuid) -> SettlementDraft {
        SettlementDraft {
            company_id,
            title_id: self.title_id,
            installment_number: self.installment_number,
            account_id: self.account_id,
            amount: self.amount,
            interest: self.interest,
            discount: self.discount,
            settled_on: self.settled_on,
        }
    }
}

pub struct RegisterSettlementResponse {
    pub data: Settlement,
    pub labels: Labels,
    /// The settlement an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterSettlementUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterSettlementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterSettlementRequest,
    ) -> Result<RegisterSettlementResponse, UseCaseError> {
        actor.require("settlement:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let saved = self
                    .repositories
                    .settlements
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                if actor.has("settlement:read") {
                    return self.respond(actor, saved, true).await;
                }
                let registered = saved.as_registered(request.draft(actor.company_id()))?;
                let mut response = self.respond(actor, registered, true).await?;
                let card = match request.card_id {
                    Some(card_id) => {
                        self.repositories
                            .cards
                            .label(actor.company_id(), card_id)
                            .await?
                    }
                    None => None,
                };
                response.labels.set_settlement_card(id, card);
                Ok(response)
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterSettlementRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterSettlementResponse, UseCaseError> {
        capped_money("amount", request.amount)?;
        capped_money("interest", request.interest)?;
        capped_money("discount", request.discount)?;

        let mut title = self
            .repositories
            .titles
            .find(actor.company_id(), request.title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        check_version(&title, request.version)?;
        let account = self
            .repositories
            .accounts
            .find(actor.company_id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let paid_with = match request.card_id {
            Some(card_id) => self.paid_with(actor, card_id, account.id()).await?,
            None => None,
        };
        match &paid_with {
            Some((_, card)) => {
                if title.kind() != TitleKind::Payable {
                    return Err(has_bills());
                }
                if request.settled_on < card.controlled_from() {
                    return Err(before_start(card));
                }
            }
            None if request.installments.is_some() => {
                return Err(invalid(
                    "installments",
                    "As parcelas são só do cartão de crédito.",
                ));
            }
            None => {}
        }
        let settlement = Settlement::new(request.draft(actor.company_id()))?;
        account.check_date(request.settled_on, "settled_on")?;
        title.settle(request.installment_number, request.amount)?;
        let transaction = Transaction::new(TransactionDraft {
            company_id: actor.company_id(),
            account_id: account.id(),
            direction: title.kind().direction(),
            amount: settlement.net(),
            occurred_on: settlement.settled_on(),
            description: title.description(),
            origin: TransactionOrigin::Settlement(settlement.id()),
        })?;

        let mut after = json!({
            "settlement": settlement_json(&settlement),
            "transaction_id": transaction.id(),
        });
        if let Some(card_id) = request.card_id {
            after["card_id"] = json!(card_id);
        }
        let entry = match &paid_with {
            Some((_, card)) => Some(CardEntry::purchase(
                card,
                transaction.id(),
                settlement.settled_on(),
                settlement.net(),
                request.installments.unwrap_or(1),
            )?),
            None => None,
        };
        if let Some(entry) = &entry {
            after["bills"] = entry
                .installments
                .iter()
                .map(|part| json!({ "month": part.month, "amount": part.amount }))
                .collect();
        }
        let action = ActionPerformed::new(
            actor,
            "finance.settlement.register",
            "settlement",
            settlement.id(),
        )
        .after(after)
        .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), settlement.id()));
        match (paid_with, entry) {
            (Some((lock, card)), Some(entry)) => {
                changes.periods.extend(bill_touches(&card, &entry));
                changes.credit.locks.push(lock);
                changes.credit.bills =
                    bills_of(&card, entry.installments.iter().map(|part| part.month));
                changes.credit.entries.push(Stored::New(entry));
            }
            _ => changes
                .card_marks
                .extend(request.card_id.map(|card_id| CardMark {
                    transaction_id: transaction.id(),
                    company_id: actor.company_id(),
                    account_id: account.id(),
                    card_id: Some(card_id),
                })),
        }
        changes.titles.push(Stored::Changed(title));
        changes.settlements.push(Stored::New(settlement.clone()));
        changes.transactions.push(Stored::New(transaction));
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(card_race)?;

        self.respond(actor, settlement, false).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        settlement: Settlement,
        replayed: bool,
    ) -> Result<RegisterSettlementResponse, UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&settlement)),
        )
        .await?;
        Ok(RegisterSettlementResponse {
            data: settlement,
            labels,
            replayed,
        })
    }

    /// The credit card paid with, on its own account; `None` for a debit card, whose payment
    /// leaves the bank account it debits.
    async fn paid_with(
        &self,
        actor: &Actor,
        card_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<(CreditCardLock, CreditCard)>, UseCaseError> {
        let view = self
            .repositories
            .cards
            .find(actor.company_id(), card_id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;
        let lock = credit_lock(&view);
        let Some(credit) = view.credit else {
            check_card(&self.repositories, actor.company_id(), card_id, account_id).await?;
            return Ok(None);
        };
        if credit.card.account_id() != account_id {
            return Err(account_changed());
        }
        Ok(Some((lock, credit.card)))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::{Kit, PARTNER_NAMES, assert_text_is_absent, date};
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn request(title_id: Uuid, account_id: Uuid, amount: i64) -> RegisterSettlementRequest {
        RegisterSettlementRequest {
            card_id: None,
            installments: None,
            retry: None,
            title_id,
            version: None,
            installment_number: 1,
            account_id,
            amount,
            interest: 50,
            discount: 20,
            settled_on: date("2026-04-12"),
        }
    }

    #[tokio::test]
    async fn settles_a_payable_and_takes_the_money_out_of_the_account() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        let settlement =
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["settlement:create"]),
                    RegisterSettlementRequest {
                        version: Some(0),
                        ..request(title.id(), account.id(), 400)
                    },
                )
                .await
                .unwrap()
                .data;

        let state = kit.store.state();
        assert_eq!(state.titles[0].status(), InstallmentStatus::Partial);
        assert_eq!(state.titles[0].settled(), 400);
        let transaction = &state.transactions[0];
        assert_eq!(transaction.direction(), CashDirection::Out);
        assert_eq!(transaction.amount(), 430);
        assert_eq!(
            transaction.origin(),
            TransactionOrigin::Settlement(settlement.id())
        );
        assert_eq!(state.actions[0].action, "finance.settlement.register");
    }

    #[tokio::test]
    async fn ac_16_settles_a_payable_on_a_card_and_its_balance_goes_negative() {
        let kit = Kit::new();
        let card = kit.card_account("Cartão Visa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["settlement:create"]),
                RegisterSettlementRequest {
                    version: Some(0),
                    ..request(title.id(), card.id(), 400)
                },
            )
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.transactions[0].account_id(), card.id());
        assert_eq!(state.transactions[0].direction(), CashDirection::Out);
        assert_eq!(state.transactions[0].amount(), 430);
    }

    #[tokio::test]
    async fn a_title_without_a_payee_is_settled_and_reversed_like_any_other() {
        use crate::application::usecases::settlement::remove::{
            RemoveSettlementRequest, RemoveSettlementUseCase,
        };

        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.payee_less_title("2026-04-10", 85_000);

        let settlement =
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(title.id(), account.id(), 40_000))
                .await
                .unwrap()
                .data;

        {
            let state = kit.store.state();
            assert_eq!(state.titles[0].partner_id(), None);
            assert_eq!(state.titles[0].status(), InstallmentStatus::Partial);
            assert_eq!(state.transactions[0].direction(), CashDirection::Out);
            assert!(state.actions[0].subject_ids.is_empty());
        }

        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                },
            )
            .await
            .unwrap();
        let state = kit.store.state();
        assert_eq!(state.titles[0].status(), InstallmentStatus::Open);
        assert!(state.transactions[0].is_removed());
    }

    #[tokio::test]
    async fn a_receivable_brings_the_money_in() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);

        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(title.id(), account.id(), 1_000))
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.transactions[0].direction(), CashDirection::In);
        assert_eq!(state.titles[0].status(), InstallmentStatus::Settled);
    }

    #[tokio::test]
    async fn never_more_than_the_installment_owes() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        assert!(matches!(
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(title.id(), account.id(), 1_001))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "settlement_exceeds_installment",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn checks_the_version_the_installment_and_the_opening_of_the_account() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        version: Some(3),
                        ..request(title.id(), account.id(), 1)
                    }
                )
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        installment_number: 2,
                        ..request(title.id(), account.id(), 1)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "installment_number",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        settled_on: date("2025-12-31"),
                        ..request(title.id(), account.id(), 1)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "settled_on",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_title_and_the_account_belong_to_the_company() {
        let kit = Kit::new();
        let other = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    request(
                        other.manual_title(TitleKind::Payable, "2026-04-10", 1).id(),
                        account.id(),
                        1
                    )
                )
                .await,
            Err(UseCaseError::NotFound("title"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    request(title.id(), other.account("Outra", 0).id(), 1)
                )
                .await,
            Err(UseCaseError::NotFound("account"))
        ));
    }

    #[tokio::test]
    async fn requires_settlement_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["title:update"]),
                    request(Uuid::now_v7(), Uuid::now_v7(), 1)
                )
                .await,
            Err(UseCaseError::Forbidden("settlement:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_partner_of_the_title_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(title.id(), account.id(), 400))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn the_audit_copies_neither_the_description_of_the_title_nor_a_partner_name() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(title.id(), account.id(), 400))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_text_is_absent(action, &["Conta manual", "Caixa"]);
        assert_text_is_absent(action, &PARTNER_NAMES);
    }
}

use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::{PAYROLL_READ, capped_money};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{card_race, label_ids, marked_json};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::used::{CardUse, UsedCard, with_card};
use crate::application::usecases::commercial::payment_month;
use crate::application::usecases::intercompany::both_sides::{
    OneSidePayment, one_side_off_screen, one_side_payment, one_side_refused,
};
use crate::application::usecases::paid_by_other::may_be_payroll;
use crate::application::usecases::period_lock;
use crate::application::usecases::reversal::{BILL_UNDONE, owes_nothing_more};
use crate::application::usecases::title::check_version;
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, load_labels, record_removed, refuse_hidden_pay, rule,
};
use crate::enterprise::entities::commission::{CommissionMark, paid_shares, settled_of_live};
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterSettlementRequest {
    pub title_id: Uuid,
    pub version: Option<i64>,
    pub installment_number: i16,
    pub account_id: Uuid,
    pub card_id: Option<Uuid>,
    /// On a credit card only: how many bills a payment falls in, one when absent. A receipt enters
    /// one bill whole.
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
    adjustment_reason: Option<String>,
    commissions: Vec<(Uuid, i64)>,
    both_sides: Option<Arc<dyn OwnerDirectory>>,
}

impl RegisterSettlementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            adjustment_reason: None,
            commissions: Vec::new(),
            both_sides: None,
        }
    }

    /// The commissions this payment to a broker settles, each with its part of the amount.
    pub fn with_commissions(mut self, commissions: Vec<(Uuid, i64)>) -> Self {
        self.commissions = commissions;
        self
    }

    /// With `ONE_SIDE_REFUSED_ACTIVE`: who can pay a balance between two companies in both doesn't
    /// pay one side alone.
    pub fn refusing_one_side(mut self, owners: Arc<dyn OwnerDirectory>) -> Self {
        self.both_sides = Some(owners);
        self
    }

    pub fn with_adjustment_reason(mut self, reason: Option<String>) -> Self {
        self.adjustment_reason = reason;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterSettlementRequest,
    ) -> Result<RegisterSettlementResponse, UseCaseError> {
        actor.require("settlement:create")?;
        refuse_hidden_pay(&self.repositories, actor, request.title_id, "title").await?;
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
                let mut registered = saved.as_registered(request.draft(actor.company_id()))?;
                if let Some(reason) = &self.adjustment_reason {
                    registered.explain(reason)?;
                }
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
        if owes_nothing_more(&self.repositories, &title).await? {
            return Err(rule("settlement_exceeds_installment", BILL_UNDONE));
        }
        self.check_both_sides(actor, &title, request).await?;
        let account = self
            .repositories
            .accounts
            .find(actor.company_id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let card = UsedCard::find(
            &self.repositories,
            actor.company_id(),
            CardUse {
                card_id: request.card_id,
                installments: request.installments,
                account_id: account.id(),
                direction: title.kind().direction(),
                on: request.settled_on,
            },
        )
        .await?;
        let mut settlement = Settlement::new(request.draft(actor.company_id()))?;
        if let Some(reason) = &self.adjustment_reason {
            settlement.explain(reason)?;
        }
        account.check_date(request.settled_on, "settled_on")?;
        let marks = self
            .marks(actor, &title, settlement.id(), request.amount)
            .await?;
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
            "settlement": marked_json(&settlement, &marks),
            "transaction_id": transaction.id(),
        });
        if let Some(reason) = settlement.adjustment_reason() {
            after["settlement"]["adjustment_reason"] = json!(reason);
        }
        let mut changes = Changes::default();
        if let Some(card) = card {
            with_card(&mut after, card.enter(&transaction, &mut changes)?);
        }
        let mut action = ActionPerformed::new(
            actor,
            "finance.settlement.register",
            "settlement",
            settlement.id(),
        )
        .after(after)
        .personal_fields(["/settlement/adjustment_reason"])
        .subject_ids(title.partner_id());
        if settlement.adjustment_reason().is_some() {
            action = action.read_permission(
                if may_be_payroll(&self.repositories, actor, &title).await? {
                    PAYROLL_READ
                } else {
                    "title:read"
                },
            );
        }
        changes.actions.push(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), settlement.id()));
        changes
            .periods
            .extend(payment_month(&title, settlement.settled_on()));
        changes.titles.push(Stored::Changed(title));
        changes.settlements.push(Stored::New(settlement.clone()));
        changes.transactions.push(Stored::New(transaction));
        changes.commission_marks = marks;
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(card_race)?;

        self.respond(actor, settlement, false).await
    }

    /// Interest, a discount and a credit card go on one side alone: the payment of both takes none.
    async fn check_both_sides(
        &self,
        actor: &Actor,
        title: &Title,
        request: &RegisterSettlementRequest,
    ) -> Result<(), UseCaseError> {
        let Some(owners) = &self.both_sides else {
            return Ok(());
        };
        let companies = match one_side_payment(
            &self.repositories,
            owners.as_ref(),
            actor,
            title,
            Some(request.settled_on),
        )
        .await?
        {
            None | Some(OneSidePayment::Alone) => return Ok(()),
            Some(OneSidePayment::OnScreen) => return Err(one_side_off_screen()),
            Some(OneSidePayment::Both(companies)) => companies,
        };
        if request.interest != 0
            || request.discount != 0
            || !self
                .repositories
                .credit_cards
                .of_accounts(actor.company_id(), &[request.account_id])
                .await?
                .is_empty()
        {
            return Ok(());
        }
        Err(one_side_refused(&self.repositories, &companies, request.settled_on).await)
    }

    /// Checked against the title as it was read; its version guards the commit.
    async fn marks(
        &self,
        actor: &Actor,
        title: &Title,
        settlement_id: Uuid,
        amount: i64,
    ) -> Result<Vec<CommissionMark>, UseCaseError> {
        if self.commissions.is_empty() {
            return Ok(Vec::new());
        }
        let refused = |message: &str| {
            UseCaseError::from(DomainError::Invalid {
                field: "commissions",
                message: message.into(),
            })
        };
        let TitleOrigin::Brokerage(brokerage_id) = title.origin() else {
            return Err(refused(
                "Só a conta de um corretor tem comissões para marcar.",
            ));
        };
        let company_id = actor.company_id();
        let commissions = self
            .repositories
            .commissions
            .of_brokerages(company_id, &[brokerage_id])
            .await?;
        let marked = self
            .repositories
            .commissions
            .paid_marks(company_id, &[brokerage_id])
            .await?;
        let paid = paid_shares(
            &commissions,
            &HashMap::from([(brokerage_id, settled_of_live(title, &commissions))]),
            &marked,
        );
        let mut marks: Vec<CommissionMark> = Vec::new();
        for &(commission_id, part) in &self.commissions {
            let open = commissions
                .iter()
                .find(|commission| commission.id() == commission_id)
                .map(|commission| {
                    commission.counted() - paid.get(&commission_id).copied().unwrap_or(0)
                })
                .filter(|open| *open > 0)
                .filter(|_| marks.iter().all(|mark| mark.commission_id != commission_id))
                .ok_or_else(|| refused("Marque só comissões em aberto deste corretor."))?;
            if part <= 0 || part > open {
                return Err(refused(
                    "O valor de uma comissão marcada passa do que falta pagar dela.",
                ));
            }
            marks.push(CommissionMark {
                company_id,
                settlement_id,
                commission_id,
                amount: part,
            });
        }
        let total: i128 = marks.iter().map(|mark| i128::from(mark.amount)).sum();
        if total != i128::from(amount) {
            return Err(refused(
                "O valor pago precisa ser a soma das comissões marcadas.",
            ));
        }
        Ok(marks)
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
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, PARTNER_NAMES, assert_text_is_absent, date};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::calendar::{AFTER_TODAY, today};
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;
    use crate::enterprise::value_objects::period_touch::PeriodTouch;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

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

    #[test]
    fn only_purchase_freight_and_funrural_payments_take_the_month_key() {
        let kit = Kit::new();
        let manual = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let origins = [
            TitleOrigin::Purchase(Uuid::now_v7()),
            TitleOrigin::InputPurchase(Uuid::now_v7()),
            TitleOrigin::Freight(Uuid::now_v7()),
            TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
        ];

        assert_eq!(payment_month(&manual, date("2026-04-12")), None);
        for origin in origins {
            let title = Title::new(TitleDraft {
                company_id: kit.company_id,
                kind: TitleKind::Payable,
                partner_id: Some(kit.supplier),
                description: "Conta",
                category_id: kit.expense().id(),
                origin,
                installments: vec![InstallmentDraft {
                    due_on: date("2026-04-10"),
                    amount: 1_000,
                }],
            })
            .unwrap();
            assert_eq!(
                payment_month(&title, date("2026-04-12")),
                Some(PeriodTouch::month(kit.company_id, date("2026-04-01")))
            );
        }
    }

    #[tokio::test]
    async fn a_broker_is_paid_the_marked_commissions_and_the_reversal_frees_them() {
        use crate::application::usecases::commission::scenario::build;
        use crate::application::usecases::settlement::remove::{
            RemoveSettlementRequest, RemoveSettlementUseCase,
        };

        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let scenario = build(&kit).await;
        let brokerage = scenario.dated.id();
        let title = kit.broker_payable(brokerage).unwrap();
        let newest = kit
            .commissions()
            .into_iter()
            .filter(|commission| commission.brokerage_id() == brokerage)
            .max_by_key(|commission| commission.earned_on())
            .unwrap();
        let pay = async |part: i64, amount: i64| {
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .with_commissions(vec![(newest.id(), part)])
                .handle(&kit.owner(), request(title.id(), account.id(), amount))
                .await
        };
        let marks = async || {
            kit.repositories
                .commissions
                .paid_marks(kit.company_id, &[brokerage])
                .await
                .unwrap()
        };

        assert!(pay(1_000, 900).await.is_err());
        assert!(pay(4_001, 4_001).await.is_err());
        let settlement = pay(1_000, 1_000).await.unwrap().data;
        assert_eq!(marks().await.len(), 1);
        assert!(pay(3_001, 3_001).await.is_err());

        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
        assert!(marks().await.is_empty());
    }

    #[tokio::test]
    async fn a_reason_is_audited_for_who_reads_the_title() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .with_adjustment_reason(Some("Peso do comprador".to_string()))
            .handle(
                &kit.member(&["settlement:create"]),
                request(title.id(), account.id(), 400),
            )
            .await
            .unwrap();

        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.read_permission.as_deref(), Some("title:read"));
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
                    reason: "Lançada em duplicidade.".to_string(),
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
    async fn a_payment_is_dated_today_at_the_latest() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let on = |settled_on| RegisterSettlementRequest {
            settled_on,
            ..request(title.id(), account.id(), 400)
        };

        match usecase
            .handle(&kit.owner(), on(today() + Duration::days(1)))
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "settled_on");
                assert_eq!(message, AFTER_TODAY);
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
        assert_eq!(kit.store.commits(), 0);
        assert!(usecase.handle(&kit.owner(), on(today())).await.is_ok());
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
    async fn the_audit_names_the_partner_of_the_title_and_marks_only_the_reason_as_personal() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(title.id(), account.id(), 400))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.personal_fields, ["/settlement/adjustment_reason"]);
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

    #[tokio::test]
    async fn paying_a_bill_with_a_long_description_makes_an_entry_with_all_of_it() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let long = "ã".repeat(10_000);
        title.describe(&long).unwrap();
        kit.store_title(&title);

        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(title.id(), account.id(), 400))
            .await
            .unwrap();

        assert_eq!(kit.store.state().transactions[0].description(), long);
    }
}

//! Use-case tests of the inter-company payment (ADR 0025 S1-B), on the fakes. The router and
//! Postgres tests are in `infra/http/intercompany_tests.rs`.
use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{Duration, NaiveDate};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::register::{RegisterIntercompanyPaymentRequest, RegisterIntercompanyPaymentUseCase};
use super::remove::{RemoveIntercompanyPaymentRequest, RemoveIntercompanyPaymentUseCase};
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::repositories::fakes::FakeFinance;
use crate::application::usecases::fixtures::repositories;
use crate::application::usecases::reversal::BILL_UNDONE;
use crate::application::usecases::sharing::Sharing;
use crate::application::usecases::sharing::register_link::{
    RegisterSharingLinkRequest, RegisterSharingLinkUseCase,
};
use crate::application::usecases::sharing::register_offer::{
    RegisterAccountOfferRequest, RegisterAccountOfferUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::{Category, CategoryRecord};
use crate::enterprise::entities::intercompany_payment::PaymentSide;
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

struct Kit {
    store: Arc<FakeFinance>,
    owners: Arc<FakeOwnerDirectory>,
    sharing: Sharing,
    grain: Uuid,
    farm: Uuid,
    owner: Uuid,
    card: Uuid,
}

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

impl Kit {
    async fn new() -> Self {
        let store = Arc::new(FakeFinance::default());
        let owners = Arc::new(FakeOwnerDirectory::default());
        let (grain, farm, owner) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        owners.company(grain, "Cerealista Pioneiro");
        owners.company(farm, "Fazenda São Carlos");
        owners.own(grain, owner);
        owners.own(farm, owner);
        let sharing = Sharing {
            repositories: repositories(&store),
            owners: owners.clone(),
            credit_offered: false,
        };
        let card = Account::new(
            farm,
            "Cartão SCVC",
            AccountKind::Card,
            None,
            0,
            date("2026-11-10"),
        )
        .unwrap();
        store.seed(|state| state.accounts.push(card.clone()));
        let kit = Self {
            store,
            owners,
            sharing,
            grain,
            farm,
            owner,
            card: card.id(),
        };
        let link = RegisterSharingLinkUseCase::new(kit.sharing.clone())
            .handle(
                &kit.owner_in(grain),
                RegisterSharingLinkRequest { company_id: farm },
            )
            .await
            .unwrap();
        RegisterAccountOfferUseCase::new(kit.sharing.clone())
            .handle(
                &kit.owner_in(farm),
                RegisterAccountOfferRequest {
                    link_id: link.id,
                    account_id: card.id(),
                },
            )
            .await
            .unwrap();
        kit
    }

    fn owner_in(&self, company_id: Uuid) -> Actor {
        Actor::user(None, self.owner, company_id, true, BTreeSet::new())
    }

    fn member_in(&self, company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    fn title(&self, company_id: Uuid, kind: TitleKind) -> Title {
        let category = Category::new(
            company_id,
            "Peças",
            match kind {
                TitleKind::Payable => CategoryKind::Expense,
                TitleKind::Receivable => CategoryKind::Income,
            },
        )
        .unwrap();
        let title = Title::new(TitleDraft {
            company_id,
            kind,
            partner_id: (kind == TitleKind::Receivable).then(Uuid::now_v7),
            description: "Peças do secador",
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date("2026-11-20"),
                amount: 1_000,
            }],
        })
        .unwrap();
        self.store.seed(|state| {
            state.categories.push(category.clone());
            state.titles.push(title.clone());
        });
        title
    }

    fn request(&self, title_id: Uuid, account_id: Uuid) -> RegisterIntercompanyPaymentRequest {
        RegisterIntercompanyPaymentRequest {
            retry: None,
            installments: None,
            title_id,
            installment_number: 1,
            account_id,
            amount: 1_000,
            interest: 50,
            discount: 20,
            settled_on: date("2026-11-11"),
            version: None,
        }
    }

    async fn register(
        &self,
        actor: &Actor,
        request: RegisterIntercompanyPaymentRequest,
    ) -> Result<
        crate::application::repositories::traits::sharing_repository::PaymentView,
        UseCaseError,
    > {
        RegisterIntercompanyPaymentUseCase::new(self.sharing.clone())
            .handle(actor, request)
            .await
            .map(|response| response.data)
    }
}

fn rule_code(result: &Result<impl std::fmt::Debug, UseCaseError>) -> &str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        Err(UseCaseError::NotFound(_)) => "404",
        Err(UseCaseError::Forbidden(_)) => "403",
        Err(UseCaseError::Repository(_)) => "409",
        _ => "other",
    }
}

#[tokio::test]
async fn the_payment_writes_both_companies_and_audits_each_with_its_own_ids() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);

    let view = kit
        .register(
            &kit.member_in(kit.grain, &["settlement:create", "shared_account:use"]),
            kit.request(title.id(), kit.card),
        )
        .await
        .unwrap();

    assert_eq!(view.side, PaymentSide::Expense);
    assert_eq!(view.other_company_name, "Fazenda São Carlos");
    assert_eq!(view.net, 1_030);
    let state = kit.store.state();
    let out = state
        .transactions
        .iter()
        .find(|transaction| transaction.company_id() == kit.farm)
        .unwrap();
    assert_eq!(out.amount(), 1_030);
    let debts: Vec<(Uuid, TitleKind, Option<Uuid>)> = state
        .titles
        .iter()
        .filter(|title| title.origin().is_intercompany())
        .map(|title| (title.company_id(), title.kind(), title.partner_id()))
        .collect();
    assert_eq!(
        debts,
        [
            (kit.farm, TitleKind::Receivable, None),
            (kit.grain, TitleKind::Payable, None)
        ]
    );
    let copies: Vec<Option<Uuid>> = state
        .actions
        .iter()
        .filter(|action| action.action == "finance.intercompany_payment.create")
        .map(|action| action.company_id)
        .collect();
    assert_eq!(copies, [Some(kit.grain), Some(kit.farm)]);
}

#[tokio::test]
async fn the_bill_of_an_undone_operation_is_not_paid_with_another_companys_account() {
    let kit = Kit::new().await;
    let mut purchase = Purchase::new(PurchaseDraft {
        company_id: kit.grain,
        producer_id: Uuid::now_v7(),
        product_id: Uuid::now_v7(),
        quantity: 600_000,
        purchased_on: date("2026-11-10"),
        purchased_at: None,
        harvest_id: None,
    })
    .unwrap();
    purchase.undo(true, None);
    let mut bill = Title::new(TitleDraft {
        company_id: kit.grain,
        kind: TitleKind::Payable,
        partner_id: Some(purchase.producer_id()),
        description: "Compra de soja",
        category_id: kit.title(kit.grain, TitleKind::Payable).category_id(),
        origin: TitleOrigin::Purchase(purchase.id()),
        installments: vec![InstallmentDraft {
            due_on: date("2026-11-20"),
            amount: 1_000,
        }],
    })
    .unwrap();
    bill.settle(1, 400).unwrap();
    kit.store.seed(|state| {
        state.undone_left_zero = true;
        state.purchases.push(purchase);
        state.titles.push(bill.clone());
    });
    let request = RegisterIntercompanyPaymentRequest {
        amount: 100,
        ..kit.request(bill.id(), kit.card)
    };

    let refused = kit.register(&kit.owner_in(kit.grain), request).await;

    assert_eq!(rule_code(&refused), "settlement_exceeds_installment");
    match refused {
        Err(UseCaseError::Domain(DomainError::Rule { message, .. })) => {
            assert_eq!(message, BILL_UNDONE);
        }
        other => panic!("expected a rule, got {other:?}"),
    }
    assert!(kit.store.state().transactions.is_empty());
}

#[tokio::test]
async fn the_description_of_a_payment_is_read_in_both_audits_only_by_who_reads_the_title() {
    let kit = Kit::new().await;
    let parts = kit.title(kit.grain, TitleKind::Payable);
    let salary = kit.title(kit.grain, TitleKind::Payable);
    kit.store.seed(|state| {
        let category = state
            .categories
            .iter_mut()
            .find(|category| category.id() == salary.category_id())
            .unwrap();
        *category = Category::restore(CategoryRecord {
            id: salary.category_id(),
            company_id: kit.grain,
            name: "Folha".to_string(),
            kind: CategoryKind::Expense,
            system_key: None,
            is_payroll: true,
            created_at: salary.created_at(),
            deleted_at: None,
        })
        .unwrap();
    });

    for (title, readers) in [(parts, "title:read"), (salary, "payroll:read")] {
        kit.store.seed(|state| state.actions.clear());
        let owner = kit.owner_in(kit.grain);
        let view = kit
            .register(&owner, kit.request(title.id(), kit.card))
            .await
            .unwrap();
        RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone())
            .handle(
                &owner,
                RemoveIntercompanyPaymentRequest {
                    id: view.id,
                    reason: "Paguei a conta errada.".to_string(),
                },
            )
            .await
            .unwrap();

        let state = kit.store.state();
        for (name, personal) in [
            ("finance.intercompany_payment.create", "/description"),
            ("finance.intercompany_payment.remove", "/reversal_reason"),
        ] {
            let copies: Vec<_> = state
                .actions
                .iter()
                .filter(|action| action.action == name)
                .collect();
            assert_eq!(copies.len(), 2);
            for copy in copies {
                assert_eq!(copy.read_permission.as_deref(), Some(readers));
                assert!(copy.personal_fields.contains(&personal.to_string()));
            }
        }
    }
}

#[tokio::test]
async fn the_refusals_come_in_the_bound_order_and_write_nothing() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let receivable = kit.title(kit.grain, TitleKind::Receivable);
    let payer = kit.member_in(kit.grain, &["settlement:create", "shared_account:use"]);
    let commits = kit.store.commits();

    let forged = kit.request(Uuid::now_v7(), Uuid::now_v7());
    assert_eq!(
        rule_code(
            &kit.register(&kit.member_in(kit.grain, &["settlement:create"]), forged)
                .await
        ),
        "403"
    );
    assert_eq!(
        rule_code(
            &kit.register(&payer, kit.request(Uuid::now_v7(), Uuid::now_v7()))
                .await
        ),
        "404"
    );
    assert_eq!(
        rule_code(
            &kit.register(&payer, kit.request(receivable.id(), Uuid::now_v7()))
                .await
        ),
        "intercompany_payable_only"
    );
    assert_eq!(
        rule_code(
            &kit.register(&payer, kit.request(title.id(), Uuid::now_v7()))
                .await
        ),
        "404"
    );
    let before_opening = RegisterIntercompanyPaymentRequest {
        settled_on: date("2026-11-09"),
        amount: 5_000,
        version: Some(9),
        ..kit.request(title.id(), kit.card)
    };
    kit.owners.disown(kit.farm, kit.owner);
    assert_eq!(
        rule_code(&kit.register(&payer, before_opening).await),
        "account_not_offered"
    );
    kit.owners.own(kit.farm, kit.owner);
    let before_opening = RegisterIntercompanyPaymentRequest {
        settled_on: date("2026-11-09"),
        amount: 5_000,
        version: Some(9),
        ..kit.request(title.id(), kit.card)
    };
    assert_eq!(
        rule_code(&kit.register(&payer, before_opening).await),
        "409",
        "Delta 10: the version before the opening date"
    );
    let before_opening = RegisterIntercompanyPaymentRequest {
        settled_on: date("2026-11-09"),
        amount: 5_000,
        ..kit.request(title.id(), kit.card)
    };
    assert_eq!(
        rule_code(&kit.register(&payer, before_opening).await),
        "settlement_exceeds_installment",
        "Delta 10: the installment before the opening date"
    );
    let before_opening = RegisterIntercompanyPaymentRequest {
        settled_on: date("2026-11-09"),
        ..kit.request(title.id(), kit.card)
    };
    assert_eq!(
        rule_code(&kit.register(&payer, before_opening).await),
        "settled_on",
        "Delta 10: the opening date last"
    );
    let stale = RegisterIntercompanyPaymentRequest {
        amount: 5_000,
        version: Some(9),
        ..kit.request(title.id(), kit.card)
    };
    assert_eq!(rule_code(&kit.register(&payer, stale).await), "409");
    let too_much = RegisterIntercompanyPaymentRequest {
        amount: 5_000,
        ..kit.request(title.id(), kit.card)
    };
    assert_eq!(
        rule_code(&kit.register(&payer, too_much).await),
        "settlement_exceeds_installment"
    );
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn a_payment_is_never_after_today_and_its_reversal_keeps_the_reason_in_both_companies() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let owner = kit.owner_in(kit.grain);
    let tomorrow = RegisterIntercompanyPaymentRequest {
        settled_on: today() + Duration::days(1),
        ..kit.request(title.id(), kit.card)
    };
    assert_eq!(
        rule_code(&kit.register(&owner, tomorrow).await),
        "settled_on"
    );
    let view = kit
        .register(&owner, kit.request(title.id(), kit.card))
        .await
        .unwrap();
    let remove = RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone());
    let because = |reason: &str| RemoveIntercompanyPaymentRequest {
        id: view.id,
        reason: reason.to_string(),
    };

    let blank = remove.handle(&owner, because(" ")).await;
    assert_eq!(rule_code(&blank), "reason");
    remove
        .handle(&owner, because("Pago pela conta errada."))
        .await
        .unwrap();

    let state = kit.store.state();
    assert_eq!(
        state.settlements[0].reversal_reason(),
        Some("Pago pela conta errada.")
    );
    assert!(state.transactions.iter().any(|entry| {
        entry.is_removed() && entry.reversal_reason() == Some("Pago pela conta errada.")
    }));
    let copies: Vec<_> = state
        .actions
        .iter()
        .filter(|action| action.action == "finance.intercompany_payment.remove")
        .collect();
    assert_eq!(copies.len(), 2);
    for copy in copies {
        assert_eq!(
            copy.after.as_ref().unwrap()["reversal_reason"],
            "Pago pela conta errada."
        );
        assert!(
            copy.personal_fields
                .contains(&"/reversal_reason".to_string())
        );
    }
}

#[tokio::test]
async fn an_owner_of_a_reverses_without_a_shared_owner_and_b_does_not() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let view = kit
        .register(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
        .await
        .unwrap();
    kit.owners.disown(kit.farm, kit.owner);
    let remove = RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone());
    let request = || RemoveIntercompanyPaymentRequest {
        id: view.id,
        reason: "Lançada em duplicidade.".to_string(),
    };

    let from_b = remove
        .handle(
            &kit.member_in(kit.grain, &["settlement:delete", "shared_account:use"]),
            request(),
        )
        .await;
    assert_eq!(rule_code(&from_b), "account_not_offered");
    let member_of_a = remove
        .handle(
            &kit.member_in(kit.farm, &["settlement:delete", "shared_account:use"]),
            request(),
        )
        .await;
    assert_eq!(rule_code(&member_of_a), "403");

    remove
        .handle(&kit.owner_in(kit.farm), request())
        .await
        .unwrap();

    let state = kit.store.state();
    assert!(state.intercompany_payments[0].is_reversed());
    assert!(
        state
            .titles
            .iter()
            .filter(|title| title.origin().is_intercompany())
            .all(Title::is_removed)
    );
    assert_eq!(
        state
            .titles
            .iter()
            .find(|stored| stored.id() == title.id())
            .unwrap()
            .settled(),
        0
    );
    let sides: Vec<&str> = state
        .actions
        .iter()
        .filter(|action| action.action == "finance.intercompany_payment.remove")
        .map(|action| {
            action.after.as_ref().unwrap()["side"]
                .as_str()
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(sides, ["account", "account"]);
}

#[tokio::test]
async fn a_paying_company_without_a_name_is_an_internal_error_and_writes_nothing() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let commits = kit.store.commits();
    kit.owners.forget_name(kit.grain);

    let result = kit
        .register(
            &kit.member_in(kit.grain, &["settlement:create", "shared_account:use"]),
            kit.request(title.id(), kit.card),
        )
        .await;

    assert!(
        matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Unexpected(_)
            ))
        ),
        "{result:?}"
    );
    assert_eq!(kit.store.commits(), commits);
    assert!(kit.store.state().transactions.is_empty());
}

fn period_closed(
    result: &Result<impl std::fmt::Debug, UseCaseError>,
) -> Option<(String, shared_kernel::PeriodScope, NaiveDate, Option<Uuid>)> {
    match result {
        Err(UseCaseError::PeriodClosed {
            message,
            scope,
            month,
            account_id,
        }) => Some((message.clone(), *scope, *month, *account_id)),
        _ => None,
    }
}

const CLOSED_TEXT: &str = "O mês 11/2026 está fechado na empresa Fazenda São Carlos. Lançamentos entre empresas precisam do mês aberto nas duas.";

#[tokio::test]
async fn a_payment_on_a_locked_date_of_the_offered_account_names_the_account_company() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    kit.store
        .close_period(kit.farm, kit.card, date("2026-11-01"));
    let commits = kit.store.commits();

    let refused = kit
        .register(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
        .await;

    let (message, scope, month, account_id) = period_closed(&refused).unwrap();
    assert_eq!(message, CLOSED_TEXT);
    assert!(!message.contains("Cartão SCVC"));
    assert_eq!(
        (scope, month, account_id),
        (
            shared_kernel::PeriodScope::Intercompany,
            date("2026-11-01"),
            None
        )
    );
    assert_eq!(kit.store.commits(), commits);
    assert!(kit.store.state().intercompany_payments.is_empty());
}

#[tokio::test]
async fn a_payment_after_the_offered_account_s_last_closed_month_passes() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    kit.store
        .close_period(kit.farm, kit.card, date("2026-10-01"));

    kit.register(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
        .await
        .unwrap();

    assert_eq!(kit.store.state().intercompany_payments.len(), 1);
}

#[tokio::test]
async fn every_earlier_refusal_answers_before_the_closed_period() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    kit.store
        .close_period(kit.farm, kit.card, date("2026-11-01"));

    let forbidden = kit
        .register(
            &kit.member_in(kit.grain, &["settlement:create"]),
            kit.request(title.id(), kit.card),
        )
        .await;
    let missing = kit
        .register(
            &kit.owner_in(kit.grain),
            kit.request(Uuid::now_v7(), kit.card),
        )
        .await;
    let stale = kit
        .register(
            &kit.owner_in(kit.grain),
            RegisterIntercompanyPaymentRequest {
                version: Some(title.version() + 7),
                ..kit.request(title.id(), kit.card)
            },
        )
        .await;
    kit.owners.disown(kit.farm, kit.owner);
    let unshared = kit
        .register(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
        .await;

    assert_eq!(rule_code(&forbidden), "403");
    assert_eq!(rule_code(&missing), "404");
    assert!(period_closed(&stale).is_none(), "{stale:?}");
    assert_eq!(rule_code(&unshared), "account_not_offered");
}

#[tokio::test]
async fn a_payment_made_before_a_reimbursement_mark_is_not_reversed_by_either_side() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let in_part = RegisterIntercompanyPaymentRequest {
        amount: 400,
        ..kit.request(title.id(), kit.card)
    };
    let view = kit
        .register(&kit.owner_in(kit.grain), in_part)
        .await
        .unwrap();
    kit.store.seed(|state| {
        state
            .titles
            .iter_mut()
            .find(|stored| stored.id() == title.id())
            .unwrap()
            .reimburse(1, Uuid::now_v7(), date("2026-11-11"))
            .unwrap();
    });

    for (company, side) in [
        (kit.grain, "na sua empresa"),
        (kit.farm, "na outra empresa"),
    ] {
        let refused = RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone())
            .handle(
                &kit.owner_in(company),
                RemoveIntercompanyPaymentRequest {
                    id: view.id,
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await;
        assert_eq!(rule_code(&refused), "installment_marked_for_reimbursement");
        let Err(UseCaseError::Domain(DomainError::Rule { message, .. })) = refused else {
            panic!("refused by another rule");
        };
        assert_eq!(
            message,
            format!(
                "Esta parcela está marcada para reembolso {side}. Desfaça a marca antes de estornar."
            )
        );
    }
    assert!(!kit.store.state().intercompany_payments[0].is_reversed());
}

#[tokio::test]
async fn a_reversal_on_a_locked_date_is_refused_and_keeps_the_payment() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let view = kit
        .register(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
        .await
        .unwrap();
    kit.store
        .close_period(kit.farm, kit.card, date("2026-11-01"));

    let refused = RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone())
        .handle(
            &kit.owner_in(kit.farm),
            RemoveIntercompanyPaymentRequest {
                id: view.id,
                reason: "Lançada em duplicidade.".to_string(),
            },
        )
        .await;

    assert_eq!(period_closed(&refused).unwrap().0, CLOSED_TEXT);
    assert!(!kit.store.state().intercompany_payments[0].is_reversed());
}

struct ClosingUnitOfWork {
    store: Arc<FakeFinance>,
    close: (Uuid, Uuid, NaiveDate),
}

#[async_trait::async_trait]
impl crate::application::repositories::traits::unit_of_work::UnitOfWork for ClosingUnitOfWork {
    async fn commit(
        &self,
        changes: crate::application::repositories::traits::unit_of_work::Changes,
    ) -> Result<bool, shared_kernel::RepositoryError> {
        let (company_id, account_id, month) = self.close;
        self.store.close_period(company_id, account_id, month);
        crate::application::repositories::traits::unit_of_work::UnitOfWork::commit(
            self.store.as_ref(),
            changes,
        )
        .await
    }
}

#[tokio::test]
async fn a_close_committed_after_the_pre_check_reads_the_same_text_from_the_flow() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let mut sharing = kit.sharing.clone();
    sharing.repositories.unit_of_work = Arc::new(ClosingUnitOfWork {
        store: kit.store.clone(),
        close: (kit.farm, kit.card, date("2026-11-01")),
    });

    let refused = RegisterIntercompanyPaymentUseCase::new(sharing)
        .handle(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
        .await;

    let (message, scope, month, account_id) = period_closed(&refused).unwrap();
    assert_eq!(message, CLOSED_TEXT);
    assert_eq!(
        (scope, month, account_id),
        (
            shared_kernel::PeriodScope::Intercompany,
            date("2026-11-01"),
            None
        )
    );
    assert!(kit.store.state().intercompany_payments.is_empty());
}

#[tokio::test]
async fn a_month_closed_in_either_company_refuses_the_payment_and_its_reversal() {
    for of_expense in [true, false] {
        let kit = Kit::new().await;
        let (closed, name) = if of_expense {
            (kit.grain, "Cerealista Pioneiro")
        } else {
            (kit.farm, "Fazenda São Carlos")
        };
        let paid = kit.title(kit.grain, TitleKind::Payable);
        let view = kit
            .register(&kit.owner_in(kit.grain), kit.request(paid.id(), kit.card))
            .await
            .unwrap();
        let title = kit.title(kit.grain, TitleKind::Payable);
        kit.store.close_month(closed, date("2026-11-01"));
        let commits = kit.store.commits();
        let reverse = async |company: Uuid| {
            RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone())
                .handle(
                    &kit.owner_in(company),
                    RemoveIntercompanyPaymentRequest {
                        id: view.id,
                        reason: "Lançada em duplicidade.".to_string(),
                    },
                )
                .await
        };

        let answers = [
            kit.register(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
                .await
                .map(|_| ()),
            reverse(kit.grain).await,
            reverse(kit.farm).await,
        ];

        for refused in answers {
            let (message, scope, month, account_id) = period_closed(&refused).unwrap();
            assert_eq!(
                message,
                format!(
                    "O mês 11/2026 está fechado na empresa {name}. Lançamentos entre empresas precisam do mês aberto nas duas."
                )
            );
            assert_eq!(
                (scope, month, account_id),
                (
                    shared_kernel::PeriodScope::Intercompany,
                    date("2026-11-01"),
                    None
                )
            );
        }
        assert_eq!(kit.store.commits(), commits);
        assert_eq!(kit.store.state().intercompany_payments.len(), 1);
        assert!(!kit.store.state().intercompany_payments[0].is_reversed());
    }
}

#[tokio::test]
async fn another_month_closed_in_both_companies_leaves_the_payment_free() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    for company in [kit.grain, kit.farm] {
        kit.store.close_month(company, date("2026-10-01"));
    }

    kit.register(&kit.owner_in(kit.grain), kit.request(title.id(), kit.card))
        .await
        .unwrap();

    assert_eq!(kit.store.state().intercompany_payments.len(), 1);
}

#[tokio::test]
async fn neither_side_reverses_the_payment_of_a_purchase_without_the_proof() {
    let kit = Kit::new().await;
    let title = kit.title(kit.grain, TitleKind::Payable);
    let purchase = Title::new(TitleDraft {
        company_id: kit.grain,
        kind: TitleKind::Payable,
        partner_id: Some(Uuid::now_v7()),
        description: "Compra de soja",
        category_id: title.category_id(),
        origin: TitleOrigin::Purchase(Uuid::now_v7()),
        installments: vec![InstallmentDraft {
            due_on: date("2026-11-20"),
            amount: 1_000,
        }],
    })
    .unwrap();
    kit.store.seed(|state| state.titles.push(purchase.clone()));
    let view = kit
        .register(
            &kit.owner_in(kit.grain),
            kit.request(purchase.id(), kit.card),
        )
        .await
        .unwrap();

    for company in [kit.grain, kit.farm] {
        let refused = RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone())
            .asking_refund_proof()
            .handle(
                &kit.owner_in(company),
                RemoveIntercompanyPaymentRequest {
                    id: view.id,
                    reason: "Compra desfeita.".to_string(),
                },
            )
            .await;
        assert_eq!(rule_code(&refused), "refund_proof_required");
        let Err(UseCaseError::Domain(DomainError::Rule { message, .. })) = refused else {
            panic!("refused by another rule");
        };
        assert_eq!(
            message.contains("na companhia Cerealista Pioneiro"),
            company == kit.farm
        );
    }
    assert!(!kit.store.state().intercompany_payments[0].is_reversed());
}

#[tokio::test]
async fn either_side_states_what_happened_and_both_audits_tell_it() {
    for (account_side, wrong_data) in [(false, false), (true, false), (false, true), (true, true)] {
        let kit = Kit::new().await;
        let category = kit.title(kit.grain, TitleKind::Payable).category_id();
        let purchase = Title::new(TitleDraft {
            company_id: kit.grain,
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Compra de soja",
            category_id: category,
            origin: TitleOrigin::Purchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-11-20"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store.seed(|state| state.titles.push(purchase.clone()));
        let view = kit
            .register(
                &kit.owner_in(kit.grain),
                kit.request(purchase.id(), kit.card),
            )
            .await
            .unwrap();
        let company = if account_side { kit.farm } else { kit.grain };
        let reverse = async |reason: &str| {
            RemoveIntercompanyPaymentUseCase::new(kit.sharing.clone())
                .asking_refund_proof()
                .stating_no_money_moved(!wrong_data)
                .stating_wrong_data(wrong_data)
                .handle(
                    &kit.owner_in(company),
                    RemoveIntercompanyPaymentRequest {
                        id: view.id,
                        reason: reason.to_string(),
                    },
                )
                .await
        };

        assert_eq!(rule_code(&reverse("engano").await), "reason");
        assert!(!kit.store.state().intercompany_payments[0].is_reversed());
        reverse("Digitei na compra errada.").await.unwrap();

        let state = kit.store.state();
        assert!(state.intercompany_payments[0].is_reversed());
        assert!(
            state.settlements[0].is_removed()
                && state.settlements[0].no_money_moved() != wrong_data
        );
        let (told, name, key) = if wrong_data {
            (
                "O pagamento existe e foi lançado com dado errado: Digitei na compra errada.",
                "finance.intercompany_payment.remove_wrong_data",
                "wrong_data",
            )
        } else {
            (
                "Digitado por engano, nenhum dinheiro saiu nem entrou: Digitei na compra errada.",
                "finance.intercompany_payment.remove",
                "no_money_moved",
            )
        };
        assert!(
            state
                .transactions
                .iter()
                .any(|entry| entry.is_removed() && entry.reversal_reason() == Some(told))
        );
        let copies: Vec<_> = state
            .actions
            .iter()
            .filter(|action| action.action == name)
            .map(|action| action.after.as_ref().unwrap()[key].clone())
            .collect();
        assert_eq!(copies, [true, true]);
    }
}

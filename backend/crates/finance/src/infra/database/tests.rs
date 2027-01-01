use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::title_repository::{
    TitleFilter, TitlePage, TitleStatusFilter,
};
use crate::application::repositories::traits::unit_of_work::{Changes, SettingsChange, Stored};
use crate::application::usecases::account::remove::{RemoveAccountRequest, RemoveAccountUseCase};
use crate::application::usecases::category::remove::{
    RemoveCategoryRequest, RemoveCategoryUseCase,
};
use crate::application::usecases::fixation::register::{
    RegisterFixationRequest, RegisterFixationUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::title::InstallmentInput;
use crate::application::usecases::title::register::{RegisterTitleRequest, RegisterTitleUseCase};
use crate::application::usecases::{Ports, Repositories, ensure_categories, system_category_of};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

const ROUNDS: usize = 12;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        }
    }

    fn company_id(&self) -> Uuid {
        self.kit.company_id
    }

    fn owner(&self) -> Actor {
        self.kit.owner()
    }

    fn ports(&self) -> Ports {
        self.kit.ports.clone()
    }

    fn audited(&self, entity_id: Uuid) -> Changes {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            entity_id,
        ))
    }

    async fn save(&self, changes: Changes) {
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
    }

    async fn categories(&self) -> Vec<Category> {
        let defaults = Category::defaults(self.company_id()).unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "company",
            self.company_id(),
        );
        self.repositories
            .categories
            .ensure_defaults(self.company_id(), &defaults, &action)
            .await
            .unwrap();
        defaults
    }

    async fn account(&self, name: &str, opening_balance: i64) -> Account {
        let account = Account::new(
            self.company_id(),
            name,
            AccountKind::Cash,
            None,
            opening_balance,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = self.audited(account.id());
        changes.accounts.push(Stored::New(account.clone()));
        self.save(changes).await;
        account
    }

    fn title(&self, kind: TitleKind, category: &Category, installments: &[(&str, i64)]) -> Title {
        Title::new(TitleDraft {
            company_id: self.company_id(),
            kind,
            partner_id: Some(self.kit.supplier),
            description: "Conta",
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: installments
                .iter()
                .map(|(due_on, amount)| InstallmentDraft {
                    due_on: date(due_on),
                    amount: *amount,
                })
                .collect(),
        })
        .unwrap()
    }

    async fn save_title(&self, title: &Title) {
        let mut changes = self.audited(title.id());
        changes.titles.push(Stored::New(title.clone()));
        self.save(changes).await;
    }

    fn sale_contract(&self, sacks_count: i64) -> Contract {
        Contract::new(
            self.company_id(),
            ContractTerms {
                kind: ContractKind::Sale,
                partner_id: self.kit.buyer,
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
                quantity: Some(sacks(sacks_count)),
                agreed_value: None,
                pricing: Pricing::ToBeFixed,
                premium: None,
                payment_modality: PaymentModality::OnFixation,
                payment_term_days: Some(0),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap()
    }

    async fn save_contract(&self, contract: &Contract) {
        let mut changes = self.audited(contract.id());
        changes.contracts.push(Stored::New(contract.clone()));
        self.save(changes).await;
    }

    async fn count(&self, sql: &'static str, id: Uuid) -> i64 {
        sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn is_conflict(result: &Result<impl Sized, UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    )
}

fn settlement(title_id: Uuid, account_id: Uuid, amount: i64) -> RegisterSettlementRequest {
    RegisterSettlementRequest {
        card_id: None,
        installments: None,
        retry: None,
        title_id,
        version: None,
        installment_number: 1,
        account_id,
        amount,
        interest: 0,
        discount: 0,
        settled_on: date("2026-04-12"),
    }
}

#[sqlx::test(migrations = false)]
async fn purging_a_title_removes_its_installments_and_settlements_without_orphans_every_time(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let account = pg.account("Caixa", 0).await;
    let register = RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports());
    let kept = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 3_000)]);
    pg.save_title(&kept).await;

    // Repeated rounds: the result must not depend on the order of the RI triggers.
    for _ in 0..ROUNDS {
        let purged = pg.title(
            TitleKind::Payable,
            &categories[4],
            &[("2026-04-10", 1_000), ("2026-05-10", 2_000)],
        );
        pg.save_title(&purged).await;
        register
            .handle(&pg.owner(), settlement(purged.id(), account.id(), 400))
            .await
            .unwrap();
        // A reversed settlement stays as a soft-deleted row; only live ones refuse the purge.
        sqlx::query("UPDATE finance.settlements SET deleted_at = now() WHERE title_id = $1")
            .bind(purged.id())
            .execute(&pool)
            .await
            .unwrap();

        let mut changes = pg.audited(purged.id());
        changes.purged_titles.push(purged.clone());
        pg.save(changes).await;

        for table in [
            "titles WHERE id",
            "installments WHERE title_id",
            "settlements WHERE title_id",
        ] {
            let sql: &'static str =
                Box::leak(format!("SELECT count(*) FROM finance.{table} = $1").into_boxed_str());
            assert_eq!(pg.count(sql, purged.id()).await, 0, "{table}");
        }
    }

    let installments = "SELECT count(*) FROM finance.installments WHERE title_id = $1";
    assert_eq!(pg.count(installments, kept.id()).await, 1);
    let orphans: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.installments i
         WHERE NOT EXISTS (SELECT 1 FROM finance.titles t WHERE t.id = i.title_id)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(orphans, 0);
}

#[sqlx::test(migrations = false)]
async fn two_settlements_racing_on_one_title_never_lose_an_update(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let account = pg.account("Caixa", 0).await;
    let usecase = RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports());
    let owner = pg.owner();

    for _ in 0..ROUNDS {
        let title = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 1_000)]);
        pg.save_title(&title).await;

        let (first, second) = tokio::join!(
            usecase.handle(&owner, settlement(title.id(), account.id(), 400)),
            usecase.handle(&owner, settlement(title.id(), account.id(), 400)),
        );

        let wins = [&first, &second]
            .iter()
            .filter(|result| result.is_ok())
            .count() as i64;
        assert!(wins >= 1);
        for result in [&first, &second] {
            assert!(result.is_ok() || is_conflict(result));
        }
        let settled: i64 = pg
            .count(
                "SELECT settled FROM finance.installments WHERE title_id = $1",
                title.id(),
            )
            .await;
        let settlements = pg
            .count(
                "SELECT count(*) FROM finance.settlements WHERE title_id = $1 AND deleted_at IS NULL",
                title.id(),
            )
            .await;
        let transactions = pg
            .count(
                "SELECT count(*) FROM finance.transactions t
                 JOIN finance.settlements s ON s.id = t.origin_id
                 WHERE s.title_id = $1",
                title.id(),
            )
            .await;
        assert_eq!(settled, 400 * wins);
        assert_eq!((settlements, transactions), (wins, wins));
    }
}

#[sqlx::test(migrations = false)]
async fn a_settlement_on_a_stale_title_writes_no_transaction_and_leaves_the_balance(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let account = pg.account("Caixa", 5_000).await;
    let title = pg.title(
        TitleKind::Receivable,
        &categories[10],
        &[("2026-04-10", 1_000)],
    );
    pg.save_title(&title).await;
    let usecase = RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports());
    usecase
        .handle(
            &pg.owner(),
            RegisterSettlementRequest {
                version: Some(0),
                ..settlement(title.id(), account.id(), 300)
            },
        )
        .await
        .unwrap();

    let stale = usecase
        .handle(
            &pg.owner(),
            RegisterSettlementRequest {
                version: Some(0),
                ..settlement(title.id(), account.id(), 300)
            },
        )
        .await;

    assert!(is_conflict(&stale));
    let view = pg
        .repositories
        .accounts
        .view(pg.company_id(), account.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.balance, 5_300);
}

#[sqlx::test(migrations = false)]
async fn removing_an_account_while_it_is_settled_never_leaves_a_live_transaction_in_a_removed_account(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let owner = pg.owner();
    let settle = RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports());
    let remove = RemoveAccountUseCase::new(pg.repositories.clone());

    for round in 0..ROUNDS {
        let account = pg.account(&format!("Conta {round}"), 0).await;
        let title = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 1_000)]);
        pg.save_title(&title).await;

        let (settled, removed) = tokio::join!(
            settle.handle(&owner, settlement(title.id(), account.id(), 400)),
            remove.handle(
                &owner,
                RemoveAccountRequest {
                    id: account.id(),
                    confirm_closed_months: false
                }
            ),
        );

        let removed_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::query_scalar("SELECT deleted_at FROM finance.accounts WHERE id = $1")
                .bind(account.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let live = pg
            .count(
                "SELECT count(*) FROM finance.transactions WHERE account_id = $1 AND deleted_at IS NULL",
                account.id(),
            )
            .await;
        assert!(
            removed_at.is_none() || live == 0,
            "round {round}: the account was removed with {live} live transaction(s); settled={:?} removed={:?}",
            settled.as_ref().map(|_| ()),
            removed.as_ref().map(|_| ()),
        );
        if settled.is_ok() {
            assert!(removed_at.is_none());
        }
    }
}

#[sqlx::test(migrations = false)]
async fn removing_a_category_while_a_title_is_registered_never_leaves_a_live_title_in_a_removed_category(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let owner = pg.owner();
    let register = RegisterTitleUseCase::new(pg.repositories.clone(), pg.ports());
    let remove = RemoveCategoryUseCase::new(pg.repositories.clone());
    pg.categories().await;

    for round in 0..ROUNDS {
        let category = Category::new(
            pg.company_id(),
            &format!("Categoria {round}"),
            crate::enterprise::value_objects::category_kind::CategoryKind::Expense,
        )
        .unwrap();
        let mut changes = pg.audited(category.id());
        changes.categories.push(Stored::New(category.clone()));
        pg.save(changes).await;

        let (registered, removed) = tokio::join!(
            register.handle(
                &owner,
                RegisterTitleRequest {
                    kind: "payable".to_string(),
                    partner_id: Some(pg.kit.supplier),
                    description: "Conta".to_string(),
                    category_id: category.id(),
                    installments: vec![InstallmentInput {
                        due_on: date("2026-04-10"),
                        amount: 1_000,
                    }],
                    planting_id: None,
                    machine_id: None,
                    retry: None,
                    purchase_request_id: None,
                    purchase_request_version: None,
                    confirm_duplicate: true,
                }
            ),
            remove.handle(&owner, RemoveCategoryRequest { id: category.id() }),
        );

        let removed_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::query_scalar("SELECT deleted_at FROM finance.categories WHERE id = $1")
                .bind(category.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let live = pg
            .count(
                "SELECT count(*) FROM finance.titles WHERE category_id = $1 AND deleted_at IS NULL",
                category.id(),
            )
            .await;
        assert!(
            removed_at.is_none() || live == 0,
            "round {round}: the category was removed while {live} live title(s) use it; registered={:?} removed={:?}",
            registered.as_ref().map(|_| ()),
            removed.as_ref().map(|_| ()),
        );
    }
}

#[sqlx::test(migrations = false)]
async fn fixations_racing_on_one_contract_never_pass_its_quantity(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.categories().await;
    let owner = pg.owner();
    let usecase = RegisterFixationUseCase::new(pg.repositories.clone(), pg.ports());

    for _ in 0..ROUNDS {
        let contract = pg.sale_contract(1_000);
        pg.save_contract(&contract).await;
        let request = || RegisterFixationRequest {
            retry: None,
            contract_id: contract.id(),
            quantity: sacks(600),
            price_per_sack: 13_000,
            fixed_on: date("2026-03-10"),
        };

        let (first, second) = tokio::join!(
            usecase.handle(&owner, request()),
            usecase.handle(&owner, request())
        );

        let fixed = pg
            .count(
                "SELECT COALESCE(SUM(quantity), 0)::bigint FROM finance.fixations WHERE contract_id = $1",
                contract.id(),
            )
            .await;
        assert!(
            fixed <= sacks(1_000),
            "fixed {fixed} grams of a 1000-sack contract"
        );
        assert_eq!(
            fixed,
            sacks(600) * [&first, &second].iter().filter(|r| r.is_ok()).count() as i64
        );
        for result in [&first, &second] {
            assert!(
                result.is_ok()
                    || is_conflict(result)
                    || matches!(
                        result,
                        Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                            code: "fixation_exceeds_contract",
                            ..
                        }))
                    )
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_fixation_a_sale_item_uses_is_never_deleted_by_the_database_guard(pool: PgPool) {
    use crate::enterprise::entities::sale::{Sale, SaleDraft};
    use shared_kernel::value_objects::MovementKind;

    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(1_000);
    pg.save_contract(&contract).await;
    let fixation = Fixation::new(
        pg.company_id(),
        contract.id(),
        sacks(100),
        13_000,
        date("2026-03-10"),
    )
    .unwrap();
    let mut sale = Sale::new(SaleDraft {
        company_id: pg.company_id(),
        movement_id: Uuid::now_v7(),
        movement_kind: MovementKind::Exit,
        ticket_id: None,
        buyer_id: Some(pg.kit.buyer),
        product_id: pg.kit.soybean.id,
        quantity: sacks(50),
        occurred_at: "2026-03-11T15:00:00Z".parse().unwrap(),
        harvest_id: Some(pg.kit.harvest.id),
    })
    .unwrap();
    sale.allocate_to_be_fixed(contract.id(), None).unwrap();
    sale.take_from_fixation(fixation.id(), 13_000, sacks(100))
        .unwrap();
    let mut changes = pg.audited(fixation.id());
    changes.fixations.push(fixation.clone());
    changes.sales.push(Stored::New(sale.clone()));
    pg.save(changes).await;

    let mut deletion = pg.audited(fixation.id());
    deletion.deleted_fixations.push(fixation.clone());
    let refused = pg.repositories.unit_of_work.commit(deletion).await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    assert_eq!(
        pg.count(
            "SELECT count(*) FROM finance.fixations WHERE id = $1",
            fixation.id()
        )
        .await,
        1
    );
    let item_fixation: Option<Uuid> =
        sqlx::query_scalar("SELECT fixation_id FROM finance.sale_items WHERE sale_id = $1")
            .bind(sale.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(item_fixation, Some(fixation.id()));
}

#[sqlx::test(migrations = false)]
async fn allocating_a_sale_and_removing_its_fixation_at_once_never_leaves_a_priced_item_without_receivable(
    pool: PgPool,
) {
    use crate::application::usecases::fixation::remove::{
        RemoveFixationRequest, RemoveFixationUseCase,
    };
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::enterprise::entities::sale::{Sale, SaleDraft};
    use shared_kernel::value_objects::MovementKind;

    let pg = Pg::new(&pool).await;
    pg.categories().await;
    let owner = pg.owner();
    let update = UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports());
    let remove = RemoveFixationUseCase::new(
        pg.repositories.clone(),
        pg.ports(),
        pg.kit.fiscal_notes.clone(),
    );

    for round in 0..ROUNDS {
        let contract = pg.sale_contract(1_000);
        pg.save_contract(&contract).await;
        let fixation = Fixation::new(
            pg.company_id(),
            contract.id(),
            sacks(100),
            13_000,
            date("2026-03-10"),
        )
        .unwrap();
        let sale = Sale::new(SaleDraft {
            company_id: pg.company_id(),
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(pg.kit.buyer),
            product_id: pg.kit.soybean.id,
            quantity: sacks(50),
            occurred_at: "2026-03-11T15:00:00Z".parse().unwrap(),
            harvest_id: Some(pg.kit.harvest.id),
        })
        .unwrap();
        let mut changes = pg.audited(fixation.id());
        changes.fixations.push(fixation.clone());
        changes.sales.push(Stored::New(sale.clone()));
        pg.save(changes).await;

        let (allocated, removed) = tokio::join!(
            update.handle(
                &owner,
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                }
            ),
            remove.handle(
                &owner,
                RemoveFixationRequest {
                    id: fixation.id(),
                    reason: None
                }
            ),
        );

        let exists = pg
            .count(
                "SELECT count(*) FROM finance.fixations WHERE id = $1",
                fixation.id(),
            )
            .await;
        let priced_items = pg
            .count(
                "SELECT count(*) FROM finance.sale_items WHERE sale_id = $1 AND price_per_sack IS NOT NULL",
                sale.id(),
            )
            .await;
        let linked_items: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.sale_items WHERE sale_id = $1 AND fixation_id = $2",
        )
        .bind(sale.id())
        .bind(fixation.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        let receivables = pg
            .count(
                "SELECT count(*) FROM finance.titles WHERE origin = 'fixation' AND origin_id = $1 AND deleted_at IS NULL",
                fixation.id(),
            )
            .await;
        assert!(
            priced_items == linked_items,
            "round {round}: a priced item lost its fixation (allocated={:?}, removed={:?})",
            allocated.as_ref().map(|_| ()),
            removed.as_ref().map(|_| ()),
        );
        assert!(
            priced_items == 0 || receivables > 0,
            "round {round}: item without receivable"
        );
        assert!(
            priced_items == 0 || exists == 1,
            "round {round}: priced by a deleted fixation"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_commit_that_fails_at_the_end_leaves_no_row_no_inbox_entry_and_no_outbox_event(
    pool: PgPool,
) {
    use crate::application::usecases::fixtures::inbox;
    use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
    use shared_kernel::events::{EventEnvelope, PurchaseRegistered};

    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let mut account = pg.account("Caixa", 0).await;
    account.remove();
    let mut removal = pg.audited(account.id());
    removal.accounts.push(Stored::Changed(account.clone()));
    pg.save(removal).await;
    let outbox_before: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let contract = pg.sale_contract(10);
    let title = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 100)]);
    let entry = inbox("finance.test");
    let mut changes = pg.audited(contract.id());
    changes.inbox = Some(entry);
    changes.contracts.push(Stored::New(contract.clone()));
    changes.titles.push(Stored::New(title.clone()));
    changes.events.push(EventEnvelope::new(
        &pg.owner(),
        &PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id: pg.company_id(),
            producer_id: pg.kit.producer,
            product_id: pg.kit.soybean.id,
            harvest_id: None,
            quantity: 1,
            occurred_at: chrono::Utc::now(),
            fiscal_invoice_id: None,
        },
    ));
    changes.transactions.push(Stored::New(
        Transaction::new(TransactionDraft {
            company_id: pg.company_id(),
            account_id: account.id(),
            direction: CashDirection::Out,
            amount: 1,
            occurred_on: date("2026-03-10"),
            description: "Luz",
            origin: TransactionOrigin::Manual(categories[4].id()),
        })
        .unwrap(),
    ));

    let result = pg.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    assert_eq!(
        pg.count(
            "SELECT count(*) FROM finance.contracts WHERE id = $1",
            contract.id()
        )
        .await,
        0
    );
    assert_eq!(
        pg.count(
            "SELECT count(*) FROM finance.titles WHERE id = $1",
            title.id()
        )
        .await,
        0
    );
    assert_eq!(
        pg.count(
            "SELECT count(*) FROM finance.inbox WHERE event_id = $1",
            entry.event_id
        )
        .await,
        0
    );
    let outbox_after: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(outbox_after, outbox_before);
}

#[sqlx::test(migrations = false)]
async fn uniqueness_holds_when_two_requests_race_for_the_same_name_or_the_same_lousa_moment(
    pool: PgPool,
) {
    use crate::application::usecases::account::register::{
        RegisterAccountRequest, RegisterAccountUseCase,
    };
    use crate::application::usecases::board_price::register::{
        RegisterBoardPriceRequest, RegisterBoardPriceUseCase,
    };
    use crate::application::usecases::category::register::{
        RegisterCategoryRequest, RegisterCategoryUseCase,
    };

    let pg = Pg::new(&pool).await;
    pg.categories().await;
    let owner = pg.owner();
    let accounts = RegisterAccountUseCase::new(pg.repositories.clone());
    let categories = RegisterCategoryUseCase::new(pg.repositories.clone());
    let lousa = RegisterBoardPriceUseCase::new(pg.repositories.clone(), pg.ports());
    let moment: chrono::DateTime<chrono::Utc> = "2026-03-10T11:00:00Z".parse().unwrap();

    for round in 0..ROUNDS {
        let name = format!("Conta {round}");
        let account = || RegisterAccountRequest {
            name: name.clone(),
            kind: "cash".to_string(),
            bank: None,
            opening_balance: 0,
            opening_on: date("2026-01-01"),
        };
        let (first, second) = tokio::join!(
            accounts.handle(&owner, account()),
            accounts.handle(&owner, account())
        );
        assert_eq!([&first, &second].iter().filter(|r| r.is_ok()).count(), 1);
        for result in [&first, &second] {
            assert!(matches!(
                result,
                Ok(_)
                    | Err(UseCaseError::Conflict { .. })
                    | Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ));
        }

        let category = || RegisterCategoryRequest {
            name: format!("Categoria {round}"),
            kind: "expense".to_string(),
        };
        let (first, second) = tokio::join!(
            categories.handle(&owner, category()),
            categories.handle(&owner, category())
        );
        assert_eq!([&first, &second].iter().filter(|r| r.is_ok()).count(), 1);
        for result in [&first, &second] {
            assert!(matches!(
                result,
                Ok(_)
                    | Err(UseCaseError::Conflict { .. })
                    | Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ));
        }

        let entry = || RegisterBoardPriceRequest {
            product_id: pg.kit.soybean.id,
            effective_at: Some(moment + chrono::Duration::minutes(round as i64)),
            price_per_sack: 12_000,
        };
        let (first, second) =
            tokio::join!(lousa.handle(&owner, entry()), lousa.handle(&owner, entry()));
        assert_eq!([&first, &second].iter().filter(|r| r.is_ok()).count(), 1);
        for result in [&first, &second] {
            assert!(matches!(
                result,
                Ok(_)
                    | Err(UseCaseError::Conflict { .. })
                    | Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ));
        }
    }
    let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.board_prices")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((accounts, entries), (ROUNDS as i64, ROUNDS as i64));
}

#[sqlx::test(migrations = false)]
async fn recategorizing_a_title_while_its_new_category_is_removed_never_leaves_a_live_title_in_a_removed_category(
    pool: PgPool,
) {
    use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};
    use crate::enterprise::value_objects::category_kind::CategoryKind;

    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let owner = pg.owner();
    let update = UpdateTitleUseCase::new(pg.repositories.clone(), pg.ports());
    let remove = RemoveCategoryUseCase::new(pg.repositories.clone());

    for round in 0..ROUNDS {
        let target = Category::new(
            pg.company_id(),
            &format!("Destino {round}"),
            CategoryKind::Expense,
        )
        .unwrap();
        let mut changes = pg.audited(target.id());
        changes.categories.push(Stored::New(target.clone()));
        pg.save(changes).await;
        let title = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 100)]);
        pg.save_title(&title).await;

        let (updated, removed) = tokio::join!(
            update.handle(
                &owner,
                UpdateTitleRequest {
                    id: title.id(),
                    version: None,
                    description: None,
                    category_id: Some(target.id()),
                    installments: None,
                    planting_id: None,
                    machine_id: None,
                    partner_id: None,
                }
            ),
            remove.handle(&owner, RemoveCategoryRequest { id: target.id() }),
        );

        let removed_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::query_scalar("SELECT deleted_at FROM finance.categories WHERE id = $1")
                .bind(target.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let live = pg
            .count(
                "SELECT count(*) FROM finance.titles WHERE category_id = $1 AND deleted_at IS NULL",
                target.id(),
            )
            .await;
        assert!(
            removed_at.is_none() || live == 0,
            "round {round}: removed category with {live} live title(s); updated={:?} removed={:?}",
            updated.as_ref().map(|_| ()),
            removed.as_ref().map(|_| ()),
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_settings_change_read_before_another_keeps_the_field_the_other_changed(pool: PgPool) {
    use crate::enterprise::entities::settings::Settings;

    let pg = Pg::new(&pool).await;
    let read = Settings::defaults(pg.company_id());
    let mut markup = read.clone();
    markup.set_withdrawal_markup(1_200).unwrap();
    let mut fee = read.clone();
    fee.set_drying_cleaning_fee(350).unwrap();

    for after in [markup, fee] {
        let mut changes = pg.audited(pg.company_id());
        changes.settings = Some(SettingsChange {
            before: read.clone(),
            after,
        });
        pg.save(changes).await;
    }

    let stored = pg.repositories.settings.get(pg.company_id()).await.unwrap();
    assert_eq!(stored.withdrawal_markup_per_sack(), 1_200);
    assert_eq!(stored.drying_cleaning_fee_per_sack(), Some(350));
}

#[sqlx::test(migrations = false)]
async fn stores_the_shareholders_and_the_payment_terms_and_a_change_of_one_keeps_the_other(
    pool: PgPool,
) {
    use crate::enterprise::entities::settings::Settings;

    let pg = Pg::new(&pool).await;
    let (magno, clovito) = (Uuid::now_v7(), Uuid::now_v7());
    let read = Settings::defaults(pg.company_id());
    let mut partners = read.clone();
    partners.set_shareholders(vec![magno, clovito]);
    let mut terms = read.clone();
    terms.set_buyer_payment_days(Some(2)).unwrap();
    terms.set_producer_payment_days(Some(3)).unwrap();

    for after in [partners, terms] {
        let mut changes = pg.audited(pg.company_id());
        changes.settings = Some(SettingsChange {
            before: read.clone(),
            after,
        });
        pg.save(changes).await;
    }
    let stored = pg.repositories.settings.get(pg.company_id()).await.unwrap();
    let mut only_magno = stored.clone();
    only_magno.set_shareholders(vec![magno]);
    only_magno.set_buyer_payment_days(None).unwrap();
    let mut changes = pg.audited(pg.company_id());
    changes.settings = Some(SettingsChange {
        before: stored.clone(),
        after: only_magno,
    });
    pg.save(changes).await;
    let changed = pg.repositories.settings.get(pg.company_id()).await.unwrap();
    let elsewhere = pg.repositories.settings.get(Uuid::now_v7()).await.unwrap();

    let mut both = vec![magno, clovito];
    both.sort();
    assert_eq!(stored.shareholder_ids(), both);
    assert_eq!(
        (
            stored.buyer_payment_business_days(),
            stored.producer_payment_business_days()
        ),
        (Some(2), Some(3))
    );
    assert_eq!(changed.shareholder_ids(), [magno]);
    assert_eq!(
        (
            changed.buyer_payment_business_days(),
            changed.producer_payment_business_days()
        ),
        (None, Some(3))
    );
    assert!(elsewhere.shareholder_ids().is_empty());
}

#[sqlx::test(migrations = false)]
async fn two_shareholder_saves_at_the_same_time_never_mix_their_lists(pool: PgPool) {
    use crate::enterprise::entities::settings::Settings;

    let pg = Pg::new(&pool).await;
    let read = Settings::defaults(pg.company_id());
    let save = |ids: Vec<Uuid>| {
        let mut after = read.clone();
        after.set_shareholders(ids);
        let mut changes = pg.audited(pg.company_id());
        changes.settings = Some(SettingsChange {
            before: read.clone(),
            after,
        });
        pg.repositories.unit_of_work.commit(changes)
    };

    for round in 0..ROUNDS {
        let magno = vec![Uuid::now_v7()];
        let mut others = vec![Uuid::now_v7(), Uuid::now_v7()];
        others.sort();
        let (first, second) = tokio::join!(save(magno.clone()), save(others.clone()));
        first.unwrap();
        second.unwrap();

        let stored = pg.repositories.settings.get(pg.company_id()).await.unwrap();
        assert!(
            stored.shareholder_ids() == magno || stored.shareholder_ids() == others,
            "round {round}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn two_settings_updates_of_different_fields_at_the_same_time_both_land(pool: PgPool) {
    use crate::application::usecases::settings::update::{
        UpdateSettingsRequest, UpdateSettingsUseCase,
    };

    let pg = Pg::new(&pool).await;
    let owner = pg.owner();
    let update = UpdateSettingsUseCase::new(pg.repositories.clone(), pg.ports());

    for round in 0..ROUNDS as i64 {
        let (markup, fee) = tokio::join!(
            update.handle(
                &owner,
                UpdateSettingsRequest {
                    withdrawal_markup_per_sack: Some(2_000 + round),
                    drying_cleaning_fee_per_sack: None,
                    shareholder_ids: None,
                    buyer_payment_business_days: None,
                    producer_payment_business_days: None,
                    shortfall_charge_term_business_days: None,
                    shareholder_withdrawals_fee_free: None,
                }
            ),
            update.handle(
                &owner,
                UpdateSettingsRequest {
                    withdrawal_markup_per_sack: None,
                    drying_cleaning_fee_per_sack: Some(300 + round),
                    shareholder_ids: None,
                    buyer_payment_business_days: None,
                    producer_payment_business_days: None,
                    shortfall_charge_term_business_days: None,
                    shareholder_withdrawals_fee_free: None,
                }
            ),
        );
        markup.unwrap();
        fee.unwrap();

        let stored = pg.repositories.settings.get(pg.company_id()).await.unwrap();
        assert_eq!(
            (
                stored.withdrawal_markup_per_sack(),
                stored.drying_cleaning_fee_per_sack()
            ),
            (2_000 + round, Some(300 + round)),
            "round {round}"
        );
    }
}

fn page() -> PageRequest {
    PageRequest::new(Some(1), Some(100)).unwrap()
}

async fn list_titles(
    repositories: &Repositories,
    company_id: Uuid,
    filter: &TitleFilter,
) -> TitlePage {
    repositories
        .titles
        .list(company_id, filter, date("2026-10-15"), &page())
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_title_list_of_the_database_matches_the_fake_for_every_filter(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let expense = &categories[4];
    let income = &categories[10];

    let overdue_and_future = pg.title(
        TitleKind::Payable,
        expense,
        &[("2999-01-10", 200), ("2020-01-10", 100)],
    );
    let mut partly_settled = pg.title(TitleKind::Receivable, income, &[("2999-02-01", 300)]);
    partly_settled.settle(1, 100).unwrap();
    let mut settled = pg.title(TitleKind::Payable, expense, &[("2020-03-01", 50)]);
    settled.settle(1, 50).unwrap();
    let mut overdue_partial = pg.title(TitleKind::Payable, expense, &[("2020-04-01", 100)]);
    overdue_partial.settle(1, 30).unwrap();
    let generated = Title::new(TitleDraft {
        company_id: pg.company_id(),
        kind: TitleKind::Receivable,
        partner_id: Some(pg.kit.buyer),
        description: "Venda",
        category_id: income.id(),
        origin: TitleOrigin::Sale(Uuid::now_v7()),
        installments: vec![InstallmentDraft {
            due_on: date("2026-10-15"),
            amount: 700,
        }],
    })
    .unwrap();
    let mut removed = pg.title(TitleKind::Payable, expense, &[("2020-05-01", 999)]);
    removed.remove();

    let all = [
        &overdue_and_future,
        &partly_settled,
        &settled,
        &overdue_partial,
        &generated,
        &removed,
    ];
    for title in all {
        pg.save_title(title).await;
    }
    pg.kit.store.seed(|state| {
        for title in all {
            state.titles.push(title.clone());
        }
    });

    let periods = [
        DatePeriod::default(),
        DatePeriod::new(Some(date("2020-01-01")), Some(date("2020-12-31"))).unwrap(),
        DatePeriod::new(Some(date("2999-01-15")), None).unwrap(),
        DatePeriod::new(None, Some(date("2020-01-10"))).unwrap(),
    ];
    let statuses = [
        None,
        Some(TitleStatusFilter::Open),
        Some(TitleStatusFilter::Overdue),
        Some(TitleStatusFilter::Settled),
    ];
    for kind in [None, Some(TitleKind::Payable), Some(TitleKind::Receivable)] {
        for status in statuses {
            for due in &periods {
                for origin in [
                    None,
                    Some(TitleOriginKind::Sale),
                    Some(TitleOriginKind::Manual),
                ] {
                    let filter = TitleFilter {
                        kind,
                        status,
                        due: *due,
                        origin,
                        ..TitleFilter::default()
                    };

                    let real = list_titles(&pg.repositories, pg.company_id(), &filter).await;
                    let fake = list_titles(&pg.kit.repositories, pg.company_id(), &filter).await;

                    let ids = |page: &TitlePage| -> Vec<Uuid> {
                        page.items.iter().map(Title::id).collect()
                    };
                    let context = format!("{filter:?}");
                    assert_eq!(ids(&real), ids(&fake), "order and members: {context}");
                    assert_eq!(real.total, fake.total, "total: {context}");
                    assert_eq!(real.open_amount, fake.open_amount, "open: {context}");
                    assert_eq!(
                        real.overdue_amount, fake.overdue_amount,
                        "overdue: {context}"
                    );
                }
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn titles_list_by_next_open_due_date_with_settled_ones_last(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let expense = &categories[4];
    let later = pg.title(TitleKind::Payable, expense, &[("2026-12-01", 100)]);
    let sooner = pg.title(TitleKind::Payable, expense, &[("2026-11-01", 100)]);
    let mut paid_first = pg.title(
        TitleKind::Payable,
        expense,
        &[("2026-01-01", 100), ("2027-01-01", 100)],
    );
    paid_first.settle(1, 100).unwrap();
    let mut done = pg.title(TitleKind::Payable, expense, &[("2020-01-01", 100)]);
    done.settle(1, 100).unwrap();
    for title in [&later, &sooner, &paid_first, &done] {
        pg.save_title(title).await;
    }

    let page = list_titles(&pg.repositories, pg.company_id(), &TitleFilter::default()).await;

    let order: Vec<Uuid> = page.items.iter().map(Title::id).collect();
    assert_eq!(order, [sooner.id(), later.id(), paid_first.id(), done.id()]);
    assert_eq!(page.open_amount, 300);
}

mod ledger_and_totals {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::traits::credit_card_repository::PaymentChange;
    use crate::application::repositories::traits::transaction_repository::{
        TransactionEntry, TransactionFilter,
    };
    use crate::enterprise::entities::account::BankDetails;
    use crate::enterprise::entities::board_price::BoardPrice;
    use crate::enterprise::entities::card::Card;
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::entities::credit_card::{BillDays, BillPayment, CreditCard};
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::sale::{Sale, SaleDraft};
    use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
    use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
    use crate::enterprise::value_objects::card_kind::CardKind;
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

    type EntryShape = (Uuid, i64, Option<Uuid>, Option<Uuid>, Option<Uuid>);

    fn purchase_contract(pg: &Pg, sacks_count: i64) -> Contract {
        Contract::new(
            pg.company_id(),
            ContractTerms {
                kind: ContractKind::Purchase,
                partner_id: pg.kit.producer,
                product_id: pg.kit.soybean.id,
                harvest_id: pg.kit.harvest.id,
                quantity: Some(sacks(sacks_count)),
                agreed_value: None,
                pricing: Pricing::ToBeFixed,
                premium: Some(100),
                payment_modality: PaymentModality::OnFixation,
                payment_term_days: Some(0),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap()
    }

    fn purchase(
        pg: &Pg,
        contract: &Contract,
        board_price: &BoardPrice,
        count: i64,
        price: i64,
    ) -> Purchase {
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: pg.company_id(),
            producer_id: pg.kit.producer,
            product_id: pg.kit.soybean.id,
            quantity: sacks(count),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(pg.kit.harvest.id),
        })
        .unwrap();
        purchase
            .price_by_contract(contract.id(), price, Some(board_price.id()))
            .unwrap();
        purchase
    }

    fn sale(pg: &Pg, contract: &Contract, count: i64) -> Sale {
        let mut sale = Sale::new(SaleDraft {
            company_id: pg.company_id(),
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(pg.kit.buyer),
            product_id: pg.kit.soybean.id,
            quantity: sacks(count),
            occurred_at: "2026-03-11T15:00:00Z".parse().unwrap(),
            harvest_id: Some(pg.kit.harvest.id),
        })
        .unwrap();
        sale.allocate_to_be_fixed(contract.id(), None).unwrap();
        sale
    }

    #[sqlx::test(migrations = false)]
    async fn contract_totals_of_the_database_match_the_fake_and_round_half_up(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let buying = purchase_contract(&pg, 1_000);
        let selling = pg.sale_contract(2_000);
        let lousa = BoardPrice::new(pg.company_id(), pg.kit.soybean.id, None, 6_000).unwrap();
        let first = purchase(&pg, &buying, &lousa, 100, 6_100);
        let second = purchase(&pg, &buying, &lousa, 250, 6_333);
        let mut canceled = purchase(&pg, &buying, &lousa, 40, 9_999);
        canceled.undo(false, Some("invalid"));
        let mut reverted = purchase(&pg, &buying, &lousa, 10, 6_000);
        reverted.undo(true, None);
        let early = Fixation::new(
            pg.company_id(),
            selling.id(),
            sacks(300),
            13_000,
            date("2026-03-01"),
        )
        .unwrap();
        let late = Fixation::new(
            pg.company_id(),
            selling.id(),
            sacks(500),
            13_500,
            date("2026-03-02"),
        )
        .unwrap();
        let mut priced = sale(&pg, &selling, 400);
        priced
            .take_from_fixation(early.id(), early.price_per_sack(), sacks(300))
            .unwrap();
        priced
            .take_from_fixation(late.id(), late.price_per_sack(), sacks(500))
            .unwrap();
        let waiting = sale(&pg, &selling, 200);
        let mut dropped = sale(&pg, &selling, 77);
        dropped.cancel().unwrap();
        let link =
            ContractLink::new(pg.company_id(), selling.id(), buying.id(), sacks(500)).unwrap();

        let mut changes = pg.audited(buying.id());
        changes.board_prices.push(lousa.clone());
        for contract in [&buying, &selling] {
            changes.contracts.push(Stored::New(contract.clone()));
        }
        changes.fixations.extend([early.clone(), late.clone()]);
        changes.links.push(Stored::New(link.clone()));
        for purchase in [&first, &second, &canceled, &reverted] {
            changes.purchases.push(Stored::New(purchase.clone()));
        }
        for sale in [&priced, &waiting, &dropped] {
            changes.sales.push(Stored::New(sale.clone()));
        }
        pg.save(changes).await;
        pg.kit.store.seed(|state| {
            state.board_prices.push(lousa.clone());
            state.contracts.extend([buying.clone(), selling.clone()]);
            state.fixations.extend([early.clone(), late.clone()]);
            state.links.push(link.clone());
            state.purchases.extend([
                first.clone(),
                second.clone(),
                canceled.clone(),
                reverted.clone(),
            ]);
            state
                .sales
                .extend([priced.clone(), waiting.clone(), dropped.clone()]);
        });
        let ids = [buying.id(), selling.id()];

        let real = pg
            .repositories
            .contracts
            .totals(pg.company_id(), &ids)
            .await
            .unwrap();
        let fake = pg
            .kit
            .repositories
            .contracts
            .totals(pg.company_id(), &ids)
            .await
            .unwrap();

        assert_eq!(real, fake);
        let buying_totals = real[&buying.id()];
        assert_eq!(buying_totals.delivered, sacks(100 + 250));
        assert_eq!(buying_totals.fixed, buying_totals.delivered);
        assert_eq!(buying_totals.priced_quantity, sacks(350));
        assert_eq!(buying_totals.average_price, Some(6_266));
        assert_eq!(buying_totals.covered, sacks(500));
        let selling_totals = real[&selling.id()];
        assert_eq!(selling_totals.delivered, sacks(600));
        assert_eq!(selling_totals.fixed, sacks(800));
        assert_eq!(selling_totals.fixation_average_price, Some(13_313));
        assert_eq!(selling_totals.unpriced_delivered, sacks(200));
        assert_eq!(selling_totals.covered, sacks(500));
        assert!(!real.contains_key(&Uuid::now_v7()));
    }

    #[sqlx::test(migrations = false)]
    async fn the_ledger_of_the_database_matches_the_fake_with_balances_and_filters(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let categories = pg.categories().await;
        let cash = pg.account("Caixa", 10_000).await;
        let bank = Account::new(
            pg.company_id(),
            "Banco",
            AccountKind::Bank,
            Some(BankDetails::new("001", "1234", "56789").unwrap()),
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = pg.audited(bank.id());
        changes.accounts.push(Stored::New(bank.clone()));
        pg.save(changes).await;
        let card = Card::new(
            CardKind::Credit,
            pg.company_id(),
            "Cartão",
            "Bandeira Exemplo",
            "0000",
            bank.id(),
        )
        .unwrap();
        let on_card = Account::new(
            pg.company_id(),
            card.name(),
            AccountKind::Card,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let credit = CreditCard::new(
            card.id(),
            pg.company_id(),
            on_card.id(),
            date("2026-01-01"),
            None,
            BillDays::new(25, 5).unwrap(),
            std::iter::empty(),
        )
        .unwrap();
        let bill = credit.bill(date("2026-03-01"));
        let payment_id = Uuid::now_v7();
        let transaction = |account: &Account,
                           direction: CashDirection,
                           amount: i64,
                           on: &str,
                           origin: TransactionOrigin| {
            Transaction::new(TransactionDraft {
                company_id: pg.company_id(),
                account_id: account.id(),
                direction,
                amount,
                occurred_on: date(on),
                description: "Lançamento",
                origin,
            })
            .unwrap()
        };
        let energy = categories[4].id();
        let transfer_id = Uuid::now_v7();
        let mut removed = transaction(
            &cash,
            CashDirection::Out,
            999,
            "2026-03-01",
            TransactionOrigin::Manual(energy),
        );
        removed.remove();
        let title = pg.title(TitleKind::Payable, &categories[4], &[("2026-03-05", 700)]);
        pg.save_title(&title).await;
        let settlement = Settlement::new(SettlementDraft {
            company_id: pg.company_id(),
            title_id: title.id(),
            installment_number: 1,
            account_id: cash.id(),
            amount: 700,
            interest: 0,
            discount: 0,
            settled_on: date("2026-03-05"),
        })
        .unwrap();
        let mut settled_title = title.clone();
        settled_title.settle(1, 700).unwrap();
        let rows = [
            transaction(
                &cash,
                CashDirection::In,
                5_000,
                "2026-03-02",
                TransactionOrigin::Manual(categories[10].id()),
            ),
            transaction(
                &cash,
                CashDirection::Out,
                1_200,
                "2026-03-02",
                TransactionOrigin::Manual(energy),
            ),
            transaction(
                &cash,
                CashDirection::Out,
                700,
                "2026-03-05",
                TransactionOrigin::Settlement(settlement.id()),
            ),
            transaction(
                &cash,
                CashDirection::Out,
                2_000,
                "2026-03-06",
                TransactionOrigin::Transfer(transfer_id),
            ),
            transaction(
                &bank,
                CashDirection::In,
                2_000,
                "2026-03-06",
                TransactionOrigin::Transfer(transfer_id),
            ),
            transaction(
                &bank,
                CashDirection::Out,
                1_500,
                "2026-03-07",
                TransactionOrigin::CardBill(payment_id),
            ),
            transaction(
                &on_card,
                CashDirection::In,
                1_500,
                "2026-03-07",
                TransactionOrigin::CardBill(payment_id),
            ),
            removed,
        ];
        let payment = BillPayment {
            id: payment_id,
            company_id: pg.company_id(),
            card_id: card.id(),
            bill_id: bill.id,
            amount: 1_500,
            paid_on: date("2026-03-07"),
            bank_transaction_id: rows[5].id(),
            card_transaction_id: rows[6].id(),
            interest_transaction_id: None,
            created_at: Utc::now(),
            reversed_at: None,
        };
        let mut changes = pg.audited(cash.id());
        changes.accounts.push(Stored::New(on_card.clone()));
        changes.cards.push(Stored::New(card));
        changes.credit.cards.push(credit);
        changes.credit.bills.push(bill);
        changes.credit.payments.push(PaymentChange::Paid {
            payment,
            expected_open_amount: 0,
        });
        changes.settlements.push(Stored::New(settlement.clone()));
        for row in &rows {
            changes.transactions.push(Stored::New(row.clone()));
        }
        pg.save(changes).await;
        let mut changes = pg.audited(title.id());
        changes.titles.push(Stored::Changed(settled_title.clone()));
        pg.save(changes).await;
        pg.kit.store.seed(|state| {
            state
                .accounts
                .extend([cash.clone(), bank.clone(), on_card.clone()]);
            state.titles.push(settled_title.clone());
            state.settlements.push(settlement.clone());
            state.transactions.extend(rows.iter().cloned());
            state.categories.extend(categories.iter().cloned());
        });

        let filters = [
            TransactionFilter::default(),
            TransactionFilter {
                account_id: Some(cash.id()),
                ..TransactionFilter::default()
            },
            TransactionFilter {
                account_id: Some(bank.id()),
                ..TransactionFilter::default()
            },
            TransactionFilter {
                account_id: Some(on_card.id()),
                ..TransactionFilter::default()
            },
            TransactionFilter {
                direction: Some(CashDirection::Out),
                ..TransactionFilter::default()
            },
            TransactionFilter {
                category_id: Some(energy),
                ..TransactionFilter::default()
            },
            TransactionFilter {
                period: DatePeriod::new(Some(date("2026-03-05")), Some(date("2026-03-05")))
                    .unwrap(),
                ..TransactionFilter::default()
            },
        ];
        for filter in filters {
            let real = pg
                .repositories
                .transactions
                .list(pg.company_id(), &filter, &page())
                .await
                .unwrap();
            let fake = pg
                .kit
                .repositories
                .transactions
                .list(pg.company_id(), &filter, &page())
                .await
                .unwrap();
            let shape = |page: &shared_kernel::Page<TransactionEntry>| -> Vec<EntryShape> {
                page.items
                    .iter()
                    .map(|entry| {
                        (
                            entry.transaction.id(),
                            entry.balance_after,
                            entry.category_id,
                            entry.title_id,
                            entry.counterpart_account_id,
                        )
                    })
                    .collect()
            };
            assert_eq!(shape(&real), shape(&fake), "{filter:?}");
            assert_eq!(real.total, fake.total, "{filter:?}");

            let total = u32::try_from(real.total).unwrap();
            for number in 1..=total + 1 {
                let one = pg
                    .repositories
                    .transactions
                    .list(
                        pg.company_id(),
                        &filter,
                        &PageRequest::new(Some(number), Some(1)).unwrap(),
                    )
                    .await
                    .unwrap();
                let expected: Vec<EntryShape> = shape(&real)
                    .into_iter()
                    .skip(usize::try_from(number - 1).unwrap())
                    .take(1)
                    .collect();
                assert_eq!(shape(&one), expected, "{filter:?}, page {number}");
                assert_eq!(one.total, real.total, "{filter:?}, page {number}");
            }
        }

        let statement = pg
            .repositories
            .transactions
            .list(
                pg.company_id(),
                &TransactionFilter {
                    account_id: Some(cash.id()),
                    ..TransactionFilter::default()
                },
                &page(),
            )
            .await
            .unwrap();
        let balances: Vec<i64> = statement
            .items
            .iter()
            .map(|entry| entry.balance_after)
            .collect();
        assert_eq!(
            balances,
            [
                10_000 + 5_000 - 1_200 - 700 - 2_000,
                10_000 + 5_000 - 1_200 - 700,
                10_000 + 5_000 - 1_200,
                10_000 + 5_000
            ]
        );
        let by_title_category = pg
            .repositories
            .transactions
            .list(
                pg.company_id(),
                &TransactionFilter {
                    category_id: Some(energy),
                    ..TransactionFilter::default()
                },
                &page(),
            )
            .await
            .unwrap();
        assert_eq!(by_title_category.total, 2);
        let created_before_now = Utc::now();
        assert!(
            statement
                .items
                .iter()
                .all(|entry| entry.transaction.created_at() <= created_before_now)
        );
    }
}

mod purge_and_defaults {
    use std::sync::Arc;

    use rust_decimal::Decimal;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::traits::board_price_repository::BoardPriceFilter;
    use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
    use crate::application::repositories::traits::unit_of_work::{
        MonthPayable, MonthlyWithholdingChange,
    };
    use crate::application::usecases::commercial::{
        fixation_title, purchase_title, sale_title_due_on, withdrawal_title,
    };
    use crate::application::usecases::company::purge::{
        PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
    };
    use crate::application::usecases::fixtures::{inbox, moment};
    use crate::application::usecases::freight::freight_title;
    use crate::enterprise::entities::account::BankDetails;
    use crate::enterprise::entities::board_price::BoardPrice;
    use crate::enterprise::entities::company_withdrawal::CompanyWithdrawal;
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::entities::employee_payment::{
        EmployeePayment, EmployeePaymentDraft, EmployeePaymentOrigin,
    };
    use crate::enterprise::entities::freight::{Freight, FreightPayment, FreightTermsDraft};
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseDraft, InputPurchaseItem,
    };
    use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
    use crate::enterprise::entities::partner_credit::{
        CreditMoveTarget, PartnerCredit, PartnerCreditMove,
    };
    use crate::enterprise::entities::producer_withholding::ProducerWithholding;
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, SpotPrice};
    use crate::enterprise::entities::sale::{Sale, SaleDraft};
    use crate::enterprise::entities::settings::Settings;
    use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
    use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
    use crate::enterprise::entities::withdrawal::{Withdrawal, WithdrawalDraft};
    use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
    use crate::enterprise::entities::withholding_tax::{WithholdingTax, WithholdingTaxDraft};
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
    use crate::enterprise::value_objects::freight_method::FreightMethod;
    use crate::enterprise::value_objects::freight_terms::FreightTerms;
    use crate::enterprise::value_objects::paid_days::PaidDays;
    use crate::enterprise::value_objects::system_category::SystemCategory;
    use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
    use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
    use crate::enterprise::value_objects::withholding_reason::WithholdingReason;
    use crate::infra::database::company_data_repository::PgCompanyDataRepository;

    const TABLES: [&str; 43] = [
        "withholding_notices",
        "brokerages",
        "commissions",
        "withholding_taxes",
        "producer_withholdings",
        "purchase_withholdings",
        "monthly_withholdings",
        "accounts",
        "bank_accounts",
        "categories",
        "transactions",
        "titles",
        "installments",
        "partner_credit_moves",
        "partner_credits",
        "contract_advances",
        "settlements",
        "board_prices",
        "settings",
        "settings_shareholders",
        "contracts",
        "fixations",
        "contract_links",
        "purchases",
        "purchase_spot_prices",
        "purchase_items",
        "sales",
        "sale_items",
        "sale_allocations",
        "company_withdrawals",
        "withdrawals",
        "withdrawal_charges",
        "input_purchases",
        "input_purchase_items",
        "input_receipts",
        "input_receipt_items",
        "input_purchase_closings",
        "employee_payments",
        "freights",
        "freight_payments",
        "quality_standard_items",
        "contract_quality_items",
        "inbox",
    ];

    async fn rows(pool: &PgPool, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{table}"
        )))
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn census(pool: &PgPool) -> Vec<(&'static str, i64)> {
        let mut counts = Vec::new();
        for table in TABLES {
            counts.push((table, rows(pool, table).await));
        }
        counts
    }

    async fn seed_everything(pg: &Pg, company_id: Uuid) {
        let (producer, buyer, supplier, carrier) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let (soybean, diesel, harvest) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let categories = Category::defaults(company_id).unwrap();
        let category = |key: SystemCategory| {
            categories
                .iter()
                .find(|category| category.system_key() == Some(key))
                .unwrap()
                .id()
        };
        let mut changes = pg.audited(company_id);
        for category in &categories {
            changes.categories.push(Stored::New(category.clone()));
        }

        let bank = Account::new(
            company_id,
            "Banco",
            AccountKind::Bank,
            Some(BankDetails::new("001", "1234", "98765-0").unwrap()),
            1_000,
            date("2026-01-01"),
        )
        .unwrap();
        changes.accounts.push(Stored::New(bank.clone()));
        let manual = Transaction::new(TransactionDraft {
            company_id,
            account_id: bank.id(),
            direction: CashDirection::Out,
            amount: 100,
            occurred_on: date("2026-03-01"),
            description: "Luz",
            origin: TransactionOrigin::Manual(categories[4].id()),
        })
        .unwrap();
        changes.transactions.push(Stored::New(manual));

        let mut payable = Title::new(TitleDraft {
            company_id,
            kind: TitleKind::Payable,
            partner_id: Some(supplier),
            description: "Energia",
            category_id: categories[4].id(),
            origin: TitleOrigin::Manual,
            installments: vec![
                InstallmentDraft {
                    due_on: date("2026-04-10"),
                    amount: 500,
                },
                InstallmentDraft {
                    due_on: date("2026-05-10"),
                    amount: 500,
                },
            ],
        })
        .unwrap();
        payable.settle(1, 500).unwrap();
        let settlement = Settlement::new(SettlementDraft {
            company_id,
            title_id: payable.id(),
            installment_number: 1,
            account_id: bank.id(),
            amount: 500,
            interest: 10,
            discount: 0,
            settled_on: date("2026-04-10"),
        })
        .unwrap();
        let settlement_transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: bank.id(),
            direction: CashDirection::Out,
            amount: settlement.net(),
            occurred_on: settlement.settled_on(),
            description: "Energia",
            origin: TransactionOrigin::Settlement(settlement.id()),
        })
        .unwrap();
        changes.titles.push(Stored::New(payable));
        let (credit_id, return_id) = (Uuid::now_v7(), Uuid::now_v7());
        let returned = Transaction::new(TransactionDraft {
            company_id,
            account_id: bank.id(),
            direction: CashDirection::Out,
            amount: 10,
            occurred_on: date("2026-04-11"),
            description: "Energia",
            origin: TransactionOrigin::CreditReturn(return_id),
        })
        .unwrap();
        changes
            .partner_credit_moves
            .push(Stored::New(PartnerCreditMove {
                id: return_id,
                company_id,
                credit_id,
                target: CreditMoveTarget::Return {
                    transaction_id: returned.id(),
                    document_ids: vec![Uuid::now_v7()],
                },
                amount: 10,
                moved_on: date("2026-04-11"),
                created_by: Uuid::now_v7(),
                created_at: shared_kernel::now(),
                undone: None,
            }));
        changes.transactions.push(Stored::New(returned));
        changes.partner_credits.push(PartnerCredit {
            id: credit_id,
            company_id,
            partner_id: supplier,
            settlement_id: Some(settlement.id()),
            amount: settlement.net(),
            created_by: Uuid::now_v7(),
            created_at: shared_kernel::now(),
        });
        changes.settlements.push(Stored::New(settlement));
        changes
            .transactions
            .push(Stored::New(settlement_transaction));

        let lousa = BoardPrice::new(
            company_id,
            soybean,
            Some(moment("2026-03-01T11:00:00Z")),
            6_000,
        )
        .unwrap();
        changes.board_prices.push(lousa.clone());
        let mut settings = Settings::defaults(company_id);
        settings.set_drying_cleaning_fee(350).unwrap();
        settings.set_shareholders(vec![producer, buyer]);
        changes.settings = Some(SettingsChange {
            before: Settings::defaults(company_id),
            after: settings,
        });

        let contract = |kind: ContractKind, partner_id: Uuid| {
            Contract::new(
                company_id,
                ContractTerms {
                    kind,
                    partner_id,
                    product_id: soybean,
                    harvest_id: harvest,
                    quantity: Some(sacks(1_000)),
                    agreed_value: None,
                    pricing: Pricing::ToBeFixed,
                    premium: (kind == ContractKind::Purchase).then_some(100),
                    payment_modality: PaymentModality::OnFixation,
                    payment_term_days: Some(0),
                    payment_due_on: None,
                    delivery_from: date("2026-01-01"),
                    delivery_until: date("2026-06-30"),
                    notes: None,
                },
            )
            .unwrap()
        };
        let buying = contract(ContractKind::Purchase, producer);
        let selling = contract(ContractKind::Sale, buyer);
        changes.contracts.push(Stored::New(buying.clone()));
        changes.contracts.push(Stored::New(selling.clone()));
        let advanced = Transaction::new(TransactionDraft {
            company_id,
            account_id: bank.id(),
            direction: CashDirection::Out,
            amount: 200,
            occurred_on: date("2026-03-02"),
            description: "Adiantamento",
            origin: TransactionOrigin::Manual(category(SystemCategory::GrainPurchase)),
        })
        .unwrap();
        changes.contract_advances.push(Stored::New(
            crate::enterprise::entities::contract_advance::ContractAdvance::register(
                &buying,
                &advanced,
                None,
                Uuid::now_v7(),
            )
            .unwrap(),
        ));
        changes.transactions.push(Stored::New(advanced));
        let brokerage = crate::enterprise::entities::brokerage::Brokerage::new(
            company_id,
            selling.id(),
            crate::enterprise::entities::brokerage::BrokerageTerms {
                broker_id: supplier,
                rate: crate::enterprise::value_objects::commission_rate::CommissionRate::Fixed(
                    50_000,
                ),
                due_on: None,
                on_net: false,
            },
        );
        changes.commissions.extend(
            crate::enterprise::entities::commission::Commission::fixed(&brokerage).map(Stored::New),
        );
        changes.brokerages.push(Stored::New(brokerage));
        let quality = crate::application::usecases::quality_standard::quality_items(
            "items",
            &crate::application::usecases::quality_standard::testing::soybean_standard(),
        )
        .unwrap();
        changes.quality_standards.push(
            crate::enterprise::entities::quality_standard::QualityStandard::new(
                company_id,
                soybean,
                quality.clone(),
            ),
        );
        changes.contract_qualities.push(
            crate::enterprise::entities::quality_standard::ContractQuality::new(&selling, quality)
                .unwrap(),
        );
        let fixation = Fixation::new(
            company_id,
            selling.id(),
            sacks(100),
            13_000,
            date("2026-03-10"),
        )
        .unwrap();
        changes.fixations.push(fixation.clone());
        changes.links.push(Stored::New(
            ContractLink::new(company_id, selling.id(), buying.id(), sacks(100)).unwrap(),
        ));

        let purchase_of = |spot: bool| {
            let mut purchase = Purchase::new(PurchaseDraft {
                company_id,
                producer_id: producer,
                product_id: soybean,
                quantity: sacks(10),
                purchased_on: date("2026-03-10"),
                purchased_at: None,
                harvest_id: Some(harvest),
            })
            .unwrap();
            if spot {
                purchase
                    .price_at_spot(SpotPrice::new(lousa.id(), 6_000, 200).unwrap())
                    .unwrap();
            } else {
                purchase
                    .price_by_contract(buying.id(), 6_100, Some(lousa.id()))
                    .unwrap();
            }
            purchase
        };
        for spot in [true, false] {
            let purchase = purchase_of(spot);
            let title = purchase_title(
                &purchase,
                purchase.purchased_on(),
                Some("Soja"),
                category(SystemCategory::GrainPurchase),
                None,
            )
            .unwrap()
            .unwrap();
            changes.purchases.push(Stored::New(purchase));
            changes.titles.push(Stored::New(title));
        }

        let mut by_fixation = Sale::new(SaleDraft {
            company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(buyer),
            product_id: soybean,
            quantity: sacks(40),
            occurred_at: moment("2026-03-11T15:00:00Z"),
            harvest_id: Some(harvest),
        })
        .unwrap();
        by_fixation
            .allocate_to_be_fixed(selling.id(), None)
            .unwrap();
        by_fixation
            .take_from_fixation(fixation.id(), 13_000, sacks(100))
            .unwrap();
        let fixation_receivable = fixation_title(
            &fixation,
            &selling,
            Some("Soja"),
            category(SystemCategory::GrainSale),
            selling.due_date(fixation.fixed_on()),
            by_fixation.value().unwrap(),
        )
        .unwrap();
        let mut at_board = Sale::new(SaleDraft {
            company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Transfer,
            ticket_id: None,
            buyer_id: Some(producer),
            product_id: soybean,
            quantity: sacks(5),
            occurred_at: moment("2026-03-12T15:00:00Z"),
            harvest_id: Some(harvest),
        })
        .unwrap();
        at_board.price_at_board(lousa.id(), 6_000, 1_000).unwrap();
        let board_receivable = sale_title_due_on(
            &at_board,
            None,
            at_board.sold_on(),
            Some("Soja"),
            category(SystemCategory::GrainSale),
        )
        .unwrap()
        .unwrap();
        changes.sales.push(Stored::New(by_fixation));
        changes.sales.push(Stored::New(at_board));
        changes.titles.push(Stored::New(fixation_receivable));
        changes.titles.push(Stored::New(board_receivable));

        let mut withdrawal = Withdrawal::new(WithdrawalDraft {
            company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: producer,
            product_id: soybean,
            quantity: sacks(30),
            occurred_at: moment("2026-03-13T15:00:00Z"),
            harvest_id: Some(harvest),
        })
        .unwrap();
        withdrawal.charge_fee(350).unwrap();
        let fee = withdrawal_title(
            &withdrawal,
            Some("Soja"),
            category(SystemCategory::DryingCleaningFee),
        )
        .unwrap()
        .unwrap();
        changes.withdrawals.push(Stored::New(withdrawal));
        changes.titles.push(Stored::New(fee));
        let mut no_sale = Sale::new(SaleDraft {
            company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: None,
            product_id: soybean,
            quantity: sacks(5),
            occurred_at: moment("2026-03-14T15:00:00Z"),
            harvest_id: Some(harvest),
        })
        .unwrap();
        no_sale.cancel().unwrap();
        changes
            .company_withdrawals
            .push(Stored::New(CompanyWithdrawal::of_canceled_sale(
                &no_sale, None,
            )));
        changes.sales.push(Stored::New(no_sale));

        let input = InputPurchase::new(InputPurchaseDraft {
            company_id,
            supplier_id: supplier,
            invoice_number: Some("4521"),
            purchased_on: date("2026-03-10"),
            category_id: categories[6].id(),
            items: vec![
                InputPurchaseItem::new(diesel, 1_000, 600_000).unwrap(),
                InputPurchaseItem::new(diesel, 500, 300_000).unwrap(),
            ],
        })
        .unwrap();
        let input_title = Title::new(TitleDraft {
            company_id,
            kind: TitleKind::Payable,
            partner_id: Some(supplier),
            description: "Compra de insumos",
            category_id: categories[6].id(),
            origin: TitleOrigin::InputPurchase(input.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: input.total(),
            }],
        })
        .unwrap();
        let input_id = input.id();
        changes.input_purchases.push(Stored::New(input));
        changes.titles.push(Stored::New(input_title));

        let freight = Freight::new(
            company_id,
            None,
            FreightTermsDraft {
                carrier_id: carrier,
                terms: FreightTerms::Cif,
                company_pays: true,
                payment: Some(
                    FreightPayment::new(
                        FreightMethod::PerKm,
                        350,
                        Some(Decimal::new(1205, 1)),
                        date("2026-04-10"),
                    )
                    .unwrap(),
                ),
                informed_value: None,
            },
        )
        .unwrap();
        let freight_payable = freight_title(&freight, category(SystemCategory::Freight))
            .unwrap()
            .unwrap();
        changes.freights.push(Stored::New(freight));
        changes.titles.push(Stored::New(freight_payable));

        let funrural = WithholdingTax::new(WithholdingTaxDraft {
            company_id,
            name: "Funrural",
            rate: WithholdingRate::new(163).unwrap(),
            withheld_by_default: true,
            active: true,
            payee_id: supplier,
            due_day: 20,
            due_day_adjustment:
                crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment::None,
        })
        .unwrap();
        let mut withheld = Purchase::new(PurchaseDraft {
            company_id,
            producer_id: producer,
            product_id: soybean,
            quantity: sacks(500),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        withheld.withhold(std::slice::from_ref(&funrural)).unwrap();
        withheld
            .price_at_spot(SpotPrice::new(lousa.id(), 6_000, 0).unwrap())
            .unwrap();
        changes.producer_withholdings.push(ProducerWithholding::new(
            company_id,
            buyer,
            funrural.id(),
            false,
        ));
        changes.monthly_withholdings.push(MonthlyWithholdingChange {
            purchase_id: withheld.id(),
            month: MonthlyWithholding::new(&funrural, withheld.purchased_on()),
            delta: 48_900,
            payable: Some(MonthPayable {
                description: "Funrural retido em 03/2026".to_string(),
                category_id: category(SystemCategory::WithheldTax),
            }),
            exit: None,
        });
        changes.withholding_notices.push(WithholdingNotice::new(
            company_id,
            &[funrural.name()],
            WithholdingChange::TaxRemoved {
                purchase_id: withheld.id(),
                reason: WithholdingReason::parse("reason", "Produtor isento por liminar").unwrap(),
            },
            None,
        ));
        changes.withholding_taxes.push(Stored::New(funrural));
        changes.purchases.push(Stored::New(withheld));

        let employee_payment = EmployeePayment::new(EmployeePaymentDraft {
            company_id,
            employee_id: Uuid::now_v7(),
            kind: EmployeePaymentKind::DailyWage,
            reference_month: date("2026-09-01"),
            amount: 45_000,
            days: Some(PaidDays::from_half_days(9).unwrap()),
            due_on: date("2026-09-12"),
            category_id: categories[6].id(),
            notes: Some("Pago no balcão"),
            origin: EmployeePaymentOrigin::Manual,
        })
        .unwrap();
        changes.titles.push(Stored::New(
            Title::new(TitleDraft {
                company_id,
                kind: TitleKind::Payable,
                partner_id: Some(employee_payment.employee_id()),
                description: &employee_payment.describe(),
                category_id: employee_payment.category_id(),
                origin: TitleOrigin::EmployeePayment(employee_payment.id()),
                installments: vec![InstallmentDraft {
                    due_on: employee_payment.due_on(),
                    amount: employee_payment.amount(),
                }],
            })
            .unwrap(),
        ));
        changes
            .employee_payments
            .push(Stored::New(employee_payment));

        pg.save(changes).await;
        sqlx::query(
            "WITH receipt AS (
               INSERT INTO finance.input_receipts
                 (id, company_id, input_purchase_id, received_on, received_by, created_at)
               VALUES (gen_random_uuid(), $1, $2, '2026-03-12', gen_random_uuid(), now())
               RETURNING id, input_purchase_id),
             item AS (
               INSERT INTO finance.input_receipt_items
                 (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
               SELECT id, input_purchase_id, 1, 400, 0, 240000 FROM receipt)
             INSERT INTO finance.input_purchase_closings
               (id, company_id, input_purchase_id, line, quantity, cost, reason, closed_by,
                closed_at)
             VALUES (gen_random_uuid(), $1, $2, 2, 500, 300000, 'Acabou no fornecedor',
                     gen_random_uuid(), now())",
        )
        .bind(company_id)
        .bind(input_id)
        .execute(&pg.pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_removes_every_table_of_it_and_nothing_of_another(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Uuid::now_v7();
        seed_everything(&pg, pg.company_id()).await;
        let alone = census(&pool).await;
        seed_everything(&pg, other).await;
        let both = census(&pool).await;
        for ((table, one), (_, two)) in alone.iter().zip(both.iter()) {
            if *table != "inbox" {
                assert!(*one > 0, "{table} was not seeded");
                assert_eq!(*two, one * 2, "{table}");
            }
        }
        let data = PgCompanyDataRepository::new(pool.clone());
        let counts_before = data.count(other).await.unwrap();
        let usecase = PurgeCompanyFinanceUseCase::new(
            Arc::new(PgCompanyDataRepository::new(pool.clone())),
            pg.repositories.unit_of_work.clone(),
            pg.kit.storage.clone(),
        );
        let event = inbox("finance.CompanyPurged");

        let first = usecase
            .handle(
                &pg.kit.system(),
                PurgeCompanyFinanceRequest { inbox: event },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &pg.kit.system(),
                PurgeCompanyFinanceRequest { inbox: event },
            )
            .await
            .unwrap();

        let after = census(&pool).await;
        for ((table, one), (_, left)) in alone.iter().zip(after.iter()) {
            if *table != "inbox" {
                assert_eq!(left, one, "{table} must keep only the other company");
            }
        }
        assert!(first.data.is_some());
        assert!(again.data.is_none());
        assert_eq!(data.count(other).await.unwrap(), counts_before);
        assert!(data.count(pg.company_id()).await.unwrap().is_empty());
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'finance.company_purged'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audits, 1);
    }

    // installments_title_company_fkey (title_id, company_id) is NO ACTION: the installments
    // must go before the titles or the purge aborts halfway.
    #[sqlx::test(migrations = false)]
    async fn purging_a_company_removes_its_titles_with_installments_and_keeps_another_ones(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let other = Uuid::now_v7();
        for company_id in [pg.company_id(), other] {
            let (category, title) = (Uuid::now_v7(), Uuid::now_v7());
            for statement in [
                "INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at)
                 VALUES ($2, $1, 'Compra de grão', 'expense', 'grain_purchase', now())",
                "INSERT INTO finance.titles
                   (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                    created_at)
                 VALUES ($3, $1, 'payable', $1, 'Título', $2, 'manual', NULL, now())",
                "INSERT INTO finance.installments
                   (title_id, company_id, number, due_on, amount, settled)
                 VALUES ($3, $1, 1, '2026-03-10', 3000000, 0)",
            ] {
                sqlx::query(statement)
                    .bind(company_id)
                    .bind(category)
                    .bind(title)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        }
        let usecase = PurgeCompanyFinanceUseCase::new(
            Arc::new(PgCompanyDataRepository::new(pool.clone())),
            pg.repositories.unit_of_work.clone(),
            pg.kit.storage.clone(),
        );

        usecase
            .handle(
                &pg.kit.system(),
                PurgeCompanyFinanceRequest {
                    inbox: inbox("finance.CompanyPurged"),
                },
            )
            .await
            .unwrap();

        for table in ["titles", "installments"] {
            assert_eq!(rows(&pool, table).await, 1, "{table}");
        }
        let left: Option<Uuid> = sqlx::query_scalar("SELECT company_id FROM finance.installments")
            .fetch_optional(&pool)
            .await
            .unwrap();
        assert_eq!(left, Some(other));
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_removes_its_harvest_closings_and_keeps_another_ones(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Uuid::now_v7();
        for company_id in [pg.company_id(), other] {
            let closing = Uuid::now_v7();
            let product = Uuid::now_v7();
            for statement in [
                "INSERT INTO finance.settings (company_id, withdrawal_markup_per_sack)
                 VALUES ($1, 1000)",
                "INSERT INTO finance.harvest_closings
                   (id, company_id, harvest_id, closed_at, closed_by, partial)
                 VALUES ($2, $1, gen_random_uuid(), now(), gen_random_uuid(), false)",
                "INSERT INTO finance.harvest_closing_products
                   (closing_id, product_id, bought, bought_unpriced, sold, sold_unpriced,
                    to_deliver, to_receive, company_stock, uncovered, carried_surplus_quantity,
                    carried_surplus_value, surplus_quantity, surplus_price_per_sack,
                    surplus_value, surplus_status)
                 VALUES ($2, $3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 60000, 12000, 12000, 'recorded')",
                "INSERT INTO finance.harvest_closing_owners
                   (closing_id, product_id, owner_id, quantity, owner_group)
                 VALUES ($2, $3, NULL, 60000, 'house')",
                "INSERT INTO finance.harvest_closing_tickets
                   (closing_id, ticket_id, product_id, quantity, second_weighing_at)
                 VALUES ($2, gen_random_uuid(), $3, 60000, now())",
                "INSERT INTO finance.harvest_closing_refused_tickets
                   (closing_id, ticket_id, product_id, quantity, second_weighing_at, left_out)
                 VALUES ($2, gen_random_uuid(), $3, 60000, now(), true)",
            ] {
                sqlx::query(statement)
                    .bind(company_id)
                    .bind(closing)
                    .bind(product)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        }
        let usecase = PurgeCompanyFinanceUseCase::new(
            Arc::new(PgCompanyDataRepository::new(pool.clone())),
            pg.repositories.unit_of_work.clone(),
            pg.kit.storage.clone(),
        );

        usecase
            .handle(
                &pg.kit.system(),
                PurgeCompanyFinanceRequest {
                    inbox: inbox("finance.CompanyPurged"),
                },
            )
            .await
            .unwrap();

        for table in [
            "harvest_closings",
            "harvest_closing_products",
            "harvest_closing_owners",
            "harvest_closing_tickets",
            "harvest_closing_refused_tickets",
        ] {
            assert_eq!(rows(&pool, table).await, 1, "{table}");
        }
        let left: Option<Uuid> =
            sqlx::query_scalar("SELECT company_id FROM finance.harvest_closings")
                .fetch_optional(&pool)
                .await
                .unwrap();
        assert_eq!(left, Some(other));
    }

    #[sqlx::test(migrations = false)]
    async fn the_defaults_are_created_once_even_when_two_first_reads_race(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let first = Category::defaults(pg.company_id()).unwrap();
        let second = Category::defaults(pg.company_id()).unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "company",
            pg.company_id(),
        );

        let (one, two) = tokio::join!(
            pg.repositories
                .categories
                .ensure_defaults(pg.company_id(), &first, &action),
            pg.repositories
                .categories
                .ensure_defaults(pg.company_id(), &second, &action),
        );

        assert!(one.is_ok() && two.is_ok());
        assert_eq!(rows(&pool, "categories").await, 13);
        let system: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.categories WHERE system_key IS NOT NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(system, 6);
    }

    #[sqlx::test(migrations = false)]
    async fn the_lousa_in_effect_of_the_database_matches_the_fake(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let soybean = pg.kit.soybean.id;
        let corn = pg.kit.corn.id;
        let entry = |product: Uuid, at: &str, price: i64| {
            BoardPrice::new(pg.company_id(), product, Some(moment(at)), price).unwrap()
        };
        let entries = [
            entry(soybean, "2026-03-10T11:00:00Z", 12_000),
            entry(soybean, "2026-03-10T17:00:00Z", 12_150),
            entry(soybean, "2026-03-11T02:59:59.999999Z", 12_200),
            entry(soybean, "2026-03-11T03:00:00Z", 12_300),
            entry(corn, "2026-03-10T12:00:00Z", 5_000),
            BoardPrice::new(
                Uuid::now_v7(),
                soybean,
                Some(moment("2026-03-10T17:30:00Z")),
                99_000,
            )
            .unwrap(),
        ];
        let mut changes = pg.audited(pg.company_id());
        changes.board_prices.extend(entries.iter().cloned());
        pg.save(changes).await;
        pg.kit
            .store
            .seed(|state| state.board_prices.extend(entries.iter().cloned()));
        let day = crate::application::repositories::traits::board_price_repository::Day {
            starts_at: moment("2026-03-10T03:00:00Z"),
            ends_at: moment("2026-03-11T02:59:59.999999Z"),
        };

        for moment_text in [
            "2026-03-10T10:59:59Z",
            "2026-03-10T11:00:00Z",
            "2026-03-10T16:59:59Z",
            "2026-03-10T17:00:00Z",
            "2026-03-11T02:59:59.999999Z",
            "2026-03-11T03:00:00Z",
            "2026-04-01T00:00:00Z",
        ] {
            for product in [soybean, corn] {
                let at = moment(moment_text);
                let real = pg
                    .repositories
                    .board_prices
                    .in_effect_at(pg.company_id(), product, at)
                    .await
                    .unwrap();
                let fake = pg
                    .kit
                    .repositories
                    .board_prices
                    .in_effect_at(pg.company_id(), product, at)
                    .await
                    .unwrap();
                assert_eq!(
                    real.map(|entry| entry.id()),
                    fake.map(|entry| entry.id()),
                    "{moment_text}"
                );
            }
        }
        for filter in [
            BoardPriceFilter::default(),
            BoardPriceFilter {
                product_id: Some(soybean),
                in_effect_on: Some(day),
                ..BoardPriceFilter::default()
            },
            BoardPriceFilter {
                in_effect_at: Some(moment("2026-03-10T18:00:00Z")),
                ..BoardPriceFilter::default()
            },
            BoardPriceFilter {
                from: Some(moment("2026-03-10T17:00:00Z")),
                to: Some(moment("2026-03-11T03:00:00Z")),
                ..BoardPriceFilter::default()
            },
        ] {
            let real = pg
                .repositories
                .board_prices
                .list(pg.company_id(), &filter, &page())
                .await
                .unwrap();
            let fake = pg
                .kit
                .repositories
                .board_prices
                .list(pg.company_id(), &filter, &page())
                .await
                .unwrap();
            let ids = |page: &shared_kernel::Page<BoardPrice>| -> Vec<Uuid> {
                page.items.iter().map(BoardPrice::id).collect()
            };
            assert_eq!(ids(&real), ids(&fake), "{filter:?}");
            assert_eq!(real.total, fake.total, "{filter:?}");
        }
    }
}

mod lists {
    use rust_decimal::Decimal;
    use shared_kernel::Page;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::traits::contract_link_repository::ContractLinkFilter;
    use crate::application::repositories::traits::contract_repository::ContractFilter;
    use crate::application::repositories::traits::freight_repository::FreightFilter;
    use crate::application::repositories::traits::input_purchase_repository::InputPurchaseFilter;
    use crate::application::repositories::traits::purchase_repository::PurchaseFilter;
    use crate::application::repositories::traits::sale_repository::SaleFilter;
    use crate::application::repositories::traits::settlement_repository::SettlementFilter;
    use crate::application::repositories::traits::withdrawal_repository::WithdrawalFilter;
    use crate::enterprise::entities::board_price::BoardPrice;
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::entities::freight::{Freight, FreightPayment, FreightTermsDraft};
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseDraft, InputPurchaseItem,
    };
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, SpotPrice};
    use crate::enterprise::entities::sale::{Sale, SaleDraft};
    use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
    use crate::enterprise::entities::withdrawal::{Withdrawal, WithdrawalDraft};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::freight_method::FreightMethod;
    use crate::enterprise::value_objects::freight_terms::FreightTerms;
    use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;

    fn ids<T>(page: &Page<T>, id: impl Fn(&T) -> Uuid) -> Vec<Uuid> {
        page.items.iter().map(id).collect()
    }

    fn period(from: Option<&str>, to: Option<&str>) -> DatePeriod {
        DatePeriod::new(from.map(date), to.map(date)).unwrap()
    }

    fn moment(text: &str) -> chrono::DateTime<chrono::Utc> {
        text.parse().unwrap()
    }

    struct Fixture {
        producer: Uuid,
        other_producer: Uuid,
        ticket: Uuid,
        other_ticket: Uuid,
        purchase_contract: Uuid,
        first_sale: Uuid,
        harvests: [Uuid; 2],
    }

    async fn seed(pg: &Pg) -> Fixture {
        let kit = &pg.kit;
        let company_id = pg.company_id();
        let categories = pg.categories().await;
        let other_producer = Uuid::now_v7();
        let (ticket, other_ticket) = (Uuid::now_v7(), Uuid::now_v7());
        let lousa = BoardPrice::new(
            company_id,
            kit.soybean.id,
            Some(moment("2026-03-01T11:00:00Z")),
            6_000,
        )
        .unwrap();
        let buying = Contract::new(
            company_id,
            ContractTerms {
                kind: ContractKind::Purchase,
                partner_id: kit.producer,
                product_id: kit.soybean.id,
                harvest_id: kit.harvest.id,
                quantity: Some(sacks(1_000)),
                agreed_value: None,
                pricing: Pricing::Fixed(6_000),
                premium: None,
                payment_modality: PaymentModality::Term,
                payment_term_days: Some(30),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        let mut closed = Contract::new(
            company_id,
            ContractTerms {
                kind: ContractKind::Sale,
                partner_id: kit.buyer,
                product_id: kit.corn.id,
                harvest_id: kit.corn_harvest.id,
                quantity: Some(sacks(10)),
                agreed_value: None,
                pricing: Pricing::ToBeFixed,
                premium: None,
                payment_modality: PaymentModality::OnFixation,
                payment_term_days: Some(0),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        closed.close();
        let selling = pg.sale_contract(500);
        let link = ContractLink::new(company_id, selling.id(), buying.id(), sacks(10)).unwrap();

        let mut changes = pg.audited(company_id);
        changes.board_prices.push(lousa.clone());
        for contract in [&buying, &closed, &selling] {
            changes.contracts.push(Stored::New(contract.clone()));
        }
        changes.links.push(Stored::New(link));

        let purchase =
            |producer: Uuid, product: Uuid, harvest: Option<Uuid>, on: &str, count: i64| {
                Purchase::new(PurchaseDraft {
                    company_id,
                    producer_id: producer,
                    product_id: product,
                    quantity: sacks(count),
                    purchased_on: date(on),
                    purchased_at: None,
                    harvest_id: harvest,
                })
                .unwrap()
            };
        let pending = purchase(
            kit.producer,
            kit.soybean.id,
            Some(kit.harvest.id),
            "2026-03-12",
            5,
        );
        let mut spot = purchase(
            kit.producer,
            kit.soybean.id,
            Some(kit.harvest.id),
            "2026-03-10",
            10,
        );
        spot.price_at_spot(SpotPrice::new(lousa.id(), 6_000, 100).unwrap())
            .unwrap();
        let mut by_contract = purchase(
            kit.producer,
            kit.soybean.id,
            Some(kit.harvest.id),
            "2026-03-11",
            20,
        );
        by_contract
            .price_by_contract(buying.id(), 6_000, None)
            .unwrap();
        let mut canceled = purchase(other_producer, kit.corn.id, None, "2026-03-09", 3);
        canceled.undo(false, Some("insufficient_stock"));
        for purchase in [&pending, &spot, &by_contract, &canceled] {
            changes.purchases.push(Stored::New(purchase.clone()));
        }

        let sale = |buyer: Option<Uuid>,
                    product: Uuid,
                    harvest: Option<Uuid>,
                    at: &str,
                    ticket: Option<Uuid>,
                    count: i64| {
            Sale::new(SaleDraft {
                company_id,
                movement_id: Uuid::now_v7(),
                movement_kind: MovementKind::Exit,
                ticket_id: ticket,
                buyer_id: buyer,
                product_id: product,
                quantity: sacks(count),
                occurred_at: moment(at),
                harvest_id: harvest,
            })
            .unwrap()
        };
        let waiting = sale(
            None,
            kit.soybean.id,
            Some(kit.harvest.id),
            "2026-03-13T15:00:00Z",
            Some(other_ticket),
            4,
        );
        let mut typed = sale(
            Some(kit.buyer),
            kit.soybean.id,
            Some(kit.harvest.id),
            "2026-03-11T15:00:00Z",
            Some(ticket),
            6,
        );
        typed.price_typed(6_500, None).unwrap();
        let mut by_fixation = sale(
            Some(kit.buyer),
            kit.soybean.id,
            Some(kit.harvest.id),
            "2026-03-12T15:00:00Z",
            None,
            2,
        );
        by_fixation
            .allocate_to_be_fixed(selling.id(), None)
            .unwrap();
        let mut dropped = sale(
            Some(other_producer),
            kit.corn.id,
            None,
            "2026-03-10T15:00:00Z",
            None,
            1,
        );
        dropped.cancel().unwrap();
        for sale in [&waiting, &typed, &by_fixation, &dropped] {
            changes.sales.push(Stored::New(sale.clone()));
        }

        let withdrawal = |producer: Uuid, at: &str, ticket: Option<Uuid>, harvest: Option<Uuid>| {
            Withdrawal::new(WithdrawalDraft {
                company_id,
                movement_id: Uuid::now_v7(),
                ticket_id: ticket,
                producer_id: producer,
                product_id: kit.soybean.id,
                quantity: sacks(7),
                occurred_at: moment(at),
                harvest_id: harvest,
            })
            .unwrap()
        };
        let waiting_fee = withdrawal(
            kit.producer,
            "2026-03-14T15:00:00Z",
            Some(ticket),
            Some(kit.harvest.id),
        );
        let mut charged = withdrawal(
            kit.producer,
            "2026-03-13T15:00:00Z",
            None,
            Some(kit.harvest.id),
        );
        charged.charge_fee(350).unwrap();
        let mut undone = withdrawal(
            other_producer,
            "2026-03-12T15:00:00Z",
            Some(other_ticket),
            None,
        );
        undone.undo(false);
        for withdrawal in [&waiting_fee, &charged, &undone] {
            changes.withdrawals.push(Stored::New(withdrawal.clone()));
        }

        let input = |supplier: Uuid, on: &str, product: Uuid| {
            InputPurchase::new(InputPurchaseDraft {
                company_id,
                supplier_id: supplier,
                invoice_number: None,
                purchased_on: date(on),
                category_id: categories[6].id(),
                items: vec![InputPurchaseItem::new(product, 100, 5_000).unwrap()],
            })
            .unwrap()
        };
        let diesel = input(kit.supplier, "2026-03-10", kit.diesel.id);
        let mut reverted = input(other_producer, "2026-03-11", Uuid::now_v7());
        reverted.undo(true);
        for purchase in [&diesel, &reverted] {
            changes.input_purchases.push(Stored::New(purchase.clone()));
        }

        let freight = |ticket: Option<Uuid>, carrier: Uuid, pays: bool| {
            Freight::new(
                company_id,
                ticket,
                FreightTermsDraft {
                    carrier_id: carrier,
                    terms: FreightTerms::Cif,
                    company_pays: pays,
                    payment: pays.then(|| {
                        FreightPayment::new(
                            FreightMethod::PerKm,
                            350,
                            Some(Decimal::new(1205, 1)),
                            date("2026-04-10"),
                        )
                        .unwrap()
                    }),
                    informed_value: None,
                },
            )
            .unwrap()
        };
        for freight in [
            freight(Some(ticket), kit.carrier, true),
            freight(Some(other_ticket), kit.carrier, false),
            freight(None, other_producer, true),
        ] {
            changes.freights.push(Stored::New(freight));
        }

        let account = Account::new(
            company_id,
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let other_account = Account::new(
            company_id,
            "Banco",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut first_title =
            pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 1_000)]);
        let mut second_title =
            pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 1_000)]);
        let settlement = |title: &mut Title, account: &Account, amount: i64, on: &str| {
            title.settle(1, amount).unwrap();
            Settlement::new(SettlementDraft {
                company_id,
                title_id: title.id(),
                installment_number: 1,
                account_id: account.id(),
                amount,
                interest: 0,
                discount: 0,
                settled_on: date(on),
            })
            .unwrap()
        };
        let settlements = [
            settlement(&mut first_title, &account, 100, "2026-04-01"),
            settlement(&mut first_title, &other_account, 200, "2026-04-05"),
            settlement(&mut second_title, &account, 300, "2026-04-05"),
        ];
        changes.accounts.push(Stored::New(account));
        changes.accounts.push(Stored::New(other_account));
        changes.titles.push(Stored::New(first_title));
        changes.titles.push(Stored::New(second_title));
        for settlement in &settlements {
            changes.settlements.push(Stored::New(settlement.clone()));
        }

        pg.save(changes.clone()).await;
        assert!(kit.repositories.unit_of_work.commit(changes).await.unwrap());
        Fixture {
            producer: kit.producer,
            other_producer,
            ticket,
            other_ticket,
            purchase_contract: buying.id(),
            first_sale: waiting.id(),
            harvests: [kit.harvest.id, kit.old_harvest.id],
        }
    }

    #[sqlx::test(migrations = false)]
    async fn every_list_filter_of_the_database_matches_the_fake(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let fixture = seed(&pg).await;
        let company_id = pg.company_id();
        let (real, fake) = (&pg.repositories, &pg.kit.repositories);
        let page = PageRequest::new(Some(1), Some(100)).unwrap();
        let statuses = [
            None,
            Some(CommercialStatus::Pending),
            Some(CommercialStatus::Priced),
            Some(CommercialStatus::Canceled),
            Some(CommercialStatus::Reverted),
        ];
        let periods = [
            DatePeriod::default(),
            period(Some("2026-03-11"), None),
            period(None, Some("2026-03-11")),
            period(Some("2026-03-11"), Some("2026-03-12")),
        ];

        for status in statuses {
            for period in periods {
                let filter = PurchaseFilter {
                    status,
                    period,
                    ..PurchaseFilter::default()
                };
                let (a, b) = (
                    real.purchases
                        .list(company_id, &filter, &page)
                        .await
                        .unwrap(),
                    fake.purchases
                        .list(company_id, &filter, &page)
                        .await
                        .unwrap(),
                );
                assert_eq!(ids(&a, Purchase::id), ids(&b, Purchase::id), "{filter:?}");
                assert_eq!(a.total, b.total, "{filter:?}");

                let filter = SaleFilter {
                    status,
                    period,
                    ..SaleFilter::default()
                };
                let (a, b) = (
                    real.sales.list(company_id, &filter, &page).await.unwrap(),
                    fake.sales.list(company_id, &filter, &page).await.unwrap(),
                );
                assert_eq!(ids(&a, Sale::id), ids(&b, Sale::id), "{filter:?}");
                assert_eq!(a.total, b.total, "{filter:?}");

                let filter = WithdrawalFilter {
                    status,
                    period,
                    ..WithdrawalFilter::default()
                };
                let (a, b) = (
                    real.withdrawals
                        .list(company_id, &filter, &page)
                        .await
                        .unwrap(),
                    fake.withdrawals
                        .list(company_id, &filter, &page)
                        .await
                        .unwrap(),
                );
                assert_eq!(
                    ids(&a, Withdrawal::id),
                    ids(&b, Withdrawal::id),
                    "{filter:?}"
                );
                assert_eq!(a.total, b.total, "{filter:?}");
            }
        }
        for producer in [None, Some(fixture.producer), Some(fixture.other_producer)] {
            for harvest in [None, Some(fixture.harvests[0]), Some(fixture.harvests[1])] {
                for product in [None, Some(pg.kit.soybean.id), Some(pg.kit.corn.id)] {
                    let filter = PurchaseFilter {
                        producer_id: producer,
                        harvest_id: harvest,
                        product_id: product,
                        ..PurchaseFilter::default()
                    };
                    let (a, b) = (
                        real.purchases
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                        fake.purchases
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                    );
                    assert_eq!(ids(&a, Purchase::id), ids(&b, Purchase::id), "{filter:?}");
                    assert_eq!(a.total, b.total, "{filter:?}");

                    let filter = WithdrawalFilter {
                        producer_id: producer,
                        harvest_id: harvest,
                        product_id: product,
                        ..WithdrawalFilter::default()
                    };
                    let (a, b) = (
                        real.withdrawals
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                        fake.withdrawals
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                    );
                    assert_eq!(
                        ids(&a, Withdrawal::id),
                        ids(&b, Withdrawal::id),
                        "{filter:?}"
                    );
                    assert_eq!(a.total, b.total, "{filter:?}");

                    let filter = SaleFilter {
                        buyer_id: producer,
                        harvest_id: harvest,
                        product_id: product,
                        ..SaleFilter::default()
                    };
                    let (a, b) = (
                        real.sales.list(company_id, &filter, &page).await.unwrap(),
                        fake.sales.list(company_id, &filter, &page).await.unwrap(),
                    );
                    assert_eq!(ids(&a, Sale::id), ids(&b, Sale::id), "{filter:?}");
                    assert_eq!(a.total, b.total, "{filter:?}");
                }
            }
        }
        for ticket in [None, Some(fixture.ticket), Some(fixture.other_ticket)] {
            let filter = WithdrawalFilter {
                ticket_id: ticket,
                ..WithdrawalFilter::default()
            };
            let (a, b) = (
                real.withdrawals
                    .list(company_id, &filter, &page)
                    .await
                    .unwrap(),
                fake.withdrawals
                    .list(company_id, &filter, &page)
                    .await
                    .unwrap(),
            );
            assert_eq!(
                ids(&a, Withdrawal::id),
                ids(&b, Withdrawal::id),
                "{filter:?}"
            );
            let filter = SaleFilter {
                ticket_id: ticket,
                ..SaleFilter::default()
            };
            let (a, b) = (
                real.sales.list(company_id, &filter, &page).await.unwrap(),
                fake.sales.list(company_id, &filter, &page).await.unwrap(),
            );
            assert_eq!(ids(&a, Sale::id), ids(&b, Sale::id), "{filter:?}");
            let filter = FreightFilter {
                ticket_id: ticket,
                ..FreightFilter::default()
            };
            let (a, b) = (
                real.freights
                    .list(company_id, &filter, &page)
                    .await
                    .unwrap(),
                fake.freights
                    .list(company_id, &filter, &page)
                    .await
                    .unwrap(),
            );
            assert_eq!(ids(&a, Freight::id), ids(&b, Freight::id), "{filter:?}");
            assert_eq!(a.total, b.total, "{filter:?}");
        }
        let filter = SaleFilter {
            movement_id: Some(fixture.first_sale),
            ..SaleFilter::default()
        };
        assert_eq!(
            real.sales
                .list(company_id, &filter, &page)
                .await
                .unwrap()
                .total,
            fake.sales
                .list(company_id, &filter, &page)
                .await
                .unwrap()
                .total
        );
        let filter = PurchaseFilter {
            contract_id: Some(fixture.purchase_contract),
            ..PurchaseFilter::default()
        };
        let (a, b) = (
            real.purchases
                .list(company_id, &filter, &page)
                .await
                .unwrap(),
            fake.purchases
                .list(company_id, &filter, &page)
                .await
                .unwrap(),
        );
        assert_eq!(ids(&a, Purchase::id), ids(&b, Purchase::id));
        assert_eq!(a.total, 1);

        for status in [
            None,
            Some(InputPurchaseStatus::Registered),
            Some(InputPurchaseStatus::Reverted),
            Some(InputPurchaseStatus::Canceled),
        ] {
            for product in [None, Some(pg.kit.diesel.id)] {
                for (supplier, alike_supplier_id, alike_category_id) in [
                    (None, None, None),
                    (Some(pg.kit.supplier), None, None),
                    (None, Some(pg.kit.supplier), None),
                    (None, None, Some(pg.kit.category("Combustível").id())),
                    (None, Some(pg.kit.supplier), Some(Uuid::now_v7())),
                    (None, None, Some(Uuid::now_v7())),
                ] {
                    let filter = InputPurchaseFilter {
                        alike_supplier_id,
                        alike_category_id,
                        status,
                        product_id: product,
                        supplier_id: supplier,
                        period: period(Some("2026-03-10"), Some("2026-03-10")),
                        in_barter: None,
                        pending_delivery: None,
                    };
                    let (a, b) = (
                        real.input_purchases
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                        fake.input_purchases
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                    );
                    assert_eq!(
                        ids(&a, InputPurchase::id),
                        ids(&b, InputPurchase::id),
                        "{filter:?}"
                    );
                    assert_eq!(a.total, b.total, "{filter:?}");
                }
            }
        }
        let today = crate::enterprise::value_objects::calendar::today();
        for pays in [None, Some(true), Some(false)] {
            for carrier in [None, Some(pg.kit.carrier), Some(fixture.other_producer)] {
                for window in [
                    DatePeriod::default(),
                    DatePeriod::new(Some(today), Some(today)).unwrap(),
                    DatePeriod::new(None, Some(date("2020-01-01"))).unwrap(),
                ] {
                    let filter = FreightFilter {
                        carrier_id: carrier,
                        company_pays: pays,
                        period: window,
                        ..FreightFilter::default()
                    };
                    let (a, b) = (
                        real.freights
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                        fake.freights
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                    );
                    assert_eq!(ids(&a, Freight::id), ids(&b, Freight::id), "{filter:?}");
                    assert_eq!(a.total, b.total, "{filter:?}");
                }
            }
        }
        for kind in [None, Some(ContractKind::Purchase), Some(ContractKind::Sale)] {
            for open in [None, Some(true), Some(false)] {
                for modality in [
                    None,
                    Some(PaymentModality::Term),
                    Some(PaymentModality::OnFixation),
                    Some(PaymentModality::OnDelivery),
                ] {
                    let filter = ContractFilter {
                        kind,
                        open,
                        payment_modality: modality,
                        ..ContractFilter::default()
                    };
                    let (a, b) = (
                        real.contracts
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                        fake.contracts
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                    );
                    assert_eq!(ids(&a, Contract::id), ids(&b, Contract::id), "{filter:?}");
                    assert_eq!(a.total, b.total, "{filter:?}");
                }
            }
        }
        let first_page = PageRequest::new(Some(1), Some(2)).unwrap();
        let second_page = PageRequest::new(Some(2), Some(2)).unwrap();
        let all = real
            .contracts
            .list(company_id, &ContractFilter::default(), &page)
            .await
            .unwrap();
        let (one, two) = (
            real.contracts
                .list(company_id, &ContractFilter::default(), &first_page)
                .await
                .unwrap(),
            real.contracts
                .list(company_id, &ContractFilter::default(), &second_page)
                .await
                .unwrap(),
        );
        assert_eq!(one.total, all.total);
        assert_eq!(
            [ids(&one, Contract::id), ids(&two, Contract::id)].concat(),
            ids(&all, Contract::id)
        );

        let stored = real
            .settlements
            .list(company_id, &SettlementFilter::default(), &page)
            .await
            .unwrap();
        let first = stored.items[0].title_id();
        let account = stored.items[0].account_id();
        for title in [None, Some(first)] {
            for account_id in [None, account] {
                for window in [
                    DatePeriod::default(),
                    period(Some("2026-04-05"), None),
                    period(None, Some("2026-04-01")),
                ] {
                    let filter = SettlementFilter {
                        title_id: title,
                        account_id,
                        period: window,
                        hide_pay: false,
                    };
                    let (a, b) = (
                        real.settlements
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                        fake.settlements
                            .list(company_id, &filter, &page)
                            .await
                            .unwrap(),
                    );
                    assert_eq!(
                        ids(&a, Settlement::id),
                        ids(&b, Settlement::id),
                        "{filter:?}"
                    );
                    assert_eq!(a.total, b.total, "{filter:?}");
                }
            }
        }
        let links = real
            .links
            .list(company_id, &ContractLinkFilter::default(), &page)
            .await
            .unwrap();
        assert_eq!(links.total, 1);
        let filter = ContractLinkFilter {
            purchase_contract_id: Some(fixture.purchase_contract),
            ..ContractLinkFilter::default()
        };
        assert_eq!(
            real.links
                .list(company_id, &filter, &page)
                .await
                .unwrap()
                .total,
            fake.links
                .list(company_id, &filter, &page)
                .await
                .unwrap()
                .total
        );
    }
}

mod withholdings {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::traits::purchase_withholding_repository::PurchaseWithholdingFilter;
    use crate::application::repositories::traits::withholding_tax_repository::WithholdingTaxFilter;
    use crate::application::usecases::category::list::{
        ListCategoriesRequest, ListCategoriesUseCase,
    };
    use crate::application::usecases::fixtures::{inbox, moment};
    use crate::application::usecases::purchase::register::{
        RegisterPurchaseRequest, RegisterPurchaseUseCase,
    };
    use crate::application::usecases::purchase::reject::{
        RejectPurchaseRequest, RejectPurchaseUseCase,
    };
    use crate::application::usecases::purchase::update::{
        UpdatePurchaseRequest, UpdatePurchaseUseCase,
    };
    use crate::application::usecases::purchase::{ContractInput, SpotPriceInput};
    use crate::enterprise::entities::board_price::{BoardPrice, BoardPriceRecord};
    use crate::enterprise::entities::producer_withholding::ProducerWithholding;
    use crate::enterprise::entities::purchase::Purchase;
    use crate::enterprise::entities::withholding_tax::{WithholdingTax, WithholdingTaxDraft};
    use crate::enterprise::value_objects::category_kind::CategoryKind;
    use crate::enterprise::value_objects::producer_note::ProducerNote;
    use crate::enterprise::value_objects::system_category::SystemCategory;
    use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
    use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

    const WITHHOLDINGS_VERSION: i64 = 20261017111229;

    fn tax(pg: &Pg, name: &str, rate: i32, active: bool) -> WithholdingTax {
        WithholdingTax::new(WithholdingTaxDraft {
            company_id: pg.company_id(),
            name,
            rate: WithholdingRate::new(rate).unwrap(),
            withheld_by_default: true,
            active,
            payee_id: pg.kit.government,
            due_day: 20,
            due_day_adjustment:
                crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment::None,
        })
        .unwrap()
    }

    async fn ready(pool: &PgPool) -> (Pg, WithholdingTax) {
        let pg = Pg::new(pool).await;
        pg.kit.stock.set(
            pg.company_id(),
            pg.kit.soybean.id,
            Some(pg.kit.producer),
            Some(pg.kit.harvest.id),
            sacks(100_000),
        );
        pg.categories().await;
        let funrural = tax(&pg, "Funrural", 163, true);
        let mut changes = pg.audited(funrural.id());
        changes.board_prices.push(
            BoardPrice::restore(BoardPriceRecord {
                id: Uuid::now_v7(),
                company_id: pg.company_id(),
                product_id: pg.kit.soybean.id,
                effective_at: moment("2026-01-01T11:00:00Z"),
                price_per_sack: 6_000,
                created_at: Utc::now(),
            })
            .unwrap(),
        );
        changes
            .withholding_taxes
            .push(Stored::New(funrural.clone()));
        pg.save(changes).await;
        (pg, funrural)
    }

    fn purchase_request(pg: &Pg, purchased_on: &str, priced: bool) -> RegisterPurchaseRequest {
        RegisterPurchaseRequest {
            farm: false,
            retry: None,
            producer_id: pg.kit.producer,
            product_id: pg.kit.soybean.id,
            harvest_id: Some(pg.kit.harvest.id),
            quantity: sacks(500),
            purchased_on: date(purchased_on),
            purchased_at: None,
            spot_price: priced.then_some(SpotPriceInput {
                board_price_id: None,
                premium: None,
            }),
            contract: None,
            producer_note: Some(ProducerNote::WithNote),
            withholding_tax_ids: None,
            withholding_reason: None,
            installments: None,
        }
    }

    async fn register(pg: &Pg, purchased_on: &str, priced: bool) -> Purchase {
        RegisterPurchaseUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), purchase_request(pg, purchased_on, priced))
            .await
            .unwrap()
            .data
    }

    async fn reject(pg: &Pg, purchase: &Purchase) -> Purchase {
        RejectPurchaseUseCase::new(pg.repositories.clone())
            .handle(
                &pg.kit.system(),
                RejectPurchaseRequest {
                    purchase_id: purchase.id(),
                    code: "insufficient_stock".to_string(),
                    inbox: inbox("finance.PurchaseRejected"),
                },
            )
            .await
            .unwrap()
            .data
            .unwrap()
    }

    async fn month_payables(pg: &Pg) -> Vec<Title> {
        let mut titles = pg
            .repositories
            .titles
            .list(
                pg.company_id(),
                &TitleFilter {
                    origin: Some(TitleOriginKind::MonthlyWithholding),
                    ..TitleFilter::default()
                },
                date("2026-01-01"),
                &PageRequest::new(None, Some(100)).unwrap(),
            )
            .await
            .unwrap()
            .items;
        titles.sort_by_key(|title| title.installments()[0].due_on());
        titles
    }

    #[sqlx::test(migrations = false)]
    async fn purchases_of_one_month_at_the_same_time_wait_for_each_other_and_both_grow_it(
        pool: PgPool,
    ) {
        let (pg, _) = ready(&pool).await;
        let months = [
            "2026-01-10",
            "2026-02-10",
            "2026-03-10",
            "2026-04-10",
            "2026-05-10",
            "2026-06-10",
        ];

        for purchased_on in months {
            let usecase = RegisterPurchaseUseCase::new(pg.repositories.clone(), pg.ports());
            let (first, second) = (pg.owner(), pg.owner());
            let (one, two) = tokio::join!(
                usecase.handle(&first, purchase_request(&pg, purchased_on, true)),
                usecase.handle(&second, purchase_request(&pg, purchased_on, true)),
            );
            assert!(one.is_ok() && two.is_ok(), "{purchased_on}");
        }

        let payables = month_payables(&pg).await;
        assert_eq!(payables.len(), months.len());
        assert!(payables.iter().all(|title| title.amount() == 97_800));
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.monthly_withholdings WHERE company_id = $1",
                pg.company_id()
            )
            .await,
            6
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_tax_removed_while_a_purchase_withholds_it_never_stays_on_the_purchase(pool: PgPool) {
        use crate::application::usecases::withholding_tax::remove::{
            RemoveWithholdingTaxRequest, RemoveWithholdingTaxUseCase,
        };

        let (pg, _) = ready(&pool).await;
        for round in 0..ROUNDS {
            let raced = tax(&pg, &format!("Taxa {round}"), 1, true);
            let mut changes = pg.audited(raced.id());
            changes.withholding_taxes.push(Stored::New(raced.clone()));
            pg.save(changes).await;
            let register = RegisterPurchaseUseCase::new(pg.repositories.clone(), pg.ports());
            let remove = RemoveWithholdingTaxUseCase::new(pg.repositories.clone());
            let (clerk, owner) = (pg.owner(), pg.owner());

            let (registered, removed) = tokio::join!(
                register.handle(&clerk, purchase_request(&pg, "2026-03-10", true)),
                remove.handle(
                    &owner,
                    RemoveWithholdingTaxRequest {
                        id: raced.id(),
                        reason: Some("Cadastrado em dobro".to_string()),
                    }
                ),
            );

            let (withheld, gone): (bool, bool) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM finance.purchase_withholdings WHERE tax_id = $1),
                        (SELECT deleted_at IS NOT NULL FROM finance.withholding_taxes WHERE id = $1)",
            )
            .bind(raced.id())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert!(!(withheld && gone), "round {round}");
            assert!(registered.is_ok() || removed.is_ok(), "round {round}");
            for failed in [registered.err(), removed.err()].into_iter().flatten() {
                assert!(
                    matches!(
                        failed,
                        UseCaseError::Repository(RepositoryError::Conflict(_))
                            | UseCaseError::Domain(shared_kernel::DomainError::Rule {
                                code: "withholding_tax_in_use",
                                ..
                            })
                    ),
                    "round {round}: {failed:?}"
                );
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_purchase_naming_a_tax_removed_meanwhile_writes_nothing(pool: PgPool) {
        let (pg, funrural) = ready(&pool).await;
        let mut purchase = Purchase::new(crate::enterprise::entities::purchase::PurchaseDraft {
            company_id: pg.company_id(),
            producer_id: pg.kit.producer,
            product_id: pg.kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        let mut removed = funrural.clone();
        removed.remove();
        let mut removal = pg.audited(removed.id());
        removal.withholding_taxes.push(Stored::Changed(removed));
        pg.save(removal).await;

        let mut changes = pg.audited(purchase.id());
        changes.purchases.push(Stored::New(purchase.clone()));

        assert!(matches!(
            pg.repositories.unit_of_work.commit(changes).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            pg.repositories
                .purchases
                .find(pg.company_id(), purchase.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    fn pending_purchase_with(pg: &Pg, tax: &WithholdingTax) -> Purchase {
        let mut purchase = Purchase::new(crate::enterprise::entities::purchase::PurchaseDraft {
            company_id: pg.company_id(),
            producer_id: pg.kit.producer,
            product_id: pg.kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        purchase.withhold(std::slice::from_ref(tax)).unwrap();
        purchase
    }

    #[sqlx::test(migrations = false)]
    async fn a_purchase_waits_for_a_removal_in_flight_and_is_refused_once_it_commits(pool: PgPool) {
        let (pg, funrural) = ready(&pool).await;
        let purchase = pending_purchase_with(&pg, &funrural);
        let mut changes = pg.audited(purchase.id());
        changes.purchases.push(Stored::New(purchase.clone()));
        let mut removal = pool.begin().await.unwrap();
        sqlx::query("UPDATE finance.withholding_taxes SET deleted_at = now() WHERE id = $1")
            .bind(funrural.id())
            .execute(&mut *removal)
            .await
            .unwrap();
        let attempt = pg.repositories.unit_of_work.commit(changes);
        tokio::pin!(attempt);

        let blocked = tokio::time::timeout(std::time::Duration::from_millis(500), &mut attempt)
            .await
            .is_err();
        removal.commit().await.unwrap();

        assert!(blocked);
        assert!(matches!(attempt.await, Err(RepositoryError::Conflict(_))));
        assert!(
            pg.repositories
                .purchases
                .find(pg.company_id(), purchase.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removal_waits_for_a_purchase_in_flight_and_is_refused_once_it_commits(pool: PgPool) {
        let (pg, funrural) = ready(&pool).await;
        let purchase = pending_purchase_with(&pg, &funrural);
        let mut changes = pg.audited(purchase.id());
        changes.purchases.push(Stored::New(purchase.clone()));
        pg.save(changes).await;
        sqlx::query("DELETE FROM finance.purchase_withholdings WHERE purchase_id = $1")
            .bind(purchase.id())
            .execute(&pool)
            .await
            .unwrap();
        let mut in_flight = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM finance.withholding_taxes WHERE id = $1 FOR SHARE")
            .bind(funrural.id())
            .execute(&mut *in_flight)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO finance.purchase_withholdings (purchase_id, tax_id, name, rate, amount, status)
             VALUES ($1, $2, 'Funrural', 163, NULL, 'withheld')",
        )
        .bind(purchase.id())
        .bind(funrural.id())
        .execute(&mut *in_flight)
        .await
        .unwrap();
        let mut removed = funrural.clone();
        removed.remove();
        let mut changes = pg.audited(removed.id());
        changes.withholding_taxes.push(Stored::Changed(removed));
        let attempt = pg.repositories.unit_of_work.commit(changes);
        tokio::pin!(attempt);

        let blocked = tokio::time::timeout(std::time::Duration::from_millis(500), &mut attempt)
            .await
            .is_err();
        in_flight.commit().await.unwrap();

        assert!(blocked);
        assert!(matches!(attempt.await, Err(RepositoryError::Conflict(_))));
        let gone: bool = sqlx::query_scalar(
            "SELECT deleted_at IS NOT NULL FROM finance.withholding_taxes WHERE id = $1",
        )
        .bind(funrural.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!gone);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purchase_is_read_back_with_its_withholdings(pool: PgPool) {
        let (pg, funrural) = ready(&pool).await;
        let pending = register(&pg, "2026-03-10", false).await;
        let priced = register(&pg, "2026-03-11", true).await;

        for purchase in [pending, priced] {
            let stored = pg
                .repositories
                .purchases
                .find(pg.company_id(), purchase.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(stored, purchase);
            assert_eq!(stored.withholdings()[0].tax_id(), funrural.id());
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_purchase_above_its_contract_is_read_back_and_exported_in_its_two_prices(
        pool: PgPool,
    ) {
        let (pg, _) = ready(&pool).await;
        let company_id = pg.company_id();
        let contract = Contract::new(
            company_id,
            ContractTerms {
                kind: ContractKind::Purchase,
                partner_id: pg.kit.producer,
                product_id: pg.kit.soybean.id,
                harvest_id: pg.kit.harvest.id,
                quantity: Some(sacks(300)),
                agreed_value: None,
                pricing: Pricing::Fixed(11_000),
                premium: None,
                payment_modality: PaymentModality::OnDelivery,
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        pg.save_contract(&contract).await;

        let purchase = RegisterPurchaseUseCase::new(pg.repositories.clone(), pg.ports())
            .typing_price(Some(12_000))
            .confirming_over_contract(true)
            .seeing_over_contract(Some(sacks(200)))
            .handle(
                &pg.owner(),
                RegisterPurchaseRequest {
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..purchase_request(&pg, "2026-03-11", false)
                },
            )
            .await
            .unwrap()
            .data;

        let stored = pg
            .repositories
            .purchases
            .find(company_id, purchase.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored, purchase);
        assert_eq!(stored.over_contract().unwrap().quantity, sacks(200));
        let totals = pg
            .repositories
            .contracts
            .totals(company_id, &[contract.id()])
            .await
            .unwrap();
        let delivered = &totals[&contract.id()];
        assert_eq!(delivered.delivered, sacks(500));
        assert_eq!(delivered.delivered_value, 3_300_000 + 2_400_000);

        let files = crate::infra::database::export::export_company(&pool, company_id)
            .await
            .unwrap();
        let items = files
            .iter()
            .find(|file| file.path() == "financeiro/itens_das_compras.csv")
            .unwrap();
        let text = String::from_utf8(items.bytes().to_vec()).unwrap();
        assert_eq!(
            text.lines().skip(1).collect::<Vec<_>>(),
            [
                format!("{};1;18000;110,00;;33000,00", purchase.id()),
                format!("{};2;12000;120,00;;24000,00", purchase.id()),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_withheld_list_shows_each_amount_with_its_month_payable_and_the_totals(
        pool: PgPool,
    ) {
        let (pg, funrural) = ready(&pool).await;
        let first = register(&pg, "2026-03-10", true).await;
        let second = register(&pg, "2026-03-25", true).await;
        register(&pg, "2026-03-12", false).await;
        register(&pg, "2026-04-02", true).await;
        let mut march = month_payables(&pg).await[0].clone();
        march.settle(1, 97_800).unwrap();
        let mut paid = pg.audited(march.id());
        paid.titles.push(Stored::Changed(march.clone()));
        pg.save(paid).await;
        let reverted = reject(&pg, &second).await;
        assert_eq!(
            reverted.withholdings()[0].status(),
            WithholdingStatus::Reverted
        );
        let in_march = |filter: PurchaseWithholdingFilter| PurchaseWithholdingFilter {
            period: DatePeriod::new(Some(date("2026-03-01")), Some(date("2026-03-31"))).unwrap(),
            ..filter
        };
        let repository = pg.repositories.purchase_withholdings.clone();
        let company_id = pg.company_id();
        let list = |filter| {
            let repository = repository.clone();
            async move { repository.list(company_id, &filter, &page()).await.unwrap() }
        };

        let all = list(in_march(PurchaseWithholdingFilter::default())).await;

        type Row = (
            Uuid,
            i64,
            WithholdingStatus,
            Option<(Uuid, i64, &'static str, i64)>,
        );
        let rows: Vec<Row> = all
            .items
            .iter()
            .map(|entry| {
                (
                    entry.purchase_id,
                    entry.amount,
                    entry.status,
                    entry.guide.as_ref().map(|guide| {
                        (
                            guide.title_id,
                            guide.number,
                            guide.status(),
                            guide.difference,
                        )
                    }),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    second.id(),
                    48_900,
                    WithholdingStatus::Reverted,
                    Some((march.id(), 1, "settled", 48_900))
                ),
                (
                    first.id(),
                    48_900,
                    WithholdingStatus::Withheld,
                    Some((march.id(), 1, "settled", 48_900))
                ),
            ]
        );
        assert_eq!(all.total, 2);
        assert_eq!(all.items[1].gross_value, 3_000_000);
        assert_eq!(all.items[1].tax_name, "Funrural");
        assert_eq!(all.items[1].rate.hundredths(), 163);
        assert_eq!(all.totals.len(), 1);
        assert_eq!(
            (
                all.totals[0].tax_id,
                all.totals[0].name.as_str(),
                all.totals[0].amount,
                all.totals[0].reverted
            ),
            (funrural.id(), "Funrural", 97_800, 48_900)
        );
        let only_reverted = list(in_march(PurchaseWithholdingFilter {
            status: Some(WithholdingStatus::Reverted),
            ..PurchaseWithholdingFilter::default()
        }))
        .await;
        assert_eq!(only_reverted.items.len(), 1);
        assert_eq!(only_reverted.totals[0].amount, 48_900);
        let other_producer = list(in_march(PurchaseWithholdingFilter {
            producer_id: Some(pg.kit.buyer),
            ..PurchaseWithholdingFilter::default()
        }))
        .await;
        assert!(other_producer.items.is_empty() && other_producer.totals.is_empty());
        let other_tax = list(in_march(PurchaseWithholdingFilter {
            tax_id: Some(Uuid::now_v7()),
            ..PurchaseWithholdingFilter::default()
        }))
        .await;
        assert_eq!(other_tax.total, 0);
        let foreign = pg
            .repositories
            .purchase_withholdings
            .list(
                Uuid::now_v7(),
                &in_march(PurchaseWithholdingFilter::default()),
                &page(),
            )
            .await
            .unwrap();
        assert_eq!(foreign.total, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_month_payable_emptied_without_payment_is_removed_and_comes_back_with_a_new_purchase(
        pool: PgPool,
    ) {
        let (pg, _) = ready(&pool).await;
        let first = register(&pg, "2026-03-10", true).await;
        let second = register(&pg, "2026-03-25", true).await;

        UpdatePurchaseUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                UpdatePurchaseRequest {
                    id: second.id(),
                    withholding_tax_ids: Some(vec![]),
                    withholding_reason: Some("Produtor isento por liminar".to_string()),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(month_payables(&pg).await[0].amount(), 48_900);
        reject(&pg, &first).await;
        assert!(month_payables(&pg).await.is_empty());
        register(&pg, "2026-03-28", true).await;

        let payables = month_payables(&pg).await;
        assert_eq!(payables.len(), 1);
        assert_eq!(payables[0].amount(), 48_900);
        assert_eq!(payables[0].description(), "Funrural retido em 03/2026");
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.monthly_withholdings WHERE company_id = $1",
                pg.company_id()
            )
            .await,
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_tax_left_out_of_a_purchase_leaves_its_rows_and_can_then_be_removed(pool: PgPool) {
        use crate::application::usecases::withholding_tax::remove::{
            RemoveWithholdingTaxRequest, RemoveWithholdingTaxUseCase,
        };

        let (pg, funrural) = ready(&pool).await;
        let senar = tax(&pg, "Senar", 20, true);
        let mut changes = pg.audited(senar.id());
        changes.withholding_taxes.push(Stored::New(senar.clone()));
        pg.save(changes).await;
        let purchase = RegisterPurchaseUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    withholding_tax_ids: Some(vec![funrural.id(), senar.id()]),
                    ..purchase_request(&pg, "2026-03-10", true)
                },
            )
            .await
            .unwrap()
            .data;
        let rows = "SELECT count(*) FROM finance.purchase_withholdings WHERE purchase_id = $1";
        assert_eq!(pg.count(rows, purchase.id()).await, 2);
        let remove = |id: Uuid| {
            let usecase = RemoveWithholdingTaxUseCase::new(pg.repositories.clone());
            let owner = pg.owner();
            async move {
                let reason = Some("Cadastrado em dobro".to_string());
                usecase
                    .handle(&owner, RemoveWithholdingTaxRequest { id, reason })
                    .await
            }
        };
        assert!(matches!(
            remove(senar.id()).await,
            Err(shared_kernel::UseCaseError::Domain(
                shared_kernel::DomainError::Rule {
                    code: "withholding_tax_in_use",
                    ..
                }
            ))
        ));

        let changed = UpdatePurchaseUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    withholding_tax_ids: Some(vec![funrural.id()]),
                    withholding_reason: Some("Produtor isento por liminar".to_string()),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(pg.count(rows, purchase.id()).await, 1);
        let stored = pg
            .repositories
            .purchases
            .find(pg.company_id(), purchase.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.withholdings(), changed.withholdings());
        assert_eq!(stored.withheld_value(), Some(48_900));
        assert!(
            !pg.repositories
                .withholding_taxes
                .in_use(pg.company_id(), senar.id())
                .await
                .unwrap()
        );
        remove(senar.id()).await.unwrap();
        let payables = month_payables(&pg).await;
        assert_eq!(payables.len(), 1);
        assert_eq!(payables[0].amount(), 48_900);
    }

    #[sqlx::test(migrations = false)]
    async fn the_tax_registry_reads_and_guards_in_the_database(pool: PgPool) {
        let (pg, funrural) = ready(&pool).await;
        let inactive = tax(&pg, "Senar", 20, false);
        let mut removed = tax(&pg, "Antigo", 100, true);
        removed.remove();
        let mut changes = pg.audited(inactive.id());
        changes
            .withholding_taxes
            .push(Stored::New(inactive.clone()));
        changes.withholding_taxes.push(Stored::New(removed.clone()));
        changes.producer_withholdings.push(ProducerWithholding::new(
            pg.company_id(),
            pg.kit.producer,
            inactive.id(),
            true,
        ));
        pg.save(changes).await;
        register(&pg, "2026-03-10", true).await;
        let taxes = &pg.repositories.withholding_taxes;
        let company_id = pg.company_id();

        let names = |page: shared_kernel::Page<WithholdingTax>| {
            page.items
                .iter()
                .map(|tax| tax.name().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(
                taxes
                    .list(company_id, &WithholdingTaxFilter::default(), &page())
                    .await
                    .unwrap()
            ),
            ["Funrural", "Senar"]
        );
        assert_eq!(
            names(
                taxes
                    .list(
                        company_id,
                        &WithholdingTaxFilter {
                            active: Some(false)
                        },
                        &page()
                    )
                    .await
                    .unwrap()
            ),
            ["Senar"]
        );
        assert!(
            taxes
                .find(company_id, removed.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            taxes
                .find_many(company_id, &[removed.id(), funrural.id()])
                .await
                .unwrap()
                .len(),
            2
        );
        assert!(taxes.name_taken(company_id, "Senar", None).await.unwrap());
        assert!(!taxes.name_taken(company_id, "Antigo", None).await.unwrap());
        assert!(
            !taxes
                .name_taken(company_id, "Senar", Some(inactive.id()))
                .await
                .unwrap()
        );
        assert!(taxes.in_use(company_id, funrural.id()).await.unwrap());
        assert!(!taxes.in_use(company_id, inactive.id()).await.unwrap());
        let settings: Vec<(String, Option<bool>)> = taxes
            .of_producer(company_id, pg.kit.producer)
            .await
            .unwrap()
            .into_iter()
            .map(|producer_tax| (producer_tax.tax.name().to_string(), producer_tax.setting))
            .collect();
        assert_eq!(
            settings,
            [
                ("Funrural".to_string(), None),
                ("Senar".to_string(), Some(true))
            ]
        );

        let mut gone = inactive.clone();
        gone.remove();
        let mut removal = pg.audited(gone.id());
        removal.withholding_taxes.push(Stored::Changed(gone));
        pg.save(removal).await;
        let mut used = funrural.clone();
        used.remove();
        let mut refused = pg.audited(used.id());
        refused.withholding_taxes.push(Stored::Changed(used));
        assert!(matches!(
            pg.repositories.unit_of_work.commit(refused).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.producer_withholdings WHERE company_id = $1",
                company_id
            )
            .await,
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_with_categories_gets_impostos_retidos_from_its_own_category_of_that_name(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let mut changes = pg.audited(pg.company_id());
        for category in Category::defaults(pg.company_id())
            .unwrap()
            .into_iter()
            .filter(|category| category.system_key() != Some(SystemCategory::WithheldTax))
        {
            changes.categories.push(Stored::New(category));
        }
        let own =
            Category::new(pg.company_id(), "Impostos retidos", CategoryKind::Expense).unwrap();
        changes.categories.push(Stored::New(own.clone()));
        pg.save(changes).await;

        ListCategoriesUseCase::new(pg.repositories.clone())
            .handle(
                &pg.owner(),
                ListCategoriesRequest {
                    page: None,
                    per_page: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

        let system = pg
            .repositories
            .categories
            .system(pg.company_id(), SystemCategory::WithheldTax)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(system.id(), own.id());
        assert_eq!(system.name(), "Impostos retidos");
    }

    #[sqlx::test(migrations = false)]
    async fn the_purchases_before_the_release_have_no_withholdings_and_keep_their_payables(
        pool: PgPool,
    ) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(&pool).await.unwrap();
        sqlx::migrate!()
            .run_to(WITHHOLDINGS_VERSION - 1, &pool)
            .await
            .unwrap();
        let company_id = Uuid::now_v7();
        let (purchase_id, category_id, title_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        for statement in [
            "INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at)
             VALUES ($2, $1, 'Compra de grão', 'expense', 'grain_purchase', now())",
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
             VALUES ($3, $1, $1, $1, 30000000, '2026-03-10', 'priced', now())",
            "INSERT INTO finance.purchase_items (purchase_id, line, quantity, price_per_sack, value)
             VALUES ($3, 1, 30000000, 6000, 3000000)",
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ($4, $1, 'payable', $1, 'Compra de Soja em 10/03/2026', $2, 'purchase', $3,
                     now())",
            "INSERT INTO finance.installments (title_id, number, due_on, amount, settled)
             VALUES ($4, 1, '2026-03-10', 3000000, 0)",
        ] {
            sqlx::query(statement)
                .bind(company_id)
                .bind(category_id)
                .bind(purchase_id)
                .bind(title_id)
                .execute(&pool)
                .await
                .unwrap();
        }

        crate::migrate(&pool).await.unwrap();

        let repositories = pg_repositories(&pool);
        let purchase = repositories
            .purchases
            .find(company_id, purchase_id)
            .await
            .unwrap()
            .unwrap();
        assert!(purchase.withholdings().is_empty());
        assert_eq!(purchase.value(), Some(3_000_000));
        assert_eq!(purchase.net_value(), Some(3_000_000));
        let title = repositories
            .titles
            .find(company_id, title_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(title.amount(), 3_000_000);
        assert_eq!(title.version(), 0);
        let system_keys: Vec<String> =
            sqlx::query_scalar("SELECT system_key FROM finance.categories WHERE company_id = $1")
                .bind(company_id)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(system_keys, ["grain_purchase"]);
        for statement in [
            "INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at)
             VALUES (gen_random_uuid(), $1, 'Impostos retidos', 'expense', 'withheld_tax', now())",
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES (gen_random_uuid(), $1, 'payable', $1, 'Funrural retido em 03/2026', $2,
                     'monthly_withholding', gen_random_uuid(), now())",
        ] {
            sqlx::query(statement)
                .bind(company_id)
                .bind(category_id)
                .execute(&pool)
                .await
                .unwrap();
        }
    }
}

mod contract_numbers {
    use chrono::Datelike;

    use super::*;
    use crate::application::repositories::traits::contract_repository::ContractFilter;
    use crate::application::usecases::contract::next_number::{
        NextContractNumberRequest, NextContractNumberUseCase,
    };
    use crate::application::usecases::contract::register::{
        RegisterContractRequest, RegisterContractUseCase,
    };
    use crate::application::usecases::contract::update::{
        UpdateContractRequest, UpdateContractUseCase,
    };
    use crate::enterprise::value_objects::calendar::today;
    use crate::enterprise::value_objects::contract_number::ContractNumber;

    fn numbered(sequence: u32) -> String {
        format!("{sequence:03}/{}", today().year())
    }

    fn sale(pg: &Pg) -> RegisterContractRequest {
        RegisterContractRequest {
            retry: None,
            kind: "sale".to_string(),
            number: None,
            partner_id: pg.kit.buyer,
            product_id: pg.kit.soybean.id,
            harvest_id: Some(pg.kit.harvest.id),
            quantity: Some(sacks(100)),
            agreed_value: None,
            pricing: "fixed".to_string(),
            price_per_sack: Some(13_000),
            premium: None,
            payment_modality: "on_delivery".to_string(),
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-01-01"),
            delivery_until: date("2026-06-30"),
            notes: None,
            brokerage: None,
            quality_items: None,
            barter_purchase_ids: None,
            additional_buyer_ids: None,
        }
    }

    fn with_number(pg: &Pg, kind: ContractKind, number: &str) -> Contract {
        let mut contract = pg.sale_contract(100);
        if kind == ContractKind::Purchase {
            contract = Contract::new(
                pg.company_id(),
                ContractTerms {
                    kind,
                    partner_id: pg.kit.producer,
                    product_id: pg.kit.soybean.id,
                    harvest_id: pg.kit.harvest.id,
                    quantity: Some(sacks(100)),
                    agreed_value: None,
                    pricing: Pricing::Fixed(12_000),
                    premium: None,
                    payment_modality: PaymentModality::OnDelivery,
                    payment_term_days: None,
                    payment_due_on: None,
                    delivery_from: date("2026-01-01"),
                    delivery_until: date("2026-06-30"),
                    notes: None,
                },
            )
            .unwrap();
        }
        contract.set_number(ContractNumber::new(number).unwrap());
        contract
    }

    async fn commit(pg: &Pg, contract: &Contract) -> Result<bool, RepositoryError> {
        let mut changes = pg.audited(contract.id());
        changes.contracts.push(Stored::New(contract.clone()));
        pg.repositories.unit_of_work.commit(changes).await
    }

    async fn suggestion(pg: &Pg, kind: &str) -> String {
        NextContractNumberUseCase::new(pg.repositories.clone())
            .handle(
                &pg.owner(),
                NextContractNumberRequest {
                    kind: kind.to_string(),
                },
            )
            .await
            .unwrap()
            .data
            .as_str()
            .to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn contracts_registered_at_once_get_consecutive_numbers(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let usecase = RegisterContractUseCase::new(pg.repositories.clone(), pg.ports());
        let owner = pg.owner();

        for _ in 0..ROUNDS {
            let (first, second, third) = tokio::join!(
                usecase.handle(&owner, sale(&pg)),
                usecase.handle(&owner, sale(&pg)),
                usecase.handle(&owner, sale(&pg)),
            );
            for result in [&first, &second, &third] {
                assert!(result.is_ok(), "{:?}", result.as_ref().err());
            }
        }

        let mut numbers: Vec<String> = sqlx::query_scalar(
            "SELECT number FROM finance.contracts WHERE company_id = $1 AND kind = 'sale'",
        )
        .bind(pg.company_id())
        .fetch_all(&pool)
        .await
        .unwrap();
        numbers.sort();
        let expected: Vec<String> = (1..=(3 * ROUNDS as u32)).map(numbered).collect();
        assert_eq!(numbers, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn a_suggested_number_another_contract_took_is_refused_under_the_lock(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        commit(&pg, &with_number(&pg, ContractKind::Sale, &numbered(1)))
            .await
            .unwrap();
        let stale = with_number(&pg, ContractKind::Sale, &numbered(1));
        let mut changes = pg.audited(stale.id());
        changes.contracts.push(Stored::New(stale.clone()));
        changes.suggested_numbers.push(stale.id());

        let result = pg.repositories.unit_of_work.commit(changes).await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.contracts WHERE id = $1",
                stale.id()
            )
            .await,
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_number_is_unique_per_company_and_kind_without_case_among_contracts_not_removed(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let other = Pg {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(&pool),
        };
        let mut first = with_number(&pg, ContractKind::Sale, "CT-7781");
        commit(&pg, &first).await.unwrap();

        let same_kind = commit(&pg, &with_number(&pg, ContractKind::Sale, "ct-7781")).await;
        let other_kind = commit(&pg, &with_number(&pg, ContractKind::Purchase, "CT-7781")).await;
        let other_company =
            commit(&other, &with_number(&other, ContractKind::Sale, "CT-7781")).await;
        first.remove();
        let mut changes = pg.audited(first.id());
        changes.contracts.push(Stored::Changed(first.clone()));
        pg.save(changes).await;
        let after_removal = commit(&pg, &with_number(&pg, ContractKind::Sale, "ct-7781")).await;

        assert!(matches!(same_kind, Err(RepositoryError::Conflict(_))));
        assert!(other_kind.is_ok());
        assert!(other_company.is_ok());
        assert!(after_removal.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn a_contract_from_before_numbers_has_none_and_its_typed_number_moves_the_sequence(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let legacy = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                price_per_sack, payment_modality, delivery_from, delivery_until, created_at)
             VALUES ($1, $2, 'sale', $3, $4, $5, 6000000, 'fixed', 13000, 'on_delivery',
                     '2026-01-01', '2026-06-30', now())",
        )
        .bind(legacy)
        .bind(pg.company_id())
        .bind(pg.kit.buyer)
        .bind(pg.kit.soybean.id)
        .bind(pg.kit.harvest.id)
        .execute(&pool)
        .await
        .unwrap();

        let stored = pg
            .repositories
            .contracts
            .find(pg.company_id(), legacy)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.number(), None);
        assert_eq!(suggestion(&pg, "sale").await, numbered(1));

        UpdateContractUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                UpdateContractRequest {
                    id: legacy,
                    number: Some(Some(numbered(3))),
                    notes: None,
                    delivery_from: None,
                    delivery_until: None,
                    payment_term_days: None,
                    payment_due_on: None,
                    quantity: None,
                    agreed_value: None,
                    pricing: None,
                    price_per_sack: None,
                    premium: None,
                    payment_modality: None,
                    harvest_id: None,
                    brokerage: None,
                    quality_items: None,
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(suggestion(&pg, "sale").await, numbered(4));
        assert_eq!(suggestion(&pg, "purchase").await, numbered(1));
    }

    #[sqlx::test(migrations = false)]
    async fn the_suggestion_counts_removed_contracts_and_skips_other_formats(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let mut removed = with_number(&pg, ContractKind::Sale, &numbered(7));
        commit(&pg, &removed).await.unwrap();
        removed.remove();
        let mut changes = pg.audited(removed.id());
        changes.contracts.push(Stored::Changed(removed.clone()));
        pg.save(changes).await;
        for number in [
            "CT-7781",
            "12/2026",
            "9999/2001",
            "0000000000000000009999/2026",
        ] {
            commit(&pg, &with_number(&pg, ContractKind::Sale, number))
                .await
                .unwrap();
        }

        assert_eq!(suggestion(&pg, "sale").await, numbered(8));
    }

    #[sqlx::test(migrations = false)]
    async fn the_list_finds_a_contract_by_its_number_without_case(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let wanted = with_number(&pg, ContractKind::Sale, "CT-7781");
        commit(&pg, &wanted).await.unwrap();
        commit(&pg, &with_number(&pg, ContractKind::Sale, "CT-77810"))
            .await
            .unwrap();
        commit(&pg, &pg.sale_contract(100)).await.unwrap();

        let page = pg
            .repositories
            .contracts
            .list(
                pg.company_id(),
                &ContractFilter {
                    number: Some("ct-7781".to_string()),
                    ..ContractFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id(), wanted.id());
        assert_eq!(
            page.items[0].number().map(ContractNumber::as_str),
            Some("CT-7781")
        );
    }

    const CONTRACT_NUMBERS_VERSION: i64 = 20261017140024;

    fn registered_at(pg: &Pg, moment: &str, number: &str) -> Contract {
        use crate::application::usecases::fixtures::moment as at;
        use crate::enterprise::entities::contract::ContractRecord;

        Contract::restore(ContractRecord {
            id: Uuid::now_v7(),
            company_id: pg.company_id(),
            kind: ContractKind::Sale,
            number: Some(number.to_string()),
            partner_id: pg.kit.buyer,
            product_id: pg.kit.soybean.id,
            harvest_id: pg.kit.harvest.id,
            quantity: Some(sacks(100)),
            agreed_value: None,
            pricing: Pricing::Fixed(13_000),
            premium: None,
            payment_modality: PaymentModality::OnDelivery,
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-01-01"),
            delivery_until: date("2027-06-30"),
            notes: None,
            closed_at: None,
            shortfall: None,
            barter_purchase_ids: Vec::new(),
            additional_buyer_ids: Vec::new(),
            version: 0,
            created_at: at(moment),
            deleted_at: None,
        })
        .unwrap()
    }

    async fn commit_suggested(pg: &Pg, contract: &Contract) -> Result<bool, RepositoryError> {
        let mut changes = pg.audited(contract.id());
        changes.contracts.push(Stored::New(contract.clone()));
        changes.suggested_numbers.push(contract.id());
        pg.repositories.unit_of_work.commit(changes).await
    }

    async fn taken(pg: &Pg, kind: ContractKind, number: &str, except: Option<Uuid>) -> bool {
        pg.repositories
            .contracts
            .number_taken(
                pg.company_id(),
                kind,
                &ContractNumber::new(number).unwrap(),
                except,
            )
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_year_of_a_suggested_number_is_the_registration_year_in_brasilia(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        commit(&pg, &registered_at(&pg, "2026-12-20T12:00:00Z", "009/2026"))
            .await
            .unwrap();

        let after_midnight = registered_at(&pg, "2027-01-01T03:30:00Z", "001/2027");
        let before_midnight_new_year = registered_at(&pg, "2027-01-01T02:30:00Z", "001/2027");
        let before_midnight_old_year = registered_at(&pg, "2027-01-01T02:30:00Z", "010/2026");

        assert!(
            commit_suggested(&pg, &before_midnight_new_year)
                .await
                .is_err()
        );
        assert!(
            commit_suggested(&pg, &before_midnight_old_year)
                .await
                .unwrap()
        );
        assert!(commit_suggested(&pg, &after_midnight).await.unwrap());
        let stored: Vec<String> = sqlx::query_scalar(
            "SELECT number FROM finance.contracts WHERE company_id = $1 ORDER BY number",
        )
        .bind(pg.company_id())
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(stored, ["001/2027", "009/2026", "010/2026"]);
    }

    #[sqlx::test(migrations = false)]
    async fn number_taken_skips_removed_contracts_other_kinds_other_companies_and_the_contract_itself(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let other = Pg {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(&pool),
        };
        let mut removed = with_number(&pg, ContractKind::Sale, "CT-1");
        commit(&pg, &removed).await.unwrap();
        removed.remove();
        let mut changes = pg.audited(removed.id());
        changes.contracts.push(Stored::Changed(removed.clone()));
        pg.save(changes).await;
        let live = with_number(&pg, ContractKind::Sale, "CT-2");
        commit(&pg, &live).await.unwrap();
        commit(&other, &with_number(&other, ContractKind::Sale, "CT-3"))
            .await
            .unwrap();

        assert!(taken(&pg, ContractKind::Sale, "ct-2", None).await);
        assert!(taken(&pg, ContractKind::Sale, "  CT-2  ", None).await);
        assert!(!taken(&pg, ContractKind::Sale, "CT-2", Some(live.id())).await);
        assert!(!taken(&pg, ContractKind::Purchase, "CT-2", None).await);
        assert!(!taken(&pg, ContractKind::Sale, "CT-1", None).await);
        assert!(!taken(&pg, ContractKind::Sale, "CT-3", None).await);
    }

    #[sqlx::test(migrations = false)]
    async fn an_update_answers_contract_number_in_use_only_for_a_live_contract_of_its_kind(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let mut removed = with_number(&pg, ContractKind::Sale, "CT-1");
        commit(&pg, &removed).await.unwrap();
        removed.remove();
        let mut changes = pg.audited(removed.id());
        changes.contracts.push(Stored::Changed(removed.clone()));
        pg.save(changes).await;
        let first = with_number(&pg, ContractKind::Sale, "CT-2");
        let second = with_number(&pg, ContractKind::Sale, "CT-3");
        let purchase = with_number(&pg, ContractKind::Purchase, "CT-4");
        for contract in [&first, &second, &purchase] {
            commit(&pg, contract).await.unwrap();
        }
        let usecase = UpdateContractUseCase::new(pg.repositories.clone(), pg.ports());
        let renumber = |id: Uuid, number: &str| UpdateContractRequest {
            id,
            number: Some(Some(number.to_string())),
            notes: None,
            delivery_from: None,
            delivery_until: None,
            payment_term_days: None,
            payment_due_on: None,
            quantity: None,
            agreed_value: None,
            pricing: None,
            price_per_sack: None,
            premium: None,
            payment_modality: None,
            harvest_id: None,
            brokerage: None,
            quality_items: None,
            barter_purchase_ids: None,
            additional_buyer_ids: None,
        };

        let taken = usecase
            .handle(&pg.owner(), renumber(second.id(), " ct-2 "))
            .await;
        let own_case = usecase
            .handle(&pg.owner(), renumber(second.id(), "ct-3"))
            .await
            .unwrap();
        let removed_one = usecase
            .handle(&pg.owner(), renumber(second.id(), "CT-1"))
            .await
            .unwrap();
        let same_as_a_purchase = usecase
            .handle(&pg.owner(), renumber(first.id(), "CT-4"))
            .await
            .unwrap();

        assert!(matches!(
            taken,
            Err(UseCaseError::Conflict {
                code: "contract_number_in_use",
                ..
            })
        ));
        assert_eq!(
            own_case.data.contract.number().map(ContractNumber::as_str),
            Some("ct-3")
        );
        assert_eq!(
            removed_one
                .data
                .contract
                .number()
                .map(ContractNumber::as_str),
            Some("CT-1")
        );
        assert_eq!(
            same_as_a_purchase
                .data
                .contract
                .number()
                .map(ContractNumber::as_str),
            Some("CT-4")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_renumbering_to_a_taken_number_is_refused_by_the_unique_index(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let first = with_number(&pg, ContractKind::Sale, "CT-1");
        let mut second = with_number(&pg, ContractKind::Sale, "CT-2");
        commit(&pg, &first).await.unwrap();
        commit(&pg, &second).await.unwrap();
        second.set_number(ContractNumber::new("ct-1").unwrap());
        let mut changes = pg.audited(second.id());
        changes.contracts.push(Stored::Changed(second.clone()));

        let result = pg.repositories.unit_of_work.commit(changes).await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        let stored: String =
            sqlx::query_scalar("SELECT number FROM finance.contracts WHERE id = $1")
                .bind(second.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(stored, "CT-2");
    }

    #[sqlx::test(migrations = false)]
    async fn the_contracts_before_numbers_existed_keep_every_value_and_have_no_number(
        pool: PgPool,
    ) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(&pool).await.unwrap();
        sqlx::migrate!()
            .run_to(CONTRACT_NUMBERS_VERSION - 1, &pool)
            .await
            .unwrap();
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                price_per_sack, premium, payment_modality, payment_term_days, payment_due_on,
                delivery_from, delivery_until, notes, closed_at, version, created_at, deleted_at)
             VALUES
               (gen_random_uuid(), $1, 'sale', $1, $1, $1, 30000000, 'fixed', 13000, NULL,
                'on_delivery', NULL, NULL, '2026-01-01', '2026-06-30', NULL, NULL, 0,
                '2026-03-10T12:00:00Z', NULL),
               (gen_random_uuid(), $1, 'purchase', $1, $1, $1, 6000500, 'to_be_fixed', NULL, 150,
                'term', NULL, '2026-07-15', '2026-05-01', '2026-05-31', 'Entrega na balsa',
                '2026-06-01T12:00:00Z', 3, '2026-03-11T12:00:00Z', NULL),
               (gen_random_uuid(), $1, 'purchase', $1, $1, $1, 1, 'fixed', 1, NULL,
                'term', 30, NULL, '2026-01-01', '2026-01-01', NULL, NULL, 1,
                '2026-03-12T12:00:00Z', '2026-03-13T12:00:00Z')",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let before: Vec<String> = sqlx::query_scalar(
            "SELECT jsonb_strip_nulls(to_jsonb(c))::text FROM finance.contracts c ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        crate::migrate(&pool).await.unwrap();

        let after: Vec<String> = sqlx::query_scalar(
            "SELECT jsonb_strip_nulls(to_jsonb(c))::text FROM finance.contracts c ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let numbered: i64 =
            sqlx::query_scalar("SELECT count(*) FROM finance.contracts WHERE number IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(before.len(), 3);
        assert_eq!(after, before);
        assert_eq!(numbered, 0);
        let listed = pg_repositories(&pool)
            .contracts
            .list(
                company_id,
                &ContractFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.total, 2);
        assert!(
            listed
                .items
                .iter()
                .all(|contract| contract.number().is_none())
        );
    }
}

mod quality_standards {
    use super::*;
    use crate::application::usecases::contract::get::{GetContractRequest, GetContractUseCase};
    use crate::application::usecases::contract::register::{
        RegisterContractRequest, RegisterContractUseCase,
    };
    use crate::application::usecases::contract::update::{
        UpdateContractRequest, UpdateContractUseCase,
    };
    use crate::application::usecases::quality_standard::list::{
        ListQualityStandardsRequest, ListQualityStandardsUseCase,
    };
    use crate::application::usecases::quality_standard::testing::{
        maximum, soybean_standard, text,
    };
    use crate::application::usecases::quality_standard::update::{
        UpdateQualityStandardRequest, UpdateQualityStandardUseCase,
    };
    use crate::application::usecases::quality_standard::{QualityItemInput, quality_items};
    use crate::enterprise::entities::quality_standard::{
        ContractQuality, QualityItems, QualityStandard,
    };

    fn sale(pg: &Pg, items: Option<Vec<QualityItemInput>>) -> RegisterContractRequest {
        RegisterContractRequest {
            retry: None,
            kind: "sale".to_string(),
            number: None,
            partner_id: pg.kit.buyer,
            product_id: pg.kit.soybean.id,
            harvest_id: Some(pg.kit.harvest.id),
            quantity: Some(sacks(100)),
            agreed_value: None,
            pricing: "fixed".to_string(),
            price_per_sack: Some(13_000),
            premium: None,
            payment_modality: "on_delivery".to_string(),
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-01-01"),
            delivery_until: date("2026-06-30"),
            notes: None,
            quality_items: items,
            brokerage: None,
            barter_purchase_ids: None,
            additional_buyer_ids: None,
        }
    }

    fn items_update(id: Uuid, items: Vec<QualityItemInput>) -> UpdateContractRequest {
        UpdateContractRequest {
            id,
            number: None,
            notes: None,
            delivery_from: None,
            delivery_until: None,
            payment_term_days: None,
            payment_due_on: None,
            quantity: None,
            agreed_value: None,
            pricing: None,
            price_per_sack: None,
            premium: None,
            payment_modality: None,
            harvest_id: None,
            quality_items: Some(items),
            brokerage: None,
            barter_purchase_ids: None,
            additional_buyer_ids: None,
        }
    }

    async fn set_standard(pg: &Pg, product_id: Uuid, items: Vec<QualityItemInput>) {
        UpdateQualityStandardUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                UpdateQualityStandardRequest { product_id, items },
            )
            .await
            .unwrap();
    }

    async fn contract_items(pg: &Pg, id: Uuid) -> QualityItems {
        GetContractUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), GetContractRequest { id })
            .await
            .unwrap()
            .data
            .quality_items
    }

    fn summary(items: &QualityItems) -> Vec<String> {
        items
            .items()
            .iter()
            .map(|item| {
                let limit = item.limit();
                format!(
                    "{} {} {:?} {:?} {:?} {:?}",
                    item.position(),
                    item.name(),
                    limit.max_value().map(|value| value.to_string()),
                    limit.unit().map(|unit| unit.as_str()),
                    limit.allowed(),
                    limit.text(),
                )
            })
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn a_standard_is_read_back_in_order_replaced_and_removed(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let soybean = pg.kit.soybean.id;

        set_standard(&pg, soybean, soybean_standard()).await;
        let saved = pg
            .repositories
            .quality_standards
            .find(pg.company_id(), soybean)
            .await
            .unwrap()
            .unwrap();
        set_standard(&pg, soybean, vec![maximum("Umidade", "13.5", "percent")]).await;
        let replaced = pg
            .repositories
            .quality_standards
            .find(pg.company_id(), soybean)
            .await
            .unwrap()
            .unwrap();
        set_standard(&pg, soybean, vec![]).await;

        assert_eq!(
            summary(saved.items()),
            [
                "1 Umidade Some(\"14\") Some(\"percent\") None None",
                "2 Matérias estranhas e impurezas Some(\"0\") Some(\"percent\") None None",
                "3 Ardidos e avariados (total) Some(\"8\") Some(\"percent\") None None",
                "4 Insetos vivos None None Some(false) None",
                "5 Tipo de produto None None None Some(\"Declarado Intacta\")",
            ]
        );
        assert_eq!(
            summary(replaced.items()),
            ["1 Umidade Some(\"13.5\") Some(\"percent\") None None"]
        );
        assert_eq!(
            pg.repositories
                .quality_standards
                .find(pg.company_id(), soybean)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.quality_standard_items WHERE company_id = $1",
                pg.company_id(),
            )
            .await,
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_list_is_by_product_name_and_holds_only_the_company_standards(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Pg {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(&pool),
        };
        set_standard(&pg, pg.kit.soybean.id, soybean_standard()).await;
        set_standard(
            &pg,
            pg.kit.corn.id,
            vec![maximum("Umidade", "14.5", "percent")],
        )
        .await;
        set_standard(&other, other.kit.soybean.id, soybean_standard()).await;

        let listed = ListQualityStandardsUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                ListQualityStandardsRequest {
                    page: None,
                    per_page: None,
                    product_id: None,
                },
            )
            .await
            .unwrap();

        let products: Vec<Uuid> = listed
            .data
            .iter()
            .map(QualityStandard::product_id)
            .collect();
        assert_eq!(products, [pg.kit.corn.id, pg.kit.soybean.id]);
        assert_eq!(listed.meta.total, 2);
        assert_eq!(
            pg.repositories
                .quality_standards
                .find(pg.company_id(), other.kit.soybean.id)
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_contract_has_only_its_own_items_whatever_the_standard_says(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let register = RegisterContractUseCase::new(pg.repositories.clone(), pg.ports());
        set_standard(&pg, pg.kit.soybean.id, soybean_standard()).await;
        let typed = register
            .handle(
                &pg.owner(),
                sale(
                    &pg,
                    Some(vec![text("Tipo de produto", "Declarado Intacta")]),
                ),
            )
            .await
            .unwrap()
            .data
            .contract;
        let without = register
            .handle(&pg.owner(), sale(&pg, None))
            .await
            .unwrap()
            .data
            .contract;

        set_standard(
            &pg,
            pg.kit.soybean.id,
            vec![maximum("Umidade", "13", "percent")],
        )
        .await;

        assert_eq!(
            summary(&contract_items(&pg, typed.id()).await),
            ["1 Tipo de produto None None None Some(\"Declarado Intacta\")"]
        );
        assert!(contract_items(&pg, without.id()).await.items().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_contract_from_before_the_release_has_no_items_until_an_update_gives_it_some(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let legacy = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                price_per_sack, payment_modality, delivery_from, delivery_until, notes,
                created_at)
             VALUES ($1, $2, 'sale', $3, $4, $5, 6000000, 'fixed', 13000, 'on_delivery',
                     '2026-01-01', '2026-06-30', 'Umidade até 14%', now())",
        )
        .bind(legacy)
        .bind(pg.company_id())
        .bind(pg.kit.buyer)
        .bind(pg.kit.soybean.id)
        .bind(pg.kit.harvest.id)
        .execute(&pool)
        .await
        .unwrap();
        set_standard(&pg, pg.kit.soybean.id, soybean_standard()).await;
        let stored = pg
            .repositories
            .contracts
            .find(pg.company_id(), legacy)
            .await
            .unwrap()
            .unwrap();

        let untouched = contract_items(&pg, legacy).await;
        UpdateContractUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), items_update(legacy, soybean_standard()))
            .await
            .unwrap();
        let updated = pg
            .repositories
            .contracts
            .find(pg.company_id(), legacy)
            .await
            .unwrap()
            .unwrap();

        assert!(untouched.is_empty());
        assert_eq!(contract_items(&pg, legacy).await.items().len(), 5);
        assert_eq!(updated.version(), stored.version() + 1);
        assert_eq!(updated.notes(), Some("Umidade até 14%"));
        assert_eq!(updated.quantity(), stored.quantity());
        assert_eq!(updated.pricing(), stored.pricing());
        assert_eq!(updated.number(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn two_item_changes_on_one_contract_at_once_never_mix_their_lists(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let contract = pg.sale_contract(100);
        pg.save_contract(&contract).await;
        let usecase = UpdateContractUseCase::new(pg.repositories.clone(), pg.ports());
        let owner = pg.owner();
        let first = vec![
            maximum("Umidade", "14", "percent"),
            maximum("Impurezas", "1", "percent"),
        ];
        let second = vec![maximum("Ardidos", "8", "percent")];

        for _ in 0..ROUNDS {
            let (one, two) = tokio::join!(
                usecase.handle(&owner, items_update(contract.id(), first.clone())),
                usecase.handle(&owner, items_update(contract.id(), second.clone())),
            );
            assert!(one.is_ok() || two.is_ok());
            for result in [&one, &two] {
                assert!(result.is_ok() || is_conflict(result));
            }
            let names: Vec<String> = contract_items(&pg, contract.id())
                .await
                .items()
                .iter()
                .map(|item| item.name().to_string())
                .collect();
            assert!(
                names == ["Umidade", "Impurezas"] || names == ["Ardidos"],
                "{names:?}"
            );
            usecase
                .handle(&owner, items_update(contract.id(), vec![]))
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn two_standard_updates_at_once_never_mix_their_lists(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let usecase = UpdateQualityStandardUseCase::new(pg.repositories.clone(), pg.ports());
        let owner = pg.owner();
        let product_id = pg.kit.soybean.id;
        let first = vec![
            maximum("Umidade", "14", "percent"),
            maximum("Impurezas", "1", "percent"),
            maximum("Temperatura", "30", "celsius"),
        ];
        let second = vec![maximum("Ardidos", "8", "percent")];

        for _ in 0..ROUNDS {
            let (one, two) = tokio::join!(
                usecase.handle(
                    &owner,
                    UpdateQualityStandardRequest {
                        product_id,
                        items: first.clone()
                    }
                ),
                usecase.handle(
                    &owner,
                    UpdateQualityStandardRequest {
                        product_id,
                        items: second.clone()
                    }
                ),
            );
            for result in [&one, &two] {
                assert!(result.is_ok() || is_conflict(result));
            }
            let stored = pg
                .repositories
                .quality_standards
                .find(pg.company_id(), product_id)
                .await
                .unwrap()
                .unwrap();
            let names: Vec<&str> = stored
                .items()
                .items()
                .iter()
                .map(|item| item.name())
                .collect();
            assert!(
                names == ["Umidade", "Impurezas", "Temperatura"] || names == ["Ardidos"],
                "{names:?}"
            );
            set_standard(&pg, product_id, vec![]).await;
        }
    }

    #[sqlx::test(migrations = false)]
    async fn long_texts_are_read_and_longer_ones_refused(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let soybean = pg.kit.soybean.id;
        set_standard(&pg, soybean, soybean_standard()).await;
        let contract = pg.sale_contract(100);
        pg.save_contract(&contract).await;
        let mut changes = pg.audited(contract.id());
        changes.contract_qualities.push(
            ContractQuality::new(
                &contract,
                quality_items("quality_items", &soybean_standard()).unwrap(),
            )
            .unwrap(),
        );
        pg.save(changes).await;
        let long = "é".repeat(10_000);
        for write in [
            "UPDATE finance.contracts SET notes = $1",
            "UPDATE finance.quality_standard_items SET text = $1 WHERE limit_kind = 'text'",
            "UPDATE finance.contract_quality_items SET text = $1 WHERE limit_kind = 'text'",
        ] {
            sqlx::query(write).bind(&long).execute(&pool).await.unwrap();
        }

        let read = pg
            .repositories
            .contracts
            .find(pg.company_id(), contract.id())
            .await
            .unwrap()
            .unwrap();
        let standard = pg
            .repositories
            .quality_standards
            .find(pg.company_id(), soybean)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(read.notes(), Some(long.as_str()));
        for items in [
            standard.into_items(),
            contract_items(&pg, contract.id()).await,
        ] {
            assert_eq!(items.items()[4].limit().text(), Some(long.as_str()));
        }
        let too_long = "é".repeat(10_001);
        let typed = [text("Tipo de produto", &too_long)];
        assert!(quality_items("quality_items", &typed).is_err());
        assert!(contract.clone().set_notes(Some(&too_long)).is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn the_items_of_another_company_are_never_read_or_replaced(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let contract = pg.sale_contract(100);
        pg.save_contract(&contract).await;
        let items = quality_items("quality_items", &soybean_standard()).unwrap();
        let mut changes = pg.audited(contract.id());
        changes
            .contract_qualities
            .push(ContractQuality::new(&contract, items).unwrap());
        pg.save(changes).await;

        let foreign = pg
            .repositories
            .quality_standards
            .of_contracts(Uuid::now_v7(), &[contract.id()])
            .await
            .unwrap();
        let own = pg
            .repositories
            .quality_standards
            .of_contracts(pg.company_id(), &[contract.id()])
            .await
            .unwrap();

        assert!(foreign.is_empty());
        assert_eq!(own[&contract.id()].items().len(), 5);
    }
}

mod brokerages {
    use chrono::{DateTime, Utc};
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::traits::commission_repository::{
        CommissionFilter, CommissionPage,
    };
    use crate::application::repositories::traits::contract_repository::ContractFilter;
    use crate::application::repositories::traits::unit_of_work::UnitOfWork;
    use crate::application::usecases::brokerage::{
        BrokerageInput, BrokeragePatch, Leftover, RateInput, RateValueInput,
    };
    use crate::application::usecases::contract::register::{
        RegisterContractRequest, RegisterContractUseCase,
    };
    use crate::application::usecases::contract::update::{
        UpdateContractRequest, UpdateContractUseCase,
    };
    use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms};
    use crate::enterprise::entities::commission::{Commission, CommissionRecord};
    use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::commission_status::CommissionStatus;
    use crate::enterprise::value_objects::system_category::SystemCategory;

    fn fixed(cents: i64) -> Option<RateInput> {
        Some(RateInput {
            kind: "fixed".to_string(),
            value: Some(RateValueInput::Cents(cents)),
        })
    }

    async fn change(pg: &Pg, contract_id: Uuid, patch: BrokeragePatch) {
        change_keeping(pg, contract_id, patch, None).await.unwrap();
    }

    async fn change_keeping(
        pg: &Pg,
        contract_id: Uuid,
        patch: BrokeragePatch,
        keeps: Option<i64>,
    ) -> Result<(), UseCaseError> {
        UpdateContractUseCase::new(pg.repositories.clone(), pg.ports())
            .with_broker_leftover(keeps.map(|keeps| {
                let leftover = Leftover {
                    keeps,
                    passes: None,
                };
                (leftover, "Troca de corretor.".to_string())
            }))
            .handle(
                &pg.owner(),
                UpdateContractRequest {
                    id: contract_id,
                    number: None,
                    notes: None,
                    delivery_from: None,
                    delivery_until: None,
                    payment_term_days: None,
                    payment_due_on: None,
                    quantity: None,
                    agreed_value: None,
                    pricing: None,
                    price_per_sack: None,
                    premium: None,
                    payment_modality: None,
                    harvest_id: None,
                    brokerage: Some(patch),
                    quality_items: None,
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                },
            )
            .await
            .map(|_| ())
    }

    async fn payable(pg: &Pg, brokerage_id: Uuid) -> Option<Title> {
        pg.repositories
            .titles
            .by_origins(pg.company_id(), &[TitleOrigin::Brokerage(brokerage_id)])
            .await
            .unwrap()
            .into_iter()
            .next()
    }

    #[sqlx::test(migrations = false)]
    async fn a_brokerage_its_commission_and_its_payable_are_written_changed_and_removed(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let contract = RegisterContractUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                RegisterContractRequest {
                    retry: None,
                    kind: "sale".to_string(),
                    number: None,
                    partner_id: pg.kit.buyer,
                    product_id: pg.kit.soybean.id,
                    harvest_id: Some(pg.kit.harvest.id),
                    quantity: Some(sacks(500)),
                    agreed_value: None,
                    pricing: "fixed".to_string(),
                    price_per_sack: Some(6_500),
                    premium: None,
                    payment_modality: "on_delivery".to_string(),
                    payment_term_days: None,
                    payment_due_on: None,
                    delivery_from: date("2026-01-01"),
                    delivery_until: date("2026-06-30"),
                    notes: None,
                    brokerage: Some(BrokerageInput {
                        broker_id: Some(pg.kit.broker),
                        rate: fixed(50_000),
                        due_on: Some(Some(date("2026-06-30"))),
                        on_net: None,
                        applies_to: None,
                        previous_due_on: None,
                    }),
                    quality_items: None,
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        let brokerage = pg
            .repositories
            .brokerages
            .current_of(pg.company_id(), &[contract.id()])
            .await
            .unwrap()
            .remove(0);
        let registered = payable(&pg, brokerage.id()).await.unwrap();
        let category = pg
            .repositories
            .categories
            .system(pg.company_id(), SystemCategory::BrokerCommission)
            .await
            .unwrap()
            .unwrap();

        change(
            &pg,
            contract.id(),
            BrokeragePatch::Set(BrokerageInput {
                rate: fixed(60_000),
                ..BrokerageInput::default()
            }),
        )
        .await;
        let commissions = pg
            .repositories
            .commissions
            .of_brokerages(pg.company_id(), &[brokerage.id()])
            .await
            .unwrap();
        let changed = payable(&pg, brokerage.id()).await.unwrap();
        change(&pg, contract.id(), BrokeragePatch::Remove).await;

        assert_eq!(brokerage.broker_id(), pg.kit.broker);
        assert_eq!(brokerage.due_on(), Some(date("2026-06-30")));
        assert_eq!(registered.amount(), 50_000);
        assert_eq!(registered.category_id(), category.id());
        assert_eq!(commissions.len(), 1);
        assert_eq!(commissions[0].origin(), CommissionOrigin::Fixed);
        assert_eq!(commissions[0].value(), Some(60_000));
        assert_eq!(commissions[0].rate(), CommissionRate::Fixed(60_000));
        assert_eq!(changed.amount(), 60_000);
        assert!(payable(&pg, brokerage.id()).await.is_none());
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.brokerages WHERE contract_id = $1",
                contract.id()
            )
            .await,
            0
        );
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.commissions WHERE brokerage_id = $1",
                brokerage.id()
            )
            .await,
            0
        );
    }

    fn brokerage(pg: &Pg, contract: &Contract, broker_id: Uuid, due_on: Option<&str>) -> Brokerage {
        Brokerage::new(
            pg.company_id(),
            contract.id(),
            BrokerageTerms {
                broker_id,
                rate: CommissionRate::PerSack(10),
                due_on: due_on.map(date),
                on_net: false,
            },
        )
    }

    fn commission(
        brokerage: &Brokerage,
        earned_on: &str,
        value: i64,
        status: CommissionStatus,
    ) -> Commission {
        Commission::restore(CommissionRecord {
            id: Uuid::now_v7(),
            company_id: brokerage.company_id(),
            brokerage_id: brokerage.id(),
            origin: CommissionOrigin::Sale(Uuid::now_v7()),
            earned_on: date(earned_on),
            rate: brokerage.rate(),
            value: Some(value),
            status,
            created_at: "2026-03-01T12:00:00Z".parse::<DateTime<Utc>>().unwrap(),
        })
        .unwrap()
    }

    fn broker_payable(
        pg: &Pg,
        category: &Category,
        brokerage: &Brokerage,
        amount: i64,
        paid: i64,
    ) -> Title {
        let mut title = Title::new(TitleDraft {
            company_id: pg.company_id(),
            kind: TitleKind::Payable,
            partner_id: Some(brokerage.broker_id()),
            description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
            category_id: category.id(),
            origin: TitleOrigin::Brokerage(brokerage.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-06-30"),
                amount,
            }],
        })
        .unwrap();
        title.settle(1, paid).unwrap();
        title
    }

    struct Seeded {
        dated: Brokerage,
        undated: Brokerage,
        ended: Brokerage,
        contract: Contract,
        other_broker: Uuid,
    }

    async fn seed(pg: &Pg) -> Seeded {
        let categories = pg.categories().await;
        pg.kit.categories();
        let category = categories
            .iter()
            .find(|category| category.system_key() == Some(SystemCategory::BrokerCommission))
            .unwrap()
            .clone();
        let contract = pg.sale_contract(1_000);
        let other_contract = pg.sale_contract(1_000);
        let other_broker = Uuid::now_v7();
        let mut ended = brokerage(pg, &contract, other_broker, Some("2026-05-31"));
        ended.end();
        let dated = brokerage(pg, &contract, pg.kit.broker, Some("2026-06-30"));
        let undated = brokerage(pg, &other_contract, pg.kit.broker, None);
        let commissions = [
            commission(&ended, "2026-03-01", 3_000, CommissionStatus::Reverted),
            commission(&dated, "2026-03-10", 5_000, CommissionStatus::Earned),
            commission(&dated, "2026-03-11", 5_000, CommissionStatus::Earned),
            commission(&dated, "2026-03-12", 5_000, CommissionStatus::Canceled),
            commission(&undated, "2026-04-02", 5_000, CommissionStatus::Earned),
        ];
        let mut changes = pg.audited(contract.id());
        changes.contracts.push(Stored::New(contract.clone()));
        changes.contracts.push(Stored::New(other_contract));
        changes
            .brokerages
            .extend([&ended, &dated, &undated].map(|brokerage| Stored::New(brokerage.clone())));
        changes
            .commissions
            .extend(commissions.into_iter().map(Stored::New));
        changes.titles.push(Stored::New(broker_payable(
            pg, &category, &dated, 10_000, 6_000,
        )));
        changes.titles.push(Stored::New(broker_payable(
            pg, &category, &ended, 3_000, 3_000,
        )));
        pg.save(changes.clone()).await;
        assert!(
            UnitOfWork::commit(pg.kit.store.as_ref(), changes)
                .await
                .unwrap()
        );
        Seeded {
            dated,
            undated,
            ended,
            contract,
            other_broker,
        }
    }

    const LEFTOVER_UP: &str =
        include_str!("../../../migrations/20270306100000_add_brokerages_leftover.up.sql");
    const LEFTOVER_DOWN: &str =
        include_str!("../../../migrations/20270306100000_add_brokerages_leftover.down.sql");

    #[sqlx::test(migrations = false)]
    async fn what_was_decided_about_a_broker_who_left_is_never_lost_on_the_way_back(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        seed(&pg).await;
        let run = async |sql: &'static str| sqlx::raw_sql(sql).execute(&pool).await;

        run("UPDATE finance.brokerages SET leftover = 'dropped' WHERE ended_at IS NOT NULL")
            .await
            .unwrap();
        assert!(run(LEFTOVER_DOWN).await.is_err());
        assert!(
            run("UPDATE finance.brokerages SET leftover = 'kept'")
                .await
                .is_err()
        );
        run("UPDATE finance.brokerages SET leftover = NULL")
            .await
            .unwrap();

        run(LEFTOVER_DOWN).await.unwrap();
        run(LEFTOVER_UP).await.unwrap();
    }

    fn ids(page: &CommissionPage) -> Vec<Uuid> {
        page.items.iter().map(Commission::id).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn the_commission_list_and_its_totals_of_the_database_match_the_fake(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let seeded = seed(&pg).await;
        let page = PageRequest::new(None, None).unwrap();
        let filters = [
            CommissionFilter::default(),
            CommissionFilter {
                broker_id: Some(pg.kit.broker),
                ..CommissionFilter::default()
            },
            CommissionFilter {
                broker_id: Some(seeded.other_broker),
                ..CommissionFilter::default()
            },
            CommissionFilter {
                contract_id: Some(seeded.contract.id()),
                ..CommissionFilter::default()
            },
            CommissionFilter {
                brokerage_id: Some(seeded.undated.id()),
                ..CommissionFilter::default()
            },
            CommissionFilter {
                brokerage_id: Some(seeded.ended.id()),
                ..CommissionFilter::default()
            },
            CommissionFilter {
                status: Some(CommissionStatus::Canceled),
                ..CommissionFilter::default()
            },
            CommissionFilter {
                period: DatePeriod::new(Some(date("2026-03-11")), Some(date("2026-03-31")))
                    .unwrap(),
                ..CommissionFilter::default()
            },
        ];

        for filter in filters {
            let real = pg
                .repositories
                .commissions
                .list(pg.company_id(), &filter, &page)
                .await
                .unwrap();
            let fake = pg
                .kit
                .repositories
                .commissions
                .list(pg.company_id(), &filter, &page)
                .await
                .unwrap();
            assert_eq!(ids(&real), ids(&fake), "{filter:?}");
            assert_eq!(real.total, fake.total, "{filter:?}");
            assert_eq!(real.totals, fake.totals, "{filter:?}");
        }
        let all = pg
            .repositories
            .commissions
            .list(pg.company_id(), &CommissionFilter::default(), &page)
            .await
            .unwrap();
        assert_eq!(all.totals.earned, 18_000);
        assert_eq!(all.totals.without_due_date, 5_000);
        assert_eq!(all.totals.settled, 9_000);
        assert_eq!(all.totals.open, 4_000);
        assert_eq!(seeded.dated.contract_id(), seeded.contract.id());
    }

    #[sqlx::test(migrations = false)]
    async fn the_contract_list_finds_the_contracts_of_a_current_broker(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let seeded = seed(&pg).await;
        let page = PageRequest::new(None, None).unwrap();

        for (broker_id, wanted) in [(pg.kit.broker, 2), (seeded.other_broker, 0)] {
            let listed = pg
                .repositories
                .contracts
                .list(
                    pg.company_id(),
                    &ContractFilter {
                        broker_id: Some(broker_id),
                        ..ContractFilter::default()
                    },
                    &page,
                )
                .await
                .unwrap();
            assert_eq!(listed.total, wanted);
            assert_eq!(listed.items.len() as i64, wanted);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_contract_keeps_one_current_brokerage_and_a_delivery_one_live_commission(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let seeded = seed(&pg).await;
        let second = brokerage(&pg, &seeded.contract, pg.kit.broker, None);
        let mut twice = pg.audited(second.id());
        twice.brokerages.push(Stored::New(second));
        let live = pg
            .repositories
            .commissions
            .of_brokerages(pg.company_id(), &[seeded.dated.id()])
            .await
            .unwrap()
            .remove(0);
        let mut copy = commission(&seeded.dated, "2026-03-20", 1, CommissionStatus::Earned);
        copy = Commission::restore(CommissionRecord {
            id: copy.id(),
            company_id: copy.company_id(),
            brokerage_id: copy.brokerage_id(),
            origin: live.origin(),
            earned_on: copy.earned_on(),
            rate: copy.rate(),
            value: copy.value(),
            status: copy.status(),
            created_at: copy.created_at(),
        })
        .unwrap();
        let mut duplicated = pg.audited(copy.id());
        duplicated.commissions.push(Stored::New(copy));

        let brokerage_result = pg.repositories.unit_of_work.commit(twice).await;
        let commission_result = pg.repositories.unit_of_work.commit(duplicated).await;

        assert!(matches!(
            brokerage_result,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(matches!(
            commission_result,
            Err(RepositoryError::Conflict(_))
        ));
    }

    async fn fixed_contract(pg: &Pg) -> Contract {
        RegisterContractUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                RegisterContractRequest {
                    retry: None,
                    kind: "sale".to_string(),
                    number: None,
                    partner_id: pg.kit.buyer,
                    product_id: pg.kit.soybean.id,
                    harvest_id: Some(pg.kit.harvest.id),
                    quantity: Some(sacks(500)),
                    agreed_value: None,
                    pricing: "fixed".to_string(),
                    price_per_sack: Some(6_500),
                    premium: None,
                    payment_modality: "on_delivery".to_string(),
                    payment_term_days: None,
                    payment_due_on: None,
                    delivery_from: date("2026-01-01"),
                    delivery_until: date("2026-06-30"),
                    notes: None,
                    brokerage: Some(BrokerageInput {
                        broker_id: Some(pg.kit.broker),
                        rate: fixed(50_000),
                        due_on: Some(Some(date("2026-06-30"))),
                        on_net: None,
                        applies_to: None,
                        previous_due_on: None,
                    }),
                    quality_items: None,
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                },
            )
            .await
            .unwrap()
            .data
            .contract
    }

    #[sqlx::test(migrations = false)]
    async fn after_a_payment_a_new_broker_ends_the_brokerage_and_starts_another(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let contract = fixed_contract(&pg).await;
        let first = pg
            .repositories
            .brokerages
            .current_of(pg.company_id(), &[contract.id()])
            .await
            .unwrap()
            .remove(0);
        let payable_before = payable(&pg, first.id()).await.unwrap();
        sqlx::query("UPDATE finance.installments SET settled = 30000 WHERE title_id = $1")
            .bind(payable_before.id())
            .execute(&pool)
            .await
            .unwrap();
        let other = Uuid::now_v7();
        pg.kit
            .partners
            .set(pg.company_id(), other, "Outro Corretor");
        let below = UpdateContractUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                UpdateContractRequest {
                    id: contract.id(),
                    number: None,
                    notes: None,
                    delivery_from: None,
                    delivery_until: None,
                    payment_term_days: None,
                    payment_due_on: None,
                    quantity: None,
                    agreed_value: None,
                    pricing: None,
                    price_per_sack: None,
                    premium: None,
                    payment_modality: None,
                    harvest_id: None,
                    brokerage: Some(BrokeragePatch::Set(BrokerageInput {
                        rate: fixed(20_000),
                        ..BrokerageInput::default()
                    })),
                    quality_items: None,
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                },
            )
            .await;

        let replaced = || {
            BrokeragePatch::Set(BrokerageInput {
                broker_id: Some(other),
                rate: fixed(20_000),
                ..BrokerageInput::default()
            })
        };
        let unanswered = change_keeping(&pg, contract.id(), replaced(), None).await;
        change_keeping(&pg, contract.id(), replaced(), Some(50_000))
            .await
            .unwrap();

        assert!(matches!(
            unanswered,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "brokerage_leftover",
                ..
            }))
        ));
        assert!(matches!(
            below,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "commission_below_paid",
                ..
            }))
        ));
        let brokerages = pg
            .repositories
            .brokerages
            .of_contract(pg.company_id(), contract.id())
            .await
            .unwrap();
        assert_eq!(brokerages.len(), 2);
        assert_eq!(brokerages[0].id(), first.id());
        assert!(brokerages[0].ended_at().is_some());
        assert_eq!(brokerages[0].broker_id(), pg.kit.broker);
        assert!(brokerages[1].is_current());
        assert_eq!(brokerages[1].broker_id(), other);
        let old = payable(&pg, first.id()).await.unwrap();
        assert_eq!((old.amount(), old.settled()), (50_000, 30_000));
        assert_eq!(old.partner_id(), Some(pg.kit.broker));
        let new = payable(&pg, brokerages[1].id()).await.unwrap();
        assert_eq!((new.amount(), new.settled()), (20_000, 0));
        assert_eq!(new.partner_id(), Some(other));
        let commissions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM finance.commissions WHERE status = 'earned'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(commissions, 2);
    }
}

mod employee_payments {
    use chrono::NaiveDate;

    use super::*;
    use crate::application::repositories::traits::employee_payment_repository::EmployeePaymentFilter;
    use crate::enterprise::entities::employee_payment::{
        EmployeePayment, EmployeePaymentDraft, EmployeePaymentOrigin,
    };
    use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
    use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
    use crate::enterprise::value_objects::paid_days::PaidDays;

    fn payment(
        pg: &Pg,
        category: &Category,
        employee_id: Uuid,
        kind: EmployeePaymentKind,
        month: &str,
        amount: i64,
    ) -> EmployeePayment {
        EmployeePayment::new(EmployeePaymentDraft {
            company_id: pg.company_id(),
            employee_id,
            kind,
            reference_month: date(month),
            amount,
            days: (kind == EmployeePaymentKind::DailyWage)
                .then(|| PaidDays::from_half_days(9).unwrap()),
            due_on: date("2026-10-05"),
            category_id: category.id(),
            notes: None,
            origin: EmployeePaymentOrigin::Manual,
        })
        .unwrap()
    }

    async fn store(pg: &Pg, payment: &EmployeePayment) {
        let mut changes = pg.audited(payment.id());
        changes.employee_payments.push(Stored::New(payment.clone()));
        pg.save(changes).await;
        let copy = payment.clone();
        pg.kit
            .store
            .seed(|state| state.employee_payments.push(copy));
    }

    #[sqlx::test(migrations = false)]
    async fn the_payment_list_of_the_database_matches_the_fake_for_every_filter(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let category = pg.categories().await[6].clone();
        let (jose, antonio) = (Uuid::now_v7(), Uuid::now_v7());
        let mut canceled = payment(
            &pg,
            &category,
            jose,
            EmployeePaymentKind::Advance,
            "2026-09-01",
            50_000,
        );
        canceled.cancel().unwrap();
        for stored in [
            payment(
                &pg,
                &category,
                jose,
                EmployeePaymentKind::Salary,
                "2026-09-01",
                250_000,
            ),
            payment(
                &pg,
                &category,
                jose,
                EmployeePaymentKind::Salary,
                "2026-10-01",
                260_000,
            ),
            payment(
                &pg,
                &category,
                antonio,
                EmployeePaymentKind::DailyWage,
                "2026-09-01",
                45_000,
            ),
            payment(
                &pg,
                &category,
                antonio,
                EmployeePaymentKind::DailyWage,
                "2026-11-01",
                30_000,
            ),
            canceled,
        ] {
            store(&pg, &stored).await;
        }
        let month = |text: &str| Some(date(text));
        let page = PageRequest::new(Some(1), Some(2)).unwrap();
        let mut checked = 0;
        for employee_id in [None, Some(jose), Some(antonio)] {
            for kind in [
                None,
                Some(EmployeePaymentKind::Salary),
                Some(EmployeePaymentKind::DailyWage),
            ] {
                for status in [
                    None,
                    Some(EmployeePaymentStatus::Registered),
                    Some(EmployeePaymentStatus::Canceled),
                ] {
                    for (from_month, to_month) in [
                        (None, None),
                        (month("2026-09-01"), month("2026-09-01")),
                        (month("2026-10-01"), None),
                        (None, month("2026-10-01")),
                    ] {
                        let filter = EmployeePaymentFilter {
                            employee_id,
                            kind,
                            status,
                            from_month,
                            to_month,
                            origin: None,
                        };
                        for page in [PageRequest::new(None, None).unwrap(), page] {
                            let real = pg
                                .repositories
                                .employee_payments
                                .list(pg.company_id(), &filter, &page)
                                .await
                                .unwrap();
                            let fake = pg
                                .kit
                                .repositories
                                .employee_payments
                                .list(pg.company_id(), &filter, &page)
                                .await
                                .unwrap();
                            let ids = |items: &[EmployeePayment]| -> Vec<Uuid> {
                                items.iter().map(EmployeePayment::id).collect()
                            };
                            assert_eq!(ids(&real.items), ids(&fake.items), "{filter:?}");
                            assert_eq!(
                                (real.total, real.amount),
                                (fake.total, fake.amount),
                                "{filter:?}"
                            );
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(checked, 216);
        let all = pg
            .repositories
            .employee_payments
            .list(
                pg.company_id(),
                &EmployeePaymentFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(all.total, 5);
        assert_eq!(all.amount, 585_000);
        assert_eq!(
            all.items
                .iter()
                .map(EmployeePayment::reference_month)
                .collect::<Vec<NaiveDate>>()[0],
            date("2026-11-01")
        );
        let other_company = pg
            .repositories
            .employee_payments
            .list(
                Uuid::now_v7(),
                &EmployeePaymentFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(other_company.total, 0);

        let real = pg
            .repositories
            .employee_payments
            .registered_between(pg.company_id(), date("2026-09-01"), date("2026-10-01"))
            .await
            .unwrap();
        let fake = pg
            .kit
            .repositories
            .employee_payments
            .registered_between(pg.company_id(), date("2026-09-01"), date("2026-10-01"))
            .await
            .unwrap();
        let mut real: Vec<Uuid> = real.iter().map(EmployeePayment::id).collect();
        let mut fake: Vec<Uuid> = fake.iter().map(EmployeePayment::id).collect();
        real.sort();
        fake.sort();
        assert_eq!(real, fake);
        assert_eq!(real.len(), 3);
    }

    fn launch_request(
        category: &Category,
        employee: Uuid,
        launch_id: Uuid,
    ) -> crate::application::usecases::employee_payment::scheduled_salary::RegisterScheduledSalaryRequest
{
        crate::application::usecases::employee_payment::scheduled_salary::RegisterScheduledSalaryRequest {
            launch_id,
            partner_id: employee,
            reference_month: date("2026-11-01"),
            amount: 250_000,
            due_on: date("2026-11-07"),
            category_id: category.id(),
            inbox: shared_kernel::events::InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "finance.EmployeeSalaryLaunchRequested",
            },
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_scheduled_salary_states_read_the_payable_of_each_launch(pool: PgPool) {
        use crate::application::usecases::employee_payment::scheduled_salary::{
            RegisterScheduledSalaryOutcome, RegisterScheduledSalaryUseCase,
        };
        use crate::infra::database::queries::find_scheduled_salary_payment_states;
        let pg = Pg::new(&pool).await;
        let category = pg.categories().await[6].clone();
        let system = pg.kit.system();
        let register = RegisterScheduledSalaryUseCase::new(pg.repositories.clone(), pg.ports());
        let mut launches = Vec::new();
        for name in ["Ana", "Bruno", "Carla", "Davi", "Eva"] {
            let launch_id = Uuid::now_v7();
            let outcome = register
                .handle(
                    &system,
                    launch_request(&category, pg.kit.employee(name), launch_id),
                )
                .await
                .unwrap();
            let RegisterScheduledSalaryOutcome::Registered {
                employee_payment_id,
                title_id,
            } = outcome
            else {
                panic!("{outcome:?}")
            };
            launches.push((launch_id, employee_payment_id, title_id));
        }
        let [open, partial, settled, two_installments, canceled] =
            [0, 1, 2, 3, 4].map(|i| launches[i]);
        sqlx::query("UPDATE finance.installments SET settled = 100000 WHERE title_id = $1")
            .bind(partial.2)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE finance.installments SET settled = amount WHERE title_id = $1")
            .bind(settled.2)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE finance.installments SET amount = 100000, settled = 100000 WHERE title_id = $1",
        )
        .bind(two_installments.2)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.installments (title_id, number, due_on, amount, settled)
             VALUES ($1, 2, '2026-12-07', 150000, 0)",
        )
        .bind(two_installments.2)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE finance.employee_payments SET status = 'canceled' WHERE id = $1")
            .bind(canceled.1)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = $1")
            .bind(canceled.2)
            .execute(&pool)
            .await
            .unwrap();
        let ids: Vec<Uuid> = launches.iter().map(|launch| launch.0).collect();
        let state = |states: &[crate::ScheduledSalaryPayment], launch: Uuid| {
            states
                .iter()
                .find(|state| state.launch_id == launch)
                .unwrap()
                .clone()
        };

        let before_the_due_date =
            find_scheduled_salary_payment_states(&pool, pg.company_id(), &ids, date("2026-11-05"))
                .await
                .unwrap();
        let after_it =
            find_scheduled_salary_payment_states(&pool, pg.company_id(), &ids, date("2026-11-08"))
                .await
                .unwrap();

        assert_eq!(before_the_due_date.len(), 5);
        let open_state = state(&before_the_due_date, open.0);
        assert_eq!(open_state.payment_status, "registered");
        assert_eq!(open_state.payment_id, open.1);
        assert_eq!(open_state.title_id, Some(open.2));
        assert_eq!(open_state.title_status.as_deref(), Some("open"));
        assert_eq!(open_state.open_amount, Some(250_000));
        assert_eq!(open_state.next_due_on, Some(date("2026-11-07")));
        assert_eq!(open_state.overdue, Some(false));
        assert_eq!(state(&after_it, open.0).overdue, Some(true));
        let partial_state = state(&before_the_due_date, partial.0);
        assert_eq!(partial_state.title_status.as_deref(), Some("partial"));
        assert_eq!(partial_state.open_amount, Some(150_000));
        let settled_state = state(&after_it, settled.0);
        assert_eq!(settled_state.title_status.as_deref(), Some("settled"));
        assert_eq!(settled_state.open_amount, Some(0));
        assert_eq!(settled_state.next_due_on, None);
        assert_eq!(settled_state.overdue, Some(false));
        let two = state(&after_it, two_installments.0);
        assert_eq!(two.title_status.as_deref(), Some("partial"));
        assert_eq!(two.open_amount, Some(150_000));
        assert_eq!(two.next_due_on, Some(date("2026-12-07")));
        assert_eq!(two.overdue, Some(false));
        let gone = state(&after_it, canceled.0);
        assert_eq!(gone.payment_status, "canceled");
        assert_eq!(
            (
                gone.title_id,
                gone.title_status,
                gone.open_amount,
                gone.next_due_on,
                gone.overdue
            ),
            (None, None, None, None, None)
        );
        assert!(
            find_scheduled_salary_payment_states(&pool, Uuid::now_v7(), &ids, date("2026-11-08"))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            find_scheduled_salary_payment_states(&pool, pg.company_id(), &[], date("2026-11-08"))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            find_scheduled_salary_payment_states(
                &pool,
                pg.company_id(),
                &[Uuid::now_v7()],
                date("2026-11-08")
            )
            .await
            .unwrap()
            .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_scheduled_salary_is_launched_once_per_launch_and_company_and_withdrawn_unless_paid(
        pool: PgPool,
    ) {
        use crate::application::usecases::employee_payment::scheduled_salary::{
            CancelScheduledSalaryOutcome, CancelScheduledSalaryRequest,
            CancelScheduledSalaryUseCase, RegisterScheduledSalaryOutcome,
            RegisterScheduledSalaryUseCase,
        };
        use crate::enterprise::value_objects::employee_payment_origin_kind::EmployeePaymentOriginKind;

        let pg = Pg::new(&pool).await;
        let category = pg.categories().await[6].clone();
        let jose = pg.kit.employee("José");
        let launch_id = Uuid::now_v7();
        let system = pg.kit.system();
        let register = RegisterScheduledSalaryUseCase::new(pg.repositories.clone(), pg.ports());

        let first = register
            .handle(&system, launch_request(&category, jose, launch_id))
            .await
            .unwrap();
        let again = register
            .handle(&system, launch_request(&category, jose, launch_id))
            .await
            .unwrap();

        assert_eq!(again, first);
        let RegisterScheduledSalaryOutcome::Registered {
            employee_payment_id,
            title_id,
        } = first
        else {
            panic!("{first:?}")
        };
        let stored = pg
            .repositories
            .employee_payments
            .find(pg.company_id(), employee_payment_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.origin(),
            EmployeePaymentOrigin::ScheduledSalary(launch_id)
        );
        let found = pg
            .repositories
            .employee_payments
            .find_scheduled_salary_payments(pg.company_id(), &[launch_id, Uuid::now_v7()])
            .await
            .unwrap();
        assert_eq!(found, std::slice::from_ref(&stored));
        assert!(
            pg.repositories
                .employee_payments
                .find_scheduled_salary_payments(Uuid::now_v7(), &[launch_id])
                .await
                .unwrap()
                .is_empty()
        );
        let titles = pg
            .repositories
            .titles
            .by_origins(
                pg.company_id(),
                &[TitleOrigin::EmployeePayment(stored.id())],
            )
            .await
            .unwrap();
        assert_eq!((titles.len(), titles[0].id()), (1, title_id));
        let outbox: Vec<(String,)> =
            sqlx::query_as("SELECT event_type FROM outbox.events WHERE event_type LIKE 'ScheduledSalary%' ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(outbox.len(), 2);
        assert!(
            outbox
                .iter()
                .all(|(kind,)| kind == "ScheduledSalaryRegistered")
        );

        let list = |origin| {
            let (pg, page) = (&pg, PageRequest::new(None, None).unwrap());
            async move {
                pg.repositories
                    .employee_payments
                    .list(
                        pg.company_id(),
                        &EmployeePaymentFilter {
                            origin,
                            ..EmployeePaymentFilter::default()
                        },
                        &page,
                    )
                    .await
                    .unwrap()
                    .total
            }
        };
        assert_eq!(
            list(Some(EmployeePaymentOriginKind::ScheduledSalary)).await,
            1
        );
        assert_eq!(list(Some(EmployeePaymentOriginKind::Manual)).await, 0);

        let cancel = CancelScheduledSalaryUseCase::new(pg.repositories.clone());
        let withdraw = |launch_id| {
            cancel.handle(
                &system,
                CancelScheduledSalaryRequest {
                    launch_id,
                    inbox: shared_kernel::events::InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "finance.EmployeeSalaryLaunchWithdrawn",
                    },
                },
            )
        };
        assert_eq!(
            withdraw(launch_id).await.unwrap(),
            CancelScheduledSalaryOutcome::Canceled
        );
        let canceled = pg
            .repositories
            .employee_payments
            .find(pg.company_id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        assert!(canceled.is_canceled());
        assert!(
            pg.repositories
                .titles
                .by_origins(
                    pg.company_id(),
                    &[TitleOrigin::EmployeePayment(stored.id())]
                )
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_refuses_a_second_payment_for_one_launch_and_an_inconsistent_origin(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let category = pg.categories().await[6].clone();
        let launch_id = Uuid::now_v7();
        let launched = |launch_id: Uuid, company_id: Uuid| {
            let mut draft = payment(
                &pg,
                &category,
                Uuid::now_v7(),
                EmployeePaymentKind::Salary,
                "2026-11-01",
                250_000,
            );
            draft = EmployeePayment::restore(
                crate::enterprise::entities::employee_payment::EmployeePaymentRecord {
                    id: draft.id(),
                    company_id,
                    employee_id: draft.employee_id(),
                    kind: draft.kind(),
                    reference_month: draft.reference_month(),
                    amount: draft.amount(),
                    half_days: None,
                    due_on: draft.due_on(),
                    category_id: draft.category_id(),
                    notes: None,
                    origin: "scheduled_salary".to_string(),
                    origin_id: Some(launch_id),
                    status: draft.status(),
                    version: 0,
                    created_at: draft.created_at(),
                    gross_amount: None,
                    deduction: None,
                    lines: Vec::new(),
                    goes_on: false,
                    parts: Vec::new(),
                },
            )
            .unwrap();
            draft
        };
        store(&pg, &launched(launch_id, pg.company_id())).await;

        let mut duplicate = pg.audited(launch_id);
        duplicate
            .employee_payments
            .push(Stored::New(launched(launch_id, pg.company_id())));
        assert!(matches!(
            pg.repositories.unit_of_work.commit(duplicate).await,
            Err(shared_kernel::RepositoryError::Conflict(constraint))
                if constraint == "employee_payments_origin_key"
        ));

        // the key is per company: another company may reuse the id
        let other_company = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.employee_payments
               (id, company_id, employee_id, kind, reference_month, amount, due_on, category_id,
                status, created_at, origin, origin_id)
             VALUES ($1, $2, $3, 'salary', '2026-11-01', 1000, '2026-11-07', $4, 'registered',
                     now(), 'scheduled_salary', $5)",
        )
        .bind(Uuid::now_v7())
        .bind(other_company)
        .bind(Uuid::now_v7())
        .bind(category.id())
        .bind(launch_id)
        .execute(&pool)
        .await
        .unwrap();

        // named CHECKs: origin and origin_id agree, and only known origins
        for (origin, origin_id, constraint) in [
            (
                "manual",
                Some(Uuid::now_v7()),
                "employee_payments_origin_check",
            ),
            ("scheduled_salary", None, "employee_payments_origin_check"),
            (
                "payroll",
                Some(Uuid::now_v7()),
                "employee_payments_origin_kind_check",
            ),
        ] {
            let manual = payment(
                &pg,
                &category,
                Uuid::now_v7(),
                EmployeePaymentKind::Salary,
                "2026-10-01",
                1_000,
            );
            store(&pg, &manual).await;
            let error = sqlx::query(
                "UPDATE finance.employee_payments SET origin = $1, origin_id = $2 WHERE id = $3",
            )
            .bind(origin)
            .bind(origin_id)
            .bind(manual.id())
            .execute(&pool)
            .await
            .unwrap_err();
            assert!(error.to_string().contains(constraint), "{error}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_payment_reads_back_as_it_was_written_and_the_database_keeps_days_to_daily_wages(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let category = pg.categories().await[6].clone();
        let daily = payment(
            &pg,
            &category,
            Uuid::now_v7(),
            EmployeePaymentKind::DailyWage,
            "2026-09-01",
            45_000,
        );
        store(&pg, &daily).await;

        let found = pg
            .repositories
            .employee_payments
            .find(pg.company_id(), daily.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.days(), daily.days());
        assert_eq!(found.kind(), EmployeePaymentKind::DailyWage);
        assert_eq!(found.reference_month(), date("2026-09-01"));
        assert!(
            pg.repositories
                .employee_payments
                .find(Uuid::now_v7(), daily.id())
                .await
                .unwrap()
                .is_none()
        );

        for (kind, half_days, month) in [
            ("salary", Some(4_i16), "2026-09-01"),
            ("daily_wage", None, "2026-09-01"),
            ("daily_wage", Some(63), "2026-09-01"),
            ("salary", None, "2026-09-15"),
        ] {
            let inserted = sqlx::query(
                "INSERT INTO finance.employee_payments
                   (id, company_id, employee_id, kind, reference_month, amount, half_days, due_on,
                    category_id, status, created_at)
                 VALUES ($1, $2, $3, $4, $5::date, 100, $6, '2026-10-05', $7, 'registered', now())",
            )
            .bind(Uuid::now_v7())
            .bind(pg.company_id())
            .bind(Uuid::now_v7())
            .bind(kind)
            .bind(month)
            .bind(half_days)
            .bind(category.id())
            .execute(&pool)
            .await;
            assert!(inserted.is_err(), "{kind} {half_days:?} {month}");
        }

        let title = Title::new(TitleDraft {
            company_id: pg.company_id(),
            kind: TitleKind::Payable,
            partner_id: Some(daily.employee_id()),
            description: &daily.describe(),
            category_id: category.id(),
            origin: TitleOrigin::EmployeePayment(daily.id()),
            installments: vec![InstallmentDraft {
                due_on: daily.due_on(),
                amount: daily.amount(),
            }],
        })
        .unwrap();
        pg.save_title(&title).await;
        let origins = pg
            .repositories
            .titles
            .by_origins(pg.company_id(), &[TitleOrigin::EmployeePayment(daily.id())])
            .await
            .unwrap();
        assert_eq!(origins.len(), 1);
        assert_eq!(origins[0].description(), "Diárias 09/2026 (4,5 dias)");
    }
}

mod harvest_closings {
    use chrono::{Duration, Utc};
    use shared_kernel::{PageRequest, RepositoryError};

    use super::*;
    use crate::application::repositories::traits::harvest_closing_repository::HarvestClosingFilter;
    use crate::application::repositories::traits::unit_of_work::HARVEST_CLOSED;
    use crate::enterprise::entities::harvest_closing::{
        ClosingFigures, ClosingOwner, ClosingProduct, ClosingSurplus, ClosingTicket,
        HarvestClosing, HarvestClosingDraft, RefusedLoad, SurplusAnswer,
    };
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::value_objects::closing_status::ClosingStatus;
    use crate::enterprise::value_objects::owner_group::OwnerGroup;
    use crate::enterprise::value_objects::surplus_status::SurplusStatus;
    use crate::infra::database::harvest_closing_repository::insert_closing;
    use crate::infra::database::unit_of_work::harvest_closing_key;

    fn closing(pg: &Pg, harvest_id: Uuid, minutes_ago: i64) -> HarvestClosing {
        let product_id = pg.kit.soybean.id;
        HarvestClosing::new(HarvestClosingDraft {
            company_id: pg.company_id(),
            harvest_id,
            closed_at: Utc::now() - Duration::minutes(minutes_ago),
            closed_by: Uuid::now_v7(),
            products: vec![ClosingProduct {
                product_id,
                figures: ClosingFigures {
                    bought: 240_000_000,
                    average_purchase_price: Some(11_550),
                    sold: 240_000_000,
                    sold_unpriced: 18_000_000,
                    average_sale_price: Some(12_025),
                    gain_per_sack: Some(475),
                    gross_result: Some(1_900_000),
                    uncovered: -1,
                    ..ClosingFigures::default()
                },
                carried_surplus_quantity: 1,
                carried_surplus_value: 2,
                surplus: ClosingSurplus::new(20_799_000, Some(12_000)).unwrap(),
                missing_quantity: Some(5_799_000),
            }],
            owners: vec![
                ClosingOwner {
                    product_id,
                    owner_id: None,
                    quantity: 5,
                    group: OwnerGroup::House,
                },
                ClosingOwner {
                    product_id,
                    owner_id: Some(pg.kit.producer),
                    quantity: 48_000_000,
                    group: OwnerGroup::ThirdParty,
                },
            ],
            tickets: vec![
                ClosingTicket {
                    ticket_id: Uuid::now_v7(),
                    product_id,
                    quantity: 15_000_000,
                    second_weighing_at: "2026-04-22T10:00:00Z".parse().unwrap(),
                    customer_id: Some(pg.kit.buyer),
                    refused: None,
                },
                ClosingTicket {
                    ticket_id: Uuid::now_v7(),
                    product_id,
                    quantity: 5_799_000,
                    second_weighing_at: "2026-04-23T10:00:00Z".parse().unwrap(),
                    customer_id: None,
                    refused: Some(RefusedLoad::LacksEntry),
                },
                ClosingTicket {
                    ticket_id: Uuid::now_v7(),
                    product_id,
                    quantity: 1_000_000,
                    second_weighing_at: "2026-04-24T10:00:00Z".parse().unwrap(),
                    customer_id: Some(pg.kit.buyer),
                    refused: Some(RefusedLoad::LeftOut),
                },
            ],
        })
    }

    async fn store(pg: &Pg, closing: &HarvestClosing) -> Result<bool, RepositoryError> {
        let mut changes = pg.audited(closing.id());
        changes.harvest_closings.push(Stored::New(closing.clone()));
        pg.repositories.unit_of_work.commit(changes).await
    }

    #[sqlx::test(migrations = false)]
    async fn a_closing_comes_back_as_it_was_kept(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let kept = closing(&pg, pg.kit.harvest.id, 0);
        store(&pg, &kept).await.unwrap();

        let found = pg
            .repositories
            .harvest_closings
            .find(pg.company_id(), kept.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(found.id(), kept.id());
        assert_eq!(found.products(), kept.products());
        assert_eq!(found.owners(), kept.owners());
        assert_eq!(found.tickets(), kept.tickets());
        assert!(found.partial());
        assert_eq!(
            found.closed_at().timestamp_micros(),
            kept.closed_at().timestamp_micros()
        );
        assert!(
            pg.repositories
                .harvest_closings
                .find(Uuid::now_v7(), kept.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    /// The version before the refused loads doesn't know their table.
    #[sqlx::test(migrations = false)]
    async fn the_refused_loads_stay_out_of_the_old_table_and_go_with_their_closing(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let kept = closing(&pg, pg.kit.harvest.id, 0);
        store(&pg, &kept).await.unwrap();

        let posted: Vec<Uuid> =
            sqlx::query_scalar("SELECT ticket_id FROM finance.harvest_closing_tickets")
                .fetch_all(&pool)
                .await
                .unwrap();
        sqlx::query("DELETE FROM finance.harvest_closings")
            .execute(&pool)
            .await
            .unwrap();
        let left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM finance.harvest_closing_refused_tickets")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(posted, [kept.tickets()[0].ticket_id]);
        assert_eq!(left, 0);
    }

    fn purchase(pg: &Pg) -> Purchase {
        Purchase::new(PurchaseDraft {
            company_id: pg.company_id(),
            producer_id: pg.kit.producer,
            product_id: pg.kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(pg.kit.harvest.id),
        })
        .unwrap()
    }

    async fn buy(pg: &Pg) -> Result<bool, RepositoryError> {
        let purchase = purchase(pg);
        let mut changes = pg.audited(purchase.id());
        changes.purchases.push(Stored::New(purchase));
        pg.repositories.unit_of_work.commit(changes).await
    }

    async fn wait_for_a_waiter(pg: &Pg) {
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            while pg
                .count(
                    "SELECT count(*) FROM pg_locks
                     WHERE locktype = 'advisory' AND NOT granted AND $1 IS NOT NULL
                       AND database = (SELECT oid FROM pg_database
                                       WHERE datname = current_database())",
                    pg.company_id(),
                )
                .await
                == 0
            {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("nobody waited on the harvest's lock");
    }

    const BOUGHT: &str = "SELECT count(*) FROM finance.purchases WHERE company_id = $1";

    #[sqlx::test(migrations = false)]
    async fn a_purchase_saved_while_the_harvest_closes_sees_the_closing(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let mut kept = closing(&pg, pg.kit.harvest.id, 0);
        let mut closing_tx = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(harvest_closing_key(pg.company_id(), pg.kit.harvest.id))
            .execute(&mut *closing_tx)
            .await
            .unwrap();
        insert_closing(&mut closing_tx, &kept).await.unwrap();

        let (late, ()) = tokio::join!(buy(&pg), async {
            wait_for_a_waiter(&pg).await;
            closing_tx.commit().await.unwrap();
        });

        assert!(matches!(late, Err(RepositoryError::Conflict(code)) if code == HARVEST_CLOSED));
        assert_eq!(pg.count(BOUGHT, pg.company_id()).await, 0);

        kept.apply_surplus(SurplusAnswer::Rejected("invalid"));
        kept.reopen(Uuid::now_v7(), "Compra registrada depois", Utc::now())
            .unwrap();
        let mut changes = pg.audited(kept.id());
        changes.harvest_closings.push(Stored::Changed(kept));
        pg.save(changes).await;
        buy(&pg).await.unwrap();
        assert_eq!(pg.count(BOUGHT, pg.company_id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_closing_waits_for_the_purchase_being_saved_and_two_purchases_do_not_wait(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let mut buying = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))")
            .bind(harvest_closing_key(pg.company_id(), pg.kit.harvest.id))
            .execute(&mut *buying)
            .await
            .unwrap();
        buy(&pg).await.unwrap();
        let kept = closing(&pg, pg.kit.harvest.id, 0);

        let (closed, ()) = tokio::join!(store(&pg, &kept), async {
            wait_for_a_waiter(&pg).await;
            assert_eq!(
                pg.count(
                    "SELECT count(*) FROM finance.harvest_closings WHERE company_id = $1",
                    pg.company_id()
                )
                .await,
                0
            );
            buying.commit().await.unwrap();
        });

        closed.unwrap();
        assert!(matches!(
            buy(&pg).await,
            Err(RepositoryError::Conflict(code)) if code == HARVEST_CLOSED
        ));
        assert_eq!(pg.count(BOUGHT, pg.company_id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_harvest_holds_one_closing_in_force(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let first = closing(&pg, pg.kit.harvest.id, 0);
        store(&pg, &first).await.unwrap();

        let second = store(&pg, &closing(&pg, pg.kit.harvest.id, 0)).await;

        assert!(matches!(second, Err(RepositoryError::Conflict(_))));
        store(&pg, &closing(&pg, pg.kit.old_harvest.id, 0))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn reopening_and_the_stock_answer_are_written_on_the_version_read(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let kept = closing(&pg, pg.kit.harvest.id, 30);
        store(&pg, &kept).await.unwrap();
        let movement_id = Uuid::now_v7();
        let mut recorded = kept.clone();
        recorded.apply_surplus(SurplusAnswer::Recorded(&[(pg.kit.soybean.id, movement_id)]));
        let mut changes = pg.audited(kept.id());
        changes
            .harvest_closings
            .push(Stored::Changed(recorded.clone()));
        pg.save(changes).await;
        let mut reopened = pg
            .repositories
            .harvest_closings
            .find(pg.company_id(), kept.id())
            .await
            .unwrap()
            .unwrap();
        reopened
            .reopen(Uuid::now_v7(), "Compra registrada depois", Utc::now())
            .unwrap();
        let mut stale = kept.clone();
        stale.apply_surplus(SurplusAnswer::Rejected("invalid"));

        let mut changes = pg.audited(kept.id());
        changes
            .harvest_closings
            .push(Stored::Changed(reopened.clone()));
        pg.save(changes).await;
        let mut late = pg.audited(kept.id());
        late.harvest_closings.push(Stored::Changed(stale));

        assert!(matches!(
            pg.repositories.unit_of_work.commit(late).await,
            Err(RepositoryError::Conflict(_))
        ));
        let found = pg
            .repositories
            .harvest_closings
            .find(pg.company_id(), kept.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.status(), ClosingStatus::Reopened);
        assert_eq!(found.reopen_reason(), Some("Compra registrada depois"));
        assert_eq!(
            found.products()[0].surplus.status,
            Some(SurplusStatus::Recorded)
        );
        assert_eq!(found.products()[0].surplus.movement_id, Some(movement_id));
        assert!(
            pg.repositories
                .harvest_closings
                .in_force(pg.company_id(), pg.kit.harvest.id)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_closings_list_newest_first_and_filters_by_harvest_and_status(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let mut old = closing(&pg, pg.kit.harvest.id, 60);
        old.reopen(Uuid::now_v7(), "Motivo antigo", Utc::now())
            .unwrap_err();
        old.apply_surplus(SurplusAnswer::Rejected("invalid"));
        old.reopen(Uuid::now_v7(), "Motivo antigo", Utc::now())
            .unwrap();
        store(&pg, &old).await.unwrap();
        let current = closing(&pg, pg.kit.harvest.id, 0);
        store(&pg, &current).await.unwrap();
        let other = closing(&pg, pg.kit.old_harvest.id, 30);
        store(&pg, &other).await.unwrap();
        let page = PageRequest::new(None, None).unwrap();
        let ids = |filter: HarvestClosingFilter| {
            let pg = &pg;
            let page = &page;
            async move {
                let found = pg
                    .repositories
                    .harvest_closings
                    .list(pg.company_id(), &filter, page)
                    .await
                    .unwrap();
                let fake = pg
                    .kit
                    .repositories
                    .harvest_closings
                    .list(pg.company_id(), &filter, page)
                    .await
                    .unwrap();
                let listed: Vec<Uuid> = found.items.iter().map(HarvestClosing::id).collect();
                let faked: Vec<Uuid> = fake.items.iter().map(HarvestClosing::id).collect();
                assert_eq!(listed, faked);
                assert_eq!(found.total, listed.len() as i64);
                listed
            }
        };
        for kept in [&old, &current, &other] {
            let copy = kept.clone();
            pg.kit.store.seed(|state| state.harvest_closings.push(copy));
        }

        assert_eq!(
            ids(HarvestClosingFilter::default()).await,
            [current.id(), other.id(), old.id()]
        );
        assert_eq!(
            ids(HarvestClosingFilter {
                harvest_id: Some(pg.kit.harvest.id),
                status: None
            })
            .await,
            [current.id(), old.id()]
        );
        assert_eq!(
            ids(HarvestClosingFilter {
                harvest_id: Some(pg.kit.harvest.id),
                status: Some(ClosingStatus::Reopened)
            })
            .await,
            [old.id()]
        );
        let of_harvest: Vec<Uuid> = pg
            .repositories
            .harvest_closings
            .of_harvest(pg.company_id(), pg.kit.harvest.id)
            .await
            .unwrap()
            .iter()
            .map(HarvestClosing::id)
            .collect();
        assert_eq!(of_harvest, [current.id(), old.id()]);
    }
}

#[sqlx::test(migrations = false)]
async fn a_planting_on_payables_and_outs_is_stored_filtered_and_read_as_its_expenses(pool: PgPool) {
    use crate::application::usecases::title::list::{ListTitlesRequest, ListTitlesUseCase};
    use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};
    use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};
    use crate::application::usecases::transaction::list::{
        ListTransactionsRequest, ListTransactionsUseCase,
    };
    use crate::application::usecases::transaction::register::{
        RegisterTransactionRequest, RegisterTransactionUseCase,
    };
    use crate::infra::database::queries::find_planting_expenses;

    let pg = Pg::new(&pool).await;
    let owner = pg.owner();
    let expense = pg
        .categories()
        .await
        .into_iter()
        .find(|category| {
            category.kind()
                == crate::enterprise::value_objects::category_kind::CategoryKind::Expense
        })
        .unwrap();
    let account = pg.account("Caixa", 0).await;
    let talhao_a = pg.kit.planting("Talhão A", false);
    let talhao_b = pg.kit.planting("Talhão B", false);
    let register = RegisterTitleUseCase::new(pg.repositories.clone(), pg.ports());
    let payable = |description: &str, planting_id| RegisterTitleRequest {
        kind: "payable".to_string(),
        partner_id: Some(pg.kit.supplier),
        description: description.to_string(),
        category_id: expense.id(),
        installments: vec![
            InstallmentInput {
                due_on: date("2026-05-10"),
                amount: 700_000,
            },
            InstallmentInput {
                due_on: date("2026-04-10"),
                amount: 500_000,
            },
        ],
        planting_id,
        machine_id: None,
        retry: None,
        purchase_request_id: None,
        purchase_request_version: None,
        confirm_duplicate: true,
    };
    let spraying = register
        .handle(&owner, payable("Pulverização aérea", Some(talhao_a)))
        .await
        .unwrap()
        .data
        .title;
    let moved = register
        .handle(&owner, payable("Análise de solo", Some(talhao_a)))
        .await
        .unwrap()
        .data
        .title;
    let removed = register
        .handle(&owner, payable("Colheita contratada", Some(talhao_a)))
        .await
        .unwrap()
        .data
        .title;
    register
        .handle(&owner, payable("Energia", None))
        .await
        .unwrap();
    UpdateTitleUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            UpdateTitleRequest {
                id: moved.id(),
                version: None,
                description: None,
                category_id: None,
                installments: None,
                planting_id: Some(Some(talhao_b)),
                machine_id: None,
                partner_id: None,
            },
        )
        .await
        .unwrap();
    RemoveTitleUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(&owner, RemoveTitleRequest { id: removed.id() })
        .await
        .unwrap();
    let out = RegisterTransactionUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            RegisterTransactionRequest {
                card_id: None,
                installments: None,
                retry: None,
                account_id: account.id(),
                direction: "out".to_string(),
                amount: 80_000,
                occurred_on: date("2026-03-15"),
                description: "Frete do adubo".to_string(),
                category_id: expense.id(),
                planting_id: Some(talhao_a),
            },
        )
        .await
        .unwrap()
        .data
        .transaction;

    let titles = ListTitlesUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            ListTitlesRequest {
                page: None,
                per_page: None,
                kind: None,
                partner_id: None,
                category_id: None,
                status: None,
                from: None,
                to: None,
                origin: None,
                origin_id: None,
                planting_id: Some(talhao_a),
                machine_id: None,
                receipt: None,
                invoice: None,
                mismatch: None,
                payroll: None,
                q: None,
                not_charged: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        titles.data.iter().map(Title::id).collect::<Vec<_>>(),
        [spraying.id()]
    );
    assert_eq!(titles.data[0].planting_id(), Some(talhao_a));
    let transactions = ListTransactionsUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            ListTransactionsRequest {
                page: None,
                per_page: None,
                account_id: None,
                from: None,
                to: None,
                direction: None,
                category_id: None,
                planting_id: Some(talhao_a),
            },
        )
        .await
        .unwrap();
    assert_eq!(transactions.meta.total, 1);
    assert_eq!(
        transactions.data[0].transaction.planting_id(),
        Some(talhao_a)
    );

    let expenses = find_planting_expenses(&pool, pg.company_id(), &[talhao_a, talhao_b])
        .await
        .unwrap();
    let rows: Vec<_> = expenses
        .iter()
        .map(|expense| {
            (
                expense.planting_id,
                expense.kind.as_str(),
                expense.id,
                expense.description.as_str(),
                expense.date,
                expense.amount,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                talhao_a,
                "transaction",
                out.id(),
                "Frete do adubo",
                date("2026-03-15"),
                80_000
            ),
            (
                talhao_a,
                "title",
                spraying.id(),
                "Pulverização aérea",
                date("2026-04-10"),
                1_200_000
            ),
            (
                talhao_b,
                "title",
                moved.id(),
                "Análise de solo",
                date("2026-04-10"),
                1_200_000
            ),
        ]
    );
    assert!(
        expenses
            .iter()
            .all(|row| row.category_name.as_deref() == Some(expense.name()))
    );
    assert!(
        find_planting_expenses(&pool, Uuid::now_v7(), &[talhao_a])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn a_machine_is_stored_on_the_bill_and_changes_no_cost_of_the_talhao(pool: PgPool) {
    use crate::infra::database::queries::{find_general_expenses, find_planting_expenses};

    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let planting = pg.kit.planting("Talhão A", false);
    let machine = pg.kit.machine("Trator azul", true);
    let mut of_field = pg.title(
        TitleKind::Payable,
        &categories[4],
        &[("2026-04-10", 90_000)],
    );
    of_field.plant(Some(planting)).unwrap();
    let mut of_none = pg.title(
        TitleKind::Payable,
        &categories[4],
        &[("2026-04-12", 35_000)],
    );
    of_none.name_machine(Some(machine)).unwrap();
    for title in [&of_field, &of_none] {
        pg.save_title(title).await;
    }
    let costs = async || {
        let expenses = find_planting_expenses(&pool, pg.company_id(), &[planting])
            .await
            .unwrap();
        let general = find_general_expenses(
            &pool,
            pg.company_id(),
            date("2026-04-01"),
            date("2026-04-30"),
        )
        .await
        .unwrap();
        (
            expenses.iter().map(|row| row.amount).collect::<Vec<_>>(),
            general,
        )
    };
    let before = costs().await;

    let mut named = pg
        .repositories
        .titles
        .find(pg.company_id(), of_field.id())
        .await
        .unwrap()
        .unwrap();
    named.name_machine(Some(machine)).unwrap();
    let mut changes = pg.audited(of_field.id());
    changes.titles.push(Stored::Changed(named));
    pg.save(changes).await;

    let listed = list_titles(
        &pg.repositories,
        pg.company_id(),
        &TitleFilter {
            machine_id: Some(machine),
            ..TitleFilter::default()
        },
    )
    .await;
    assert_eq!(
        listed.items.iter().map(Title::id).collect::<Vec<_>>(),
        [of_field.id(), of_none.id()]
    );
    assert!(
        listed
            .items
            .iter()
            .all(|title| title.machine_id() == Some(machine))
    );
    assert_eq!(before.0, [90_000]);
    assert_eq!(costs().await, before);
}

#[sqlx::test(migrations = false)]
async fn planting_expenses_count_a_title_once_at_its_total_and_skip_removed_cleared_and_foreign_ones(
    pool: PgPool,
) {
    use crate::application::usecases::title::list::{ListTitlesRequest, ListTitlesUseCase};
    use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};
    use crate::application::usecases::transaction::register::{
        RegisterTransactionRequest, RegisterTransactionUseCase,
    };
    use crate::application::usecases::transaction::remove::{
        RemoveTransactionRequest, RemoveTransactionUseCase,
    };
    use crate::enterprise::value_objects::category_kind::CategoryKind;
    use crate::infra::database::queries::find_planting_expenses;

    let pg = Pg::new(&pool).await;
    let other = Pg {
        pool: pool.clone(),
        kit: Kit::new(),
        repositories: pg_repositories(&pool),
    };
    let owner = pg.owner();
    let expense_of = |categories: Vec<Category>| {
        categories
            .into_iter()
            .find(|category| category.kind() == CategoryKind::Expense)
            .unwrap()
    };
    let expense = expense_of(pg.categories().await);
    let foreign_expense = expense_of(other.categories().await);
    let account = pg.account("Caixa", 0).await;
    let talhao = pg.kit.planting("Talhão A", false);
    other.kit.plantings.set(
        other.company_id(),
        crate::application::ports::planting_directory::PlantingInfo {
            id: talhao,
            field_name: "Talhão A".to_string(),
            harvest_id: other.kit.harvest.id,
            removed: false,
        },
    );
    let payable = |description: &str, category_id, partner_id| RegisterTitleRequest {
        kind: "payable".to_string(),
        partner_id: Some(partner_id),
        description: description.to_string(),
        category_id,
        installments: vec![
            InstallmentInput {
                due_on: date("2026-04-10"),
                amount: 500_000,
            },
            InstallmentInput {
                due_on: date("2026-05-10"),
                amount: 700_000,
            },
        ],
        planting_id: Some(talhao),
        machine_id: None,
        retry: None,
        purchase_request_id: None,
        purchase_request_version: None,
        confirm_duplicate: true,
    };
    let settled = RegisterTitleUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            payable("Pulverização aérea", expense.id(), pg.kit.supplier),
        )
        .await
        .unwrap()
        .data
        .title;
    let cleared = RegisterTitleUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            payable("Análise de solo", expense.id(), pg.kit.supplier),
        )
        .await
        .unwrap()
        .data
        .title;
    RegisterTitleUseCase::new(other.repositories.clone(), other.ports())
        .handle(
            &other.owner(),
            payable("Outra empresa", foreign_expense.id(), other.kit.supplier),
        )
        .await
        .unwrap();
    RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(&owner, settlement(settled.id(), account.id(), 300_000))
        .await
        .unwrap();
    UpdateTitleUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            UpdateTitleRequest {
                id: cleared.id(),
                version: None,
                description: None,
                category_id: None,
                installments: None,
                planting_id: Some(None),
                machine_id: None,
                partner_id: None,
            },
        )
        .await
        .unwrap();
    let out = RegisterTransactionUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            RegisterTransactionRequest {
                card_id: None,
                installments: None,
                retry: None,
                account_id: account.id(),
                direction: "out".to_string(),
                amount: 80_000,
                occurred_on: date("2026-03-15"),
                description: "Frete do adubo".to_string(),
                category_id: expense.id(),
                planting_id: Some(talhao),
            },
        )
        .await
        .unwrap()
        .data
        .transaction;
    RemoveTransactionUseCase::new(pg.repositories.clone())
        .explaining(Some("Lancei duas vezes.".to_string()))
        .handle(&owner, RemoveTransactionRequest { id: out.id() })
        .await
        .unwrap();

    let expenses = find_planting_expenses(&pool, pg.company_id(), &[talhao])
        .await
        .unwrap();
    assert_eq!(
        expenses
            .iter()
            .map(|expense| (
                expense.kind.as_str(),
                expense.id,
                expense.date,
                expense.amount
            ))
            .collect::<Vec<_>>(),
        [("title", settled.id(), date("2026-04-10"), 1_200_000)]
    );
    let stored: Option<Uuid> =
        sqlx::query_scalar("SELECT planting_id FROM finance.titles WHERE id = $1")
            .bind(cleared.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, None);
    let titles = ListTitlesUseCase::new(pg.repositories.clone(), pg.ports())
        .handle(
            &owner,
            ListTitlesRequest {
                page: None,
                per_page: None,
                kind: None,
                partner_id: None,
                category_id: None,
                status: None,
                from: None,
                to: None,
                origin: None,
                origin_id: None,
                planting_id: Some(talhao),
                machine_id: None,
                receipt: None,
                invoice: None,
                mismatch: None,
                payroll: None,
                q: None,
                not_charged: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        titles.data.iter().map(Title::id).collect::<Vec<_>>(),
        [settled.id()]
    );
    assert_eq!(
        find_planting_expenses(&pool, other.company_id(), &[talhao])
            .await
            .unwrap()
            .len(),
        1
    );
}

mod barter {
    use std::borrow::Cow;
    use std::sync::Arc;

    use super::*;
    use crate::application::usecases::commercial::undo_sale;
    use crate::application::usecases::movement::apply::{
        ApplyMovementRequest, ApplyMovementUseCase,
    };
    use crate::application::usecases::reversal::asked_by;
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseDraft, InputPurchaseItem,
    };
    use crate::enterprise::entities::sale::{Sale, SaleDraft};
    use crate::enterprise::value_objects::category_kind::CategoryKind;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;
    use shared_kernel::value_objects::MovementKind;

    use crate::application::repositories::traits::category_repository::CategoryTotals;
    use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
    use crate::application::usecases::company::purge::{
        PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
    };
    use crate::application::usecases::fixtures::inbox;
    use crate::infra::database::company_data_repository::PgCompanyDataRepository;
    use crate::infra::database::sale_split_tests::load;
    use shared_kernel::DomainError;

    const BARTER_MIGRATION: i64 = 20261027180000;

    type SettlementSnapshot = (
        Uuid,
        Uuid,
        Uuid,
        i16,
        Option<Uuid>,
        i64,
        i64,
        i64,
        chrono::NaiveDate,
        chrono::DateTime<chrono::Utc>,
        Option<chrono::DateTime<chrono::Utc>>,
    );

    async fn snapshot(pool: &PgPool) -> Vec<SettlementSnapshot> {
        sqlx::query_as(
            "SELECT id, company_id, title_id, installment_number, account_id, amount, interest,
                    discount, settled_on, created_at, deleted_at
             FROM finance.settlements ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn every_existing_settlement_stays_a_payment_with_the_same_values(pool: PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(&pool).await.unwrap();
        let mut before = sqlx::migrate!();
        before.migrations = Cow::Owned(
            before
                .migrations
                .iter()
                .filter(|migration| migration.version < BARTER_MIGRATION)
                .cloned()
                .collect(),
        );
        before.run(&pool).await.unwrap();
        let (company, account, category, title) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        sqlx::query(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ($1, $2, 'Caixa', 'cash', 0, '2026-01-01', now())",
        )
        .bind(account)
        .bind(company)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, 'Insumos', 'expense', now())",
        )
        .bind(category)
        .bind(company)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at)
             VALUES ($1, $2, 'payable', $3, 'Conta', $4, 'manual', now())",
        )
        .bind(title)
        .bind(company)
        .bind(Uuid::now_v7())
        .bind(category)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.installments (title_id, number, due_on, amount, settled)
             VALUES ($1, 1, '2026-04-30', 10000000000000, 10000000000000)",
        )
        .bind(title)
        .execute(&pool)
        .await
        .unwrap();
        for (amount, interest, discount, deleted) in [
            (9_999_999_999_999_i64, 0_i64, 0_i64, false),
            (1, 1_000, 500, false),
            (100_000, 0, 0, true),
        ] {
            sqlx::query(
                "INSERT INTO finance.settlements
                   (id, company_id, title_id, installment_number, account_id, amount, interest,
                    discount, settled_on, created_at, deleted_at)
                 VALUES ($1, $2, $3, 1, $4, $5, $6, $7, '2026-04-05', now(),
                         CASE WHEN $8 THEN now() END)",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(title)
            .bind(account)
            .bind(amount)
            .bind(interest)
            .bind(discount)
            .bind(deleted)
            .execute(&pool)
            .await
            .unwrap();
        }
        let stored = snapshot(&pool).await;

        crate::migrate(&pool).await.unwrap();

        assert_eq!(snapshot(&pool).await, stored);
        let kinds: Vec<(String, Option<Uuid>)> =
            sqlx::query_as("SELECT kind, offset_id FROM finance.settlements")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(kinds.len(), 3);
        assert!(
            kinds
                .iter()
                .all(|(kind, offset_id)| kind == "payment" && offset_id.is_none())
        );
        assert!(
            sqlx::query("UPDATE finance.settlements SET account_id = NULL WHERE kind = 'payment'")
                .execute(&pool)
                .await
                .is_err()
        );
    }

    struct Barter {
        contract: Contract,
        payable: Title,
    }

    async fn expense(pg: &Pg) -> Category {
        pg.categories()
            .await
            .into_iter()
            .find(|category| category.kind() == CategoryKind::Expense)
            .unwrap()
    }

    async fn barter(pg: &Pg, expense: &Category, total: i64) -> Barter {
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: pg.company_id(),
            supplier_id: pg.kit.buyer,
            invoice_number: Some("1234"),
            purchased_on: date("2025-09-10"),
            category_id: expense.id(),
            items: vec![InputPurchaseItem::new(pg.kit.diesel.id, 1, total).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id: pg.company_id(),
            kind: TitleKind::Payable,
            partner_id: Some(pg.kit.buyer),
            description: "Compra de insumos",
            category_id: expense.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-30"),
                amount: total,
            }],
        })
        .unwrap();
        let mut changes = pg.audited(purchase.id());
        changes.input_purchases.push(Stored::New(purchase.clone()));
        changes.titles.push(Stored::New(payable.clone()));
        pg.save(changes).await;
        let mut contract = Contract::new(
            pg.company_id(),
            ContractTerms {
                kind: ContractKind::Sale,
                partner_id: pg.kit.buyer,
                product_id: pg.kit.soybean.id,
                harvest_id: pg.kit.harvest.id,
                quantity: Some(sacks(1_500)),
                agreed_value: None,
                pricing: Pricing::Fixed(12_000),
                premium: None,
                payment_modality: PaymentModality::Term,
                payment_term_days: Some(30),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        contract.set_barter(vec![purchase.id()]).unwrap();
        pg.save_contract(&contract).await;
        Barter { contract, payable }
    }

    async fn sale(pg: &Pg, count: i64) -> Sale {
        let sale = Sale::new(SaleDraft {
            company_id: pg.company_id(),
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(pg.kit.buyer),
            product_id: pg.kit.soybean.id,
            quantity: sacks(count),
            occurred_at: crate::application::usecases::fixtures::moment("2026-03-20T15:00:00Z"),
            harvest_id: Some(pg.kit.harvest.id),
        })
        .unwrap();
        let mut changes = pg.audited(sale.id());
        changes.sales.push(Stored::New(sale.clone()));
        pg.save(changes).await;
        sale
    }

    fn priced(sale: &Sale, contract: &Contract) -> UpdateSaleRequest {
        UpdateSaleRequest {
            id: sale.id(),
            buyer_id: None,
            price_per_sack: None,
            contract_id: Some(contract.id()),
            due_on: None,
            version: None,
            confirm_end_allocations: None,
            confirm_over_contract: None,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_offset_and_its_estorno_are_saved_and_read_back(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let stored = pg
            .repositories
            .contracts
            .find(pg.company_id(), barter.contract.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.barter_purchase_ids(),
            barter.contract.barter_purchase_ids()
        );
        let delivered = sale(&pg, 600).await;

        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();

        let offsets = pg
            .repositories
            .settlements
            .offsets_of_contract(pg.company_id(), barter.contract.id())
            .await
            .unwrap();
        assert_eq!(offsets.len(), 1);
        assert_eq!(offsets[0].amount(), 7_200_000);
        assert_eq!(offsets[0].settled_on(), delivered.sold_on());
        let sides = pg
            .repositories
            .settlements
            .of_offset(pg.company_id(), offsets[0].id())
            .await
            .unwrap();
        assert_eq!(sides.len(), 2);
        assert!(sides.iter().all(|side| side.account_id().is_none()));
        let payable = pg
            .repositories
            .titles
            .find(pg.company_id(), barter.payable.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(payable.open_amount(), 4_800_000);
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.transactions WHERE company_id = $1",
                pg.company_id()
            )
            .await,
            0
        );
        let by_account = pg
            .repositories
            .settlements
            .list(
                pg.company_id(),
                &crate::application::repositories::traits::settlement_repository::SettlementFilter {
                    account_id: Some(Uuid::now_v7()),
                    ..Default::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(by_account.total, 0);

        RemoveSettlementUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                RemoveSettlementRequest {
                    id: sides[1].id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();

        assert!(
            pg.repositories
                .settlements
                .offsets_of_contract(pg.company_id(), barter.contract.id())
                .await
                .unwrap()
                .is_empty()
        );
        let payable = pg
            .repositories
            .titles
            .find(pg.company_id(), barter.payable.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(payable.open_amount(), 12_000_000);
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.settlements
                 WHERE company_id = $1 AND deleted_at IS NULL",
                pg.company_id()
            )
            .await,
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_load_born_in_a_barter_contract_pays_the_inputs_in_the_same_commit(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;

        ApplyMovementUseCase::new(pg.repositories.clone(), pg.ports())
            .with_loads_to_contracts()
            .handle(
                &pg.kit.system(),
                ApplyMovementRequest {
                    movement: load(&pg.kit, 600),
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .unwrap();

        assert_eq!(live_offsets(&pool, barter.contract.id()).await, 7_200_000);
        let payable = pg
            .repositories
            .titles
            .find(pg.company_id(), barter.payable.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(payable.open_amount(), 4_800_000);
    }

    #[sqlx::test(migrations = false)]
    async fn the_ticket_reversal_of_a_barter_sale_undoes_the_offset_and_reverses_the_receivable(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let delivered = sale(&pg, 600).await;
        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();
        assert_eq!(live_offsets(&pool, barter.contract.id()).await, 7_200_000);
        let delivered = pg
            .repositories
            .sales
            .find(pg.company_id(), delivered.id())
            .await
            .unwrap()
            .unwrap();
        let mut changes = pg.audited(delivered.id());
        undo_sale(
            &pg.repositories,
            &pg.owner(),
            delivered.clone(),
            asked_by(&pg.owner(), ReversalReason::TicketReversed),
            &mut changes,
        )
        .await
        .unwrap();

        pg.save(changes).await;

        assert_eq!(live_offsets(&pool, barter.contract.id()).await, 0);
        let payable = pg
            .repositories
            .titles
            .find(pg.company_id(), barter.payable.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(payable.open_amount(), 12_000_000);
        let receivable: (bool, i64, i64, i64) = sqlx::query_as(
            "SELECT t.reversed_by_offset_id IS NOT NULL, i.amount, i.settled,
                    (SELECT sum(s.amount)::bigint FROM finance.settlements s
                     WHERE s.title_id = t.id AND s.deleted_at IS NULL)
             FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
             WHERE t.company_id = $1 AND t.kind = 'receivable' AND t.deleted_at IS NULL",
        )
        .bind(pg.company_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(receivable, (true, 7_200_000, 7_200_000, 7_200_000));
        let undone = pg
            .repositories
            .sales
            .find(pg.company_id(), delivered.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(undone.status(), CommercialStatus::Canceled);
    }

    /// The mark lands after the reversal read the payable to check it, and before it reads the
    /// contract, on the way to writing the payable.
    #[sqlx::test(migrations = false)]
    async fn a_mark_made_during_the_reversal_of_a_barter_is_not_lost(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let delivered = sale(&pg, 600).await;
        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();
        let delivered = pg
            .repositories
            .sales
            .find(pg.company_id(), delivered.id())
            .await
            .unwrap()
            .unwrap();
        let mut marking = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE finance.contracts IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *marking)
            .await
            .unwrap();
        let (repositories, owner) = (pg.repositories.clone(), pg.owner());
        let mut changes = pg.audited(delivered.id());
        let reversal = tokio::spawn(async move {
            undo_sale(
                &repositories,
                &owner,
                delivered,
                asked_by(&owner, ReversalReason::TicketReversed),
                &mut changes,
            )
            .await
            .unwrap();
            repositories.unit_of_work.commit(changes).await
        });
        wait_until_a_read_waits_on_a_lock(&pool).await;
        sqlx::query(
            "INSERT INTO finance.title_reimbursements
               (id, company_id, title_id, installment_number, partner_id, paid_on, created_at)
             VALUES ($1, $2, $3, 1, $4, '2026-03-21', now())",
        )
        .bind(Uuid::now_v7())
        .bind(pg.company_id())
        .bind(barter.payable.id())
        .bind(Uuid::now_v7())
        .execute(&mut *marking)
        .await
        .unwrap();
        sqlx::query("UPDATE finance.titles SET version = version + 1 WHERE id = $1")
            .bind(barter.payable.id())
            .execute(&mut *marking)
            .await
            .unwrap();
        marking.commit().await.unwrap();

        assert!(matches!(
            reversal.await.unwrap(),
            Err(shared_kernel::RepositoryError::Conflict(_))
        ));
        assert_eq!(live_offsets(&pool, barter.contract.id()).await, 7_200_000);
    }

    async fn wait_until_a_read_waits_on_a_lock(pool: &PgPool) {
        for _ in 0..500 {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock')",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("no read waited on a lock");
    }

    const BARTER_VERSION: i64 = 20261027180000;

    async fn settlement_rows(pool: &PgPool) -> Vec<(Uuid, String, i64, bool)> {
        sqlx::query_as(
            "SELECT id, kind, amount, deleted_at IS NULL FROM finance.settlements ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_barter_down_file_refuses_while_an_offset_exists_and_changes_nothing(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let delivered = sale(&pg, 600).await;
        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();
        let before = settlement_rows(&pool).await;
        assert_eq!(before.len(), 2);

        let refused = sqlx::migrate!().undo(&pool, BARTER_VERSION - 1).await;

        assert!(refused.is_err());
        assert_eq!(settlement_rows(&pool).await, before);
        assert_eq!(live_offsets(&pool, barter.contract.id()).await, 7_200_000);
        let applied: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance._sqlx_migrations WHERE version = $1 AND success",
        )
        .bind(BARTER_VERSION)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(applied, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_barter_down_file_refuses_while_only_a_removed_offset_exists(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let delivered = sale(&pg, 600).await;
        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();
        let side = settlement_rows(&pool).await[0].0;
        RemoveSettlementUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                RemoveSettlementRequest {
                    id: side,
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(live_offsets(&pool, barter.contract.id()).await, 0);
        let before = settlement_rows(&pool).await;
        assert!(before.iter().all(|row| row.1 == "offset" && !row.3));

        let refused = sqlx::migrate!().undo(&pool, BARTER_VERSION - 1).await;

        assert!(refused.is_err());
        assert_eq!(settlement_rows(&pool).await, before);
        let offsets: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.offsets")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(offsets, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_barter_down_file_refuses_while_a_barter_purchase_exists(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;

        let refused = sqlx::migrate!().undo(&pool, BARTER_VERSION - 1).await;

        assert!(refused.is_err());
        let linked: Vec<Uuid> =
            sqlx::query_scalar("SELECT input_purchase_id FROM finance.barter_purchases")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(linked, barter.contract.barter_purchase_ids());
    }

    #[sqlx::test(migrations = false)]
    async fn the_barter_down_file_reverts_when_there_is_no_barter(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        pg.save_contract(&pg.sale_contract(100)).await;

        sqlx::migrate!()
            .undo(&pool, BARTER_VERSION - 1)
            .await
            .unwrap();

        let offsets: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('finance.offsets')::text")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(offsets, None);
        crate::migrate(&pool).await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_removes_its_barter_and_offsets(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let delivered = sale(&pg, 600).await;
        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();
        let data = PgCompanyDataRepository::new(pool.clone());
        let counts = data.count(pg.company_id()).await.unwrap();
        assert_eq!((counts.offsets, counts.barter_purchases), (1, 1));

        PurgeCompanyFinanceUseCase::new(
            Arc::new(data),
            pg.repositories.unit_of_work.clone(),
            pg.kit.storage.clone(),
        )
        .handle(
            &pg.kit.system(),
            PurgeCompanyFinanceRequest {
                inbox: inbox("finance.CompanyPurged"),
            },
        )
        .await
        .unwrap();

        let left: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.offsets),
                    (SELECT count(*) FROM finance.barter_purchases),
                    (SELECT count(*) FROM finance.contracts)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, (0, 0, 0));
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT table_name::text FROM information_schema.columns
             WHERE table_schema = 'finance' AND column_name = 'company_id'
               AND table_name NOT IN ('inbox', 'outbox', 'audit_log')",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(
            tables.contains(&"offsets".to_string())
                && tables.contains(&"barter_purchases".to_string())
        );
        for table in tables {
            let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT count(*) FROM finance.{table} WHERE company_id = $1"
            )))
            .bind(pg.company_id())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(rows, 0, "finance.{table} kept rows of the purged company");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn deliveries_at_the_same_time_never_offset_more_than_the_barter(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        for _ in 0..ROUNDS {
            let barter = barter(&pg, &expense, 6_000_000).await;
            let (first, second) = (sale(&pg, 600).await, sale(&pg, 600).await);
            let usecase = UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports());

            let owner = pg.owner();
            let (a, b) = tokio::join!(
                usecase.handle(&owner, priced(&first, &barter.contract)),
                usecase.handle(&owner, priced(&second, &barter.contract)),
            );

            assert!(a.is_ok() || b.is_ok());
            assert!(a.is_ok() || is_conflict(&a));
            assert!(b.is_ok() || is_conflict(&b));
            let offset: i64 = sqlx::query_scalar(
                "SELECT COALESCE(sum(amount), 0)::bigint FROM finance.offsets
                 WHERE contract_id = $1 AND deleted_at IS NULL",
            )
            .bind(barter.contract.id())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(offset, 6_000_000);
            let payable = pg
                .repositories
                .titles
                .find(pg.company_id(), barter.payable.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(payable.open_amount(), 0);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_input_purchase_is_in_one_barter_only(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 1_000).await;
        let mut other = pg.sale_contract(100);
        other
            .set_terms(
                Pricing::Fixed(12_000),
                None,
                PaymentModality::OnDelivery,
                None,
                None,
            )
            .unwrap();
        other
            .set_barter(barter.contract.barter_purchase_ids().to_vec())
            .unwrap();
        let mut changes = pg.audited(other.id());
        changes.contracts.push(Stored::New(other));

        assert!(matches!(
            pg.repositories.unit_of_work.commit(changes).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    async fn payable_of(pg: &Pg, barter: &Barter) -> Title {
        pg.repositories
            .titles
            .find(pg.company_id(), barter.payable.id())
            .await
            .unwrap()
            .unwrap()
    }

    async fn live_offsets(pool: &PgPool, contract_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT COALESCE(sum(amount), 0)::bigint FROM finance.offsets
             WHERE contract_id = $1 AND deleted_at IS NULL",
        )
        .bind(contract_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn sides_match_the_installments(pool: &PgPool, company_id: Uuid) {
        let broken: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.installments i
             JOIN finance.titles t ON t.id = i.title_id
             WHERE t.company_id = $1 AND i.settled <> COALESCE((
               SELECT sum(s.amount) FROM finance.settlements s
               WHERE s.title_id = i.title_id AND s.installment_number = i.number
                 AND s.deleted_at IS NULL), 0)",
        )
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(broken, 0);
        let unbalanced: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.offsets o
             WHERE o.company_id = $1 AND o.deleted_at IS NULL AND (
               o.amount <> (SELECT COALESCE(sum(s.amount), 0) FROM finance.settlements s
                            JOIN finance.titles t ON t.id = s.title_id
                            WHERE s.offset_id = o.id AND s.deleted_at IS NULL
                              AND t.kind = 'receivable')
               OR o.amount <> (SELECT COALESCE(sum(s.amount), 0) FROM finance.settlements s
                               JOIN finance.titles t ON t.id = s.title_id
                               WHERE s.offset_id = o.id AND s.deleted_at IS NULL
                                 AND t.kind = 'payable'))",
        )
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(unbalanced, 0);
        let orphans: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.settlements s
             JOIN finance.offsets o ON o.id = s.offset_id
             WHERE s.company_id = $1 AND (s.deleted_at IS NULL) <> (o.deleted_at IS NULL)",
        )
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(orphans, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_delivery_racing_an_estorno_keeps_both_sides_of_every_offset_together(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        for _ in 0..ROUNDS {
            let barter = barter(&pg, &expense, 12_000_000).await;
            let first = sale(&pg, 600).await;
            let sales = UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports());
            let owner = pg.owner();
            sales
                .handle(&owner, priced(&first, &barter.contract))
                .await
                .unwrap();
            let side = pg
                .repositories
                .settlements
                .of_offset(
                    pg.company_id(),
                    pg.repositories
                        .settlements
                        .offsets_of_contract(pg.company_id(), barter.contract.id())
                        .await
                        .unwrap()[0]
                        .id(),
                )
                .await
                .unwrap()[0]
                .clone();
            let second = sale(&pg, 700).await;
            let estornos = RemoveSettlementUseCase::new(pg.repositories.clone(), pg.ports());

            let (estorno, delivery) = tokio::join!(
                estornos.handle(
                    &owner,
                    RemoveSettlementRequest {
                        id: side.id(),
                        reason: "Lançada em duplicidade.".to_string()
                    }
                ),
                sales.handle(&owner, priced(&second, &barter.contract)),
            );

            assert!(estorno.is_ok() || is_conflict(&estorno));
            assert!(delivery.is_ok() || is_conflict(&delivery));
            let offset = live_offsets(&pool, barter.contract.id()).await;
            let expected: &[i64] = match (estorno.is_ok(), delivery.is_ok()) {
                (true, true) => &[8_400_000, 4_800_000],
                (true, false) => &[0],
                (false, true) => &[12_000_000],
                (false, false) => &[7_200_000],
            };
            assert!(expected.contains(&offset));
            assert_eq!(
                payable_of(&pg, &barter).await.open_amount(),
                12_000_000 - offset
            );
            sides_match_the_installments(&pool, pg.company_id()).await;
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_barter_change_racing_a_delivery_never_leaves_an_offset_without_its_barter(
        pool: PgPool,
    ) {
        use crate::application::usecases::contract::update::{
            UpdateContractRequest, UpdateContractUseCase,
        };

        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        for _ in 0..ROUNDS {
            let barter = barter(&pg, &expense, 12_000_000).await;
            let delivered = sale(&pg, 600).await;
            let sales = UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports());
            let contracts = UpdateContractUseCase::new(pg.repositories.clone(), pg.ports());
            let owner = pg.owner();

            let (change, delivery) = tokio::join!(
                contracts.handle(
                    &owner,
                    UpdateContractRequest {
                        id: barter.contract.id(),
                        number: None,
                        notes: None,
                        delivery_from: None,
                        delivery_until: None,
                        payment_term_days: None,
                        payment_due_on: None,
                        quantity: None,
                        agreed_value: None,
                        pricing: None,
                        price_per_sack: None,
                        premium: None,
                        payment_modality: None,
                        harvest_id: None,
                        quality_items: None,
                        brokerage: None,
                        barter_purchase_ids: Some(Vec::new()),
                        additional_buyer_ids: None,
                    },
                ),
                sales.handle(&owner, priced(&delivered, &barter.contract)),
            );

            assert!(change.is_ok() || delivery.is_ok());
            assert!(delivery.is_ok() || is_conflict(&delivery));
            assert!(
                change.is_ok()
                    || is_conflict(&change)
                    || matches!(
                        &change,
                        Err(UseCaseError::Domain(DomainError::Rule {
                            code: "contract_in_use",
                            ..
                        }))
                    )
            );
            let stored = pg
                .repositories
                .contracts
                .find(pg.company_id(), barter.contract.id())
                .await
                .unwrap()
                .unwrap();
            let offset = live_offsets(&pool, barter.contract.id()).await;
            if stored.barter_purchase_ids().is_empty() {
                assert_eq!(offset, 0);
                assert_eq!(payable_of(&pg, &barter).await.open_amount(), 12_000_000);
            } else {
                assert_eq!(offset, if delivery.is_ok() { 7_200_000 } else { 0 });
            }
            sides_match_the_installments(&pool, pg.company_id()).await;
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_offset_moves_no_account_and_keeps_each_category_on_its_own_dates(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let account = pg.account("Caixa", 50_000).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let manual = pg.title(TitleKind::Payable, &expense, &[("2026-04-10", 30_000)]);
        pg.save_title(&manual).await;
        RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), settlement(manual.id(), account.id(), 30_000))
            .await
            .unwrap();
        let delivered = sale(&pg, 600).await;

        let delivered = UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap()
            .data;

        let balance = pg
            .repositories
            .accounts
            .view(pg.company_id(), account.id())
            .await
            .unwrap()
            .unwrap()
            .balance;
        assert_eq!(balance, 20_000);
        assert_eq!(
            pg.count(
                "SELECT count(*) FROM finance.transactions WHERE company_id = $1",
                pg.company_id()
            )
            .await,
            1
        );
        let report = |from: &str, to: &str| {
            let (from, to) = (date(from), date(to));
            let repositories = pg.repositories.clone();
            let company_id = pg.company_id();
            async move {
                repositories
                    .categories
                    .report(company_id, from, to)
                    .await
                    .unwrap()
            }
        };
        let march = report("2026-03-01", "2026-03-31").await;
        let april = report("2026-04-01", "2026-04-30").await;
        let line = |lines: &[CategoryTotals], id: Uuid| {
            lines
                .iter()
                .find(|line| line.category_id == id)
                .map(|line| (line.due, line.done))
                .unwrap()
        };
        assert_eq!(line(&march, expense.id()), (0, 7_200_000));
        assert_eq!(line(&april, expense.id()), (12_030_000, 30_000));
        let receivable = pg
            .repositories
            .titles
            .by_origins(
                pg.company_id(),
                &[crate::application::usecases::commercial::sale_title_origin(
                    &delivered,
                )],
            )
            .await
            .unwrap()
            .remove(0);
        assert_eq!(line(&march, receivable.category_id()), (0, 7_200_000));
        assert_eq!(line(&april, receivable.category_id()), (7_200_000, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_account_filter_finds_payments_and_never_offsets(pool: PgPool) {
        use crate::application::repositories::traits::settlement_repository::SettlementFilter;

        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let account = pg.account("Caixa", 0).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let manual = pg.title(TitleKind::Payable, &expense, &[("2026-04-10", 30_000)]);
        pg.save_title(&manual).await;
        RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), settlement(manual.id(), account.id(), 30_000))
            .await
            .unwrap();
        let delivered = sale(&pg, 600).await;
        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();
        let page = PageRequest::new(None, None).unwrap();

        let by_account = pg
            .repositories
            .settlements
            .list(
                pg.company_id(),
                &SettlementFilter {
                    account_id: Some(account.id()),
                    ..Default::default()
                },
                &page,
            )
            .await
            .unwrap();
        let all = pg
            .repositories
            .settlements
            .list(pg.company_id(), &SettlementFilter::default(), &page)
            .await
            .unwrap();

        assert_eq!(by_account.total, 1);
        assert_eq!(by_account.items[0].title_id(), manual.id());
        assert_eq!(all.total, 3);
        assert_eq!(
            all.items
                .iter()
                .filter(|settlement| settlement.offset_id().is_some())
                .count(),
            2
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_payable_without_a_payee_is_stored_listed_exported_and_guarded_by_the_database(
        pool: PgPool,
    ) {
        use crate::application::usecases::title::list::{ListTitlesRequest, ListTitlesUseCase};
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let register = RegisterTitleUseCase::new(pg.repositories.clone(), pg.ports());
        let request = |description: &str, partner_id| RegisterTitleRequest {
            kind: "payable".to_string(),
            partner_id,
            description: description.to_string(),
            category_id: expense.id(),
            installments: vec![InstallmentInput {
                due_on: date("2026-04-10"),
                amount: 85_000,
            }],
            planting_id: None,
            machine_id: None,
            retry: None,
            purchase_request_id: None,
            purchase_request_version: None,
            confirm_duplicate: true,
        };
        let bare = register
            .handle(&pg.owner(), request("Energia 10/2026", None))
            .await
            .unwrap()
            .data
            .title;
        register
            .handle(&pg.owner(), request("Frete", Some(pg.kit.supplier)))
            .await
            .unwrap();

        let list = ListTitlesUseCase::new(pg.repositories.clone(), pg.ports());
        let all = list
            .handle(&pg.owner(), ListTitlesRequest::default())
            .await
            .unwrap();
        assert_eq!(all.data.len(), 2);
        assert!(all.data.iter().any(|title| title.partner_id().is_none()));
        let by_partner = list
            .handle(
                &pg.owner(),
                ListTitlesRequest {
                    partner_id: Some(pg.kit.supplier),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(by_partner.data.len(), 1);
        assert!(by_partner.data.iter().all(|title| title.id() != bare.id()));

        let entries = crate::infra::database::export::export_company(&pool, pg.company_id())
            .await
            .unwrap();
        let entry = entries
            .iter()
            .find(|entry| entry.path() == "financeiro/titulos.csv")
            .unwrap();
        let csv = String::from_utf8(entry.bytes().to_vec()).unwrap();
        assert!(!csv.contains("Sem favorecido"));
        let row = csv
            .lines()
            .find(|line| line.starts_with(&bare.id().to_string()))
            .unwrap();
        assert_eq!(row.split(';').nth(2), Some(""));

        let violation = |result: Result<_, sqlx::Error>| {
            let error = result.unwrap_err();
            let database = error.as_database_error().unwrap();
            assert_eq!(database.code().as_deref(), Some("23514"));
            assert_eq!(database.constraint(), Some("titles_partner_check"));
        };
        violation(
            sqlx::query("UPDATE finance.titles SET kind = 'receivable' WHERE id = $1")
                .bind(bare.id())
                .execute(&pool)
                .await,
        );
        violation(
            sqlx::query(
                "UPDATE finance.titles SET origin = 'purchase', origin_id = $2 WHERE id = $1",
            )
            .bind(bare.id())
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await,
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_export_carries_the_barter_its_offsets_and_their_estorno(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let expense = expense(&pg).await;
        let barter = barter(&pg, &expense, 12_000_000).await;
        let delivered = sale(&pg, 600).await;
        UpdateSaleUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(&pg.owner(), priced(&delivered, &barter.contract))
            .await
            .unwrap();
        let offset = pg
            .repositories
            .settlements
            .offsets_of_contract(pg.company_id(), barter.contract.id())
            .await
            .unwrap()
            .remove(0);
        let side = pg
            .repositories
            .settlements
            .of_offset(pg.company_id(), offset.id())
            .await
            .unwrap()
            .remove(0);
        RemoveSettlementUseCase::new(pg.repositories.clone(), pg.ports())
            .handle(
                &pg.owner(),
                RemoveSettlementRequest {
                    id: side.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();

        let entries = crate::infra::database::export::export_company(&pool, pg.company_id())
            .await
            .unwrap();

        let file = |path: &str| {
            let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
            String::from_utf8(entry.bytes().to_vec()).unwrap()
        };
        let purchase_id = barter.contract.barter_purchase_ids()[0];
        assert!(
            file("financeiro/trocas.csv")
                .contains(&format!("{};{purchase_id};", barter.contract.id()))
        );
        let offsets = file("financeiro/compensacoes.csv");
        let row = offsets
            .lines()
            .find(|line| line.starts_with(&offset.id().to_string()))
            .unwrap();
        assert!(row.starts_with(&format!(
            "{};{};{};72000,00;20/03/2026;",
            offset.id(),
            barter.contract.id(),
            delivered.id()
        )));
        assert!(row.ends_with(";Compensação na troca;;;;;;;;;;;;;"));
        let settlements = file("financeiro/baixas.csv");
        let rows: Vec<&str> = settlements
            .lines()
            .filter(|line| {
                line.ends_with(&format!(
                    ";Compensação na troca;{};;;Lançada em duplicidade.;",
                    offset.id()
                ))
            })
            .collect();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.split(';').nth(3) == Some("")));
    }
}

mod contracts_totals {
    use shared_kernel::value_objects::CompanyKind;

    use super::*;
    use crate::application::repositories::traits::contract_repository::{
        ContractFilter, ContractGroupTotals,
    };
    use crate::application::usecases::contract::list::ContractFilterInput;
    use crate::application::usecases::contracts_totals::testing::{
        close, example, other_product_contract, purchase_contract, remove, sale_contract,
    };
    use crate::application::usecases::contracts_totals::{
        ContractsTotalsRequest, ContractsTotalsResponse, ContractsTotalsUseCase,
    };

    async fn mirror(pg: &Pg) {
        let (contracts, fixations, purchases, sales) = {
            let state = pg.kit.store.state();
            (
                state.contracts.clone(),
                state.fixations.clone(),
                state.purchases.clone(),
                state.sales.clone(),
            )
        };
        let mut changes = pg.audited(Uuid::now_v7());
        changes
            .contracts
            .extend(contracts.into_iter().map(Stored::New));
        changes.fixations.extend(fixations);
        changes
            .purchases
            .extend(purchases.into_iter().map(Stored::New));
        changes.sales.extend(sales.into_iter().map(Stored::New));
        pg.save(changes).await;
    }

    fn sorted(mut rows: Vec<ContractGroupTotals>) -> Vec<ContractGroupTotals> {
        rows.sort_by_key(|row| (row.harvest_id, row.product_id, row.kind.as_str(), row.open));
        rows
    }

    async fn aggregate(
        repositories: &Repositories,
        company_id: Uuid,
        filter: &ContractFilter,
    ) -> Vec<ContractGroupTotals> {
        sorted(
            repositories
                .contracts
                .aggregate(company_id, filter)
                .await
                .unwrap(),
        )
    }

    fn filters(pg: &Pg) -> Vec<ContractFilter> {
        vec![
            ContractFilter::default(),
            ContractFilter {
                kind: Some(ContractKind::Sale),
                ..ContractFilter::default()
            },
            ContractFilter {
                kind: Some(ContractKind::Purchase),
                open: Some(true),
                ..ContractFilter::default()
            },
            ContractFilter {
                payment_modality: Some(PaymentModality::OnFixation),
                ..ContractFilter::default()
            },
            ContractFilter {
                harvest_id: Some(pg.kit.corn_harvest.id),
                ..ContractFilter::default()
            },
            ContractFilter {
                product_id: Some(pg.kit.soybean.id),
                partner_id: Some(pg.kit.buyer),
                ..ContractFilter::default()
            },
            ContractFilter {
                signed: Some(false),
                ..ContractFilter::default()
            },
            ContractFilter {
                signed: Some(true),
                ..ContractFilter::default()
            },
            ContractFilter {
                broker_id: Some(Uuid::now_v7()),
                ..ContractFilter::default()
            },
        ]
    }

    async fn scenario(pool: &PgPool) -> Pg {
        let pg = Pg::new(pool).await;
        example(&pg.kit);
        other_product_contract(&pg.kit, ContractKind::Sale, 200, 6_000);
        let closed_sale = sale_contract(&pg.kit, 90, Pricing::ToBeFixed);
        close(&pg.kit, &closed_sale);
        mirror(&pg).await;
        pg
    }

    #[sqlx::test(migrations = false)]
    async fn the_aggregate_of_the_database_matches_the_fake_for_every_filter(pool: PgPool) {
        let pg = scenario(&pool).await;

        for filter in filters(&pg) {
            let real = aggregate(&pg.repositories, pg.company_id(), &filter).await;
            let fake = aggregate(&pg.kit.repositories, pg.company_id(), &filter).await;

            assert_eq!(real, fake, "{filter:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_aggregate_gives_the_specs_example_in_the_database(pool: PgPool) {
        let pg = scenario(&pool).await;
        let filter = ContractFilter {
            product_id: Some(pg.kit.soybean.id),
            ..ContractFilter::default()
        };

        let rows = aggregate(&pg.repositories, pg.company_id(), &filter).await;

        let row = |kind, open| {
            *rows
                .iter()
                .find(|row| row.kind == kind && row.open == open)
                .unwrap()
        };
        let open_sale = row(ContractKind::Sale, true);
        assert_eq!(
            (
                open_sale.contracted.quantity,
                open_sale.contracted.value,
                open_sale.contracted.unpriced_quantity
            ),
            (sacks(4_500), Some(49_080_000), sacks(400))
        );
        assert_eq!(
            (
                open_sale.to_move.quantity,
                open_sale.to_move.value,
                open_sale.to_move.unpriced_quantity
            ),
            (sacks(3_000), Some(31_080_000), sacks(400))
        );
        let open_purchase = row(ContractKind::Purchase, true);
        assert_eq!(
            (
                open_purchase.contracted.quantity,
                open_purchase.contracted.value,
                open_purchase.contracted.unpriced_quantity
            ),
            (sacks(3_500), Some(17_250_000), sacks(2_000))
        );
        assert_eq!(
            (
                open_purchase.to_move.quantity,
                open_purchase.to_move.value,
                open_purchase.to_move.unpriced_quantity
            ),
            (sacks(2_500), Some(5_750_000), sacks(2_000))
        );
        let closed_purchase = row(ContractKind::Purchase, false);
        assert_eq!(
            (
                closed_purchase.contracted.quantity,
                closed_purchase.contracted.value,
                closed_purchase.contracted.unpriced_quantity
            ),
            (sacks(800), Some(9_120_000), 0)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_totals_follow_exactly_the_contracts_the_list_filters(pool: PgPool) {
        let pg = scenario(&pool).await;

        for filter in filters(&pg) {
            let listed = pg
                .repositories
                .contracts
                .list(
                    pg.company_id(),
                    &ContractFilter {
                        open: None,
                        ..filter.clone()
                    },
                    &PageRequest::new(Some(1), Some(100)).unwrap(),
                )
                .await
                .unwrap();
            let listed_quantity: i64 = listed.items.iter().filter_map(Contract::quantity).sum();

            let rows = aggregate(&pg.repositories, pg.company_id(), &filter).await;

            let summed: i64 = rows.iter().map(|row| row.contracted.quantity).sum();
            assert_eq!(summed, listed_quantity, "{filter:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn removed_contracts_and_other_companies_never_count(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let removed = sale_contract(&pg.kit, 700, Pricing::Fixed(12_000));
        remove(&pg.kit, &removed);
        purchase_contract(&pg.kit, 10, Pricing::Fixed(10_000));
        mirror(&pg).await;

        let mine = aggregate(
            &pg.repositories,
            pg.company_id(),
            &ContractFilter::default(),
        )
        .await;
        let theirs = aggregate(&pg.repositories, Uuid::now_v7(), &ContractFilter::default()).await;

        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].kind, ContractKind::Purchase);
        assert_eq!(mine[0].contracted.quantity, sacks(10));
        assert!(theirs.is_empty());
    }

    fn input(status: Option<&str>) -> ContractFilterInput {
        ContractFilterInput {
            kind: None,
            partner_id: None,
            product_id: None,
            harvest_id: None,
            payment_modality: None,
            status: status.map(str::to_string),
            number: None,
            broker_id: None,
            signed: None,
            complete: None,
        }
    }

    async fn answer(
        repositories: &Repositories,
        pg: &Pg,
        company_kind: CompanyKind,
        status: Option<&str>,
    ) -> ContractsTotalsResponse {
        ContractsTotalsUseCase::new(repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.owner(),
                ContractsTotalsRequest {
                    company_kind,
                    filter: input(status),
                },
            )
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_usecase_answers_the_same_over_the_database_and_the_fake(pool: PgPool) {
        let pg = scenario(&pool).await;

        for company_kind in [CompanyKind::GrainMerchant, CompanyKind::Farm] {
            for status in [None, Some("open"), Some("closed")] {
                let real = answer(&pg.repositories, &pg, company_kind, status).await;
                let fake = answer(&pg.kit.repositories, &pg, company_kind, status).await;

                assert_eq!(real, fake, "{company_kind:?} {status:?}");
                assert_eq!(real.groups.len(), 2);
            }
        }
    }

    // QA: contracts of an exact quantity in grams, to hit rounding edges.
    fn exact_contract(
        pg: &Pg,
        kind: ContractKind,
        grams: i64,
        price: i64,
        company_id: Uuid,
    ) -> Contract {
        use crate::enterprise::entities::contract::ContractTerms;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;

        let contract = Contract::new(
            company_id,
            ContractTerms {
                kind,
                partner_id: if kind == ContractKind::Sale {
                    pg.kit.buyer
                } else {
                    pg.kit.producer
                },
                product_id: pg.kit.soybean.id,
                harvest_id: pg.kit.harvest.id,
                quantity: Some(grams),
                agreed_value: None,
                pricing: Pricing::Fixed(price),
                premium: None,
                payment_modality: PaymentModality::OnDelivery,
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: crate::application::usecases::fixtures::date("2026-01-01"),
                delivery_until: crate::application::usecases::fixtures::date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        pg.kit
            .store
            .seed(|state| state.contracts.push(contract.clone()));
        contract
    }

    fn side(rows: &[ContractGroupTotals], kind: ContractKind) -> ContractGroupTotals {
        *rows
            .iter()
            .find(|row| row.kind == kind && row.open)
            .unwrap()
    }

    async fn both(pg: &Pg) -> (Vec<ContractGroupTotals>, Vec<ContractGroupTotals>) {
        let filter = ContractFilter::default();
        (
            aggregate(&pg.repositories, pg.company_id(), &filter).await,
            aggregate(&pg.kit.repositories, pg.company_id(), &filter).await,
        )
    }

    #[sqlx::test(migrations = false)]
    async fn qa_money_is_rounded_half_up_once_per_group_not_per_contract(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        // 30_000 g (half a sack) at 1 cent/sack = 0.5 cent each; the group sums 1.0 cent.
        exact_contract(&pg, ContractKind::Sale, 30_000, 1, pg.company_id());
        exact_contract(&pg, ContractKind::Sale, 30_000, 1, pg.company_id());
        // a single 0.5 cent purchase rounds up to 1 (half up).
        exact_contract(&pg, ContractKind::Purchase, 30_000, 1, pg.company_id());
        mirror(&pg).await;

        let (real, fake) = both(&pg).await;

        assert_eq!(side(&real, ContractKind::Sale).contracted.value, Some(1));
        assert_eq!(side(&real, ContractKind::Sale).to_move.value, Some(1));
        assert_eq!(
            side(&real, ContractKind::Purchase).contracted.value,
            Some(1)
        );
        assert_eq!(real, fake);
    }

    #[sqlx::test(migrations = false)]
    async fn qa_money_below_half_a_cent_rounds_down_and_one_and_a_half_rounds_up(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        // 29_999 g at 1 cent = 0.49998 -> 0 ; 3 x 0.5 = 1.5 -> 2.
        exact_contract(&pg, ContractKind::Sale, 29_999, 1, pg.company_id());
        for _ in 0..3 {
            exact_contract(&pg, ContractKind::Purchase, 30_000, 1, pg.company_id());
        }
        mirror(&pg).await;

        let (real, fake) = both(&pg).await;

        assert_eq!(side(&real, ContractKind::Sale).contracted.value, Some(0));
        assert_eq!(
            side(&real, ContractKind::Purchase).contracted.value,
            Some(2)
        );
        assert_eq!(real, fake);
    }

    #[sqlx::test(migrations = false)]
    async fn qa_a_value_above_i64_is_null_and_the_quantity_survives(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        exact_contract(
            &pg,
            ContractKind::Sale,
            sacks(10),
            i64::MAX,
            pg.company_id(),
        );
        exact_contract(
            &pg,
            ContractKind::Purchase,
            sacks(10),
            10_000,
            pg.company_id(),
        );
        mirror(&pg).await;

        let (real, fake) = both(&pg).await;

        let sale = side(&real, ContractKind::Sale);
        assert_eq!(sale.contracted.value, None);
        assert_eq!(sale.to_move.value, None);
        assert_eq!(sale.contracted.quantity, sacks(10));
        assert_eq!(
            side(&real, ContractKind::Purchase).contracted.value,
            Some(100_000)
        );
        assert_eq!(real, fake);
    }

    #[sqlx::test(migrations = false)]
    async fn qa_number_and_broker_filters_narrow_the_totals_like_the_list(pool: PgPool) {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::contract_number::ContractNumber;

        let pg = Pg::new(&pool).await;
        let numbered = sale_contract(&pg.kit, 100, Pricing::Fixed(10_000));
        pg.kit.store.seed(|state| {
            for stored in state.contracts.iter_mut() {
                if stored.id() == numbered.id() {
                    stored.set_number(ContractNumber::new("CT-77").unwrap());
                }
            }
        });
        let brokered = purchase_contract(&pg.kit, 40, Pricing::Fixed(9_000));
        sale_contract(&pg.kit, 7, Pricing::Fixed(10_000));
        pg.kit
            .brokerage(&brokered, CommissionRate::Fixed(1_000), None);
        mirror(&pg).await;
        let (brokerages, commissions) = {
            let state = pg.kit.store.state();
            (state.brokerages.clone(), state.commissions.clone())
        };
        let mut changes = pg.audited(Uuid::now_v7());
        changes
            .brokerages
            .extend(brokerages.into_iter().map(Stored::New));
        changes
            .commissions
            .extend(commissions.into_iter().map(Stored::New));
        pg.save(changes).await;

        for (filter, expected) in [
            (
                ContractFilter {
                    number: Some("ct-77".to_string()),
                    ..ContractFilter::default()
                },
                sacks(100),
            ),
            (
                ContractFilter {
                    broker_id: Some(pg.kit.broker),
                    ..ContractFilter::default()
                },
                sacks(40),
            ),
        ] {
            let real = aggregate(&pg.repositories, pg.company_id(), &filter).await;
            let fake = aggregate(&pg.kit.repositories, pg.company_id(), &filter).await;
            let listed = pg
                .repositories
                .contracts
                .list(
                    pg.company_id(),
                    &filter,
                    &PageRequest::new(Some(1), Some(100)).unwrap(),
                )
                .await
                .unwrap();

            let summed: i64 = real.iter().map(|row| row.contracted.quantity).sum();
            assert_eq!(summed, expected, "{filter:?}");
            assert_eq!(listed.total, 1, "{filter:?}");
            assert_eq!(real, fake, "{filter:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn qa_another_companys_contract_is_stored_but_never_counted(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        sale_contract(&pg.kit, 10, Pricing::Fixed(10_000));
        let other_company = Uuid::now_v7();
        exact_contract(&pg, ContractKind::Sale, sacks(999), 10_000, other_company);
        mirror(&pg).await;

        let mine = aggregate(
            &pg.repositories,
            pg.company_id(),
            &ContractFilter::default(),
        )
        .await;
        let stored: i64 =
            sqlx::query_scalar("SELECT count(*) FROM finance.contracts WHERE company_id = $1")
                .bind(other_company)
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(stored, 1);
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].contracted.quantity, sacks(10));
    }

    /// Rough performance check (run on demand):
    /// `cargo test -p finance qa_perf -- --ignored --nocapture`
    #[sqlx::test(migrations = false)]
    #[ignore = "manual performance check"]
    async fn qa_perf_aggregate_over_a_few_thousand_contracts(pool: PgPool) {
        use crate::application::usecases::contracts_totals::testing::{
            delivered_purchase, delivered_sale_at,
        };

        let pg = Pg::new(&pool).await;
        let total: i64 = std::env::var("QA_PERF_CONTRACTS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(4_000);
        for i in 0..total {
            let sale = i % 2 == 0;
            let to_be_fixed = i % 5 == 0;
            let pricing = if to_be_fixed {
                Pricing::ToBeFixed
            } else {
                Pricing::Fixed(10_000 + i)
            };
            let contract = if i % 7 == 0 {
                other_product_contract(
                    &pg.kit,
                    if sale {
                        ContractKind::Sale
                    } else {
                        ContractKind::Purchase
                    },
                    100 + i % 50,
                    9_000,
                )
            } else if sale {
                sale_contract(&pg.kit, 100 + i % 50, pricing)
            } else {
                purchase_contract(&pg.kit, 100 + i % 50, pricing)
            };
            if i % 7 != 0 {
                if sale && to_be_fixed {
                    pg.kit.fixation(&contract, 40, 11_000 + i, "2026-03-01");
                }
                if i % 3 == 0 {
                    if sale && !to_be_fixed {
                        delivered_sale_at(&pg.kit, &contract, 30, 10_000 + i);
                    } else if !sale && !to_be_fixed {
                        delivered_purchase(&pg.kit, &contract, 30, Some(10_000 + i));
                    }
                }
            }
            if i % 4 == 0 {
                close(&pg.kit, &contract);
            }
        }
        mirror(&pg).await;
        sqlx::query("ANALYZE").execute(&pool).await.unwrap();

        let filter = ContractFilter::default();
        let mut timings = Vec::new();
        for _ in 0..5 {
            let started = std::time::Instant::now();
            let rows = pg
                .repositories
                .contracts
                .aggregate(pg.company_id(), &filter)
                .await
                .unwrap();
            timings.push((started.elapsed(), rows.len()));
        }
        let started = std::time::Instant::now();
        let listed = pg
            .repositories
            .contracts
            .list(
                pg.company_id(),
                &filter,
                &PageRequest::new(Some(1), Some(100)).unwrap(),
            )
            .await
            .unwrap();
        println!(
            "QA_PERF contracts={total} aggregate runs={timings:?} list(100)={:?} total={}",
            started.elapsed(),
            listed.total
        );
    }

    /// Decision B on the real database: what the position used to compute
    /// (list + `totals().delivered`, remainder clamped at 0, open contracts)
    /// equals the aggregate's `to_move.quantity`, including over-delivery,
    /// a canceled sale, closed and removed contracts.
    #[sqlx::test(migrations = false)]
    async fn qa_position_equivalence_old_loop_vs_aggregate_in_the_database(pool: PgPool) {
        use crate::application::usecases::contracts_totals::testing::{
            delivered_purchase, delivered_sale_at,
        };

        let pg = Pg::new(&pool).await;
        example(&pg.kit);
        let over = sale_contract(&pg.kit, 100, Pricing::Fixed(12_000));
        delivered_sale_at(&pg.kit, &over, 130, 12_000);
        let canceled_sale = sale_contract(&pg.kit, 200, Pricing::Fixed(12_000));
        let sale = delivered_sale_at(&pg.kit, &canceled_sale, 50, 12_000);
        let closed = purchase_contract(&pg.kit, 400, Pricing::Fixed(11_000));
        delivered_purchase(&pg.kit, &closed, 100, Some(11_000));
        close(&pg.kit, &closed);
        let removed = sale_contract(&pg.kit, 900, Pricing::Fixed(12_000));
        remove(&pg.kit, &removed);
        purchase_contract(&pg.kit, 250, Pricing::ToBeFixed);
        other_product_contract(&pg.kit, ContractKind::Purchase, 77, 9_000);
        mirror(&pg).await;
        // the domain cannot cancel a priced sale, so force the stored status
        sqlx::query("UPDATE finance.sales SET status = 'canceled' WHERE id = $1")
            .bind(sale.id())
            .execute(&pool)
            .await
            .unwrap();

        let filter = ContractFilter {
            harvest_id: Some(pg.kit.harvest.id),
            ..ContractFilter::default()
        };
        let open = ContractFilter {
            open: Some(true),
            ..filter.clone()
        };
        let contracts = pg
            .repositories
            .contracts
            .list(
                pg.company_id(),
                &open,
                &PageRequest::new(Some(1), Some(100)).unwrap(),
            )
            .await
            .unwrap()
            .items;
        let ids: Vec<Uuid> = contracts.iter().map(Contract::id).collect();
        let totals = pg
            .repositories
            .contracts
            .totals(pg.company_id(), &ids)
            .await
            .unwrap();
        let (mut old_sale, mut old_purchase) = (0, 0);
        for contract in &contracts {
            let remaining = contract.missing(totals[&contract.id()].delivered).unwrap();
            match contract.kind() {
                ContractKind::Sale => old_sale += remaining,
                ContractKind::Purchase => old_purchase += remaining,
            }
        }

        let rows = aggregate(&pg.repositories, pg.company_id(), &filter).await;
        let new_sale: i64 = rows
            .iter()
            .filter(|row| row.open && row.kind == ContractKind::Sale)
            .map(|row| row.to_move.quantity)
            .sum();
        let new_purchase: i64 = rows
            .iter()
            .filter(|row| row.open && row.kind == ContractKind::Purchase)
            .map(|row| row.to_move.quantity)
            .sum();

        assert_eq!((new_sale, new_purchase), (old_sale, old_purchase));
        // v1 2000 + v2 1000 + over 0 + canceled sale keeps its full 200
        assert_eq!(new_sale, sacks(3_200));
        assert_eq!(new_purchase, sacks(2_750));
    }
}

#[sqlx::test(migrations = false)]
async fn two_first_uses_at_once_share_the_one_system_category(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let key = SystemCategory::IntercompanyPayable;
    let companies: Vec<Uuid> = (0..500).map(|_| Uuid::now_v7()).collect();

    for company_id in &companies {
        let actor = Actor::system(None, *company_id);
        let (first, second) = tokio::join!(
            system_category_of(&pg.repositories, &actor, *company_id, key),
            system_category_of(&pg.repositories, &actor, *company_id, key),
        );
        let (first, second) = (first.unwrap(), second.unwrap());

        assert_eq!(first.id(), second.id());
        assert_eq!(first.name(), key.name());
    }

    let saved: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.categories WHERE company_id = ANY($1)")
            .bind(&companies)
            .fetch_one(&pool)
            .await
            .unwrap();
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events
         WHERE payload->'payload'->>'action' = 'finance.category.register_system'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((saved, audited), (500, 500));
}

#[sqlx::test(migrations = false)]
async fn two_first_reads_at_once_add_the_missing_system_categories_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let companies: Vec<Uuid> = (0..100).map(|_| Uuid::now_v7()).collect();

    for company_id in &companies {
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES (gen_random_uuid(), $1, 'Arrendamento', 'expense', now())",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let actor = Actor::system(None, *company_id);
        let (first, second) = tokio::join!(
            ensure_categories(&pg.repositories, &actor),
            ensure_categories(&pg.repositories, &actor),
        );
        first.unwrap();
        second.unwrap();
    }

    let saved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.categories
         WHERE company_id = ANY($1) AND system_key IS NOT NULL",
    )
    .bind(&companies)
    .fetch_one(&pool)
    .await
    .unwrap();
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events
         WHERE payload->'payload'->>'action' = 'finance.category.register_system'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((saved, audited), (600, 600));
}

#[sqlx::test(migrations = false)]
async fn a_system_category_never_takes_the_one_a_person_named_the_same(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let key = SystemCategory::IntercompanyPayable;
    let company_id = pg.company_id();
    let actor = Actor::system(None, company_id);
    let named = |name: &str| Category::new(company_id, name, CategoryKind::Expense).unwrap();
    let own = named(key.name());
    let insert = "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
                  VALUES ($1, $2, $3, 'expense', now())";
    let mut person = pool.begin().await.unwrap();
    sqlx::query(insert)
        .bind(own.id())
        .bind(company_id)
        .bind(own.name())
        .execute(&mut *person)
        .await
        .unwrap();

    let (at_once, ()) = tokio::join!(
        system_category_of(&pg.repositories, &actor, company_id, key),
        async {
            let waiting = async {
                while sqlx::query_scalar::<_, i64>(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .fetch_one(&pool)
                .await
                .unwrap()
                    == 0
                {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
                .await
                .unwrap();
            person.commit().await.unwrap();
        }
    );
    assert!(
        matches!(
            at_once,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ),
        "{at_once:?}"
    );

    let system = system_category_of(&pg.repositories, &actor, company_id, key)
        .await
        .unwrap();
    assert_eq!(system.name(), format!("{} (sistema)", key.name()));
    assert_eq!(system.system_key(), Some(key));

    let kept = pg
        .repositories
        .categories
        .find(company_id, own.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!((kept.name(), kept.system_key()), (key.name(), None));

    let other = Uuid::now_v7();
    for name in [key.name().to_string(), format!("{} (sistema)", key.name())] {
        sqlx::query(insert)
            .bind(Uuid::now_v7())
            .bind(other)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }
    let both_taken =
        system_category_of(&pg.repositories, &Actor::system(None, other), other, key).await;
    assert!(
        matches!(
            both_taken,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ),
        "{both_taken:?}"
    );
    let theirs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.categories WHERE company_id = $1 AND system_key IS NULL",
    )
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(theirs, 2);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_keeps_its_moment_and_an_old_row_has_none(pool: PgPool) {
    use crate::application::repositories::traits::purchase_repository::PurchaseFilter;
    use crate::application::usecases::fixtures::moment;
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};

    let pg = Pg::new(&pool).await;
    let company_id = pg.company_id();
    let agreed_at = moment("2026-03-10T23:30:15.123456-03:00");
    let purchase = Purchase::new(PurchaseDraft {
        company_id,
        producer_id: pg.kit.producer,
        product_id: pg.kit.soybean.id,
        quantity: sacks(100),
        purchased_on: date("2026-03-10"),
        purchased_at: Some(agreed_at),
        harvest_id: None,
    })
    .unwrap();
    let mut changes = pg.audited(purchase.id());
    changes.purchases.push(Stored::New(purchase.clone()));
    pg.save(changes).await;
    let old = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.purchases
           (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
         VALUES ($1, $2, $3, $4, 1000, '2026-03-09', 'pending', '2026-03-09T12:00:00Z')",
    )
    .bind(old)
    .bind(company_id)
    .bind(pg.kit.producer)
    .bind(pg.kit.soybean.id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.purchase_items (purchase_id, line, quantity) VALUES ($1, 1, 1000)",
    )
    .bind(old)
    .execute(&pool)
    .await
    .unwrap();

    let purchases = &pg.repositories.purchases;
    for (id, expected) in [(purchase.id(), Some(agreed_at)), (old, None)] {
        let mut stored = purchases.find(company_id, id).await.unwrap().unwrap();
        assert_eq!(stored.purchased_at(), expected);
        stored.record_movement(Uuid::now_v7());
        let mut changes = pg.audited(id);
        changes.purchases.push(Stored::Changed(stored));
        pg.save(changes).await;
        let moved = purchases.find(company_id, id).await.unwrap().unwrap();
        assert!(moved.stock_movement_id().is_some());
        assert_eq!(moved.purchased_at(), expected);
        assert!(purchases.find(Uuid::now_v7(), id).await.unwrap().is_none());
    }
    let listed = purchases
        .list(
            company_id,
            &PurchaseFilter::default(),
            &PageRequest::new(None, Some(10)).unwrap(),
        )
        .await
        .unwrap();
    let moments: Vec<_> = listed.items.iter().map(Purchase::purchased_at).collect();
    assert_eq!(moments, vec![Some(agreed_at), None]);
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_before_the_row_lock_stops_an_unconfirmed_removal(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut account = pg.account("Caixa", 0).await;
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES (gen_random_uuid(), $1, $2, '2026-01-01', gen_random_uuid(), now(), 0, 0,
                 'counted', 0)",
    )
    .bind(pg.company_id())
    .bind(account.id())
    .execute(&pg.pool)
    .await
    .unwrap();
    account.remove();
    let mut changes = pg.audited(account.id());
    changes.accounts.push(Stored::Changed(account));

    assert!(matches!(
        pg.repositories.unit_of_work.commit(changes).await,
        Err(RepositoryError::Conflict(_))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_title_keeps_who_created_it_and_it_never_changes(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let categories = pg.categories().await;
    let owner = pg.owner();
    let person = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 1_000)]);
    let mut changes = Changes::audited(ActionPerformed::new(
        &owner,
        "finance.test",
        "test",
        person.id(),
    ));
    changes.titles.push(Stored::New(person.clone()));
    pg.save(changes).await;
    let job = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 1_000)]);
    pg.save_title(&job).await;
    let assisted = pg.title(TitleKind::Payable, &categories[4], &[("2026-04-10", 1_000)]);
    let mut changes = Changes::audited(ActionPerformed {
        assistant_connection_id: Some(Uuid::now_v7()),
        ..ActionPerformed::new(&owner, "finance.test", "test", assisted.id())
    });
    changes.titles.push(Stored::New(assisted.clone()));
    pg.save(changes).await;
    let by_assistant = "SELECT count(*) FROM finance.titles
                        WHERE id = $1 AND created_by_kind = 'assistant' AND created_by IS NOT NULL";
    assert_eq!(pg.count(by_assistant, assisted.id()).await, 1);

    let author = "SELECT count(*) FROM finance.titles
                  WHERE id = $1 AND created_by_kind = 'user' AND created_by IS NOT NULL";
    let unknown = "SELECT count(*) FROM finance.titles
                   WHERE id = $1 AND created_by_kind IS NULL AND created_by IS NULL";
    assert_eq!(pg.count(author, person.id()).await, 1);
    assert_eq!(pg.count(unknown, job.id()).await, 1);
    assert!(
        sqlx::query("UPDATE finance.titles SET created_by_kind = 'system' WHERE id = $1")
            .bind(job.id())
            .execute(&pool)
            .await
            .is_err()
    );
}

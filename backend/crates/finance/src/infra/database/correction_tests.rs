use std::path::Path;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::account::remove::{RemoveAccountRequest, RemoveAccountUseCase};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::settlement::update::{
    UpdateSettlementRequest, UpdateSettlementUseCase,
};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::installment_status::InstallmentStatus;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const ROUNDS: usize = 12;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
    income: Category,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        repositories
            .categories
            .ensure_defaults(
                kit.company_id,
                &defaults,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "finance.test",
                    "company",
                    kit.company_id,
                ),
            )
            .await
            .unwrap();
        let income = defaults[10].clone();
        Self {
            pool: pool.clone(),
            kit,
            repositories,
            income,
        }
    }

    fn owner(&self) -> Actor {
        self.kit.owner()
    }

    fn ports(&self) -> Ports {
        self.kit.ports.clone()
    }

    async fn save(&self, changes: Changes) -> Result<bool, RepositoryError> {
        self.repositories.unit_of_work.commit(changes).await
    }

    fn audited(&self, entity_id: Uuid) -> Changes {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            entity_id,
        ))
    }

    async fn account_opened(&self, name: &str, opening_on: &str) -> Account {
        let account = Account::new(
            self.kit.company_id,
            name,
            AccountKind::Cash,
            None,
            0,
            date(opening_on),
        )
        .unwrap();
        let mut changes = self.audited(account.id());
        changes.accounts.push(Stored::New(account.clone()));
        self.save(changes).await.unwrap();
        account
    }

    async fn account(&self, name: &str) -> Account {
        self.account_opened(name, "2026-01-01").await
    }

    async fn account_with(&self, name: &str, opening_balance: i64) -> Account {
        let account = Account::new(
            self.kit.company_id,
            name,
            AccountKind::Cash,
            None,
            opening_balance,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = self.audited(account.id());
        changes.accounts.push(Stored::New(account.clone()));
        self.save(changes).await.unwrap();
        account
    }

    async fn receivable(&self, amount: i64) -> Title {
        let title = Title::new(TitleDraft {
            company_id: self.kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(self.kit.buyer),
            description: "Venda soja TX",
            category_id: self.income.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date("2026-09-30"),
                amount,
            }],
        })
        .unwrap();
        let mut changes = self.audited(title.id());
        changes.titles.push(Stored::New(title.clone()));
        self.save(changes).await.unwrap();
        title
    }

    async fn settle(&self, title: &Title, account: &Account, amount: i64) -> Settlement {
        RegisterSettlementUseCase::new(self.repositories.clone(), self.ports())
            .handle(
                &self.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title.id(),
                    version: None,
                    installment_number: 1,
                    account_id: account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-09-25"),
                },
            )
            .await
            .unwrap()
            .data
    }

    fn correction(&self) -> UpdateSettlementUseCase {
        UpdateSettlementUseCase::new(self.repositories.clone(), self.ports())
    }

    async fn balance(&self, account: &Account) -> i64 {
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE WHEN direction = 'in' THEN amount ELSE -amount END), 0)::bigint
             FROM finance.transactions WHERE account_id = $1 AND deleted_at IS NULL",
        )
        .bind(account.id())
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn scalar(&self, sql: &'static str, id: Uuid) -> i64 {
        sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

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

fn is_conflict<T>(result: &Result<T, UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    )
}

#[sqlx::test(migrations = false)]
async fn a_settlement_correction_moves_its_transaction_and_the_title_follows(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let sicredi = pg.account("Sicredi PJ").await;
    let title = pg.receivable(5_000_000).await;
    let settlement = pg.settle(&title, &brasil, 4_800_000).await;

    let response = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateSettlementRequest {
                version: Some(1),
                account_id: Some(sicredi.id()),
                amount: Some(5_000_000),
                settled_on: Some(date("2026-10-03")),
                ..change(settlement.id())
            },
        )
        .await
        .unwrap();

    assert_eq!(response.labels.account(sicredi.id()), Some("Sicredi PJ"));
    assert_eq!(pg.balance(&brasil).await, 0);
    assert_eq!(pg.balance(&sicredi).await, 5_000_000);
    let stored = pg
        .repositories
        .settlements
        .find(pg.kit.company_id, settlement.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.account_id(), Some(sicredi.id()));
    assert_eq!(stored.amount(), 5_000_000);
    assert_eq!(stored.settled_on(), date("2026-10-03"));
    let transaction = pg
        .repositories
        .transactions
        .of_settlement(pg.kit.company_id, settlement.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(transaction.occurred_on(), date("2026-10-03"));
    assert_eq!(transaction.description(), "Venda soja TX");
    let title = pg
        .repositories
        .titles
        .find(pg.kit.company_id, title.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(title.status(), InstallmentStatus::Settled);
    assert_eq!(title.version(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_stale_title_version_writes_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let sicredi = pg.account("Sicredi PJ").await;
    let title = pg.receivable(5_000_000).await;
    let settlement = pg.settle(&title, &brasil, 4_800_000).await;

    let stale = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateSettlementRequest {
                version: Some(0),
                account_id: Some(sicredi.id()),
                ..change(settlement.id())
            },
        )
        .await;

    assert!(is_conflict(&stale));
    assert_eq!(pg.balance(&brasil).await, 4_800_000);
    assert_eq!(pg.balance(&sicredi).await, 0);
    assert_eq!(
        pg.scalar(
            "SELECT version FROM finance.titles WHERE id = $1",
            title.id()
        )
        .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn two_corrections_of_one_settlement_at_once_never_mix(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let sicredi = pg.account("Sicredi PJ").await;
    let caixa = pg.account("Caixa").await;
    let owner = pg.owner();
    let correction = pg.correction();

    for round in 0..ROUNDS {
        let title = pg.receivable(5_000_000).await;
        let settlement = pg.settle(&title, &brasil, 4_800_000).await;

        let (first, second) = tokio::join!(
            correction.handle(
                &owner,
                UpdateSettlementRequest {
                    version: Some(1),
                    account_id: Some(sicredi.id()),
                    amount: Some(5_000_000),
                    ..change(settlement.id())
                },
            ),
            correction.handle(
                &owner,
                UpdateSettlementRequest {
                    version: Some(1),
                    account_id: Some(caixa.id()),
                    settled_on: Some(date("2026-10-05")),
                    ..change(settlement.id())
                },
            ),
        );

        for result in [&first, &second] {
            assert!(result.is_ok() || is_conflict(result), "round {round}");
        }
        assert_eq!(
            [&first, &second]
                .iter()
                .filter(|result| result.is_ok())
                .count(),
            1,
            "round {round}"
        );
        let (account_id, amount, occurred_on): (Uuid, i64, chrono::NaiveDate) = sqlx::query_as(
            "SELECT account_id, amount, occurred_on FROM finance.transactions
             WHERE origin_id = $1 AND deleted_at IS NULL",
        )
        .bind(settlement.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        let (saved_account, saved_amount, settled_on): (Uuid, i64, chrono::NaiveDate) =
            sqlx::query_as(
                "SELECT account_id, amount, settled_on FROM finance.settlements WHERE id = $1",
            )
            .bind(settlement.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            (account_id, amount, occurred_on),
            (saved_account, saved_amount, settled_on),
            "round {round}"
        );
        let settled = pg
            .scalar(
                "SELECT settled FROM finance.installments WHERE title_id = $1",
                title.id(),
            )
            .await;
        assert_eq!(settled, saved_amount, "round {round}");
        assert!(
            [
                (sicredi.id(), 5_000_000, date("2026-09-25")),
                (caixa.id(), 4_800_000, date("2026-10-05")),
            ]
            .contains(&(account_id, amount, occurred_on)),
            "round {round}: a mix of both corrections"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_correction_racing_another_settlement_of_the_title_gets_a_conflict_or_sees_it(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let owner = pg.owner();
    let correction = pg.correction();
    let register = RegisterSettlementUseCase::new(pg.repositories.clone(), pg.ports());

    for round in 0..ROUNDS {
        let title = pg.receivable(5_000_000).await;
        let settlement = pg.settle(&title, &brasil, 3_000_000).await;

        let (corrected, registered) = tokio::join!(
            correction.handle(
                &owner,
                UpdateSettlementRequest {
                    amount: Some(4_000_000),
                    ..change(settlement.id())
                },
            ),
            register.handle(
                &owner,
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title.id(),
                    version: None,
                    installment_number: 1,
                    account_id: brasil.id(),
                    amount: 2_000_000,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-10-01"),
                },
            ),
        );

        for result in [corrected.as_ref().map(drop), registered.as_ref().map(drop)] {
            assert!(
                result.is_ok()
                    || matches!(
                        result,
                        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
                    )
                    || matches!(result, Err(UseCaseError::Domain(_))),
                "round {round}"
            );
        }
        let settled = pg
            .scalar(
                "SELECT settled FROM finance.installments WHERE title_id = $1",
                title.id(),
            )
            .await;
        let live: i64 = pg
            .scalar(
                "SELECT COALESCE(SUM(amount), 0)::bigint FROM finance.settlements
                 WHERE title_id = $1 AND deleted_at IS NULL",
                title.id(),
            )
            .await;
        assert_eq!(settled, live, "round {round}");
        assert!(settled <= 5_000_000, "round {round}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_correction_racing_its_estorno_never_leaves_the_installment_out_of_step(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let owner = pg.owner();
    let correction = pg.correction();
    let remove = RemoveSettlementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());

    for round in 0..ROUNDS {
        let title = pg.receivable(5_000_000).await;
        let settlement = pg.settle(&title, &brasil, 3_000_000).await;

        let (corrected, removed) = tokio::join!(
            correction.handle(
                &owner,
                UpdateSettlementRequest {
                    amount: Some(5_000_000),
                    ..change(settlement.id())
                },
            ),
            remove.handle(
                &owner,
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string()
                }
            ),
        );

        assert!(corrected.is_ok() || removed.is_ok(), "round {round}");
        let settled = pg
            .scalar(
                "SELECT settled FROM finance.installments WHERE title_id = $1",
                title.id(),
            )
            .await;
        let live = pg
            .scalar(
                "SELECT COALESCE(SUM(amount), 0)::bigint FROM finance.settlements
                 WHERE title_id = $1 AND deleted_at IS NULL",
                title.id(),
            )
            .await;
        let net = pg
            .scalar(
                "SELECT COALESCE(SUM(amount), 0)::bigint FROM finance.transactions
                 WHERE origin_id = $1 AND deleted_at IS NULL",
                settlement.id(),
            )
            .await;
        assert_eq!((settled, net), (live, live), "round {round}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_correction_racing_the_removal_of_its_new_account_never_leaves_a_live_row_there(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let owner = pg.owner();
    let correction = pg.correction();
    let remove = RemoveAccountUseCase::new(pg.repositories.clone());

    for round in 0..ROUNDS {
        let target = pg.account(&format!("Conta {round}")).await;
        let title = pg.receivable(5_000_000).await;
        let settlement = pg.settle(&title, &brasil, 1_000).await;

        let (corrected, removed) = tokio::join!(
            correction.handle(
                &owner,
                UpdateSettlementRequest {
                    account_id: Some(target.id()),
                    ..change(settlement.id())
                },
            ),
            remove.handle(
                &owner,
                RemoveAccountRequest {
                    id: target.id(),
                    confirm_closed_months: false
                }
            ),
        );

        let removed_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::query_scalar("SELECT deleted_at FROM finance.accounts WHERE id = $1")
                .bind(target.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let live = pg
            .scalar(
                "SELECT count(*) FROM finance.transactions
                 WHERE account_id = $1 AND deleted_at IS NULL",
                target.id(),
            )
            .await;
        assert!(
            removed_at.is_none() || live == 0,
            "round {round}: corrected={:?} removed={:?}",
            corrected.as_ref().map(drop),
            removed.as_ref().map(drop),
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_correction_moved_before_the_locked_opening_date_is_refused(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let late = pg.account_opened("Conta nova", "2026-10-01").await;
    let title = pg.receivable(5_000_000).await;
    let settlement = pg.settle(&title, &brasil, 1_000).await;
    let mut transaction = pg
        .repositories
        .transactions
        .of_settlement(pg.kit.company_id, settlement.id())
        .await
        .unwrap()
        .unwrap();
    transaction
        .follow_settlement(late.id(), 1_000, date("2026-09-25"))
        .unwrap();

    let mut changes = pg.audited(transaction.id());
    changes.transactions.push(Stored::Changed(transaction));

    assert!(matches!(
        pg.save(changes).await,
        Err(RepositoryError::Conflict(_))
    ));
    assert_eq!(pg.balance(&brasil).await, 1_000);
}

#[sqlx::test(migrations = false)]
async fn q_1_a_settlement_on_a_removed_account_corrects_its_date_and_keeps_the_name(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let sicredi = pg.account("Sicredi PJ").await;
    let title = pg.receivable(5_000_000).await;
    let settlement = pg.settle(&title, &brasil, 1_000).await;
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(brasil.id())
        .execute(&pool)
        .await
        .unwrap();

    let moved = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateSettlementRequest {
                account_id: Some(sicredi.id()),
                ..change(settlement.id())
            },
        )
        .await;
    match moved {
        Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, message })) => {
            assert_eq!(field, "account_id");
            assert!(message.starts_with("A conta Banco do Brasil PF foi removida."));
        }
        Err(other) => panic!("expected invalid account_id, got {other:?}"),
        Ok(_) => panic!("expected invalid account_id"),
    }

    let response = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateSettlementRequest {
                settled_on: Some(date("2026-10-03")),
                ..change(settlement.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(response.data.settled_on(), date("2026-10-03"));
    assert_eq!(
        response.labels.account(brasil.id()),
        Some("Banco do Brasil PF")
    );
    assert_eq!(pg.balance(&brasil).await, 1_000);
    let other = Kit::new();
    assert!(
        pg.repositories
            .accounts
            .names(other.company_id, &[brasil.id()])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_database_keeps_the_balance_of_a_removed_saved_account(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let brasil = pg.account("Banco do Brasil PF").await;
    let title = pg.receivable(5_000_000).await;
    let settlement = pg.settle(&title, &brasil, 1_000).await;
    let transaction = pg
        .repositories
        .transactions
        .of_settlement(pg.kit.company_id, settlement.id())
        .await
        .unwrap()
        .unwrap();
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(brasil.id())
        .execute(&pool)
        .await
        .unwrap();
    let save = |amount: i64, occurred_on: &str| {
        let mut corrected = transaction.clone();
        corrected
            .follow_settlement(brasil.id(), amount, date(occurred_on))
            .unwrap();
        let mut changes = pg.audited(corrected.id());
        changes.transactions.push(Stored::Changed(corrected));
        pg.save(changes)
    };

    assert!(matches!(
        save(900, "2026-09-25").await,
        Err(RepositoryError::Conflict(_))
    ));
    save(1_000, "2026-10-03").await.unwrap();
    assert_eq!(pg.balance(&brasil).await, 1_000);
}

#[sqlx::test(migrations = false)]
async fn a_correction_racing_the_removal_of_its_saved_account_never_moves_a_removed_balance(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let owner = pg.owner();
    let correction = pg.correction();
    let remove = RemoveAccountUseCase::new(pg.repositories.clone());

    for round in 0..ROUNDS {
        let saved = pg.account_with(&format!("Conta {round}"), -1_000).await;
        let title = pg.receivable(5_000_000).await;
        let settlement = pg.settle(&title, &saved, 1_000).await;

        let (corrected, removed) = tokio::join!(
            correction.handle(
                &owner,
                UpdateSettlementRequest {
                    amount: Some(900),
                    ..change(settlement.id())
                },
            ),
            remove.handle(
                &owner,
                RemoveAccountRequest {
                    id: saved.id(),
                    confirm_closed_months: false
                }
            ),
        );

        let removed_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::query_scalar("SELECT deleted_at FROM finance.accounts WHERE id = $1")
                .bind(saved.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let balance = pg.balance(&saved).await - 1_000;
        assert!(
            removed_at.is_none() || balance == 0,
            "round {round}: a removed account ended with {balance}; corrected={:?} removed={:?}",
            corrected.as_ref().map(drop),
            removed.as_ref().map(drop),
        );
        assert!(corrected.is_err() || removed.is_err(), "round {round}");
    }
}

#[test]
fn only_the_unit_of_work_updates_transactions() {
    fn visit(dir: &Path, hits: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, hits);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let squashed = text.split_whitespace().collect::<Vec<_>>().join(" ");
            for _ in squashed.matches("UPDATE finance.transactions") {
                hits.push(name.clone());
            }
        }
    }
    let mut hits = Vec::new();
    visit(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut hits,
    );
    assert_eq!(hits, ["unit_of_work.rs"]);
}

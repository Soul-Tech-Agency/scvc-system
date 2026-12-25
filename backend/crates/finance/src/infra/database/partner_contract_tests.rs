use std::sync::Arc;

use chrono::Datelike;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, SettingsChange, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox, sacks};
use crate::application::usecases::partner_contract::close::{
    ClosePartnerContractRequest, ClosePartnerContractUseCase,
};
use crate::application::usecases::partner_contract::get::{
    GetPartnerContractRequest, GetPartnerContractUseCase,
};
use crate::application::usecases::partner_contract::list::{
    ListPartnerContractsRequest, ListPartnerContractsUseCase,
};
use crate::application::usecases::partner_contract::register::{
    RegisterPartnerContractRequest, RegisterPartnerContractUseCase,
};
use crate::application::usecases::partner_contract::remove::{
    RemovePartnerContractRequest, RemovePartnerContractUseCase,
};
use crate::application::usecases::partner_contract::reopen::{
    ReopenPartnerContractRequest, ReopenPartnerContractUseCase,
};
use crate::application::usecases::partner_contract::seller_balance::{
    PartnerContractSellerBalanceRequest, PartnerContractSellerBalanceUseCase,
};
use crate::application::usecases::partner_contract::update::{
    UpdatePartnerContractRequest, UpdatePartnerContractUseCase,
};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::withdrawal::{Withdrawal, WithdrawalDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::export::export_company;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self::joined(pool).await
    }

    async fn joined(pool: &PgPool) -> Self {
        let pg = Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        };
        pg.shareholders(&[pg.kit.producer]).await;
        pg
    }

    fn audited(&self, id: Uuid) -> Changes {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            id,
        ))
    }

    async fn shareholders(&self, ids: &[Uuid]) {
        let before = self
            .repositories
            .settings
            .get(self.kit.company_id)
            .await
            .unwrap();
        let mut after = before.clone();
        after.set_shareholders(ids.to_vec());
        let mut changes = self.audited(self.kit.company_id);
        changes.settings = Some(SettingsChange {
            before: if before.shareholder_ids().is_empty() {
                Settings::defaults(self.kit.company_id)
            } else {
                before
            },
            after,
        });
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
    }

    fn request(&self) -> RegisterPartnerContractRequest {
        RegisterPartnerContractRequest {
            retry: None,
            number: None,
            seller_id: self.kit.producer,
            buyer_id: self.kit.buyer,
            product_id: self.kit.soybean.id,
            harvest_id: self.kit.harvest.id,
            quantity: sacks(1_000),
            price_per_sack: 13_000,
            delivery_from: date("2026-03-01"),
            delivery_until: date("2026-05-31"),
            notes: Some("Retirada pela Trading".to_string()),
        }
    }

    fn register(&self) -> RegisterPartnerContractUseCase {
        RegisterPartnerContractUseCase::new(self.repositories.clone(), self.kit.ports.clone())
    }

    async fn registered(&self) -> PartnerContract {
        self.register()
            .handle(&self.kit.owner(), self.request())
            .await
            .unwrap()
            .data
            .contract
    }

    async fn withdrawal(&self, sacks_count: i64) -> Withdrawal {
        let withdrawal = Withdrawal::new(WithdrawalDraft {
            company_id: self.kit.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: self.kit.producer,
            product_id: self.kit.soybean.id,
            quantity: sacks(sacks_count),
            occurred_at: "2026-03-10T12:00:00Z".parse().unwrap(),
            harvest_id: Some(self.kit.old_harvest.id),
        })
        .unwrap();
        let mut changes = self.audited(withdrawal.id());
        changes.withdrawals.push(Stored::New(withdrawal.clone()));
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        withdrawal
    }

    async fn link(&self, withdrawal: &Withdrawal, contract: &PartnerContract) {
        sqlx::query(
            "UPDATE finance.withdrawals
             SET partner_contract_id = $1, partner_contract_linked_at = now(),
                 partner_contract_linked_by = $2
             WHERE id = $3",
        )
        .bind(contract.id())
        .bind(Uuid::now_v7())
        .bind(withdrawal.id())
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn money_rows(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM finance.titles)
                  + (SELECT count(*) FROM finance.settlements)
                  + (SELECT count(*) FROM finance.commissions)
                  + (SELECT count(*) FROM finance.transactions)
                  + (SELECT count(*) FROM finance.contracts)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn year() -> i32 {
    today().year()
}

#[sqlx::test(migrations = false)]
async fn concurrent_registers_get_consecutive_numbers_of_their_own_sequence(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    sqlx::query(
        "INSERT INTO finance.contracts
           (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
            price_per_sack, payment_modality, delivery_from, delivery_until, created_at, number)
         VALUES ($1, $2, 'sale', $3, $4, $5, 1000, 'fixed', 100, 'on_delivery',
                 '2026-01-01', '2026-02-01', now(), $6)",
    )
    .bind(Uuid::now_v7())
    .bind(pg.kit.company_id)
    .bind(pg.kit.buyer)
    .bind(pg.kit.soybean.id)
    .bind(pg.kit.harvest.id)
    .bind(format!("009/{}", year()))
    .execute(&pool)
    .await
    .unwrap();

    let mut handles = Vec::new();
    for _ in 0..4 {
        let usecase = pg.register();
        let owner = pg.kit.owner();
        let request = pg.request();
        handles.push(tokio::spawn(async move {
            usecase
                .handle(&owner, request)
                .await
                .map(|response| response.data.contract.number().as_str().to_string())
        }));
    }
    let mut numbers = Vec::new();
    for handle in handles {
        numbers.push(handle.await.unwrap().unwrap());
    }
    numbers.sort();

    assert_eq!(
        numbers,
        (1..=4)
            .map(|sequence| format!("{sequence:03}/{}", year()))
            .collect::<Vec<_>>()
    );
}

#[sqlx::test(migrations = false)]
async fn a_typed_duplicate_conflicts_and_a_removed_contracts_number_may_be_typed_again(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let mut typed = pg.request();
    typed.number = Some("CT-1".to_string());
    let first = pg.register().handle(&pg.kit.owner(), typed).await.unwrap();
    let mut again = pg.request();
    again.number = Some(" ct-1 ".to_string());

    assert!(matches!(
        pg.register().handle(&pg.kit.owner(), again).await,
        Err(UseCaseError::Conflict {
            code: "partner_contract_number_in_use",
            ..
        })
    ));
    RemovePartnerContractUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.owner(),
            RemovePartnerContractRequest {
                id: first.data.contract.id(),
                version: 0,
            },
        )
        .await
        .unwrap();
    let mut reused = pg.request();
    reused.number = Some("CT-1".to_string());
    assert!(pg.register().handle(&pg.kit.owner(), reused).await.is_ok());
}

#[sqlx::test(migrations = false)]
async fn the_seller_is_checked_against_the_stored_shareholders(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.shareholders(&[pg.kit.supplier]).await;

    let refused = pg.register().handle(&pg.kit.owner(), pg.request()).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "partner_contract_seller_not_shareholder",
            ..
        }))
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.partner_contracts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrations = false)]
async fn every_write_round_trips_and_never_creates_money(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let money = pg.money_rows().await;
    let owner = pg.kit.owner();
    let contract = pg.registered().await;

    let updated = UpdatePartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &owner,
            UpdatePartnerContractRequest {
                id: contract.id(),
                version: 0,
                number: Some(Some("CT-9".to_string())),
                buyer_id: Some(pg.kit.supplier),
                quantity: Some(sacks(800)),
                price_per_sack: Some(0),
                delivery_from: None,
                delivery_until: Some(date("2026-06-30")),
                notes: Some(None),
            },
        )
        .await
        .unwrap()
        .data
        .contract;
    let closed = ClosePartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &owner,
            ClosePartnerContractRequest {
                id: contract.id(),
                version: 1,
            },
        )
        .await
        .unwrap()
        .data
        .contract;
    let reopened = ReopenPartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &owner,
            ReopenPartnerContractRequest {
                id: contract.id(),
                version: 2,
            },
        )
        .await
        .unwrap()
        .data
        .contract;
    RemovePartnerContractUseCase::new(pg.repositories.clone())
        .handle(
            &owner,
            RemovePartnerContractRequest {
                id: contract.id(),
                version: 3,
            },
        )
        .await
        .unwrap();

    assert_eq!(updated.number().as_str(), "CT-9");
    assert_eq!(updated.buyer_id(), pg.kit.supplier);
    assert_eq!(updated.price_per_sack(), 0);
    assert_eq!(updated.notes(), None);
    assert_eq!(updated.delivery_until(), date("2026-06-30"));
    assert_eq!(closed.closed().unwrap().by, owner.user_id().unwrap());
    assert!(reopened.is_open());
    assert!(
        pg.repositories
            .partner_contracts
            .find(pg.kit.company_id, contract.id())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(pg.money_rows().await, money);
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'payload'->>'action' FROM outbox.events
         WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'entity' = 'partner_contract'
         ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        actions,
        [
            "finance.partner_contract.create",
            "finance.partner_contract.update",
            "finance.partner_contract.close",
            "finance.partner_contract.reopen",
            "finance.partner_contract.remove",
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn delivered_and_loads_come_from_the_linked_withdrawals_and_a_load_blocks_removal(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.registered().await;
    let other = pg.registered().await;
    let first = pg.withdrawal(700).await;
    let second = pg.withdrawal(400).await;
    pg.withdrawal(50).await;
    pg.link(&first, &contract).await;
    pg.link(&second, &contract).await;

    let view = GetPartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            GetPartnerContractRequest { id: contract.id() },
        )
        .await
        .unwrap()
        .data;
    let listed = ListPartnerContractsUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            ListPartnerContractsRequest {
                page: None,
                per_page: None,
                status: Some("open".to_string()),
                seller_id: Some(pg.kit.producer),
                buyer_id: None,
                product_id: None,
                harvest_id: None,
                number: Some(contract.number().as_str().to_uppercase()),
            },
        )
        .await
        .unwrap();
    let removal = RemovePartnerContractUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.owner(),
            RemovePartnerContractRequest {
                id: contract.id(),
                version: 0,
            },
        )
        .await;

    assert_eq!(view.delivered, sacks(1_100));
    assert_eq!(view.over_delivered(), sacks(100));
    assert_eq!(view.loads.unwrap().len(), 2);
    assert_eq!(listed.meta.total, 1);
    assert_eq!(listed.data[0].delivered, sacks(1_100));
    assert!(matches!(
        removal,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "partner_contract_has_loads",
            ..
        }))
    ));
    let _ = other;
}

#[sqlx::test(migrations = false)]
async fn the_seller_balance_subtracts_the_other_open_contracts_to_deliver(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.kit.stock.set(
        pg.kit.company_id,
        pg.kit.soybean.id,
        Some(pg.kit.producer),
        Some(pg.kit.harvest.id),
        sacks(1_200),
    );
    let first = pg.registered().await;
    let second = pg.registered().await;
    let load = pg.withdrawal(300).await;
    pg.link(&load, &first).await;

    let balance =
        PartnerContractSellerBalanceUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.kit.owner(),
                PartnerContractSellerBalanceRequest {
                    seller_id: pg.kit.producer,
                    product_id: pg.kit.soybean.id,
                    harvest_id: pg.kit.harvest.id,
                    exclude_id: Some(second.id()),
                },
            )
            .await
            .unwrap()
            .data
            .unwrap();

    assert_eq!(balance.open_to_deliver, sacks(700));
    assert_eq!(balance.available, sacks(500));
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_link_or_an_attachment_across_companies(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other = Pg::joined(&pool).await;
    let contract = pg.registered().await;
    let foreign = other.withdrawal(10).await;

    let link = sqlx::query(
        "UPDATE finance.withdrawals
         SET partner_contract_id = $1, partner_contract_linked_at = now(),
             partner_contract_linked_by = $2
         WHERE id = $3",
    )
    .bind(contract.id())
    .bind(Uuid::now_v7())
    .bind(foreign.id())
    .execute(&pool)
    .await;
    let half = sqlx::query("UPDATE finance.withdrawals SET partner_contract_id = $1 WHERE id = $2")
        .bind(contract.id())
        .bind(foreign.id())
        .execute(&pool)
        .await;
    let attachment = sqlx::query(
        "INSERT INTO finance.partner_contract_attachments
           (id, company_id, partner_contract_id, withdrawal_id, kind, content_type, size_bytes,
            sha256, uploaded_by, uploaded_at)
         VALUES ($1, $2, $3, $4, 'document', 'application/pdf', 10, $5, $6, now())",
    )
    .bind(Uuid::now_v7())
    .bind(pg.kit.company_id)
    .bind(contract.id())
    .bind(foreign.id())
    .bind("a".repeat(64))
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await;

    assert!(link.is_err());
    assert!(half.is_err());
    assert!(attachment.is_err());
}

#[sqlx::test(migrations = false)]
async fn partner_contracts_are_exported_counted_and_purged_with_their_company_only(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other = Pg::joined(&pool).await;
    let contract = pg.registered().await;
    let kept = other.registered().await;
    let load = pg.withdrawal(100).await;
    pg.link(&load, &contract).await;

    let files = export_company(&pool, pg.kit.company_id).await.unwrap();
    let text = |path: &str| {
        String::from_utf8_lossy(
            files
                .iter()
                .find(|entry| entry.path() == path)
                .unwrap()
                .bytes(),
        )
        .to_string()
    };
    assert!(
        text("financeiro/contratos_de_socios.csv").contains(&format!(
            "{};001/{};{};{}",
            contract.id(),
            year(),
            pg.kit.producer,
            pg.kit.buyer
        ))
    );
    assert!(!text("financeiro/contratos_de_socios.csv").contains(&kept.id().to_string()));
    assert!(text("financeiro/retiradas.csv").contains(&contract.id().to_string()));
    assert!(!text("financeiro/contratos.csv").contains(&contract.id().to_string()));

    let data = PgCompanyDataRepository::new(pool.clone());
    assert_eq!(
        data.count(pg.kit.company_id)
            .await
            .unwrap()
            .partner_contracts,
        1
    );
    let purged = PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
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

    assert_eq!(purged.data.unwrap().partner_contracts, 1);
    assert!(data.count(pg.kit.company_id).await.unwrap().is_empty());
    assert_eq!(
        data.count(other.kit.company_id)
            .await
            .unwrap()
            .partner_contracts,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn the_down_migration_refuses_while_a_partner_contract_exists(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.registered().await;

    super::testing::revert_latest(&pool).await;
    let down = include_str!("../../../migrations/20261108100000_add_partner_contracts.down.sql");
    let mut tx = pool.begin().await.unwrap();
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(down))
        .execute(&mut *tx)
        .await;

    assert!(refused.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_migration_reverts_cleanly_when_empty(pool: PgPool) {
    let _pg = Pg::new(&pool).await;

    super::testing::revert_latest(&pool).await;
    let down = include_str!("../../../migrations/20261108100000_add_partner_contracts.down.sql");
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(down))
        .execute(&mut *tx)
        .await
        .unwrap();
    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('finance.partner_contracts')::text")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let column: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'finance' AND table_name = 'withdrawals'
           AND column_name LIKE 'partner_contract%'",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();

    assert_eq!(table, None);
    assert_eq!(column, 0);
}

mod link_tests {
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::usecases::withdrawal::partner_contract_link::{
        LinkPartnerContractRequest, LinkPartnerContractUseCase, UnlinkPartnerContractRequest,
        UnlinkPartnerContractUseCase,
    };

    fn link(pg: &Pg) -> LinkPartnerContractUseCase {
        LinkPartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
    }

    fn put(
        withdrawal: &Withdrawal,
        to: &PartnerContract,
        current: Option<&PartnerContract>,
    ) -> LinkPartnerContractRequest {
        LinkPartnerContractRequest {
            withdrawal_id: withdrawal.id(),
            partner_contract_id: to.id(),
            current_partner_contract_id: current.map(PartnerContract::id),
        }
    }

    fn is_conflict(error: &UseCaseError) -> bool {
        matches!(
            error,
            UseCaseError::Repository(RepositoryError::Conflict(_))
        )
    }

    async fn linked(pool: &PgPool, withdrawal: &Withdrawal) -> Option<Uuid> {
        sqlx::query_scalar("SELECT partner_contract_id FROM finance.withdrawals WHERE id = $1")
            .bind(withdrawal.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn version(pool: &PgPool, contract: &PartnerContract) -> i64 {
        sqlx::query_scalar("SELECT version FROM finance.partner_contracts WHERE id = $1")
            .bind(contract.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn link_audits(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'finance.withdrawal.partner_contract_link'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_link_round_trips_through_the_database_with_its_version_bumps(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let (a, b) = (pg.registered().await, pg.registered().await);
        let withdrawal = pg.withdrawal(100).await;
        let owner = pg.kit.owner();

        let first = link(&pg)
            .handle(&owner, put(&withdrawal, &a, None))
            .await
            .unwrap();
        let replaced = link(&pg)
            .handle(&owner, put(&withdrawal, &b, Some(&a)))
            .await
            .unwrap();
        let replay = link(&pg)
            .handle(&owner, put(&withdrawal, &b, Some(&a)))
            .await
            .unwrap();
        let stale = link(&pg).handle(&owner, put(&withdrawal, &a, None)).await;

        assert_eq!(first.data.partner_contract_id(), Some(a.id()));
        assert_eq!(replaced.data.partner_contract_id(), Some(b.id()));
        assert_eq!(replay.data.partner_contract_id(), Some(b.id()));
        assert!(is_conflict(&stale.err().unwrap()));
        assert_eq!(linked(&pool, &withdrawal).await, Some(b.id()));
        assert_eq!((version(&pool, &a).await, version(&pool, &b).await), (2, 1));
        assert_eq!(link_audits(&pool).await, 2);

        let wrong =
            UnlinkPartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
                .handle(
                    &owner,
                    UnlinkPartnerContractRequest {
                        withdrawal_id: withdrawal.id(),
                        partner_contract_id: a.id(),
                    },
                )
                .await;
        assert!(is_conflict(&wrong.err().unwrap()));
        UnlinkPartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &owner,
                UnlinkPartnerContractRequest {
                    withdrawal_id: withdrawal.id(),
                    partner_contract_id: b.id(),
                },
            )
            .await
            .unwrap();
        assert_eq!(linked(&pool, &withdrawal).await, None);
        assert_eq!(link_audits(&pool).await, 3);
    }

    #[sqlx::test(migrations = false)]
    async fn two_replaces_a_to_b_and_b_to_a_never_hang_or_split_the_state(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let (a, b) = (pg.registered().await, pg.registered().await);
        let (first, second) = (pg.withdrawal(100).await, pg.withdrawal(200).await);
        let owner = pg.kit.owner();
        link(&pg)
            .handle(&owner, put(&first, &a, None))
            .await
            .unwrap();
        link(&pg)
            .handle(&owner, put(&second, &b, None))
            .await
            .unwrap();
        let before = version(&pool, &a).await + version(&pool, &b).await;

        let (replacer, other) = (link(&pg), link(&pg));
        let (one, two) = tokio::time::timeout(std::time::Duration::from_secs(30), async {
            tokio::join!(
                replacer.handle(&owner, put(&first, &b, Some(&a))),
                other.handle(&owner, put(&second, &a, Some(&b))),
            )
        })
        .await
        .expect("no deadlock");

        let done = [&one, &two].iter().filter(|result| result.is_ok()).count();
        for result in [&one, &two] {
            if let Err(error) = result {
                assert!(is_conflict(error), "{error:?}");
            }
        }
        assert!(done >= 1);
        assert_eq!(
            linked(&pool, &first).await,
            if one.is_ok() {
                Some(b.id())
            } else {
                Some(a.id())
            }
        );
        assert_eq!(
            linked(&pool, &second).await,
            if two.is_ok() {
                Some(a.id())
            } else {
                Some(b.id())
            }
        );
        assert_eq!(
            version(&pool, &a).await + version(&pool, &b).await,
            before + 2 * done as i64
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_link_racing_a_close_or_a_remove_ends_consistent(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let (to_close, to_remove) = (pg.registered().await, pg.registered().await);
        let (closing, removing) = (pg.withdrawal(100).await, pg.withdrawal(200).await);
        let owner = pg.kit.owner();

        let (link_one, link_two) = (link(&pg), link(&pg));
        let (linked_close, closed, linked_remove, removed) =
            tokio::time::timeout(std::time::Duration::from_secs(30), async {
                let close =
                    ClosePartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());
                let remove = RemovePartnerContractUseCase::new(pg.repositories.clone());
                let (a, b, c, d) = tokio::join!(
                    link_one.handle(&owner, put(&closing, &to_close, None)),
                    close.handle(
                        &owner,
                        ClosePartnerContractRequest {
                            id: to_close.id(),
                            version: 0
                        }
                    ),
                    link_two.handle(&owner, put(&removing, &to_remove, None)),
                    remove.handle(
                        &owner,
                        RemovePartnerContractRequest {
                            id: to_remove.id(),
                            version: 0
                        }
                    ),
                );
                (a, b, c, d)
            })
            .await
            .expect("no deadlock");

        // Closing keeps links, so both may succeed in either order; removing and linking cannot.
        assert_eq!(
            linked(&pool, &closing).await.is_some(),
            linked_close.is_ok()
        );
        assert_eq!(
            linked(&pool, &removing).await.is_some(),
            linked_remove.is_ok()
        );
        assert!(!(linked_remove.is_ok() && removed.is_ok()));
        let _ = closed;
        let removed_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::query_scalar("SELECT removed_at FROM finance.partner_contracts WHERE id = $1")
                .bind(to_remove.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(removed_at.is_some(), removed.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_keeps_the_link_proof_all_or_none(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let contract = pg.registered().await;
        let withdrawal = pg.withdrawal(100).await;
        let half =
            sqlx::query("UPDATE finance.withdrawals SET partner_contract_id = $1 WHERE id = $2")
                .bind(contract.id())
                .bind(withdrawal.id())
                .execute(&pool)
                .await;
        assert!(half.is_err());
    }
}

mod sql_tests {
    use super::*;
    use crate::application::repositories::traits::partner_contract_repository::PartnerContractFilter;
    use crate::application::usecases::harvest_position::{
        HarvestPositionRequest, HarvestPositionUseCase,
    };
    use crate::application::usecases::partner_contract::linkable::{
        LinkablePartnerContractsRequest, LinkablePartnerContractsUseCase,
    };
    use crate::application::usecases::withdrawal::list::{
        ListWithdrawalsRequest, ListWithdrawalsUseCase,
    };

    fn list_request(contract: Option<Uuid>, page: u32, per_page: u32) -> ListWithdrawalsRequest {
        ListWithdrawalsRequest {
            page: Some(page),
            per_page: Some(per_page),
            producer_id: None,
            product_id: None,
            harvest_id: None,
            status: None,
            from: None,
            to: None,
            ticket_id: None,
            movement_id: None,
            partner_contract_id: contract,
            fee_exemption: None,
            shareholder_with_fee: false,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_withdrawal_filter_by_contract_pages_and_counts_only_its_loads(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let (contract, other) = (pg.registered().await, pg.registered().await);
        let mut linked = Vec::new();
        for sacks_count in [10, 20, 30] {
            let withdrawal = pg.withdrawal(sacks_count).await;
            pg.link(&withdrawal, &contract).await;
            linked.push(withdrawal.id());
        }
        let stray = pg.withdrawal(40).await;
        pg.link(&stray, &other).await;
        pg.withdrawal(50).await;
        let list = ListWithdrawalsUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());
        let owner = pg.kit.owner();

        let first = list
            .handle(&owner, list_request(Some(contract.id()), 1, 2))
            .await
            .unwrap();
        let second = list
            .handle(&owner, list_request(Some(contract.id()), 2, 2))
            .await
            .unwrap();
        let everything = list
            .handle(&owner, list_request(None, 1, 20))
            .await
            .unwrap();

        assert_eq!(first.meta.total, 3);
        assert_eq!((first.data.len(), second.data.len()), (2, 1));
        let mut seen: Vec<Uuid> = first
            .data
            .iter()
            .chain(&second.data)
            .map(Withdrawal::id)
            .collect();
        seen.sort();
        linked.sort();
        assert_eq!(seen, linked);
        assert_eq!(everything.meta.total, 5);
        assert_eq!(
            first.data[0].partner_contract_id(),
            Some(contract.id()),
            "the link comes back with the row"
        );
        assert_eq!(
            first.labels.partner_contract_number(contract.id()),
            Some(contract.number().as_str())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_all_and_open_pairs_follow_the_filters_and_the_open_state(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let (open, closed) = (pg.registered().await, pg.registered().await);
        ClosePartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.kit.owner(),
                ClosePartnerContractRequest {
                    id: closed.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();
        let contracts = &pg.repositories.partner_contracts;
        let company_id = pg.kit.company_id;

        let all = contracts
            .find_all(company_id, &PartnerContractFilter::default())
            .await
            .unwrap();
        let only_open = contracts
            .find_all(
                company_id,
                &PartnerContractFilter {
                    open: Some(true),
                    seller_id: Some(pg.kit.producer),
                    product_id: Some(pg.kit.soybean.id),
                    harvest_id: Some(pg.kit.harvest.id),
                    ..PartnerContractFilter::default()
                },
            )
            .await
            .unwrap();
        let elsewhere = contracts
            .find_all(
                company_id,
                &PartnerContractFilter {
                    seller_id: Some(Uuid::now_v7()),
                    ..PartnerContractFilter::default()
                },
            )
            .await
            .unwrap();
        let wanted = [
            (pg.kit.producer, pg.kit.soybean.id),
            (Uuid::now_v7(), Uuid::now_v7()),
        ];
        let pairs = contracts.open_pairs(company_id, &wanted).await.unwrap();
        let foreign = contracts.open_pairs(Uuid::now_v7(), &wanted).await.unwrap();
        let none = contracts.open_pairs(company_id, &[]).await.unwrap();

        assert_eq!(all.len(), 2);
        assert_eq!(
            only_open
                .iter()
                .map(PartnerContract::id)
                .collect::<Vec<_>>(),
            [open.id()]
        );
        assert!(elsewhere.is_empty());
        assert_eq!(pairs.len(), 1);
        assert!(pairs.contains(&wanted[0]));
        assert!(foreign.is_empty() && none.is_empty());

        ClosePartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.kit.owner(),
                ClosePartnerContractRequest {
                    id: open.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();
        assert!(
            contracts
                .open_pairs(company_id, &wanted)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_linkable_read_and_the_harvest_section_come_from_the_real_tables(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let position = || async {
            HarvestPositionUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
                .handle(
                    &pg.kit.owner(),
                    HarvestPositionRequest {
                        harvest_id: Some(pg.kit.harvest.id),
                    },
                )
                .await
                .unwrap()
        };
        let without = position().await;
        let contract = pg.registered().await;
        let withdrawal = pg.withdrawal(300).await;
        pg.link(&withdrawal, &contract).await;

        let with = position().await;
        let linkable =
            LinkablePartnerContractsUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
                .handle(
                    &pg.kit.owner(),
                    LinkablePartnerContractsRequest {
                        withdrawal_id: Some(withdrawal.id()),
                        ticket_id: None,
                    },
                )
                .await
                .unwrap();

        let section = with.partner_contracts.clone().unwrap();
        assert_eq!(section.len(), 1);
        assert_eq!(section[0].contracts[0].id, contract.id());
        assert_eq!(section[0].delivered, sacks(300));
        assert_eq!(section[0].to_deliver, sacks(700));
        assert_eq!(with.products, without.products);
        assert_eq!((with.bought, with.sold), (without.bought, without.sold));
        assert_eq!(linkable.contracts.len(), 1);
        assert_eq!(linkable.contracts[0].to_deliver, sacks(700));
        assert_eq!(
            linkable.labels.partner_contract_number(contract.id()),
            Some(contract.number().as_str())
        );
    }
}

mod attachment_tests {
    use bytes::Bytes;
    use futures_util::StreamExt;

    use super::*;
    use crate::application::usecases::partner_contract::attachment::get_file::{
        GetPartnerAttachmentFileRequest, GetPartnerAttachmentFileUseCase,
    };
    use crate::application::usecases::partner_contract::attachment::name_load::{
        NamePartnerAttachmentLoadRequest, NamePartnerAttachmentLoadUseCase,
    };
    use crate::application::usecases::partner_contract::attachment::remove::{
        RemovePartnerAttachmentRequest, RemovePartnerAttachmentUseCase,
    };
    use crate::application::usecases::partner_contract::attachment::send::{
        SendPartnerAttachmentRequest, SendPartnerAttachmentUseCase,
    };

    const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj << /Type /Catalog >> endobj\n";

    fn pdf(marker: &str) -> Vec<u8> {
        let mut bytes = PDF.to_vec();
        bytes.extend_from_slice(marker.as_bytes());
        bytes
    }

    async fn send(
        pg: &Pg,
        contract: &PartnerContract,
        bytes: &[u8],
    ) -> Result<
        crate::application::usecases::partner_contract::attachment::send::SendPartnerAttachmentResponse,
        UseCaseError,
    >{
        let usecase = SendPartnerAttachmentUseCase::new(
            pg.repositories.clone(),
            pg.kit.ports.clone(),
            pg.kit.storage.clone(),
        );
        let owner = pg.kit.owner();
        let permit = usecase.authorize(&owner, contract.id()).await?;
        let body = futures_util::stream::iter(vec![Ok(Bytes::copy_from_slice(bytes))]).boxed();
        usecase
            .handle(&owner, SendPartnerAttachmentRequest { permit, body })
            .await
    }

    async fn rows(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM finance.partner_contract_attachments")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn files_are_saved_deduplicated_limited_and_removed_through_the_database(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let contract = pg.registered().await;

        let first = send(&pg, &contract, &pdf("0")).await.unwrap();
        let same = send(&pg, &contract, &pdf("0")).await.unwrap();
        for index in 1..10 {
            send(&pg, &contract, &pdf(&index.to_string()))
                .await
                .unwrap();
        }
        let eleventh = send(&pg, &contract, &pdf("10")).await;

        assert!(first.created && !same.created);
        assert_eq!(same.data.attachment.id(), first.data.attachment.id());
        assert_eq!(rows(&pool).await, 10);
        assert!(matches!(
            eleventh.err().unwrap(),
            UseCaseError::Domain(DomainError::Rule {
                code: "attachment_limit",
                ..
            })
        ));
        assert_eq!(pg.kit.storage.keys().len(), 10);
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'finance.partner_contract_attachment.create'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audits, 10);

        let attachment = first.data.attachment;
        RemovePartnerAttachmentUseCase::new(pg.repositories.clone(), pg.kit.storage.clone())
            .handle(
                &pg.kit.owner(),
                RemovePartnerAttachmentRequest {
                    contract_id: contract.id(),
                    attachment_id: attachment.id(),
                },
            )
            .await
            .unwrap();
        let removed: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
            "SELECT removed_at FROM finance.partner_contract_attachments WHERE id = $1",
        )
        .bind(attachment.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(removed.is_some());
        assert_eq!(pg.kit.storage.keys().len(), 9);
        // Room again, and the removed bytes may be sent anew.
        assert!(send(&pg, &contract, &pdf("0")).await.unwrap().created);
        let read =
            GetPartnerAttachmentFileUseCase::new(pg.repositories.clone(), pg.kit.storage.clone())
                .handle(
                    &pg.kit.owner(),
                    GetPartnerAttachmentFileRequest {
                        contract_id: contract.id(),
                        attachment_id: attachment.id(),
                        preview: false,
                    },
                )
                .await;
        assert!(matches!(
            read.err().unwrap(),
            UseCaseError::NotFound("attachment")
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn the_load_is_kept_when_unlinked_and_the_database_refuses_a_foreign_one(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Pg::joined(&pool).await;
        let contract = pg.registered().await;
        let load = pg.withdrawal(100).await;
        pg.link(&load, &contract).await;
        let attachment = send(&pg, &contract, &pdf("l"))
            .await
            .unwrap()
            .data
            .attachment;
        let owner = pg.kit.owner();
        let namer =
            NamePartnerAttachmentLoadUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());
        let name = |withdrawal: Option<Uuid>| {
            namer.handle(
                &owner,
                NamePartnerAttachmentLoadRequest {
                    contract_id: contract.id(),
                    attachment_id: attachment.id(),
                    withdrawal_id: withdrawal,
                },
            )
        };

        let named = name(Some(load.id())).await.unwrap();
        sqlx::query("UPDATE finance.withdrawals SET partner_contract_id = NULL, partner_contract_linked_at = NULL, partner_contract_linked_by = NULL WHERE id = $1")
            .bind(load.id())
            .execute(&pool)
            .await
            .unwrap();
        let foreign = other.withdrawal(10).await;
        let refused = name(Some(foreign.id())).await;
        let cleared = name(None).await.unwrap();

        assert_eq!(named.withdrawal_linked, Some(true));
        assert!(refused.is_err(), "another company's load is never taken");
        assert_eq!(cleared.attachment.withdrawal_id(), None);
        let stored: Option<Uuid> = sqlx::query_scalar(
            "SELECT withdrawal_id FROM finance.partner_contract_attachments WHERE id = $1",
        )
        .bind(attachment.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, None);
    }
}

/// QA (independent) for ADR 0019 S1b part 2: SQL of the withdrawal filter and of the linkable
/// reads against a real PostgreSQL, and link x reversal under real concurrency.
mod qa_s1b {
    use shared_kernel::events::{BalanceChange, MovementRegistered};
    use shared_kernel::value_objects::MovementKind;
    use shared_kernel::{PageRequest, RepositoryError};

    use super::*;
    use crate::application::repositories::traits::partner_contract_repository::PartnerContractFilter;
    use crate::application::repositories::traits::withdrawal_repository::WithdrawalFilter;
    use crate::application::usecases::fixtures::system;
    use crate::application::usecases::movement::apply::{
        ApplyMovementRequest, ApplyMovementUseCase,
    };
    use crate::application::usecases::withdrawal::partner_contract_link::{
        LinkPartnerContractRequest, LinkPartnerContractUseCase,
    };

    fn link(pg: &Pg) -> LinkPartnerContractUseCase {
        LinkPartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
    }

    fn put(
        withdrawal: &Withdrawal,
        to: &PartnerContract,
        current: Option<&PartnerContract>,
    ) -> LinkPartnerContractRequest {
        LinkPartnerContractRequest {
            withdrawal_id: withdrawal.id(),
            partner_contract_id: to.id(),
            current_partner_contract_id: current.map(PartnerContract::id),
        }
    }

    async fn linked_ids(pg: &Pg, contract: Option<Uuid>) -> Vec<Uuid> {
        let filter = WithdrawalFilter {
            partner_contract_id: contract,
            fee_exemption: None,
            shareholder_with_fee: false,
            ..WithdrawalFilter::default()
        };
        let page = pg
            .repositories
            .withdrawals
            .list(
                pg.kit.company_id,
                &filter,
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        let mut ids: Vec<Uuid> = page.items.iter().map(Withdrawal::id).collect();
        ids.sort();
        ids
    }

    fn sorted(ids: &[&Withdrawal]) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = ids.iter().map(|w| w.id()).collect();
        ids.sort();
        ids
    }

    #[sqlx::test(migrations = false)]
    async fn the_withdrawal_filter_by_contract_returns_only_its_loads_and_no_other_companys(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let other = Pg::joined(&pool).await;
        let (a, b) = (pg.registered().await, pg.registered().await);
        let foreign = other.registered().await;
        let (w1, w2, w3, w4) = (
            pg.withdrawal(10).await,
            pg.withdrawal(20).await,
            pg.withdrawal(30).await,
            pg.withdrawal(40).await,
        );
        let w5 = other.withdrawal(50).await;
        pg.link(&w1, &a).await;
        pg.link(&w2, &a).await;
        pg.link(&w3, &b).await;
        other.link(&w5, &foreign).await;

        let of_a = linked_ids(&pg, Some(a.id())).await;
        let of_b = linked_ids(&pg, Some(b.id())).await;
        let unknown = linked_ids(&pg, Some(Uuid::now_v7())).await;
        let foreign_id_in_my_company = linked_ids(&pg, Some(foreign.id())).await;
        let my_id_in_other_company = linked_ids(&other, Some(a.id())).await;
        let no_filter = linked_ids(&pg, None).await;
        let others_own = linked_ids(&other, Some(foreign.id())).await;

        assert_eq!(of_a, sorted(&[&w1, &w2]));
        assert_eq!(of_b, sorted(&[&w3]));
        assert!(unknown.is_empty());
        assert!(foreign_id_in_my_company.is_empty());
        assert!(my_id_in_other_company.is_empty());
        assert_eq!(no_filter, sorted(&[&w1, &w2, &w3, &w4]));
        assert_eq!(others_own, sorted(&[&w5]));
    }

    #[sqlx::test(migrations = false)]
    async fn the_linkable_reads_see_only_open_contracts_of_the_company_and_the_pair(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Pg::joined(&pool).await;
        let owner = pg.kit.owner();
        let open = pg.registered().await;
        let closed = pg.registered().await;
        let removed = pg.registered().await;
        let foreign = other.registered().await;
        ClosePartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &owner,
                ClosePartnerContractRequest {
                    id: closed.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();
        RemovePartnerContractUseCase::new(pg.repositories.clone())
            .handle(
                &owner,
                RemovePartnerContractRequest {
                    id: removed.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();
        let pair = (pg.kit.producer, pg.kit.soybean.id);
        let filter = |open: Option<bool>| PartnerContractFilter {
            open,
            seller_id: Some(pair.0),
            product_id: Some(pair.1),
            ..PartnerContractFilter::default()
        };

        let only_open = pg
            .repositories
            .partner_contracts
            .find_all(pg.kit.company_id, &filter(Some(true)))
            .await
            .unwrap();
        let everything = pg
            .repositories
            .partner_contracts
            .find_all(pg.kit.company_id, &filter(None))
            .await
            .unwrap();
        let theirs = other
            .repositories
            .partner_contracts
            .find_all(other.kit.company_id, &PartnerContractFilter::default())
            .await
            .unwrap();
        let pairs = pg
            .repositories
            .partner_contracts
            .open_pairs(
                pg.kit.company_id,
                &[
                    pair,
                    pair,
                    (Uuid::now_v7(), pair.1),
                    (pair.0, Uuid::now_v7()),
                ],
            )
            .await
            .unwrap();
        let none = pg
            .repositories
            .partner_contracts
            .open_pairs(pg.kit.company_id, &[])
            .await
            .unwrap();
        let foreign_pair = other
            .repositories
            .partner_contracts
            .open_pairs(other.kit.company_id, &[pair])
            .await
            .unwrap();

        assert_eq!(
            only_open
                .iter()
                .map(PartnerContract::id)
                .collect::<Vec<_>>(),
            [open.id()]
        );
        let mut every: Vec<Uuid> = everything.iter().map(PartnerContract::id).collect();
        every.sort();
        let mut expected = [open.id(), closed.id()];
        expected.sort();
        assert_eq!(every, expected, "removed contracts never come back");
        assert_eq!(
            theirs.iter().map(PartnerContract::id).collect::<Vec<_>>(),
            [foreign.id()]
        );
        assert_eq!(pairs, std::collections::HashSet::from([pair]));
        assert!(none.is_empty());
        assert!(
            foreign_pair.is_empty(),
            "another company must not see this company's open pair"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_open_pair_ignores_a_pair_whose_only_contract_is_closed(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let only = pg.registered().await;
        ClosePartnerContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.kit.owner(),
                ClosePartnerContractRequest {
                    id: only.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();

        let pairs = pg
            .repositories
            .partner_contracts
            .open_pairs(pg.kit.company_id, &[(pg.kit.producer, pg.kit.soybean.id)])
            .await
            .unwrap();

        assert!(pairs.is_empty());
    }

    fn exit(pg: &Pg) -> MovementRegistered {
        MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            movement_id: Uuid::now_v7(),
            company_id: pg.kit.company_id,
            product_id: pg.kit.soybean.id,
            category: "grain".to_string(),
            kind: MovementKind::Exit,
            transfer_purpose: None,
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: "2026-03-10T15:00:00Z".parse().unwrap(),
            changes: vec![BalanceChange {
                company_id: pg.kit.company_id,
                product_id: pg.kit.soybean.id,
                owner_id: Some(pg.kit.producer),
                harvest_id: Some(pg.kit.harvest.id),
                delta: -sacks(100),
            }],
        }
    }

    async fn apply(pg: &Pg, movement: MovementRegistered) -> Result<(), UseCaseError> {
        ApplyMovementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &system(pg.kit.company_id),
                ApplyMovementRequest {
                    movement,
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .map(|_| ())
    }

    /// The reversal is applied after the stock marks the movement reversed (the real order).
    /// A link (or a replacement of the current link) running at the same time may win, lose with
    /// a 409, or be refused as reversed; the reversal may itself answer 409 when the link moved
    /// under it and is then redelivered (ADR 0019 Note 3: optimistic concurrency instead of
    /// FOR UPDATE). Whatever the interleaving, after the redelivery the load is reversed, unlinked,
    /// and no contract counts it.
    #[sqlx::test(migrations = false)]
    async fn a_link_racing_a_reversal_never_leaves_a_reversed_load_on_a_contract(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let (a, b) = (pg.registered().await, pg.registered().await);
        let owner = pg.kit.owner();
        let (mut won, mut link_conflicts, mut refused) = (0, 0, 0);
        let (mut reversal_conflicts, mut max_attempts) = (0, 0);
        for round in 0..40 {
            let replace = round % 2 == 1;
            let movement = exit(&pg);
            apply(&pg, movement.clone()).await.unwrap();
            let withdrawal = pg
                .repositories
                .withdrawals
                .by_movement(pg.kit.company_id, movement.movement_id)
                .await
                .unwrap()
                .expect("the exit made a withdrawal");
            if replace {
                link(&pg)
                    .handle(&owner, put(&withdrawal, &a, None))
                    .await
                    .unwrap();
            }
            let request = if replace {
                put(&withdrawal, &b, Some(&a))
            } else {
                put(&withdrawal, &a, None)
            };
            let reversal = MovementRegistered {
                movement_id: Uuid::now_v7(),
                kind: MovementKind::Reversal,
                reverses_id: Some(movement.movement_id),
                occurred_at: chrono::Utc::now(),
                changes: movement
                    .changes
                    .iter()
                    .map(|change| BalanceChange {
                        delta: -change.delta,
                        ..change.clone()
                    })
                    .collect(),
                ..movement.clone()
            };
            let linking = link(&pg);
            let (repositories, ports, company_id, stock) = (
                pg.repositories.clone(),
                pg.kit.ports.clone(),
                pg.kit.company_id,
                pg.kit.stock.clone(),
            );
            let owner = owner.clone();
            // Half of the rounds mark the stock reversal only after the finance event is applied:
            // a link that already read is_reversed = false is then in flight (the 409 window).
            let early = round % 4 < 2;

            let linking = tokio::spawn(async move { linking.handle(&owner, request).await });
            let reversing = tokio::spawn(async move {
                if early {
                    stock.reverse(company_id, reversal.reverses_id.unwrap());
                }
                let (mut attempts, mut conflicts) = (0, 0);
                loop {
                    attempts += 1;
                    let applied = ApplyMovementUseCase::new(repositories.clone(), ports.clone())
                        .handle(
                            &system(company_id),
                            ApplyMovementRequest {
                                movement: reversal.clone(),
                                inbox: inbox("finance.MovementRegistered"),
                            },
                        )
                        .await;
                    match applied {
                        Ok(_) => {
                            if !early {
                                stock.reverse(company_id, reversal.reverses_id.unwrap());
                            }
                            return (Ok(()), attempts, conflicts);
                        }
                        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
                            if attempts < 5 =>
                        {
                            conflicts += 1;
                        }
                        Err(other) => return (Err(other), attempts, conflicts),
                    }
                }
            });
            let link_result = linking.await.unwrap();
            let (reversal_result, attempts, conflicts) = reversing.await.unwrap();

            reversal_result.expect("the reversal converges after redelivery on 409");
            reversal_conflicts += conflicts;
            max_attempts = max_attempts.max(attempts);
            match &link_result {
                Ok(_) => won += 1,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_))) => link_conflicts += 1,
                Err(UseCaseError::Domain(_)) => refused += 1,
                Err(other) => panic!("unexpected link error: {other:?}"),
            }
            let after = pg
                .repositories
                .withdrawals
                .find(pg.kit.company_id, withdrawal.id())
                .await
                .unwrap()
                .unwrap();
            assert!(after.is_undone(), "the reversal always lands");
            assert_eq!(
                after.partner_contract_id(),
                None,
                "a reversed load must not stay linked (round {round}, link ok: {})",
                link_result.is_ok()
            );
        }
        eprintln!(
            "race outcomes: link_ok={won} link_conflict={link_conflicts} link_refused={refused} \
             reversal_409_retried={reversal_conflicts} max_attempts={max_attempts}"
        );
        let linked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.withdrawals WHERE partner_contract_id IS NOT NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(linked, 0);
    }

    /// ADR 0019 Note 3, deterministic: the reversal read the load linked to A; the member then
    /// moved it to B; the reversal's commit carries the stale version and answers 409 with
    /// nothing changed; the redelivered event reads B, unlinks it and bumps B.
    #[sqlx::test(migrations = false)]
    async fn a_reversal_that_read_the_old_link_answers_409_and_its_redelivery_unlinks_the_new_one(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let (a, b) = (pg.registered().await, pg.registered().await);
        let owner = pg.kit.owner();
        let movement = exit(&pg);
        apply(&pg, movement.clone()).await.unwrap();
        let read = pg
            .repositories
            .withdrawals
            .by_movement(pg.kit.company_id, movement.movement_id)
            .await
            .unwrap()
            .unwrap();
        link(&pg)
            .handle(&owner, put(&read, &a, None))
            .await
            .unwrap();
        let stale = pg
            .repositories
            .withdrawals
            .find(pg.kit.company_id, read.id())
            .await
            .unwrap()
            .unwrap();
        link(&pg)
            .handle(&owner, put(&read, &b, Some(&a)))
            .await
            .unwrap();
        let b_version = sqlx::query_scalar::<_, i64>(
            "SELECT version FROM finance.partner_contracts WHERE id = $1",
        )
        .bind(b.id())
        .fetch_one(&pool)
        .await
        .unwrap();

        let mut stale_unlink = stale.clone();
        stale_unlink.unlink();
        let mut changes = Changes::default();
        changes.withdrawals.push(Stored::Changed(stale_unlink));
        let late = pg.repositories.unit_of_work.commit(changes).await;
        let still_on_b: Option<Uuid> =
            sqlx::query_scalar("SELECT partner_contract_id FROM finance.withdrawals WHERE id = $1")
                .bind(read.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let reversal = MovementRegistered {
            movement_id: Uuid::now_v7(),
            kind: MovementKind::Reversal,
            reverses_id: Some(movement.movement_id),
            occurred_at: chrono::Utc::now(),
            changes: movement
                .changes
                .iter()
                .map(|change| BalanceChange {
                    delta: -change.delta,
                    ..change.clone()
                })
                .collect(),
            ..movement.clone()
        };
        pg.kit
            .stock
            .reverse(pg.kit.company_id, movement.movement_id);
        apply(&pg, reversal).await.unwrap();

        assert!(
            matches!(late, Err(RepositoryError::Conflict(_))),
            "the stale commit must answer 409, got {late:?}"
        );
        assert_eq!(still_on_b, Some(b.id()), "the 409 changed nothing");
        let after = pg
            .repositories
            .withdrawals
            .find(pg.kit.company_id, read.id())
            .await
            .unwrap()
            .unwrap();
        assert!(after.is_undone());
        assert_eq!(after.partner_contract_id(), None);
        let b_after = sqlx::query_scalar::<_, i64>(
            "SELECT version FROM finance.partner_contracts WHERE id = $1",
        )
        .bind(b.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            b_after,
            b_version + 1,
            "the redelivery bumps the new contract"
        );
    }
}

mod export_tests {
    use bytes::Bytes;
    use futures_util::StreamExt;
    use shared_kernel::export::ExportContent;

    use super::*;
    use crate::application::usecases::partner_contract::attachment::remove::{
        RemovePartnerAttachmentRequest, RemovePartnerAttachmentUseCase,
    };
    use crate::application::usecases::partner_contract::attachment::send::{
        SendPartnerAttachmentRequest, SendPartnerAttachmentUseCase,
    };
    use crate::enterprise::entities::contract::{Contract, ContractTerms};
    use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::contract_number::ContractNumber;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::infra::database::export::export_company_page;

    const FOLDER: &str = "financeiro/contratos-de-socios/";
    const CSV: &str = "financeiro/anexos_dos_contratos_de_socios.csv";

    const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj << /Type /Catalog >> endobj\n";

    async fn send(pg: &Pg, contract: &PartnerContract, marker: &str) -> PartnerContractAttachment {
        let mut bytes = PDF.to_vec();
        bytes.extend_from_slice(marker.as_bytes());
        let usecase = SendPartnerAttachmentUseCase::new(
            pg.repositories.clone(),
            pg.kit.ports.clone(),
            pg.kit.storage.clone(),
        );
        let owner = pg.kit.owner();
        let permit = usecase.authorize(&owner, contract.id()).await.unwrap();
        let body = futures_util::stream::iter(vec![Ok(Bytes::from(bytes))]).boxed();
        usecase
            .handle(&owner, SendPartnerAttachmentRequest { permit, body })
            .await
            .unwrap()
            .data
            .attachment
    }

    fn stored_paths(entries: &[shared_kernel::export::ExportEntry]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|entry| match entry.content() {
                ExportContent::Stored { key } => (entry.path().to_string(), key.clone()),
                ExportContent::Bytes(_) => panic!("a stored entry was expected"),
            })
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn the_export_lists_every_note_and_stores_the_files_of_those_kept(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Pg::joined(&pool).await;
        let contract = pg.registered().await;
        let foreign_contract = other.registered().await;
        let load = pg.withdrawal(100).await;
        pg.link(&load, &contract).await;
        let kept = send(&pg, &contract, "kept").await;
        let removed = send(&pg, &contract, "removed").await;
        send(&other, &foreign_contract, "foreign").await;
        RemovePartnerAttachmentUseCase::new(pg.repositories.clone(), pg.kit.storage.clone())
            .handle(
                &pg.kit.owner(),
                RemovePartnerAttachmentRequest {
                    contract_id: contract.id(),
                    attachment_id: removed.id(),
                },
            )
            .await
            .unwrap();
        sqlx::query(
            "UPDATE finance.partner_contract_attachments SET withdrawal_id = $1 WHERE id = $2",
        )
        .bind(load.id())
        .bind(kept.id())
        .execute(&pool)
        .await
        .unwrap();

        let (tables, has_files) =
            crate::infra::database::export::export_company_page(&pool, pg.kit.company_id, 1)
                .await
                .unwrap();
        let (files, more) = export_company_page(&pool, pg.kit.company_id, 2)
            .await
            .unwrap();

        let csv = String::from_utf8_lossy(
            tables
                .iter()
                .find(|entry| entry.path() == "financeiro/anexos_dos_contratos_de_socios.csv")
                .expect("the partner attachments csv")
                .bytes(),
        )
        .to_string();
        let number = contract.number().as_str().replace('/', "-");
        let expected_path = format!("financeiro/contratos-de-socios/contrato-socio-{number}-1.pdf");
        assert!(has_files);
        assert!(csv.contains(&kept.id().to_string()));
        assert!(csv.contains(&removed.id().to_string()));
        assert!(csv.contains(&load.id().to_string()));
        assert!(csv.contains(&expected_path));
        assert!(!csv.contains(&foreign_contract.id().to_string()));
        assert_eq!(csv.lines().count(), 3, "header and the two notes");
        assert!(!more);
        assert_eq!(
            stored_paths(&files),
            [(expected_path, kept.file().key())],
            "only the note not removed has a file"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn removing_the_contract_leaves_the_rows_in_the_csv_with_no_file_and_purge_counts_them(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let contract = pg.registered().await;
        send(&pg, &contract, "a").await;
        crate::application::usecases::partner_contract::remove::RemovePartnerContractUseCase::new(
            pg.repositories.clone(),
        )
        .with_files(pg.kit.storage.clone())
        .handle(
            &pg.kit.owner(),
            crate::application::usecases::partner_contract::remove::RemovePartnerContractRequest {
                id: contract.id(),
                version: 0,
            },
        )
        .await
        .unwrap();

        let (files, more) = export_company_page(&pool, pg.kit.company_id, 2)
            .await
            .unwrap();
        let data = PgCompanyDataRepository::new(pool.clone());
        let counted = data.count(pg.kit.company_id).await.unwrap();

        assert!(files.is_empty() && !more);
        assert_eq!(counted.partner_contract_attachments, 1);
        let purged = PurgeCompanyFinanceUseCase::new(
            Arc::new(PgCompanyDataRepository::new(pool.clone())),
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
        assert_eq!(purged.data.unwrap().partner_contract_attachments, 1);
        assert!(data.count(pg.kit.company_id).await.unwrap().is_empty());
    }

    async fn numbered(pg: &Pg, number: &str) -> PartnerContract {
        let mut request = pg.request();
        request.number = Some(number.to_string());
        pg.register()
            .handle(&pg.kit.owner(), request)
            .await
            .unwrap()
            .data
            .contract
    }

    async fn company_contract(pg: &Pg, number: &str) -> Uuid {
        let mut contract = Contract::new(
            pg.kit.company_id,
            ContractTerms {
                kind: ContractKind::Purchase,
                partner_id: pg.kit.producer,
                product_id: pg.kit.soybean.id,
                harvest_id: pg.kit.harvest.id,
                quantity: sacks(100),
                pricing: Pricing::Fixed(6_000),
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
        contract.set_number(ContractNumber::new(number).unwrap());
        let mut changes = pg.audited(contract.id());
        changes.contracts.push(Stored::New(contract.clone()));
        assert!(pg.repositories.unit_of_work.commit(changes).await.unwrap());
        contract.id()
    }

    async fn insert_notes(
        pool: &PgPool,
        table: &str,
        column: &str,
        company_id: Uuid,
        contract_id: Uuid,
        count: i32,
    ) {
        let sql = format!(
            "INSERT INTO finance.{table} (id, company_id, {column}, kind, content_type, size_bytes,
                 sha256, uploaded_by, uploaded_at)
             SELECT gen_random_uuid(), $1, $2, 'document', 'application/pdf', 10,
                    md5(g::text || $2::text) || md5($2::text || g::text), $1, now()
             FROM generate_series(1, $3) g"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(company_id)
            .bind(contract_id)
            .bind(count)
            .execute(pool)
            .await
            .unwrap();
    }

    fn tables_csv(tables: &[shared_kernel::export::ExportEntry]) -> String {
        String::from_utf8_lossy(
            tables
                .iter()
                .find(|entry| entry.path() == CSV)
                .expect("the partner attachments csv")
                .bytes(),
        )
        .to_string()
    }

    fn row(csv: &str, id: Uuid) -> String {
        csv.lines()
            .find(|line| line.contains(&id.to_string()))
            .expect("a row for the note")
            .to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn contracts_created_together_whose_numbers_flatten_alike_get_distinct_paths(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let slash = numbered(&pg, "001/2026").await;
        let dash = numbered(&pg, "001-2026").await;
        let alone = numbered(&pg, "ZZ-9").await;
        let a = send(&pg, &slash, "a").await;
        let b = send(&pg, &dash, "b").await;
        let c = send(&pg, &alone, "c").await;

        let (tables, _) = export_company_page(&pool, pg.kit.company_id, 1)
            .await
            .unwrap();
        let (files, more) = export_company_page(&pool, pg.kit.company_id, 2)
            .await
            .unwrap();

        let csv = tables_csv(&tables);
        let suffixed = |contract: &PartnerContract| {
            format!("{FOLDER}contrato-socio-001-2026-1-{}.pdf", contract.id())
        };
        let alone_path = format!("{FOLDER}contrato-socio-ZZ-9-1.pdf");
        let mut expected = vec![
            (suffixed(&slash), a.file().key()),
            (suffixed(&dash), b.file().key()),
            (alone_path.clone(), c.file().key()),
        ];
        expected.sort();
        assert_eq!(stored_paths(&files), expected);
        assert_ne!(suffixed(&slash), suffixed(&dash));
        assert!(!more);
        assert!(row(&csv, a.id()).contains(&suffixed(&slash)));
        assert!(row(&csv, b.id()).contains(&suffixed(&dash)));
        assert!(row(&csv, c.id()).contains(&alone_path));
    }

    #[sqlx::test(migrations = false)]
    async fn the_files_of_both_kinds_share_pages_of_one_hundred_in_path_order(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        for index in 0..6 {
            let contract = company_contract(&pg, &format!("C{index}")).await;
            insert_notes(
                &pool,
                "contract_attachments",
                "contract_id",
                pg.kit.company_id,
                contract,
                10,
            )
            .await;
        }
        for index in 0..5 {
            let contract = numbered(&pg, &format!("S{index}")).await;
            insert_notes(
                &pool,
                "partner_contract_attachments",
                "partner_contract_id",
                pg.kit.company_id,
                contract.id(),
                9,
            )
            .await;
        }

        let (_, has_files) = export_company_page(&pool, pg.kit.company_id, 1)
            .await
            .unwrap();
        let (first, more_after_first) = export_company_page(&pool, pg.kit.company_id, 2)
            .await
            .unwrap();
        let (second, more_after_second) = export_company_page(&pool, pg.kit.company_id, 3)
            .await
            .unwrap();
        let (third, _) = export_company_page(&pool, pg.kit.company_id, 4)
            .await
            .unwrap();

        assert!(has_files);
        assert_eq!(first.len(), 100);
        assert!(more_after_first);
        assert_eq!(second.len(), 5);
        assert!(!more_after_second);
        assert!(third.is_empty());
        let first = stored_paths(&first);
        let second = stored_paths(&second);
        let company = |entries: &[(String, String)]| {
            entries
                .iter()
                .filter(|(path, _)| path.starts_with("financeiro/contratos-assinados/"))
                .count()
        };
        assert_eq!(company(&first), 60);
        assert_eq!(first.len() - company(&first), 40);
        assert!(second.iter().all(|(path, _)| path.starts_with(FOLDER)));
        let all: Vec<(String, String)> = first.into_iter().chain(second).collect();
        let mut sorted = all.clone();
        sorted.sort();
        assert_eq!(all, sorted, "the pages follow the path order");
        let paths: std::collections::HashSet<&str> =
            all.iter().map(|(path, _)| path.as_str()).collect();
        let keys: std::collections::HashSet<&str> =
            all.iter().map(|(_, key)| key.as_str()).collect();
        assert_eq!((paths.len(), keys.len()), (105, 105));
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_kept_on_a_removed_contract_stays_a_row_with_no_path_and_no_file(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let contract = pg.registered().await;
        let note = send(&pg, &contract, "kept").await;
        sqlx::query(
            "UPDATE finance.partner_contracts SET removed_at = now(), removed_by = $2 WHERE id = $1",
        )
        .bind(contract.id())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

        let (tables, has_files) = export_company_page(&pool, pg.kit.company_id, 1)
            .await
            .unwrap();
        let (files, more) = export_company_page(&pool, pg.kit.company_id, 2)
            .await
            .unwrap();

        let csv = tables_csv(&tables);
        let line = row(&csv, note.id());
        let removed_at: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
            "SELECT removed_at FROM finance.partner_contract_attachments WHERE id = $1",
        )
        .bind(note.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(removed_at, None, "only the contract is removed");
        assert!(!line.contains(FOLDER), "{line}");
        assert!(
            line.contains(&format!(";{};Sócio;", contract.id())),
            "{line}"
        );
        assert!(!has_files);
        assert!(files.is_empty() && !more);
    }
}

/// QA (independent) for ADR 0019 Decision 9 / S1c export delta: the shape of the CSV, which
/// attachments get a stored file, name collisions between contracts and the purge counts.
mod qa_s1c_export {
    use bytes::Bytes;
    use futures_util::StreamExt;
    use shared_kernel::export::{ExportContent, ExportEntry};

    use super::*;
    use crate::application::usecases::partner_contract::attachment::remove::{
        RemovePartnerAttachmentRequest, RemovePartnerAttachmentUseCase,
    };
    use crate::application::usecases::partner_contract::attachment::send::{
        SendPartnerAttachmentRequest, SendPartnerAttachmentUseCase,
    };
    use crate::application::usecases::partner_contract::remove::{
        RemovePartnerContractRequest, RemovePartnerContractUseCase,
    };
    use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;
    use crate::infra::database::export::export_company_page;

    const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj << /Type /Catalog >> endobj\n";
    const CSV: &str = "financeiro/anexos_dos_contratos_de_socios.csv";
    const FOLDER: &str = "financeiro/contratos-de-socios/";

    async fn numbered(pg: &Pg, number: &str) -> PartnerContract {
        pg.register()
            .handle(
                &pg.kit.owner(),
                RegisterPartnerContractRequest {
                    number: Some(number.to_string()),
                    ..pg.request()
                },
            )
            .await
            .unwrap()
            .data
            .contract
    }

    async fn send(pg: &Pg, contract: &PartnerContract, marker: &str) -> PartnerContractAttachment {
        let mut bytes = PDF.to_vec();
        bytes.extend_from_slice(marker.as_bytes());
        let usecase = SendPartnerAttachmentUseCase::new(
            pg.repositories.clone(),
            pg.kit.ports.clone(),
            pg.kit.storage.clone(),
        );
        let owner = pg.kit.owner();
        let permit = usecase.authorize(&owner, contract.id()).await.unwrap();
        let body = futures_util::stream::iter(vec![Ok(Bytes::from(bytes))]).boxed();
        usecase
            .handle(&owner, SendPartnerAttachmentRequest { permit, body })
            .await
            .unwrap()
            .data
            .attachment
    }

    async fn remove_attachment(pg: &Pg, contract: &PartnerContract, a: &PartnerContractAttachment) {
        RemovePartnerAttachmentUseCase::new(pg.repositories.clone(), pg.kit.storage.clone())
            .handle(
                &pg.kit.owner(),
                RemovePartnerAttachmentRequest {
                    contract_id: contract.id(),
                    attachment_id: a.id(),
                },
            )
            .await
            .unwrap();
    }

    async fn remove_contract(pg: &Pg, contract: &PartnerContract) {
        RemovePartnerContractUseCase::new(pg.repositories.clone())
            .with_files(pg.kit.storage.clone())
            .handle(
                &pg.kit.owner(),
                RemovePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();
    }

    /// Every file page of the export, concatenated; the first page also carries the tables.
    async fn export(pool: &PgPool, company: Uuid) -> (String, Vec<(String, String)>) {
        let (tables, mut more) = export_company_page(pool, company, 1).await.unwrap();
        let csv = String::from_utf8(
            tables
                .iter()
                .find(|entry| entry.path() == CSV)
                .expect("the partner attachments csv")
                .bytes()
                .to_vec(),
        )
        .unwrap();
        let mut stored = Vec::new();
        let mut page = 2;
        loop {
            let (entries, next): (Vec<ExportEntry>, bool) =
                export_company_page(pool, company, page).await.unwrap();
            for entry in entries.iter().filter(|e| e.path().starts_with(FOLDER)) {
                match entry.content() {
                    ExportContent::Stored { key } => {
                        stored.push((entry.path().to_string(), key.clone()))
                    }
                    ExportContent::Bytes(_) => panic!("a stored entry was expected"),
                }
            }
            page += 1;
            if !next {
                break;
            }
        }
        assert!(
            more || stored.is_empty(),
            "has_files must announce the files"
        );
        more = false;
        let _ = more;
        (csv, stored)
    }

    fn row(csv: &str, id: Uuid) -> &str {
        let found: Vec<&str> = csv
            .lines()
            .filter(|l| l.contains(&id.to_string()))
            .collect();
        assert_eq!(found.len(), 1, "exactly one csv row per attachment");
        found[0]
    }

    #[sqlx::test(migrations = false)]
    async fn only_kept_notes_of_kept_contracts_get_files_and_every_note_is_a_row(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Pg::joined(&pool).await;
        let live = pg.registered().await;
        let gone = pg.registered().await;
        let foreign = other.registered().await;
        let first = send(&pg, &live, "first").await;
        let second = send(&pg, &live, "second").await;
        let third = send(&pg, &live, "third").await;
        let of_gone_a = send(&pg, &gone, "ga").await;
        let of_gone_b = send(&pg, &gone, "gb").await;
        let theirs = send(&other, &foreign, "theirs").await;
        remove_attachment(&pg, &live, &second).await;
        remove_contract(&pg, &gone).await;

        let (csv, stored) = export(&pool, pg.kit.company_id).await;

        assert_eq!(
            csv.lines().count(),
            1 + 5,
            "header and the five notes of the company"
        );
        assert!(
            !csv.contains(&theirs.id().to_string()),
            "another company never leaks"
        );
        assert!(!csv.contains(&foreign.id().to_string()));
        for note in [&first, &second, &third, &of_gone_a, &of_gone_b] {
            assert!(
                row(&csv, note.id()).contains("Sócio"),
                "the contract type column"
            );
        }
        // the position counts the removed note, so the third keeps "-3"
        let number = live.number().as_str().replace('/', "-");
        let path = |n: usize| format!("{FOLDER}contrato-socio-{number}-{n}.pdf");
        assert!(row(&csv, first.id()).contains(&path(1)));
        assert!(row(&csv, third.id()).contains(&path(3)));
        for dropped in [&second, &of_gone_a, &of_gone_b] {
            assert!(
                !row(&csv, dropped.id()).contains(FOLDER),
                "a removed note, or one of a removed contract, has no path"
            );
        }
        assert_eq!(
            stored,
            [(path(1), first.file().key()), (path(3), third.file().key())],
            "files only for kept notes of kept contracts, sorted by path"
        );
        let theirs_files = export(&pool, other.kit.company_id).await.1;
        assert_eq!(theirs_files.len(), 1);
        assert_eq!(theirs_files[0].1, theirs.file().key());
    }

    #[sqlx::test(migrations = false)]
    async fn contracts_whose_numbers_flatten_to_the_same_file_name_get_the_id_prefix(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let slash = numbered(&pg, "AB/1").await;
        let dash = numbered(&pg, "AB-1").await;
        let alone = numbered(&pg, "ZZ-9").await;
        let a = send(&pg, &slash, "a").await;
        let b = send(&pg, &dash, "b").await;
        let c = send(&pg, &alone, "c").await;

        let (csv, stored) = export(&pool, pg.kit.company_id).await;

        let prefixed = |contract: &PartnerContract| {
            format!("{FOLDER}contrato-socio-AB-1-1-{}.pdf", contract.id())
        };
        let paths: Vec<&str> = stored.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths.len(), 3);
        assert!(paths.contains(&prefixed(&slash).as_str()), "{paths:?}");
        assert!(paths.contains(&prefixed(&dash).as_str()), "{paths:?}");
        assert!(paths.contains(&format!("{FOLDER}contrato-socio-ZZ-9-1.pdf").as_str()));
        let unique: std::collections::HashSet<_> = paths.iter().collect();
        assert_eq!(unique.len(), 3, "no two entries share a path");
        for (note, contract) in [(&a, &slash), (&b, &dash)] {
            assert!(row(&csv, note.id()).contains(&prefixed(contract)));
        }
        assert!(row(&csv, c.id()).contains(&format!("{FOLDER}contrato-socio-ZZ-9-1.pdf")));
        // every csv path is exactly a stored path
        for (path, key) in &stored {
            assert!(csv.contains(path));
            assert!(!key.is_empty());
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_without_partner_notes_exports_a_header_only_csv_and_no_files(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Pg::joined(&pool).await;
        let contract = other.registered().await;
        send(&other, &contract, "x").await;

        let (tables, has_files) = export_company_page(&pool, pg.kit.company_id, 1)
            .await
            .unwrap();
        let csv = tables.iter().find(|e| e.path() == CSV).expect("csv exists");

        assert_eq!(String::from_utf8_lossy(csv.bytes()).lines().count(), 1);
        assert!(!has_files);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_counts_and_deletes_only_this_companys_notes(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let other = Pg::joined(&pool).await;
        let live = pg.registered().await;
        let gone = pg.registered().await;
        let foreign = other.registered().await;
        let removed = send(&pg, &live, "1").await;
        send(&pg, &live, "2").await;
        send(&pg, &gone, "3").await;
        send(&other, &foreign, "4").await;
        remove_attachment(&pg, &live, &removed).await;
        remove_contract(&pg, &gone).await;
        let data = PgCompanyDataRepository::new(pool.clone());
        let theirs_before = data.count(other.kit.company_id).await.unwrap();

        assert_eq!(
            data.count(pg.kit.company_id)
                .await
                .unwrap()
                .partner_contract_attachments,
            3,
            "removed notes and notes of removed contracts count too"
        );
        let purged = PurgeCompanyFinanceUseCase::new(
            Arc::new(PgCompanyDataRepository::new(pool.clone())),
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

        assert_eq!(purged.data.unwrap().partner_contract_attachments, 3);
        assert!(data.count(pg.kit.company_id).await.unwrap().is_empty());
        let theirs_after = data.count(other.kit.company_id).await.unwrap();
        assert_eq!(theirs_after.partner_contract_attachments, 1);
        assert_eq!(
            theirs_after.partner_contract_attachments,
            theirs_before.partner_contract_attachments
        );
    }
}

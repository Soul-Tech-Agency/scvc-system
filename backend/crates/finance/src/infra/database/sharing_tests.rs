use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::repositories as pg_repositories;
use super::testing::migrate;
use super::unit_of_work::PgUnitOfWork;
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::sharing_repository::OFFER_TARGET_GONE;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::account::purge::{PurgeAccountRequest, PurgeAccountUseCase};
use crate::application::usecases::fixtures::{date, inbox};
use crate::application::usecases::sharing::list_links::ListSharingLinksUseCase;
use crate::application::usecases::sharing::list_offered::ListOfferedAccountsUseCase;
use crate::application::usecases::sharing::register_link::{
    RegisterSharingLinkRequest, RegisterSharingLinkUseCase,
};
use crate::application::usecases::sharing::register_offer::{
    RegisterAccountOfferRequest, RegisterAccountOfferUseCase,
};
use crate::application::usecases::sharing::remove_link::{
    RemoveSharingLinkRequest, RemoveSharingLinkUseCase,
};
use crate::application::usecases::sharing::remove_offer::{
    RemoveAccountOfferRequest, RemoveAccountOfferUseCase,
};
use crate::application::usecases::sharing::{Sharing, SharingLinkView};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::sharing_link::SharingLink;
use crate::enterprise::value_objects::account_kind::AccountKind;

const ROUNDS: usize = 10;
const S1A_MIGRATION: i64 = 20261111180000;
const ACCOUNTS_KEY_MIGRATION: i64 = 20261110140000;

struct Pg {
    pool: PgPool,
    sharing: Sharing,
    owners: Arc<FakeOwnerDirectory>,
    grain: Uuid,
    farm: Uuid,
    owner: Uuid,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let owners = Arc::new(FakeOwnerDirectory::default());
        let (grain, farm, owner) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        owners.company(grain, "Cerealista Pioneiro");
        owners.company(farm, "Fazenda São Carlos");
        owners.own(grain, owner);
        owners.own(farm, owner);
        Self {
            pool: pool.clone(),
            sharing: Sharing {
                repositories: pg_repositories(pool),
                owners: owners.clone(),
                credit_offered: false,
            },
            owners,
            grain,
            farm,
            owner,
        }
    }

    fn owner_in(&self, company_id: Uuid) -> Actor {
        Actor::user(None, self.owner, company_id, true, BTreeSet::new())
    }

    async fn account(&self, company_id: Uuid, name: &str) -> Account {
        let account = Account::new(
            company_id,
            name,
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "account",
            account.id(),
        ));
        changes.accounts.push(Stored::New(account.clone()));
        PgUnitOfWork::new(self.pool.clone())
            .commit(changes)
            .await
            .unwrap();
        account
    }

    async fn link(&self) -> Result<SharingLinkView, UseCaseError> {
        RegisterSharingLinkUseCase::new(self.sharing.clone())
            .handle(
                &self.owner_in(self.grain),
                RegisterSharingLinkRequest {
                    company_id: self.farm,
                },
            )
            .await
    }

    async fn offer(
        &self,
        link_id: Uuid,
        account_id: Uuid,
    ) -> Result<SharingLinkView, UseCaseError> {
        RegisterAccountOfferUseCase::new(self.sharing.clone())
            .handle(
                &self.owner_in(self.farm),
                RegisterAccountOfferRequest {
                    link_id,
                    account_id,
                },
            )
            .await
    }

    async fn remove_link(&self, id: Uuid) -> Result<(), UseCaseError> {
        RemoveSharingLinkUseCase::new(self.sharing.clone())
            .handle(&self.owner_in(self.grain), RemoveSharingLinkRequest { id })
            .await
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn live_offers_on_removed_links(&self) -> i64 {
        self.count(
            "SELECT count(*) FROM finance.account_offers o
             JOIN finance.sharing_links l ON l.id = o.link_id
             WHERE o.withdrawn_at IS NULL AND l.removed_at IS NOT NULL",
        )
        .await
    }

    async fn outbox_companies(&self, action: &str) -> Vec<Option<Uuid>> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'ActionPerformed' ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .filter(|payload| payload["action"] == action)
            .map(|payload| payload["company_id"].as_str().map(|id| id.parse().unwrap()))
            .collect()
    }
}

#[sqlx::test(migrations = false)]
async fn a_link_and_an_offer_are_stored_with_the_target_from_the_link_and_audited_in_both(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let card = pg.account(pg.farm, "Cartão SCVC").await;

    let link = pg.link().await.unwrap();
    let view = pg.offer(link.id, card.id()).await.unwrap();

    assert_eq!(view.offered_by_us[0].account_name, "Cartão SCVC");
    let (owner, target): (Uuid, Uuid) = sqlx::query_as(
        "SELECT account_company_id, offered_to_company_id FROM finance.account_offers",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((owner, target), (pg.farm, pg.grain));
    let offered = ListOfferedAccountsUseCase::new(pg.sharing.clone())
        .handle(&pg.owner_in(pg.grain))
        .await
        .unwrap();
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].company_name, "Fazenda São Carlos");
    assert_eq!(
        pg.outbox_companies("finance.sharing_link.create").await,
        [Some(pg.grain), Some(pg.farm)]
    );
    assert_eq!(
        pg.outbox_companies("finance.account_offer.create").await,
        [Some(pg.farm), Some(pg.grain)]
    );
}

#[sqlx::test(migrations = false)]
async fn two_links_of_one_pair_at_the_same_time_leave_one_and_answer_409(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    for _ in 0..ROUNDS {
        let other = RegisterSharingLinkUseCase::new(pg.sharing.clone());
        let farm_owner = pg.owner_in(pg.farm);
        let (first, second) = tokio::join!(
            pg.link(),
            other.handle(
                &farm_owner,
                RegisterSharingLinkRequest {
                    company_id: pg.grain,
                },
            )
        );
        let results = [first.map(|view| view.id), second.map(|view| view.id)];
        let created: Vec<Uuid> = results
            .iter()
            .filter_map(|r| r.as_ref().ok().copied())
            .collect();
        assert_eq!(created.len(), 1, "{results:?}");
        assert!(results.iter().any(|result| matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "company_link_exists",
                ..
            })
        )));
        pg.remove_link(created[0]).await.unwrap();
    }
    assert_eq!(
        pg.count("SELECT count(*) FROM finance.sharing_links WHERE removed_at IS NULL")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn two_offers_of_one_account_at_the_same_time_leave_one_and_answer_409(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let link = pg.link().await.unwrap();
    for round in 0..ROUNDS {
        let card = pg.account(pg.farm, &format!("Cartão {round}")).await;
        let (first, second) =
            tokio::join!(pg.offer(link.id, card.id()), pg.offer(link.id, card.id()));
        let oks = [&first, &second].iter().filter(|r| r.is_ok()).count();
        assert_eq!(oks, 1, "{first:?} {second:?}");
        assert!([&first, &second].iter().any(|result| matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "account_already_offered",
                ..
            })
        )));
    }
    assert_eq!(
        pg.count("SELECT count(*) FROM finance.account_offers WHERE withdrawn_at IS NULL")
            .await,
        ROUNDS as i64
    );
}

#[sqlx::test(migrations = false)]
async fn an_offer_racing_the_link_removal_never_stays_live_on_a_removed_link(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    for round in 0..ROUNDS {
        let link = pg.link().await.unwrap();
        let card = pg.account(pg.farm, &format!("Cartão {round}")).await;
        let (offer, removal) = tokio::join!(pg.offer(link.id, card.id()), pg.remove_link(link.id));
        removal.unwrap();
        assert!(
            offer.is_ok()
                || matches!(
                    offer,
                    Err(UseCaseError::NotFound(_)
                        | UseCaseError::Repository(RepositoryError::Conflict(_)))
                ),
            "{offer:?}"
        );
        assert_eq!(pg.live_offers_on_removed_links().await, 0);
    }
}

#[sqlx::test(migrations = false)]
async fn a_withdrawal_racing_the_link_removal_ends_withdrawn_without_a_deadlock(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    for round in 0..ROUNDS {
        let link = pg.link().await.unwrap();
        let card = pg.account(pg.farm, &format!("Cartão {round}")).await;
        pg.offer(link.id, card.id()).await.unwrap();
        let withdraw = RemoveAccountOfferUseCase::new(pg.sharing.clone());
        let farm_owner = pg.owner_in(pg.farm);
        let (withdrawal, removal) = tokio::join!(
            withdraw.handle(
                &farm_owner,
                RemoveAccountOfferRequest {
                    link_id: link.id,
                    account_id: card.id(),
                },
            ),
            pg.remove_link(link.id)
        );
        for result in [&withdrawal, &removal] {
            assert!(
                result.is_ok()
                    || matches!(
                        result,
                        Err(UseCaseError::NotFound(_)
                            | UseCaseError::Repository(RepositoryError::Conflict(_)))
                    ),
                "{result:?}"
            );
        }
        assert!(withdrawal.is_ok() || removal.is_ok());
        assert_eq!(
            pg.count("SELECT count(*) FROM finance.account_offers WHERE withdrawn_at IS NULL")
                .await,
            0
        );
        if removal.is_err() {
            pg.remove_link(link.id).await.unwrap();
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_offer_insert_refuses_a_foreign_account_or_a_removed_link_in_sql(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let uow = PgUnitOfWork::new(pool.clone());
    let link = SharingLink::new(pg.grain, pg.farm, pg.owner, Utc::now()).unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "sharing_link",
        link.id(),
    ));
    changes.sharing_links.push(Stored::New(link));
    uow.commit(changes).await.unwrap();
    let grain_bank = pg.account(pg.grain, "Banco").await;
    let farm_card = pg.account(pg.farm, "Cartão").await;
    let offer_of = |account_company: Uuid, account_id: Uuid, link: &SharingLink| {
        let offer =
            AccountOffer::new(link, account_company, account_id, pg.owner, Utc::now()).unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "account_offer",
            offer.id(),
        ));
        changes.account_offers.push(Stored::New(offer));
        changes
    };

    let forged = uow.commit(offer_of(pg.farm, grain_bank.id(), &link)).await;
    assert!(matches!(forged, Err(RepositoryError::Conflict(name)) if name == OFFER_TARGET_GONE));

    let mut removed = link;
    removed.remove(pg.owner, Utc::now());
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "sharing_link",
        link.id(),
    ));
    changes.sharing_links.push(Stored::Changed(removed));
    uow.commit(changes).await.unwrap();
    let late = uow.commit(offer_of(pg.farm, farm_card.id(), &link)).await;
    assert!(matches!(late, Err(RepositoryError::Conflict(name)) if name == OFFER_TARGET_GONE));
    assert_eq!(
        pg.count("SELECT count(*) FROM finance.account_offers")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn purging_an_offered_account_deletes_its_offers_first(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let link = pg.link().await.unwrap();
    let card = pg.account(pg.farm, "Cartão SCVC").await;
    pg.offer(link.id, card.id()).await.unwrap();

    let refused = sqlx::query("DELETE FROM finance.accounts WHERE id = $1")
        .bind(card.id())
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        refused
            .as_database_error()
            .and_then(|e| e.code())
            .as_deref(),
        Some("23503")
    );

    PurgeAccountUseCase::new(pg.sharing.repositories.clone())
        .handle(&pg.owner_in(pg.farm), PurgeAccountRequest { id: card.id() })
        .await
        .unwrap();

    assert_eq!(
        pg.count("SELECT count(*) FROM finance.account_offers")
            .await,
        0
    );
    assert_eq!(
        pg.count("SELECT count(*) FROM finance.sharing_links WHERE removed_at IS NULL")
            .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn purging_a_company_deletes_its_links_and_every_offer_on_them_and_nothing_else(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let link = pg.link().await.unwrap();
    let card = pg.account(pg.farm, "Cartão SCVC").await;
    let bank = pg.account(pg.grain, "Banco").await;
    pg.offer(link.id, card.id()).await.unwrap();
    RegisterAccountOfferUseCase::new(pg.sharing.clone())
        .handle(
            &pg.owner_in(pg.grain),
            RegisterAccountOfferRequest {
                link_id: link.id,
                account_id: bank.id(),
            },
        )
        .await
        .unwrap();
    let third = Uuid::now_v7();
    pg.owners.company(third, "Agro Terceira");
    pg.owners.own(third, pg.owner);
    let kept = RegisterSharingLinkUseCase::new(pg.sharing.clone())
        .handle(
            &pg.owner_in(pg.farm),
            RegisterSharingLinkRequest { company_id: third },
        )
        .await
        .unwrap();
    pg.offer(kept.id, card.id()).await.unwrap();

    let purged = PgCompanyDataRepository::new(pool.clone())
        .purge(
            pg.grain,
            &ActionPerformed::new(
                &Caller::system(None),
                "finance.company.purge",
                "company",
                pg.grain,
            ),
            &inbox("finance.test"),
        )
        .await
        .unwrap();

    assert!(purged);
    assert_eq!(
        pg.count("SELECT count(*) FROM finance.sharing_links").await,
        1
    );
    let offers: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT link_id, account_id FROM finance.account_offers")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(offers, [(kept.id, card.id())]);
    assert_eq!(
        pg.count("SELECT count(*) FROM finance.accounts").await,
        1,
        "the farm's card stays"
    );
}

#[sqlx::test(migrations = false)]
async fn the_s1a_migration_down_refuses_while_a_link_exists(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.link().await.unwrap();
    let migrator = sqlx::migrate!();
    let previous = migrator
        .migrations
        .iter()
        .map(|migration| migration.version)
        .filter(|version| *version < S1A_MIGRATION)
        .max()
        .unwrap();

    assert!(migrator.undo(&pool, previous).await.is_err());

    sqlx::query("DELETE FROM finance.sharing_links")
        .execute(&pool)
        .await
        .unwrap();
    migrator.undo(&pool, previous).await.unwrap();
    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('finance.sharing_links')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(table, None);
    migrator.run(&pool).await.unwrap();
}

async fn accounts_key(pool: &PgPool) -> Option<String> {
    sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint
         WHERE conrelid = 'finance.accounts'::regclass AND conname = 'accounts_id_company_key'",
    )
    .fetch_optional(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_accounts_key_belongs_to_its_own_migration_and_s1a_alone_goes_down_and_up(
    pool: PgPool,
) {
    migrate(&pool).await;
    let migrator = sqlx::migrate!();
    let before = |version: i64| {
        migrator
            .migrations
            .iter()
            .map(|migration| migration.version)
            .filter(|v| *v < version)
            .max()
            .unwrap()
    };
    let key = Some("UNIQUE (id, company_id)".to_string());
    assert_eq!(accounts_key(&pool).await, key);
    for round in 0..2 {
        migrator.undo(&pool, before(S1A_MIGRATION)).await.unwrap();
        assert_eq!(
            accounts_key(&pool).await,
            key,
            "round {round}: S1-A's down leaves the key"
        );
        migrator
            .undo(&pool, before(ACCOUNTS_KEY_MIGRATION))
            .await
            .unwrap();
        assert_eq!(
            accounts_key(&pool).await,
            None,
            "round {round}: the key's own down drops it"
        );
        migrator.run(&pool).await.unwrap();
        assert_eq!(accounts_key(&pool).await, key, "round {round}");
    }
}

const KEY_UP: &str =
    include_str!("../../../migrations/20261110140000_add_accounts_id_company_key.up.sql");
const CREDITS_UP: &str =
    include_str!("fixtures/train_a/20261110150000_add_customer_credits.up.sql");
const CREDITS_DOWN: &str =
    include_str!("fixtures/train_a/20261110150000_add_customer_credits.down.sql");

async fn raw(pool: &PgPool, sql: &'static str) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
}

/// build/be-71-a-accounts-key's customer-credit migration (a fixture copy, not in `migrate!()`)
/// sits between the key's migration and S1-A in version order and holds foreign keys on the key.
#[sqlx::test(migrations = false)]
async fn with_the_credit_migration_present_the_key_stays_until_its_own_down_and_s1a_applies(
    pool: PgPool,
) {
    migrate(&pool).await;
    let migrator = sqlx::migrate!();
    let before = |version: i64| {
        migrator
            .migrations
            .iter()
            .map(|migration| migration.version)
            .filter(|v| *v < version)
            .max()
            .unwrap()
    };
    let key = Some("UNIQUE (id, company_id)".to_string());
    migrator
        .undo(&pool, before(ACCOUNTS_KEY_MIGRATION))
        .await
        .unwrap();
    assert_eq!(accounts_key(&pool).await, None);
    // Version order: 140000 (key), 150000 (credits), then the rest of the history, S1-A included.
    raw(&pool, KEY_UP).await;
    raw(&pool, CREDITS_UP).await;
    migrator.run(&pool).await.unwrap();
    assert_eq!(accounts_key(&pool).await, key);

    migrator.undo(&pool, before(S1A_MIGRATION)).await.unwrap();
    assert_eq!(accounts_key(&pool).await, key, "S1-A's down leaves the key");
    assert!(
        migrator
            .undo(&pool, before(ACCOUNTS_KEY_MIGRATION))
            .await
            .is_err(),
        "the key's down refuses while the credit foreign keys depend on it"
    );
    assert_eq!(accounts_key(&pool).await, key);

    raw(&pool, CREDITS_DOWN).await;
    assert_eq!(
        accounts_key(&pool).await,
        key,
        "the credits' down leaves it too"
    );
    migrator
        .undo(&pool, before(ACCOUNTS_KEY_MIGRATION))
        .await
        .unwrap();
    assert_eq!(accounts_key(&pool).await, None);
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_is_left_out_of_every_list_and_cannot_be_offered_again(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let link = pg.link().await.unwrap();
    let card = pg.account(pg.farm, "Cartão SCVC").await;
    let cash = pg.account(pg.farm, "Caixa").await;
    pg.offer(link.id, card.id()).await.unwrap();
    pg.offer(link.id, cash.id()).await.unwrap();

    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(card.id())
        .execute(&pool)
        .await
        .unwrap();

    let offered = ListOfferedAccountsUseCase::new(pg.sharing.clone())
        .handle(&pg.owner_in(pg.grain))
        .await
        .unwrap();
    assert_eq!(
        offered
            .iter()
            .map(|o| o.account_name.as_str())
            .collect::<Vec<_>>(),
        ["Caixa"]
    );
    let lists = ListSharingLinksUseCase::new(pg.sharing.clone());
    let grain_view = lists.handle(&pg.owner_in(pg.grain)).await.unwrap();
    assert_eq!(grain_view[0].offered_to_us.len(), 1);
    assert_eq!(grain_view[0].offered_to_us[0].account_id, cash.id());
    let farm_view = lists.handle(&pg.owner_in(pg.farm)).await.unwrap();
    assert_eq!(farm_view[0].offered_by_us.len(), 1);
    assert_eq!(farm_view[0].offered_by_us[0].account_id, cash.id());
    assert!(matches!(
        pg.offer(link.id, card.id()).await,
        Err(UseCaseError::NotFound(_))
    ));

    RemoveAccountOfferUseCase::new(pg.sharing.clone())
        .handle(
            &pg.owner_in(pg.farm),
            RemoveAccountOfferRequest {
                link_id: link.id,
                account_id: card.id(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        pg.count("SELECT count(*) FROM finance.account_offers WHERE withdrawn_at IS NULL")
            .await,
        1
    );
}

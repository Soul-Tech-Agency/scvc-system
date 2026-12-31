use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox, sacks};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::sale::{Sale, SaleDraft};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::export::export_company;
use crate::infra::database::queries::find_sales;

const BUYERS_VERSION: i64 = 20261103230000;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self::joined(pool)
    }

    fn joined(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        }
    }

    fn changes(&self, id: Uuid) -> Changes {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "contract",
            id,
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

    async fn contract(&self, buyers: &[Uuid]) -> Contract {
        let mut contract = Contract::new(
            self.kit.company_id,
            ContractTerms {
                kind: ContractKind::Sale,
                partner_id: self.kit.buyer,
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
                quantity: Some(sacks(1_000)),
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
        contract.set_additional_buyers(buyers.to_vec()).unwrap();
        let mut changes = self.changes(contract.id());
        changes.contracts.push(Stored::New(contract.clone()));
        self.save(changes).await;
        self.find(contract.id()).await
    }

    async fn find(&self, id: Uuid) -> Contract {
        self.repositories
            .contracts
            .find(self.kit.company_id, id)
            .await
            .unwrap()
            .unwrap()
    }

    async fn change(&self, mut contract: Contract, buyers: &[Uuid]) -> Contract {
        contract.set_additional_buyers(buyers.to_vec()).unwrap();
        let mut changes = self.changes(contract.id());
        changes.contracts.push(Stored::Changed(contract.clone()));
        self.save(changes).await;
        self.find(contract.id()).await
    }

    async fn sale(&self, buyer_id: Uuid) -> Sale {
        let sale = Sale::new(SaleDraft {
            company_id: self.kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: shared_kernel::value_objects::MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(buyer_id),
            product_id: self.kit.soybean.id,
            quantity: sacks(100),
            occurred_at: crate::application::usecases::fixtures::moment("2026-03-20T15:00:00Z"),
            harvest_id: Some(self.kit.harvest.id),
        })
        .unwrap();
        let mut changes = self.changes(sale.id());
        changes.sales.push(Stored::New(sale.clone()));
        self.save(changes).await;
        sale
    }

    async fn allocate(&self, sale: &Sale, contract: &Contract) {
        UpdateSaleUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap();
    }

    async fn rows(&self, contract_id: Uuid) -> Vec<(Uuid, Uuid, DateTime<Utc>)> {
        sqlx::query_as(
            "SELECT partner_id, company_id, added_at FROM finance.contract_buyers
             WHERE contract_id = $1 ORDER BY partner_id",
        )
        .bind(contract_id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn listed(&self, partner_id: Uuid) -> Vec<Uuid> {
        self.repositories
            .contracts
            .list(
                self.kit.company_id,
                &ContractFilter {
                    partner_id: Some(partner_id),
                    ..ContractFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
            .iter()
            .map(Contract::id)
            .collect()
    }
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

#[sqlx::test(migrations = false)]
async fn the_buyers_are_saved_with_the_contract_and_replaced_by_difference(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (supplier, carrier, producer) = (pg.kit.supplier, pg.kit.carrier, pg.kit.producer);

    let contract = pg.contract(&[supplier, carrier]).await;

    assert_eq!(
        contract.additional_buyer_ids(),
        sorted(vec![supplier, carrier]).as_slice()
    );
    let first = pg.rows(contract.id()).await;
    assert_eq!(first.len(), 2);
    assert!(first.iter().all(|row| row.1 == pg.kit.company_id));
    let kept_added_at = first.iter().find(|row| row.0 == supplier).unwrap().2;

    let changed = pg.change(contract, &[supplier, producer]).await;

    assert_eq!(
        changed.additional_buyer_ids(),
        sorted(vec![supplier, producer]).as_slice()
    );
    assert_eq!(changed.version(), 1);
    let second = pg.rows(changed.id()).await;
    assert_eq!(
        second.iter().map(|row| row.0).collect::<Vec<_>>(),
        sorted(vec![supplier, producer])
    );
    assert_eq!(
        second.iter().find(|row| row.0 == supplier).unwrap().2,
        kept_added_at
    );

    let cleared = pg.change(changed, &[]).await;
    assert!(cleared.additional_buyer_ids().is_empty());
    assert!(pg.rows(cleared.id()).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_stale_contract_saves_no_buyers(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[]).await;
    let stale = contract.clone();
    pg.change(contract, &[pg.kit.supplier]).await;

    let mut late = stale;
    late.set_additional_buyers(vec![pg.kit.carrier]).unwrap();
    let mut changes = pg.changes(late.id());
    changes.contracts.push(Stored::Changed(late.clone()));

    assert!(matches!(
        pg.repositories.unit_of_work.commit(changes).await,
        Err(RepositoryError::Conflict(_))
    ));
    assert_eq!(
        pg.rows(late.id())
            .await
            .iter()
            .map(|row| row.0)
            .collect::<Vec<_>>(),
        vec![pg.kit.supplier]
    );
}

#[sqlx::test(migrations = false)]
async fn removing_a_buyer_read_before_its_sale_was_allocated_conflicts(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier]).await;
    let read_before = pg.find(contract.id()).await;
    let sale = pg.sale(pg.kit.supplier).await;
    pg.allocate(&sale, &contract).await;

    let mut late = read_before;
    late.set_additional_buyers(Vec::new()).unwrap();
    let mut changes = pg.changes(late.id());
    changes.contracts.push(Stored::Changed(late.clone()));

    assert!(matches!(
        pg.repositories.unit_of_work.commit(changes).await,
        Err(RepositoryError::Conflict(_))
    ));
    assert_eq!(
        pg.rows(late.id())
            .await
            .iter()
            .map(|row| row.0)
            .collect::<Vec<_>>(),
        vec![pg.kit.supplier]
    );
}

#[sqlx::test(migrations = false)]
async fn the_partner_filter_finds_a_contract_by_any_buyer_only_in_its_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier]).await;
    let other = pg.contract(&[]).await;
    let elsewhere = Pg::joined(&pool);
    let theirs = Contract::new(
        elsewhere.kit.company_id,
        ContractTerms {
            kind: ContractKind::Sale,
            partner_id: elsewhere.kit.buyer,
            product_id: elsewhere.kit.soybean.id,
            harvest_id: elsewhere.kit.harvest.id,
            quantity: Some(sacks(10)),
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
    );
    let mut theirs = theirs.unwrap();
    theirs.set_additional_buyers(vec![pg.kit.supplier]).unwrap();
    let mut changes = elsewhere.changes(theirs.id());
    changes.contracts.push(Stored::New(theirs.clone()));
    elsewhere.save(changes).await;

    assert_eq!(pg.listed(pg.kit.supplier).await, vec![contract.id()]);
    let mut by_principal = pg.listed(pg.kit.buyer).await;
    by_principal.sort();
    assert_eq!(by_principal, sorted(vec![contract.id(), other.id()]));
    assert!(pg.listed(pg.kit.carrier).await.is_empty());
    assert!(
        pg.repositories
            .contracts
            .find(pg.kit.company_id, theirs.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn the_totals_count_a_contract_whole_under_any_of_its_buyers(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier]).await;
    let sale = pg.sale(pg.kit.supplier).await;
    pg.allocate(&sale, &contract).await;

    for partner_id in [pg.kit.buyer, pg.kit.supplier] {
        let groups = pg
            .repositories
            .contracts
            .aggregate(
                pg.kit.company_id,
                &ContractFilter {
                    partner_id: Some(partner_id),
                    ..ContractFilter::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].contracted.quantity, sacks(1_000));
        assert_eq!(groups[0].to_move.quantity, sacks(900));
    }
    let none = pg
        .repositories
        .contracts
        .aggregate(
            pg.kit.company_id,
            &ContractFilter {
                partner_id: Some(pg.kit.carrier),
                ..ContractFilter::default()
            },
        )
        .await
        .unwrap();
    assert!(none.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_buyers_of_the_sales_of_a_contract_leave_out_canceled_ones(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier, pg.kit.carrier]).await;
    let of_supplier = pg.sale(pg.kit.supplier).await;
    let of_carrier = pg.sale(pg.kit.carrier).await;
    pg.allocate(&of_supplier, &contract).await;
    pg.allocate(&of_carrier, &contract).await;
    sqlx::query("UPDATE finance.sales SET status = 'canceled' WHERE id = $1")
        .bind(of_carrier.id())
        .execute(&pool)
        .await
        .unwrap();

    let buyers = pg
        .repositories
        .contracts
        .sale_buyers(pg.kit.company_id, contract.id())
        .await
        .unwrap();

    assert_eq!(buyers, vec![pg.kit.supplier]);
    assert!(
        pg.repositories
            .contracts
            .sale_buyers(Uuid::now_v7(), contract.id())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn a_sale_answers_its_contracts_buyers_principal_first(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier, pg.kit.carrier]).await;
    let allocated = pg.sale(pg.kit.carrier).await;
    pg.allocate(&allocated, &contract).await;
    let loose = pg.sale(pg.kit.buyer).await;

    let found = find_sales(&pool, pg.kit.company_id, &[allocated.id(), loose.id()])
        .await
        .unwrap();

    let allocated = found.iter().find(|sale| sale.id == allocated.id()).unwrap();
    assert_eq!(allocated.contract_buyer_ids[0], pg.kit.buyer);
    assert_eq!(
        sorted(allocated.contract_buyer_ids[1..].to_vec()),
        sorted(vec![pg.kit.supplier, pg.kit.carrier])
    );
    let loose = found.iter().find(|sale| sale.id == loose.id()).unwrap();
    assert!(loose.contract_buyer_ids.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_buyers_are_exported_counted_and_purged_with_the_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier]).await;

    let files = export_company(&pool, pg.kit.company_id).await.unwrap();
    let file = files
        .iter()
        .find(|entry| entry.path() == "financeiro/compradores_dos_contratos.csv")
        .unwrap();
    let text = String::from_utf8_lossy(file.bytes()).to_string();
    assert!(text.contains("Id do contrato;Id do comprador;Adicionado em"));
    assert!(text.contains(&format!("{};{};", contract.id(), pg.kit.supplier)));

    let data = PgCompanyDataRepository::new(pool.clone());
    assert_eq!(
        data.count(pg.kit.company_id).await.unwrap().contract_buyers,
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
    assert_eq!(purged.data.unwrap().contract_buyers, 1);
    assert!(pg.rows(contract.id()).await.is_empty());
    assert_eq!(
        data.count(pg.kit.company_id).await.unwrap().contract_buyers,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn the_table_refuses_a_repeated_buyer_and_an_unknown_contract(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier]).await;

    let repeated = sqlx::query(
        "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
         VALUES ($1, $2, $3, now())",
    )
    .bind(contract.id())
    .bind(pg.kit.supplier)
    .bind(pg.kit.company_id)
    .execute(&pool)
    .await;
    let orphan = sqlx::query(
        "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
         VALUES ($1, $2, $3, now())",
    )
    .bind(Uuid::now_v7())
    .bind(pg.kit.carrier)
    .bind(pg.kit.company_id)
    .execute(&pool)
    .await;

    assert!(repeated.is_err());
    assert!(orphan.is_err());
}

#[sqlx::test(migrations = false)]
async fn who_left_is_kept_once_and_who_came_back_is_not_one_of_them(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (first, second) = (pg.kit.supplier, pg.kit.carrier);
    let mut contract = pg.contract(&[first, second]).await;

    for (buyers, left) in [
        (vec![], Some(vec![first, second])),
        (vec![first], Some(vec![second])),
        (vec![], Some(vec![first, second])),
        (vec![second, first], None),
    ] {
        contract = pg.change(contract, &buyers).await;
        let kept: Option<Vec<Uuid>> =
            sqlx::query_scalar("SELECT former_partner_ids FROM finance.contracts WHERE id = $1")
                .bind(contract.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let sorted = |ids: Option<Vec<Uuid>>| {
            ids.map(|mut ids| {
                ids.sort();
                ids
            })
        };
        assert_eq!(sorted(kept), sorted(left));
    }

    sqlx::query("UPDATE finance.contracts SET former_partner_ids = ARRAY[$1, $2, $2]::uuid[]")
        .bind(pg.kit.buyer)
        .bind(pg.kit.broker)
        .execute(&pool)
        .await
        .unwrap();
    pg.change(contract, &[first, second]).await;
    let kept: Vec<Uuid> =
        sqlx::query_scalar("SELECT unnest(former_partner_ids) FROM finance.contracts")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(kept, [pg.kit.broker]);
}

#[sqlx::test(migrations = false)]
async fn the_buyers_down_file_refuses_while_a_buyer_exists(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[pg.kit.supplier]).await;

    let refused = sqlx::migrate!().undo(&pool, BUYERS_VERSION - 1).await;

    assert!(refused.is_err());
    assert_eq!(pg.rows(contract.id()).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_buyers_migration_goes_down_and_up_and_keeps_the_contracts(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(&[]).await;
    sqlx::migrate!()
        .undo(&pool, BUYERS_VERSION - 1)
        .await
        .unwrap();
    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('finance.contract_buyers')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(table, None);
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.contracts WHERE id = $1")
        .bind(contract.id())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);

    crate::migrate(&pool).await.unwrap();
    let back = pg.find(contract.id()).await;
    assert!(back.additional_buyer_ids().is_empty());
}

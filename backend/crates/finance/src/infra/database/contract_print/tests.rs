use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;

use super::*;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::infra::database::repositories as pg_repositories;
use crate::infra::database::testing::migrate;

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

    async fn save(&self, id: Uuid, fill: impl FnOnce(&mut Changes)) {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "contract",
            id,
        ));
        fill(&mut changes);
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
    }

    fn draft(&self, kind: ContractKind, pricing: Pricing, partner_id: Uuid) -> Contract {
        Contract::new(
            self.kit.company_id,
            ContractTerms {
                kind,
                partner_id,
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
                quantity: sacks(1_000),
                pricing,
                premium: None,
                payment_modality: PaymentModality::Term,
                payment_term_days: Some(30),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: Some("Entrega no armazém"),
            },
        )
        .unwrap()
    }

    async fn contract(
        &self,
        kind: ContractKind,
        number: Option<&str>,
        partner_id: Uuid,
    ) -> Contract {
        let mut contract = self.draft(kind, Pricing::Fixed(12_100), partner_id);
        if let Some(number) = number {
            contract.set_number(ContractNumber::new(number).unwrap());
        }
        let stored = contract.clone();
        self.save(contract.id(), |changes| {
            changes.contracts.push(Stored::New(stored))
        })
        .await;
        contract
    }

    async fn find(&self, id: Uuid) -> Option<ContractForPrint> {
        find_contract_for_print(&self.pool, self.kit.company_id, id)
            .await
            .unwrap()
    }

    async fn search(
        &self,
        kind: ContractPrintKind,
        term: Option<&str>,
        partner_ids: &[Uuid],
    ) -> Page<ContractPrintPick> {
        search_contracts_for_print(
            &self.pool,
            self.kit.company_id,
            kind,
            term,
            partner_ids,
            &PageRequest::new(Some(1), Some(20)).unwrap(),
        )
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_contract_for_print_carries_its_terms_and_its_value_by_finance_s_rule(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg
        .contract(ContractKind::Purchase, Some("CP-7"), pg.kit.producer)
        .await;

    let found = pg.find(contract.id()).await.unwrap();

    assert_eq!(found.kind, ContractPrintKind::Purchase);
    assert_eq!(found.number.as_deref(), Some("CP-7"));
    assert_eq!(found.partner_id, pg.kit.producer);
    assert_eq!(found.product_id, pg.kit.soybean.id);
    assert_eq!(found.harvest_id, pg.kit.harvest.id);
    assert_eq!(found.quantity_grams, sacks(1_000));
    assert_eq!(
        found.pricing,
        ContractPrintPricing::Fixed {
            price_per_sack: 12_100
        }
    );
    assert_eq!(
        found.total_value,
        Some(value_of(sacks(1_000), 12_100).unwrap())
    );
    assert_eq!(found.payment_modality, ContractPrintModality::Term);
    assert_eq!(found.payment_term_days, Some(30));
    assert_eq!(found.delivery_until, date("2026-06-30"));
    assert_eq!(found.notes.as_deref(), Some("Entrega no armazém"));
    assert_eq!(found.brokerage, None);
    assert!(!found.closed && !found.removed);
}

#[sqlx::test(migrations = false)]
async fn a_contract_to_be_fixed_has_no_total_value(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.draft(ContractKind::Sale, Pricing::ToBeFixed, pg.kit.buyer);
    let stored = contract.clone();
    pg.save(contract.id(), |changes| {
        changes.contracts.push(Stored::New(stored))
    })
    .await;

    let found = pg.find(contract.id()).await.unwrap();

    assert_eq!(found.pricing, ContractPrintPricing::ToBeFixed);
    assert_eq!(found.total_value, None);
    assert_eq!(found.kind, ContractPrintKind::Sale);
}

#[sqlx::test(migrations = false)]
async fn a_removed_or_closed_contract_comes_back_marked_and_another_company_s_is_none(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let mut removed = pg
        .contract(ContractKind::Purchase, None, pg.kit.producer)
        .await;
    removed.remove();
    let mut closed = pg
        .contract(ContractKind::Purchase, None, pg.kit.producer)
        .await;
    closed.close();
    let (r, c) = (removed.clone(), closed.clone());
    pg.save(removed.id(), |changes| {
        changes.contracts.push(Stored::Changed(r));
        changes.contracts.push(Stored::Changed(c));
    })
    .await;

    assert!(pg.find(removed.id()).await.unwrap().removed);
    assert!(pg.find(closed.id()).await.unwrap().closed);
    assert_eq!(
        find_contract_for_print(&pool, Uuid::now_v7(), closed.id())
            .await
            .unwrap(),
        None
    );
    assert_eq!(pg.find(Uuid::now_v7()).await, None);
}

#[sqlx::test(migrations = false)]
async fn only_the_current_brokerage_is_printed_with_its_broker(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg
        .contract(ContractKind::Purchase, None, pg.kit.producer)
        .await;
    let mut ended = Brokerage::new(
        pg.kit.company_id,
        contract.id(),
        BrokerageTerms {
            broker_id: Uuid::now_v7(),
            rate: CommissionRate::Fixed(5_000),
            due_on: None,
        },
    );
    ended.end();
    let broker_id = Uuid::now_v7();
    let current = Brokerage::new(
        pg.kit.company_id,
        contract.id(),
        BrokerageTerms {
            broker_id,
            rate: CommissionRate::Percentage(150),
            due_on: None,
        },
    );
    pg.save(contract.id(), |changes| {
        changes.brokerages.push(Stored::New(ended));
        changes.brokerages.push(Stored::New(current));
    })
    .await;

    let found = pg.find(contract.id()).await.unwrap();

    assert_eq!(
        found.brokerage,
        Some(ContractPrintBrokerage {
            broker_id,
            commission: ContractPrintCommission::Percentage { hundredths: 150 },
        })
    );
}

#[sqlx::test(migrations = false)]
async fn the_search_lists_the_kind_s_live_contracts_newest_first(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg
        .contract(ContractKind::Purchase, Some("A-1"), pg.kit.producer)
        .await;
    let second = pg
        .contract(ContractKind::Purchase, Some("A-2"), pg.kit.producer)
        .await;
    pg.contract(ContractKind::Sale, Some("V-1"), pg.kit.buyer)
        .await;
    let mut gone = pg
        .contract(ContractKind::Purchase, Some("A-3"), pg.kit.producer)
        .await;
    gone.remove();
    let g = gone.clone();
    pg.save(gone.id(), |changes| {
        changes.contracts.push(Stored::Changed(g))
    })
    .await;

    let page = pg.search(ContractPrintKind::Purchase, None, &[]).await;

    let ids: Vec<Uuid> = page.items.iter().map(|pick| pick.id).collect();
    assert_eq!(ids, [second.id(), first.id()]);
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].number.as_deref(), Some("A-2"));
    assert_eq!(page.items[0].quantity_grams, sacks(1_000));
    let other = search_contracts_for_print(
        &pool,
        Uuid::now_v7(),
        ContractPrintKind::Purchase,
        None,
        &[],
        &PageRequest::new(Some(1), Some(20)).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(other.total, 0);
}

#[sqlx::test(migrations = false)]
async fn the_search_matches_the_number_or_the_partners_and_escapes_like_characters(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let percent = pg
        .contract(ContractKind::Purchase, Some("10%-A"), pg.kit.producer)
        .await;
    let underscore = pg
        .contract(ContractKind::Purchase, Some("X_1"), pg.kit.producer)
        .await;
    let backslash = pg
        .contract(ContractKind::Purchase, Some("B\\2"), pg.kit.producer)
        .await;
    let plain = pg
        .contract(ContractKind::Purchase, Some("XY1"), pg.kit.producer)
        .await;
    let other_partner = Uuid::now_v7();
    let by_partner = pg
        .contract(ContractKind::Purchase, Some("Z-9"), other_partner)
        .await;

    let ids = |page: Page<ContractPrintPick>| -> Vec<Uuid> {
        page.items.iter().map(|pick| pick.id).collect()
    };
    assert_eq!(
        ids(pg.search(ContractPrintKind::Purchase, Some("%"), &[]).await),
        [percent.id()]
    );
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, Some("x_"), &[])
            .await),
        [underscore.id()]
    );
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, Some("\\"), &[])
            .await),
        [backslash.id()]
    );
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, Some("xy"), &[other_partner])
            .await),
        [by_partner.id(), plain.id()]
    );
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, Some("  "), &[])
            .await)
        .len(),
        5
    );
}

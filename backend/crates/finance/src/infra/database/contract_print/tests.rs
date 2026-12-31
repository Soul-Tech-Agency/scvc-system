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
                quantity: Some(sacks(1_000)),
                agreed_value: None,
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
    assert_eq!(found.quantity_grams, Some(sacks(1_000)));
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
            on_net: false,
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
            on_net: false,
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
    assert_eq!(page.items[0].quantity_grams, Some(sacks(1_000)));
    assert_eq!(page.items[0].agreed_value, None);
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

async fn add_brokerage(pg: &Pg, contract: Uuid, rate: CommissionRate) -> Uuid {
    let broker_id = Uuid::now_v7();
    let brokerage = Brokerage::new(
        pg.kit.company_id,
        contract,
        BrokerageTerms {
            broker_id,
            rate,
            due_on: None,
            on_net: false,
        },
    );
    pg.save(contract, |changes| {
        changes.brokerages.push(Stored::New(brokerage))
    })
    .await;
    broker_id
}

#[sqlx::test(migrations = false)]
async fn each_commission_variant_is_printed_with_its_own_unit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    for (rate, expected) in [
        (
            CommissionRate::PerSack(10),
            ContractPrintCommission::PerSack { cents: 10 },
        ),
        (
            CommissionRate::Fixed(50_000),
            ContractPrintCommission::Fixed { cents: 50_000 },
        ),
        (
            CommissionRate::Percentage(50),
            ContractPrintCommission::Percentage { hundredths: 50 },
        ),
        (
            CommissionRate::Percentage(1),
            ContractPrintCommission::Percentage { hundredths: 1 },
        ),
    ] {
        let contract = pg
            .contract(ContractKind::Purchase, None, pg.kit.producer)
            .await;
        let broker = add_brokerage(&pg, contract.id(), rate).await;
        let found = pg.find(contract.id()).await.unwrap();
        assert_eq!(
            found.brokerage,
            Some(ContractPrintBrokerage {
                broker_id: broker,
                commission: expected
            }),
            "{rate:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_contract_whose_brokerage_ended_prints_no_broker(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(ContractKind::Sale, None, pg.kit.buyer).await;
    let mut ended = Brokerage::new(
        pg.kit.company_id,
        contract.id(),
        BrokerageTerms {
            broker_id: Uuid::now_v7(),
            rate: CommissionRate::Fixed(1_000),
            due_on: None,
            on_net: false,
        },
    );
    ended.end();
    pg.save(contract.id(), |changes| {
        changes.brokerages.push(Stored::New(ended))
    })
    .await;
    assert_eq!(pg.find(contract.id()).await.unwrap().brokerage, None);
}

#[sqlx::test(migrations = false)]
async fn the_total_is_finance_s_value_rule_half_up_at_the_cent(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    for (grams, price) in [
        (sacks(1_000), 12_000_i64),
        (sacks(1) + 1, 9_999),
        (30_001, 1),
        (30_000, 1),
        (29_999, 1),
        (1_234_567, 12_345),
    ] {
        let contract = Contract::new(
            pg.kit.company_id,
            ContractTerms {
                kind: ContractKind::Purchase,
                partner_id: pg.kit.producer,
                product_id: pg.kit.soybean.id,
                harvest_id: pg.kit.harvest.id,
                quantity: Some(grams),
                agreed_value: None,
                pricing: Pricing::Fixed(price),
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
        let stored = contract.clone();
        pg.save(contract.id(), |changes| {
            changes.contracts.push(Stored::New(stored))
        })
        .await;
        let found = pg.find(contract.id()).await.unwrap();
        let expected = (i128::from(grams) * i128::from(price) + 30_000) / 60_000;
        assert_eq!(
            found.total_value,
            Some(i64::try_from(expected).unwrap()),
            "{grams} g at {price}"
        );
        assert_eq!(found.quantity_grams, Some(grams));
    }
}

#[sqlx::test(migrations = false)]
async fn the_premium_the_payment_variants_and_the_dates_are_carried(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let terms = |modality, days, due| ContractTerms {
        kind: ContractKind::Purchase,
        partner_id: pg.kit.producer,
        product_id: pg.kit.soybean.id,
        harvest_id: pg.kit.harvest.id,
        quantity: Some(sacks(10)),
        agreed_value: None,
        pricing: Pricing::ToBeFixed,
        premium: Some(200),
        payment_modality: modality,
        payment_term_days: days,
        payment_due_on: due,
        delivery_from: date("2026-02-01"),
        delivery_until: date("2026-03-31"),
        notes: None,
    };
    for (modality, days, due, expected) in [
        (
            PaymentModality::Term,
            Some(30),
            None,
            ContractPrintModality::Term,
        ),
        (
            PaymentModality::Term,
            None,
            Some(date("2027-03-15")),
            ContractPrintModality::Term,
        ),
        (
            PaymentModality::OnFixation,
            Some(5),
            None,
            ContractPrintModality::OnFixation,
        ),
        (
            PaymentModality::OnDelivery,
            None,
            None,
            ContractPrintModality::OnDelivery,
        ),
    ] {
        let contract = Contract::new(pg.kit.company_id, terms(modality, days, due)).unwrap();
        let stored = contract.clone();
        pg.save(contract.id(), |changes| {
            changes.contracts.push(Stored::New(stored))
        })
        .await;
        let found = pg.find(contract.id()).await.unwrap();
        assert_eq!(found.payment_modality, expected);
        assert_eq!(found.payment_term_days, days.map(|days| days as u32));
        assert_eq!(found.payment_due_on, due);
        assert_eq!(found.premium_per_sack, Some(200));
        assert_eq!(found.delivery_from, date("2026-02-01"));
        assert_eq!(found.total_value, None);
    }
}

#[sqlx::test(migrations = false)]
async fn the_search_pages_and_counts_across_pages_newest_first(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut created = Vec::new();
    for index in 0..5 {
        created.push(
            pg.contract(
                ContractKind::Purchase,
                Some(&format!("P-{index}")),
                pg.kit.producer,
            )
            .await
            .id(),
        );
    }
    created.reverse();
    let page = |number: u32, per_page: u32| {
        let pool = pool.clone();
        let company = pg.kit.company_id;
        async move {
            search_contracts_for_print(
                &pool,
                company,
                ContractPrintKind::Purchase,
                None,
                &[],
                &PageRequest::new(Some(number), Some(per_page)).unwrap(),
            )
            .await
            .unwrap()
        }
    };
    let first = page(1, 2).await;
    let second = page(2, 2).await;
    let third = page(3, 2).await;
    let beyond = page(4, 2).await;
    let ids = |page: &Page<ContractPrintPick>| -> Vec<Uuid> {
        page.items.iter().map(|pick| pick.id).collect()
    };
    assert_eq!(ids(&first), created[0..2]);
    assert_eq!(ids(&second), created[2..4]);
    assert_eq!(ids(&third), created[4..5]);
    assert!(beyond.items.is_empty());
    for page in [&first, &second, &third, &beyond] {
        assert_eq!(page.total, 5, "the count ignores the page");
    }
}

#[sqlx::test(migrations = false)]
async fn the_number_term_is_case_insensitive_trimmed_and_the_kind_filter_applies(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let purchase = pg
        .contract(ContractKind::Purchase, Some("CP-Soja-7"), pg.kit.producer)
        .await;
    pg.contract(ContractKind::Sale, Some("CP-Soja-8"), pg.kit.buyer)
        .await;
    let ids = |page: Page<ContractPrintPick>| -> Vec<Uuid> {
        page.items.iter().map(|pick| pick.id).collect()
    };
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, Some("  cp-SOJA "), &[])
            .await),
        [purchase.id()]
    );
    assert_eq!(
        pg.search(ContractPrintKind::Sale, Some("cp-soja-7"), &[])
            .await
            .total,
        0,
        "a purchase number is not a sale"
    );
    assert_eq!(
        pg.search(ContractPrintKind::Purchase, Some("nada"), &[])
            .await
            .total,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn the_like_characters_are_literal_even_together_and_next_to_each_other(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let tricky = pg
        .contract(ContractKind::Purchase, Some("A\\%_B"), pg.kit.producer)
        .await;
    let decoy = pg
        .contract(ContractKind::Purchase, Some("AxyzB"), pg.kit.producer)
        .await;
    let ids = |page: Page<ContractPrintPick>| -> Vec<Uuid> {
        page.items.iter().map(|pick| pick.id).collect()
    };
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, Some("A\\%_B"), &[])
            .await),
        [tricky.id()]
    );
    for wildcard in ["A%B", "A_B", "%", "_", "A_%"] {
        let found = ids(pg
            .search(ContractPrintKind::Purchase, Some(wildcard), &[])
            .await);
        assert!(!found.contains(&decoy.id()), "{wildcard:?} matched a decoy");
    }
    assert_eq!(
        ids(pg.search(ContractPrintKind::Purchase, Some("_"), &[]).await),
        [tricky.id()]
    );
}

#[sqlx::test(migrations = false)]
async fn partner_ids_alone_or_with_a_term_are_an_or_and_stay_inside_the_company_and_the_kind(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let partner_a = Uuid::now_v7();
    let partner_b = Uuid::now_v7();
    let by_a = pg
        .contract(ContractKind::Purchase, Some("N-1"), partner_a)
        .await;
    let by_b = pg
        .contract(ContractKind::Purchase, Some("N-2"), partner_b)
        .await;
    let by_term = pg
        .contract(ContractKind::Purchase, Some("ZZ-9"), pg.kit.producer)
        .await;
    let sale_of_a = pg
        .contract(ContractKind::Sale, Some("N-3"), partner_a)
        .await;
    let mut removed = pg
        .contract(ContractKind::Purchase, Some("N-4"), partner_a)
        .await;
    removed.remove();
    let r = removed.clone();
    pg.save(removed.id(), |changes| {
        changes.contracts.push(Stored::Changed(r))
    })
    .await;
    let ids = |page: Page<ContractPrintPick>| -> std::collections::BTreeSet<Uuid> {
        page.items.iter().map(|pick| pick.id).collect()
    };
    let set = |values: &[Uuid]| {
        values
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
    };

    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, None, &[partner_a])
            .await),
        set(&[by_a.id()])
    );
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, None, &[partner_a, partner_b])
            .await),
        set(&[by_a.id(), by_b.id()])
    );
    assert_eq!(
        ids(pg
            .search(ContractPrintKind::Purchase, Some("zz"), &[partner_b])
            .await),
        set(&[by_term.id(), by_b.id()]),
        "term OR partner"
    );
    assert_eq!(
        ids(pg.search(ContractPrintKind::Sale, None, &[partner_a]).await),
        set(&[sale_of_a.id()])
    );
    assert_eq!(
        pg.search(ContractPrintKind::Purchase, None, &[Uuid::now_v7()])
            .await
            .total,
        0,
        "partners with no contract and no term match nothing, not everything"
    );
    let foreign = search_contracts_for_print(
        &pool,
        Uuid::now_v7(),
        ContractPrintKind::Purchase,
        Some("N"),
        &[partner_a, partner_b],
        &PageRequest::new(Some(1), Some(20)).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(foreign.total, 0, "another company sees none of them");
}

#[sqlx::test(migrations = false)]
async fn a_closed_contract_is_listed_marked_closed(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut closed = pg
        .contract(ContractKind::Purchase, Some("C-1"), pg.kit.producer)
        .await;
    closed.close();
    let c = closed.clone();
    pg.save(closed.id(), |changes| {
        changes.contracts.push(Stored::Changed(c))
    })
    .await;
    let page = pg.search(ContractPrintKind::Purchase, None, &[]).await;
    assert_eq!(page.total, 1);
    assert!(page.items[0].closed);
}

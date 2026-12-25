use chrono::Days;

use serde_json::{Value, json};

use super::*;
use crate::application::layout_state::layout_state;
use crate::application::ports::product_catalog::ProductMeasure;
use crate::application::repositories::fakes::dashboard_repository::FakeDashboardRepository;
use crate::application::usecases::fixtures::{
    SACK, World, card, harvest, layout, metric, op, product, today,
};

const MERCHANT: CompanyKind = CompanyKind::GrainMerchant;

struct Suggesting {
    world: World,
    repository: Arc<FakeDashboardRepository>,
}

impl Suggesting {
    fn new() -> Self {
        Self {
            world: World::new(),
            repository: Arc::default(),
        }
    }

    async fn suggest(
        &self,
        actor: &Actor,
        kind: CompanyKind,
        version: i32,
    ) -> Result<SuggestDashboardResponse, UseCaseError> {
        self.send(actor, kind, version, false).await
    }

    async fn send(
        &self,
        actor: &Actor,
        kind: CompanyKind,
        version: i32,
        replace: bool,
    ) -> Result<SuggestDashboardResponse, UseCaseError> {
        SuggestDashboardUseCase::new(
            self.repository.clone(),
            Arc::new(self.world.sources.clone()),
        )
        .handle(
            actor,
            SuggestDashboardRequest {
                version,
                replace,
                company_kind: kind,
            },
        )
        .await
    }

    async fn titles(&self, actor: &Actor, kind: CompanyKind) -> Vec<String> {
        let answer = self.suggest(actor, kind, 0).await.unwrap();
        assert!(!answer.truncated);
        titles(&answer)
    }
}

fn titles(answer: &SuggestDashboardResponse) -> Vec<String> {
    let cards = answer.data.layout.cards();
    cards.iter().map(|card| card.title().to_string()).collect()
}

#[tokio::test]
async fn a_merchant_gets_the_list_in_order_without_an_empty_card() {
    let suggesting = Suggesting::new();

    let titles = suggesting.titles(&suggesting.world.owner(), MERCHANT).await;

    assert_eq!(
        titles,
        [
            "Saldo das contas",
            "A receber em aberto",
            "A pagar em aberto",
            "Caixa projetado",
            "Estoque · Milho",
            "Estoque · Soja",
            "Contratos: a entregar · Soja",
            "Contratos: a receber · Soja",
            "Capacidade de recebimento · Soja",
            "Preço médio de compra · Soja",
            "Saldos negativos (quantidade)",
        ]
    );
    let actions = suggesting.repository.actions();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].action, "dashboard.dashboard.suggest");
}

#[tokio::test]
async fn the_stored_formulas_carry_their_parameters() {
    let suggesting = Suggesting::new();
    let world = &suggesting.world;
    suggesting
        .suggest(&world.owner(), MERCHANT, 0)
        .await
        .unwrap();

    let stored = suggesting
        .repository
        .find(world.company_id, world.user_id)
        .await
        .unwrap()
        .unwrap();

    let state = layout_state(stored.layout());
    let formulas: Vec<Value> = state["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["formula"].clone())
        .collect();
    let plain = |id: &str| json!({ "metric": id });
    let current = |id: &str| metric(id, json!({ "product_id": world.soy, "harvest": "current" }));
    let stock = |product_id| world.stock(product_id, json!({ "harvest": "current", "unit": "sc" }));
    let incoming = op(
        "add",
        &[
            plain("finance.account_balance"),
            plain("finance.receivable_open"),
        ],
    );
    assert_eq!(
        formulas,
        [
            plain("finance.account_balance"),
            plain("finance.receivable_open"),
            plain("finance.payable_open"),
            op("sub", &[incoming, plain("finance.payable_open")]),
            stock(world.corn),
            stock(world.soy),
            current("finance.contracts_to_deliver"),
            current("finance.contracts_to_receive"),
            metric(
                "finance.receiving_capacity",
                json!({ "product_id": world.soy }),
            ),
            current("finance.average_purchase_price"),
            plain("inventory.negative_count"),
        ]
    );
}

#[tokio::test]
async fn a_farm_gets_no_contracts_capacity_or_average() {
    let suggesting = Suggesting::new();

    let titles = suggesting
        .titles(&suggesting.world.owner(), CompanyKind::Farm)
        .await;

    assert_eq!(
        titles,
        [
            "Saldo das contas",
            "A receber em aberto",
            "A pagar em aberto",
            "Caixa projetado",
            "Estoque · Milho",
            "Estoque · Soja",
            "Saldos negativos (quantidade)",
        ]
    );
}

#[tokio::test]
async fn only_what_the_member_reads_is_suggested() {
    let suggesting = Suggesting::new();

    let titles = suggesting
        .titles(&suggesting.world.member(&["title:read"]), MERCHANT)
        .await;

    assert_eq!(titles, ["A receber em aberto", "A pagar em aberto"]);
    assert!(suggesting.world.sources.calls().is_empty());
}

#[tokio::test]
async fn nothing_is_stored_when_no_suggestion_applies() {
    let suggesting = Suggesting::new();

    let answer = suggesting
        .suggest(&suggesting.world.member(&[]), MERCHANT, 0)
        .await
        .unwrap();

    assert_eq!(answer.data, StoredLayout::default());
    assert!(suggesting.repository.actions().is_empty());
}

#[tokio::test]
async fn it_stops_at_24_cards_and_says_so() {
    let suggesting = Suggesting::new();
    let world = &suggesting.world;
    world.sources.change(|figures| {
        for index in 0..30 {
            let grain = product(
                &format!("Soja {index:02}"),
                Some("soybean"),
                ProductMeasure::Kilogram,
            );
            figures.stock.insert(
                (Some(world.soy_harvest), StockOwner::Company, grain.id),
                SACK,
            );
            figures.products.push(grain);
        }
    });

    let answer = suggesting
        .suggest(&world.owner(), MERCHANT, 0)
        .await
        .unwrap();

    assert!(answer.truncated);
    assert_eq!(answer.data.layout.cards().len(), 24);
    assert_eq!(titles(&answer)[23], "Estoque · Soja 17");
}

#[tokio::test]
async fn it_stops_before_a_layout_needs_more_than_48_calls() {
    let suggesting = Suggesting::new();
    let world = &suggesting.world;
    world.sources.change(|figures| {
        figures.products.clear();
        for index in 0..20 {
            let crop = format!("crop-{index:02}");
            let grain = product(&crop, Some(&crop), ProductMeasure::Kilogram);
            let mut current = harvest(&crop, &crop, None, 5, 5);
            current.starts_on = today() - Days::new(1);
            figures
                .stock
                .insert((Some(current.id), StockOwner::Company, grain.id), SACK);
            figures.products.push(grain);
            figures.harvests.push(current);
        }
    });

    let answer = suggesting
        .suggest(&world.owner(), MERCHANT, 0)
        .await
        .unwrap();

    assert!(answer.truncated);
    let cards = answer.data.layout.cards();
    assert!((5..24).contains(&cards.len()), "{}", cards.len());
    let products = world.sources.read(|figures| {
        figures
            .products
            .iter()
            .map(|product| (product.id, product.clone()))
            .collect()
    });
    assert!(most_source_calls(&cards, &products) <= MAX_SOURCE_CALLS);
    assert!(world.sources.calls().len() <= MAX_SOURCE_CALLS);
}

#[tokio::test]
async fn a_merchant_with_4_crops_and_4_harvests_of_each_gets_every_suggestion() {
    let suggesting = Suggesting::new();
    let world = &suggesting.world;
    world.sources.change(|figures| {
        figures.products.clear();
        for index in 0..4 {
            let crop = format!("crop-{index}");
            let grain = product(&crop, Some(&crop), ProductMeasure::Kilogram);
            for season in [None, Some("first"), Some("second"), Some("third")] {
                let current = harvest(&crop, &crop, season, 5, 5);
                let key = (current.id, grain.id);
                figures
                    .stock
                    .insert((Some(current.id), StockOwner::Company, grain.id), SACK);
                let contracts = figures.contracts[&(world.soy_harvest, world.soy)];
                let position = figures.positions[&(world.soy_harvest, world.soy)];
                figures.contracts.insert(key, contracts);
                figures.positions.insert(key, position);
                figures.harvests.push(current);
            }
            figures.products.push(grain);
        }
    });

    let reports = world.member(&["contract:read", "finance_report:read"]);
    for (actor, cards) in [(world.owner(), 21), (reports, 12)] {
        let suggesting = Suggesting {
            world: World {
                sources: world.sources.clone(),
                ..World::new()
            },
            repository: Arc::default(),
        };
        let before = world.sources.calls();

        let answer = suggesting.suggest(&actor, MERCHANT, 0).await.unwrap();

        assert!(!answer.truncated);
        assert_eq!(answer.data.layout.cards().len(), cards);
        let calls = world.sources.calls().split_off(before.len());
        for source in ["open_contracts", "positions"] {
            let count = calls.iter().filter(|call| **call == source).count();
            assert_eq!(count, 1, "{source}");
        }
    }
}

#[tokio::test]
async fn a_long_product_name_is_cut_at_60_characters() {
    let suggesting = Suggesting::new();
    suggesting
        .world
        .sources
        .change(|figures| figures.products[0].name = "Soja ".repeat(20));

    let titles = suggesting
        .titles(&suggesting.world.owner(), CompanyKind::Farm)
        .await;

    let long = titles.iter().find(|title| title.ends_with('…')).unwrap();
    assert_eq!(long.chars().count(), 60);
}

#[tokio::test]
async fn a_dashboard_with_cards_or_a_stale_version_is_a_conflict() {
    let suggesting = Suggesting::new();
    let world = &suggesting.world;
    let layout = layout(&[card(serde_json::json!({ "const": "1" }))]);
    let before = layout_state(&layout);
    suggesting
        .repository
        .store(Dashboard::new(world.company_id, world.user_id, layout));

    for (version, expected) in [(1, "dashboard_not_empty"), (0, "conflict")] {
        assert!(matches!(
            suggesting.suggest(&world.owner(), MERCHANT, version).await,
            Err(UseCaseError::Conflict { code, .. }) if code == expected
        ));
    }
    let kept = suggesting
        .repository
        .find(world.company_id, world.user_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(layout_state(kept.layout()), before);
}

#[tokio::test]
async fn a_source_that_fails_stores_nothing() {
    let suggesting = Suggesting::new();
    suggesting.world.sources.change(|figures| {
        figures.failing.insert("stock");
    });

    assert!(matches!(
        suggesting
            .suggest(&suggesting.world.owner(), MERCHANT, 0)
            .await,
        Err(UseCaseError::Repository(_))
    ));
    assert!(suggesting.repository.actions().is_empty());
}

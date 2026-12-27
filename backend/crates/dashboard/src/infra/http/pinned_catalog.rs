//! The whole answer of `GET /dashboard/catalog`, written before the figures by month existed.

use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::data::DashboardCatalogBody;
use crate::application::ports::catalog_options::CategoryOption;
use crate::application::ports::finance_figures::CategoryKind;
use crate::application::usecases::dashboard::catalog::{
    GetDashboardCatalogRequest, GetDashboardCatalogUseCase,
};
use crate::application::usecases::fixtures::World;

const EVERY_PERMISSION: &[&str] = &[
    "account:read",
    "board_price:read",
    "category:read",
    "contract:read",
    "field_cost:read",
    "field_harvest:read",
    "finance_report:read",
    "harvest:read",
    "input_purchase:read",
    "movement:read",
    "payroll:read",
    "payroll_summary:read",
    "product:read",
    "purchase:read",
    "receiving_capacity:read",
    "sale:read",
    "stock_balance:read",
    "ticket:read",
    "title:read",
    "transaction:read",
    "withdrawal:read",
];

/// Kinds, id, name, unit, parameters and what it reads.
const METRICS: &[[&str; 6]] = &[
    [
        "both",
        "finance.account_balance",
        "Saldo das contas",
        "brl",
        "account_id",
        "now month_end",
    ],
    [
        "both",
        "finance.receivable_open",
        "A receber em aberto",
        "brl",
        "due_until",
        "now",
    ],
    [
        "both",
        "finance.payable_open",
        "A pagar em aberto",
        "brl",
        "due_until",
        "now",
    ],
    [
        "both",
        "finance.receivable_overdue",
        "Vencidos a receber",
        "brl",
        "",
        "now",
    ],
    [
        "both",
        "finance.payable_overdue",
        "Vencidos a pagar",
        "brl",
        "",
        "now",
    ],
    [
        "both",
        "finance.cards_owed",
        "Total devido nos cartões",
        "brl",
        "",
        "now",
    ],
    [
        "both",
        "inventory.stock",
        "Estoque",
        "quantity",
        "product_id harvest season owner unit",
        "now month_end",
    ],
    [
        "both",
        "inventory.negative_count",
        "Saldos negativos (quantidade)",
        "count",
        "",
        "now",
    ],
    [
        "both",
        "finance.contracts_to_deliver",
        "Contratos: a entregar",
        "quantity",
        "product_id harvest season",
        "now",
    ],
    [
        "merchant",
        "finance.contracts_to_receive",
        "Contratos: a receber",
        "quantity",
        "product_id harvest season",
        "now",
    ],
    [
        "both",
        "finance.unsigned_contracts",
        "Contratos sem via assinada",
        "count",
        "",
        "now",
    ],
    [
        "merchant",
        "finance.position_bought",
        "Posição da safra: comprado",
        "quantity",
        "product_id harvest season",
        "now",
    ],
    [
        "merchant",
        "finance.position_sold",
        "Posição da safra: vendido",
        "quantity",
        "product_id harvest season",
        "now",
    ],
    [
        "merchant",
        "finance.position_uncovered",
        "Posição da safra: descoberto",
        "quantity",
        "product_id harvest season",
        "now",
    ],
    [
        "merchant",
        "finance.average_purchase_price",
        "Preço médio de compra",
        "brl_per_sc",
        "product_id harvest season",
        "now",
    ],
    [
        "merchant",
        "finance.average_sale_price",
        "Preço médio de venda",
        "brl_per_sc",
        "product_id harvest season",
        "now",
    ],
    [
        "merchant",
        "finance.receiving_capacity",
        "Capacidade de recebimento",
        "brl_or_quantity",
        "product_id",
        "now",
    ],
    [
        "merchant",
        "finance.board_price",
        "Preço da lousa em vigor",
        "brl_per_sc",
        "product_id",
        "now month_end",
    ],
];

/// Kinds, id, shape and options, `!` marking a required one.
const CHARTS: &[[&str; 4]] = &[
    ["both", "money_in_and_out", "columns", "months! account_id"],
    [
        "both",
        "account_balance_by_month",
        "columns",
        "months! account_id",
    ],
    ["both", "open_by_due_month", "columns", ""],
    ["both", "expenses_by_category", "bars", "period!"],
    [
        "both",
        "money_left_by_month",
        "columns",
        "months! account_id",
    ],
    ["both", "expected_cash", "columns", ""],
    ["both", "balance_by_account", "bars", ""],
    ["both", "overdue_by_delay", "columns", ""],
    ["both", "income_by_category", "bars", "period!"],
    ["both", "expenses_by_month", "columns", "months!"],
    [
        "both",
        "category_by_month",
        "columns",
        "category_id! months!",
    ],
    ["both", "paid_by_supplier", "bars", "period!"],
    ["both", "receivable_by_client", "bars", ""],
    ["both", "payable_by_supplier", "bars", ""],
    ["both", "payable_by_category", "bars", ""],
    [
        "merchant",
        "grain_trades_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    [
        "both",
        "own_stock_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    ["both", "stock_by_product", "bars", ""],
    [
        "merchant",
        "grain_trade_values_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    [
        "merchant",
        "grain_average_prices_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    [
        "merchant",
        "board_price_by_month",
        "columns",
        "product_id! months!",
    ],
    [
        "merchant",
        "third_party_stock_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    ["both", "stock_by_harvest", "bars", "product_id!"],
    ["merchant", "stock_at_board_price", "bars", ""],
    [
        "farm",
        "farm_sales_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    [
        "merchant",
        "purchases_by_producer",
        "bars",
        "product_id! period!",
    ],
    ["both", "sales_by_buyer", "bars", "product_id! period!"],
    [
        "merchant",
        "scale_movement_by_month",
        "columns",
        "product_id! months!",
    ],
    [
        "both",
        "grain_losses_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    ["both", "input_purchases_by_month", "columns", "months!"],
    [
        "farm",
        "harvested_by_month",
        "columns",
        "crop! harvest months!",
    ],
    ["farm", "field_cost_per_hectare", "bars", "harvest!"],
    [
        "merchant",
        "withdrawals_by_month",
        "columns",
        "product_id! harvest months!",
    ],
    ["farm", "field_yield_per_hectare", "bars", "harvest!"],
];

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

fn metrics_of(kind: &str) -> Vec<Value> {
    METRICS
        .iter()
        .filter(|[kinds, ..]| ["both", kind].contains(kinds))
        .map(|[_, id, name, unit, params, reads]| {
            json!({
                "id": id, "name": name, "unit": unit,
                "params": words(params), "reads": words(reads),
            })
        })
        .collect()
}

fn charts_of(kind: &str) -> Vec<Value> {
    CHARTS
        .iter()
        .filter(|[kinds, ..]| ["both", kind].contains(kinds))
        .map(|[_, id, shape, options]| {
            let options: Vec<Value> = words(options)
                .into_iter()
                .map(|option| {
                    json!({
                        "name": option.trim_end_matches('!'), "required": option.ends_with('!'),
                    })
                })
                .collect();
            json!({ "id": id, "shape": shape, "options": options, "customizable": false })
        })
        .collect()
}

async fn answer(world: &World, actor: &Actor, company_kind: CompanyKind) -> Value {
    let catalog = GetDashboardCatalogUseCase::new(Arc::new(world.sources.clone()))
        .handle(actor, GetDashboardCatalogRequest { company_kind })
        .await
        .unwrap()
        .data;
    serde_json::to_value(DashboardCatalogBody::from(catalog)).unwrap()
}

const KINDS: [(CompanyKind, &str); 2] = [
    (CompanyKind::Farm, "farm"),
    (CompanyKind::GrainMerchant, "merchant"),
];

#[tokio::test]
async fn with_every_permission_the_catalog_answers_what_it_answered_before() {
    let world = World::new();
    let category = Uuid::now_v7();
    world.sources.change(|figures| {
        figures.category_options = vec![CategoryOption {
            id: category,
            name: "Salários".to_string(),
            kind: CategoryKind::Expense,
            is_payroll: true,
        }];
    });
    for (kind, name) in KINDS {
        for actor in [world.owner(), world.member(EVERY_PERMISSION)] {
            let mut body = answer(&world, &actor, kind).await;
            let products = body["data"]["products"].take();
            let harvests = body["data"]["harvests"].take();

            assert_eq!(products.as_array().unwrap().len(), 5);
            assert_eq!(harvests.as_array().unwrap().len(), 4);
            assert_eq!(
                body,
                json!({ "data": {
                    "metrics": metrics_of(name),
                    "charts": charts_of(name),
                    "categories": [{ "id": category, "name": "Salários", "kind": "expense" }],
                    "accounts": [{ "id": world.account, "name": "Conta corrente" }],
                    "products": null,
                    "harvests": null,
                } })
            );
        }
    }
}

#[tokio::test]
async fn without_any_permission_the_catalog_is_empty() {
    let world = World::new();
    for (kind, _) in KINDS {
        assert_eq!(
            answer(&world, &world.member(&[]), kind).await,
            json!({ "data": {
                "metrics": [], "charts": [], "categories": [], "accounts": [], "products": [],
                "harvests": [],
            } })
        );
    }
}

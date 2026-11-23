mod accounts;
mod board_prices;
mod categories;
mod freights;
mod input_purchases;
mod purchases;
mod sales;
mod schemas;
mod settings;
mod settlements;
mod titles;
mod transactions;
mod withdrawals;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::FinancePorts;
use crate::application::usecases::{
    account, board_price, category, freight, input_purchase, purchase, sale,
    settings as settings_uc, settlement, title, transaction, withdrawal,
};
use crate::infra::database::{
    PgAccountRepository, PgBoardPriceRepository, PgCategoryRepository, PgFreightRepository,
    PgInputPurchaseRepository, PgOperationWriter, PgPurchaseRepository, PgSaleRepository,
    PgSettingsRepository, PgSettlementRepository, PgTitleRepository, PgTransactionRepository,
    PgWithdrawalRepository,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        accounts::register, accounts::list, accounts::get, accounts::update, accounts::remove,
        accounts::purge, accounts::transfer,
        transactions::register, transactions::list, transactions::get, transactions::remove,
        titles::register, titles::list, titles::summary, titles::get, titles::update, titles::remove,
        titles::purge,
        settlements::register, settlements::list, settlements::get, settlements::remove,
        categories::register, categories::list, categories::get, categories::update,
        categories::remove, categories::report,
        settings::get, settings::update,
        board_prices::register, board_prices::list, board_prices::get, board_prices::remove,
        purchases::register, purchases::list, purchases::get, purchases::update,
        sales::list, sales::get, sales::update, sales::cancel,
        withdrawals::list, withdrawals::get, withdrawals::update, withdrawals::cancel,
        input_purchases::register, input_purchases::list, input_purchases::get,
        freights::register, freights::list, freights::get, freights::update, freights::remove,
    ),
    components(schemas(
        shared_kernel::http::ErrorBody, shared_kernel::PageMeta,
        schemas::AccountKind, schemas::CashDirection, schemas::TitleKind, schemas::CategoryKind,
        schemas::TitleOrigin, schemas::InstallmentStatus, schemas::TitleStatusFilter,
        schemas::TransactionOrigin, schemas::CommercialStatus, schemas::InputPurchaseStatus,
        schemas::FreightTerms, schemas::FreightMethod, schemas::SaleSource,
    )),
    tags((name = "finance", description = "Contas, lançamentos, títulos, baixas, categorias, lousa, compras, vendas, retiradas, compras de insumos e fretes"))
)]
pub struct ApiDoc;

pub(crate) fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

pub(crate) struct UseCases {
    register_account: account::register::RegisterAccountUseCase,
    list_accounts: account::list::ListAccountsUseCase,
    get_account: account::get::GetAccountUseCase,
    update_account: account::update::UpdateAccountUseCase,
    remove_account: account::remove::RemoveAccountUseCase,
    purge_account: account::purge::PurgeAccountUseCase,
    transfer: account::transfer::TransferBetweenAccountsUseCase,
    register_transaction: transaction::register::RegisterTransactionUseCase,
    list_transactions: transaction::list::ListTransactionsUseCase,
    get_transaction: transaction::get::GetTransactionUseCase,
    remove_transaction: transaction::remove::RemoveTransactionUseCase,
    register_title: title::register::RegisterTitleUseCase,
    list_titles: title::list::ListTitlesUseCase,
    get_title: title::get::GetTitleUseCase,
    update_title: title::update::UpdateTitleUseCase,
    remove_title: title::remove::RemoveTitleUseCase,
    purge_title: title::purge::PurgeTitleUseCase,
    summarize_titles: title::summary::SummarizeTitlesUseCase,
    register_settlement: settlement::register::RegisterSettlementUseCase,
    list_settlements: settlement::list::ListSettlementsUseCase,
    get_settlement: settlement::get::GetSettlementUseCase,
    remove_settlement: settlement::remove::RemoveSettlementUseCase,
    register_category: category::register::RegisterCategoryUseCase,
    list_categories: category::list::ListCategoriesUseCase,
    get_category: category::get::GetCategoryUseCase,
    update_category: category::update::UpdateCategoryUseCase,
    remove_category: category::remove::RemoveCategoryUseCase,
    category_report: category::report::CategoryReportUseCase,
    get_settings: settings_uc::get::GetSettingsUseCase,
    update_settings: settings_uc::update::UpdateSettingsUseCase,
    register_board_price: board_price::register::RegisterBoardPriceUseCase,
    list_board_prices: board_price::list::ListBoardPricesUseCase,
    get_board_price: board_price::get::GetBoardPriceUseCase,
    remove_board_price: board_price::remove::RemoveBoardPriceUseCase,
    register_purchase: purchase::register::RegisterPurchaseUseCase,
    list_purchases: purchase::list::ListPurchasesUseCase,
    get_purchase: purchase::get::GetPurchaseUseCase,
    update_purchase: purchase::update::UpdatePurchaseUseCase,
    list_sales: sale::list::ListSalesUseCase,
    get_sale: sale::get::GetSaleUseCase,
    update_sale: sale::update::UpdateSaleUseCase,
    cancel_sale: sale::cancel::CancelSaleUseCase,
    list_withdrawals: withdrawal::list::ListWithdrawalsUseCase,
    get_withdrawal: withdrawal::get::GetWithdrawalUseCase,
    update_withdrawal: withdrawal::update::UpdateWithdrawalUseCase,
    cancel_withdrawal: withdrawal::cancel::CancelWithdrawalUseCase,
    register_input_purchase: input_purchase::register::RegisterInputPurchaseUseCase,
    list_input_purchases: input_purchase::list::ListInputPurchasesUseCase,
    get_input_purchase: input_purchase::get::GetInputPurchaseUseCase,
    register_freight: freight::register::RegisterFreightUseCase,
    list_freights: freight::list::ListFreightsUseCase,
    get_freight: freight::get::GetFreightUseCase,
    update_freight: freight::update::UpdateFreightUseCase,
    remove_freight: freight::remove::RemoveFreightUseCase,
}

pub(crate) type State = axum::extract::State<Arc<UseCases>>;

pub(crate) fn router(pool: PgPool, ports: FinancePorts) -> Router {
    let accounts = Arc::new(PgAccountRepository::new(pool.clone()));
    let transactions = Arc::new(PgTransactionRepository::new(pool.clone()));
    let categories = Arc::new(PgCategoryRepository::new(pool.clone()));
    let titles = Arc::new(PgTitleRepository::new(pool.clone()));
    let settlements = Arc::new(PgSettlementRepository::new(pool.clone()));
    let settings = Arc::new(PgSettingsRepository::new(pool.clone()));
    let board_prices = Arc::new(PgBoardPriceRepository::new(pool.clone()));
    let purchases = Arc::new(PgPurchaseRepository::new(pool.clone()));
    let sales = Arc::new(PgSaleRepository::new(pool.clone()));
    let withdrawals = Arc::new(PgWithdrawalRepository::new(pool.clone()));
    let input_purchases = Arc::new(PgInputPurchaseRepository::new(pool.clone()));
    let freights = Arc::new(PgFreightRepository::new(pool.clone()));
    let writer = Arc::new(PgOperationWriter::new(pool));

    let usecases = Arc::new(UseCases {
        register_account: account::register::RegisterAccountUseCase::new(accounts.clone()),
        list_accounts: account::list::ListAccountsUseCase::new(accounts.clone()),
        get_account: account::get::GetAccountUseCase::new(accounts.clone()),
        update_account: account::update::UpdateAccountUseCase::new(accounts.clone()),
        remove_account: account::remove::RemoveAccountUseCase::new(accounts.clone()),
        purge_account: account::purge::PurgeAccountUseCase::new(accounts.clone()),
        transfer: account::transfer::TransferBetweenAccountsUseCase::new(
            accounts.clone(),
            transactions.clone(),
        ),
        register_transaction: transaction::register::RegisterTransactionUseCase::new(
            transactions.clone(),
            accounts.clone(),
            categories.clone(),
        ),
        list_transactions: transaction::list::ListTransactionsUseCase::new(transactions.clone()),
        get_transaction: transaction::get::GetTransactionUseCase::new(transactions.clone()),
        remove_transaction: transaction::remove::RemoveTransactionUseCase::new(
            transactions.clone(),
        ),
        register_title: title::register::RegisterTitleUseCase::new(
            titles.clone(),
            categories.clone(),
            ports.partners.clone(),
        ),
        list_titles: title::list::ListTitlesUseCase::new(titles.clone()),
        get_title: title::get::GetTitleUseCase::new(titles.clone()),
        update_title: title::update::UpdateTitleUseCase::new(titles.clone(), categories.clone()),
        remove_title: title::remove::RemoveTitleUseCase::new(titles.clone()),
        purge_title: title::purge::PurgeTitleUseCase::new(titles.clone()),
        summarize_titles: title::summary::SummarizeTitlesUseCase::new(titles.clone()),
        register_settlement: settlement::register::RegisterSettlementUseCase::new(
            settlements.clone(),
            titles.clone(),
            accounts.clone(),
        ),
        list_settlements: settlement::list::ListSettlementsUseCase::new(settlements.clone()),
        get_settlement: settlement::get::GetSettlementUseCase::new(settlements.clone()),
        remove_settlement: settlement::remove::RemoveSettlementUseCase::new(
            settlements,
            titles.clone(),
            transactions,
        ),
        register_category: category::register::RegisterCategoryUseCase::new(categories.clone()),
        list_categories: category::list::ListCategoriesUseCase::new(categories.clone()),
        get_category: category::get::GetCategoryUseCase::new(categories.clone()),
        update_category: category::update::UpdateCategoryUseCase::new(categories.clone()),
        remove_category: category::remove::RemoveCategoryUseCase::new(categories.clone()),
        category_report: category::report::CategoryReportUseCase::new(categories.clone()),
        get_settings: settings_uc::get::GetSettingsUseCase::new(settings.clone()),
        update_settings: settings_uc::update::UpdateSettingsUseCase::new(
            settings.clone(),
            withdrawals.clone(),
            writer.clone(),
            categories.clone(),
            ports.clone(),
        ),
        register_board_price: board_price::register::RegisterBoardPriceUseCase::new(
            writer.clone(),
            sales.clone(),
            settings,
            categories.clone(),
            ports.clone(),
        ),
        list_board_prices: board_price::list::ListBoardPricesUseCase::new(board_prices.clone()),
        get_board_price: board_price::get::GetBoardPriceUseCase::new(board_prices.clone()),
        remove_board_price: board_price::remove::RemoveBoardPriceUseCase::new(board_prices.clone()),
        register_purchase: purchase::register::RegisterPurchaseUseCase::new(
            writer.clone(),
            board_prices.clone(),
            categories.clone(),
            ports.clone(),
        ),
        list_purchases: purchase::list::ListPurchasesUseCase::new(purchases.clone()),
        get_purchase: purchase::get::GetPurchaseUseCase::new(purchases.clone()),
        update_purchase: purchase::update::UpdatePurchaseUseCase::new(
            purchases,
            writer.clone(),
            board_prices,
            categories.clone(),
            ports.clone(),
        ),
        list_sales: sale::list::ListSalesUseCase::new(sales.clone()),
        get_sale: sale::get::GetSaleUseCase::new(sales.clone()),
        update_sale: sale::update::UpdateSaleUseCase::new(
            sales.clone(),
            writer.clone(),
            categories.clone(),
            ports.clone(),
        ),
        cancel_sale: sale::cancel::CancelSaleUseCase::new(sales, writer.clone()),
        list_withdrawals: withdrawal::list::ListWithdrawalsUseCase::new(withdrawals.clone()),
        get_withdrawal: withdrawal::get::GetWithdrawalUseCase::new(withdrawals.clone()),
        update_withdrawal: withdrawal::update::UpdateWithdrawalUseCase::new(
            withdrawals.clone(),
            titles.clone(),
            writer.clone(),
            categories.clone(),
            ports.clone(),
        ),
        cancel_withdrawal: withdrawal::cancel::CancelWithdrawalUseCase::new(
            withdrawals,
            titles.clone(),
            writer.clone(),
        ),
        register_input_purchase: input_purchase::register::RegisterInputPurchaseUseCase::new(
            writer.clone(),
            accounts,
            categories.clone(),
            ports.clone(),
        ),
        list_input_purchases: input_purchase::list::ListInputPurchasesUseCase::new(
            input_purchases.clone(),
        ),
        get_input_purchase: input_purchase::get::GetInputPurchaseUseCase::new(input_purchases),
        register_freight: freight::register::RegisterFreightUseCase::new(
            writer.clone(),
            categories.clone(),
            ports.clone(),
        ),
        list_freights: freight::list::ListFreightsUseCase::new(freights.clone()),
        get_freight: freight::get::GetFreightUseCase::new(freights.clone()),
        update_freight: freight::update::UpdateFreightUseCase::new(
            freights.clone(),
            titles.clone(),
            writer.clone(),
            categories,
            ports,
        ),
        remove_freight: freight::remove::RemoveFreightUseCase::new(freights, titles, writer),
    });

    Router::new()
        .route("/accounts", post(accounts::register).get(accounts::list))
        .route(
            "/accounts/{id}",
            get(accounts::get)
                .patch(accounts::update)
                .delete(accounts::remove),
        )
        .route("/accounts/{id}/purge", post(accounts::purge))
        .route("/accounts/{id}/transfer", post(accounts::transfer))
        .route(
            "/transactions",
            post(transactions::register).get(transactions::list),
        )
        .route(
            "/transactions/{id}",
            get(transactions::get).delete(transactions::remove),
        )
        .route("/titles", post(titles::register).get(titles::list))
        .route("/titles/summary", get(titles::summary))
        .route(
            "/titles/{id}",
            get(titles::get)
                .patch(titles::update)
                .delete(titles::remove),
        )
        .route("/titles/{id}/purge", post(titles::purge))
        .route(
            "/settlements",
            post(settlements::register).get(settlements::list),
        )
        .route(
            "/settlements/{id}",
            get(settlements::get).delete(settlements::remove),
        )
        .route(
            "/categories",
            post(categories::register).get(categories::list),
        )
        .route(
            "/categories/{id}",
            get(categories::get)
                .patch(categories::update)
                .delete(categories::remove),
        )
        .route("/finance/reports/categories", get(categories::report))
        .route(
            "/finance/settings",
            get(settings::get).patch(settings::update),
        )
        .route(
            "/board-prices",
            post(board_prices::register).get(board_prices::list),
        )
        .route(
            "/board-prices/{id}",
            get(board_prices::get).delete(board_prices::remove),
        )
        .route("/purchases", post(purchases::register).get(purchases::list))
        .route(
            "/purchases/{id}",
            get(purchases::get).patch(purchases::update),
        )
        .route("/sales", get(sales::list))
        .route("/sales/{id}", get(sales::get).patch(sales::update))
        .route("/sales/{id}/cancel", post(sales::cancel))
        .route("/withdrawals", get(withdrawals::list))
        .route(
            "/withdrawals/{id}",
            get(withdrawals::get).patch(withdrawals::update),
        )
        .route("/withdrawals/{id}/cancel", post(withdrawals::cancel))
        .route(
            "/input-purchases",
            post(input_purchases::register).get(input_purchases::list),
        )
        .route("/input-purchases/{id}", get(input_purchases::get))
        .route("/freights", post(freights::register).get(freights::list))
        .route(
            "/freights/{id}",
            get(freights::get)
                .patch(freights::update)
                .delete(freights::remove),
        )
        .with_state(usecases)
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Patch {
        #[serde(default, deserialize_with = "nullable")]
        value: Option<Option<i64>>,
    }

    #[test]
    fn nullable_tells_absent_from_null() {
        let parse = |json: &str| serde_json::from_str::<Patch>(json).unwrap().value;
        assert_eq!(parse("{}"), None);
        assert_eq!(parse(r#"{"value":null}"#), Some(None));
        assert_eq!(parse(r#"{"value":5}"#), Some(Some(5)));
    }

    #[test]
    fn the_spec_documents_every_route_with_decimals_as_strings() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let paths = spec["paths"].as_object().unwrap();
        for path in [
            "/accounts/{id}/transfer",
            "/titles/{id}/purge",
            "/titles/summary",
            "/finance/reports/categories",
            "/finance/settings",
            "/board-prices/{id}",
            "/sales/{id}/cancel",
            "/withdrawals/{id}/cancel",
            "/input-purchases/{id}",
            "/freights/{id}",
        ] {
            assert!(paths.contains_key(path), "{path}");
        }
        assert_eq!(paths.len(), 30);
        let summary = &spec["components"]["schemas"]["TitleSummaryData"]["properties"];
        assert_eq!(summary["as_of"]["format"], "date-time");
        assert_eq!(summary["date"]["format"], "date");
        assert!(
            spec["components"]["schemas"]["AccountData"]["properties"]["has_transactions"]
                .is_object()
        );
        let measure = &spec["components"]["schemas"]["FreightPaymentData"]["properties"]["measure"];
        assert!(measure.to_string().contains("string"));
    }

    #[test]
    fn a_freight_measure_is_read_from_a_string() {
        let body: freights::RegisterFreightBody = serde_json::from_str(
            r#"{"ticket_id":null,"terms":"fob","company_pays":true,"payment":{"method":"per_km","rate":350,"measure":"120.5","due_on":"2026-03-20"}}"#,
        )
        .unwrap();
        let fields: crate::application::usecases::freight::FreightFields = body.into_fields();
        assert_eq!(
            fields
                .payment
                .and_then(|p| p.measure)
                .map(|m| m.to_string()),
            Some("120.5".into())
        );
    }

    #[test]
    fn a_freight_patch_reads_only_the_fields_it_has() {
        let only_value: crate::application::usecases::freight::FreightChanges =
            serde_json::from_str::<freights::UpdateFreightBody>(r#"{"informed_value":500}"#)
                .unwrap()
                .into();
        let unpaid: crate::application::usecases::freight::FreightChanges =
            serde_json::from_str::<freights::UpdateFreightBody>(
                r#"{"payment":null,"informed_value":null}"#,
            )
            .unwrap()
            .into();

        assert_eq!(
            (
                only_value.terms,
                only_value.payment.is_none(),
                only_value.informed_value
            ),
            (None, true, Some(Some(500)))
        );
        assert!(matches!(unpaid.payment, Some(None)));
        assert_eq!(unpaid.informed_value, Some(None));
    }

    #[test]
    fn the_titles_summary_body_has_the_contract_shape_with_the_brasilia_offset() {
        use chrono::{TimeZone, Utc};

        use crate::application::repositories::{DueTotal, DueTotals, TitleTotals};
        use crate::application::usecases::title::summary::TitleSummary;

        let at = Utc.with_ymd_and_hms(2026, 11, 24, 2, 30, 0).unwrap();
        let data = titles::TitleSummaryData::from(TitleSummary {
            date: crate::enterprise::value_objects::brasilia::date_of(at),
            as_of: at,
            totals: TitleTotals {
                payable: DueTotals {
                    overdue: DueTotal {
                        count: 4,
                        amount: 1_834_000,
                    },
                    due_today: DueTotal {
                        count: 1,
                        amount: 250_000,
                    },
                    next_7_days: DueTotal::default(),
                },
                receivable: DueTotals::default(),
            },
        });

        assert_eq!(
            serde_json::to_value(&data).unwrap(),
            serde_json::json!({
                "date": "2026-11-23",
                "as_of": "2026-11-23T23:30:00-03:00",
                "payable": {
                    "overdue": { "count": 4, "amount": 1_834_000 },
                    "due_today": { "count": 1, "amount": 250_000 },
                    "next_7_days": { "count": 0, "amount": 0 }
                },
                "receivable": {
                    "overdue": { "count": 0, "amount": 0 },
                    "due_today": { "count": 0, "amount": 0 },
                    "next_7_days": { "count": 0, "amount": 0 }
                }
            })
        );
    }

    #[test]
    fn the_account_body_carries_has_transactions() {
        use uuid::Uuid;

        use crate::application::repositories::AccountView;
        use crate::enterprise::entities::account::tests::cash;

        let view = AccountView {
            account: cash(Uuid::now_v7(), "Caixa"),
            balance: 0,
            has_transactions: true,
        };

        let body = serde_json::to_value(accounts::AccountData::from(&view)).unwrap();

        assert_eq!(body["has_transactions"], serde_json::json!(true));
        assert_eq!(body["balance"], serde_json::json!(0));
    }

    #[test]
    fn the_spec_documents_ids_on_the_titles_list() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let params = spec["paths"]["/titles"]["get"]["parameters"]
            .as_array()
            .unwrap();

        assert!(
            params
                .iter()
                .any(|p| p["name"] == "ids" && p["in"] == "query")
        );
        assert!(spec["paths"]["/titles/summary"]["get"]["responses"]["403"].is_object());
    }
}

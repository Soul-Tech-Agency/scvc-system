mod common;
mod purchase_request;
mod quote;
mod quote_file;
mod settings;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, patch, post};
use shared_kernel::storage::{FileStorage, StagedUploads};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::expense_payment_directory::ExpensePaymentDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::task_directory::TaskDirectory;
use crate::application::usecases::Ports;
use crate::infra::database::repositories;
use crate::infra::quote_files;
use common::Procurement;

#[allow(clippy::too_many_arguments)]
pub fn router(
    pool: PgPool,
    products: Arc<dyn ProductCatalog>,
    members: Arc<dyn MemberDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    tasks: Arc<dyn TaskDirectory>,
    expense_payments: Arc<dyn ExpensePaymentDirectory>,
    file_storage: Arc<dyn FileStorage>,
    uploads: Arc<dyn StagedUploads>,
) -> Router {
    let procurement = Procurement {
        repositories: repositories(&pool),
        quote_files: quote_files(&pool, members.clone(), tasks.clone()),
        file_storage,
        uploads,
        ports: Ports {
            products,
            members,
            companies,
            tasks,
            expense_payments,
        },
    };

    Router::new()
        .route(
            "/purchase-requests",
            post(purchase_request::register).get(purchase_request::list),
        )
        .route("/purchase-requests/store-names", get(quote::store_names))
        .route(
            "/purchase-requests/person-names",
            get(purchase_request::person_names),
        )
        .route(
            "/purchase-requests/{id}",
            get(purchase_request::get).patch(purchase_request::update),
        )
        .route("/purchase-requests/{id}/quotes", post(quote::register))
        .route(
            "/purchase-requests/{id}/quotes/{quote_id}",
            patch(quote::update).delete(quote::remove),
        )
        .route(
            "/purchase-requests/{id}/quotes/{quote_id}/files",
            get(quote_file::list).post(quote_file::send),
        )
        .route(
            "/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}",
            get(quote_file::file).delete(quote_file::remove),
        )
        .route(
            "/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}/preview",
            get(quote_file::preview),
        )
        .route("/purchase-requests/{id}/mark", post(purchase_request::mark))
        .route(
            "/purchase-requests/{id}/unmark",
            post(purchase_request::unmark),
        )
        .route(
            "/purchase-requests/{id}/choose",
            post(purchase_request::choose),
        )
        .route(
            "/purchase-requests/{id}/undo-choice",
            post(purchase_request::undo_choice),
        )
        .route(
            "/purchase-requests/{id}/approve",
            post(purchase_request::approve),
        )
        .route(
            "/purchase-requests/{id}/reject",
            post(purchase_request::reject),
        )
        .route("/purchase-requests/{id}/buy", post(purchase_request::buy))
        .route(
            "/purchase-requests/{id}/undo-buy",
            post(purchase_request::undo_buy),
        )
        .route(
            "/purchase-requests/{id}/cancel",
            post(purchase_request::cancel),
        )
        .route(
            "/procurement/settings",
            get(settings::get).patch(settings::update),
        )
        .with_state(Arc::new(procurement))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        purchase_request::register,
        purchase_request::list,
        purchase_request::person_names,
        purchase_request::get,
        purchase_request::update,
        purchase_request::mark,
        purchase_request::unmark,
        purchase_request::choose,
        purchase_request::undo_choice,
        purchase_request::approve,
        purchase_request::reject,
        purchase_request::buy,
        purchase_request::undo_buy,
        purchase_request::cancel,
        quote::register,
        quote::update,
        quote::remove,
        quote::store_names,
        quote_file::list,
        quote_file::send,
        quote_file::file,
        quote_file::preview,
        quote_file::remove,
        settings::get,
        settings::update,
    ),
    components(schemas(
        common::QuoteData,
        common::TaskRef,
        common::MarkData,
        common::ChoiceData,
        common::ApprovalData,
        common::BoughtData,
        common::CancellationData,
        common::ExpenseData,
        common::PurchaseRequestData,
        common::PurchaseRequestListItemData,
        common::PurchaseRequestBody,
        common::PurchaseRequestListBody,
        common::NamesBody,
        purchase_request::FirstQuoteBody,
        purchase_request::RegisterPurchaseRequestBody,
        purchase_request::UpdatePurchaseRequestBody,
        purchase_request::VersionBody,
        purchase_request::MarkBody,
        purchase_request::ChooseBody,
        purchase_request::DecisionBody,
        purchase_request::BuyBody,
        purchase_request::CancelBody,
        quote::RegisterQuoteBody,
        quote::UpdateQuoteBody,
        quote_file::AttachQuoteFileBody,
        quote_file::QuoteFileKindData,
        quote_file::QuoteFileDetailsData,
        quote_file::QuoteFileData,
        quote_file::QuoteFileBody,
        quote_file::QuoteFileListBody,
        settings::UpdateProcurementSettingsBody,
        settings::ProcurementSettingsData,
        settings::ProcurementSettingsBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "procurement", description = "The company's internal purchases: purchase requests, the stores' quotes, the store chosen, its approval, the purchase, and the approval setting"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests;

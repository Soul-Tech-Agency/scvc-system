mod account;
mod attach_targets;
mod board_price;
mod broker_debit;
mod card;
mod card_bill;
mod card_entry;
mod card_label;
mod card_preview;
mod cash_forecast;
mod category;
mod commission;
mod common;
mod company_withdrawal;
mod contract;
mod contract_advance;
mod contract_attachment;
mod contract_link;
mod contracts_totals;
mod document;
mod employee_payment;
mod encontro;
mod encontro_list;
mod expense_report;
mod fixation;
mod freight;
mod harvest_closing;
mod harvest_position;
mod input_purchase;
mod intercompany;
mod intercompany_both_sides;
mod intercompany_not_charged;
mod not_charged;
mod paid_by_other;
mod partner_contract;
mod partner_contract_attachment;
mod partner_credit;
mod payable;
mod period_close;
mod period_month;
mod purchase;
mod quality_standard;
mod receiving_capacity;
mod reconciliation;
mod repeating_salary_lines;
mod sale;
mod service_contract;
mod service_statement;
mod settings;
mod settlement;
mod shareholder;
mod sharing;
mod shortfall_charge;
mod staged_upload;
mod statement;
mod title;
pub mod title_from_fiscal_note;
mod transaction;
mod withdrawal;
mod withholding;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, patch, post, put};
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::planting_directory::PlantingDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::purchase_request_directory::PurchaseRequestDirectory;
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::usecases::Ports;
use crate::application::usecases::document::{DocumentPorts, Documents};
use crate::application::usecases::staged_upload::{RoutePrecheck, StagedRoute};
use crate::documents::nfe::KernelNfeReader;
use crate::infra::database::repositories;
use common::Finance;
use shared_kernel::nfe::TrustAnchors;
use shared_kernel::storage::{UploadPrecheck, UploadPurpose};

pub use attach_targets::attach_targets_router;
pub use card_preview::card_preview_router;
pub use employee_payment::{with_month_key, with_salary_launches};
pub use intercompany_not_charged::{intercompany_not_charged_router, with_owner_directory};
pub use sale::with_fiscal_notes;
pub use sharing::sharing_router;
#[cfg(test)]
use sharing::sharing_router_offering_credit;
pub use staged_upload::with_staged_uploads;
pub use statement::statements_router;

pub use crate::application::usecases::not_charged::token::PreviewKey as NotChargedPreviewKey;

#[allow(clippy::too_many_arguments)]
pub fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
) -> Router {
    let finance = Finance {
        repositories: repositories(&pool),
        ports: Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
        file_storage,
        competence: Arc::new(crate::infra::database::competence::PgCompetence::new(
            pool.clone(),
        )),
    };

    let routes = Router::new()
        .route("/accounts", post(account::register).get(account::list))
        .route(
            "/accounts/{id}",
            get(account::get)
                .patch(account::update)
                .delete(account::remove),
        )
        .route("/accounts/removed", get(account::list_removed))
        .route("/cards", post(card::register).get(card::list))
        .route(
            "/cards/{id}",
            get(card::get).patch(card::update).delete(card::remove),
        )
        .route(
            "/card-labels",
            post(card_label::register).get(card_label::list),
        )
        .route(
            "/card-labels/{id}",
            patch(card_label::update).delete(card_label::remove),
        )
        .route("/titles/{id}/paid-by-other", post(paid_by_other::register))
        .route(
            "/titles/{id}/paid-by-other/{number}",
            delete(paid_by_other::undo),
        )
        .route("/cards/{id}/bills", get(card_bill::list))
        .route("/cards/{id}/purchase-bills", get(card_bill::purchase_bills))
        .route("/cards/{id}/charges", post(card_entry::charge))
        .route("/cards/{id}/refunds", post(card_entry::refund))
        .route("/card-entries/{id}", delete(card_entry::remove))
        .route("/card-entries/{id}/move", post(card_entry::move_entry))
        .route("/card-bills/{id}", get(card_bill::get))
        .route("/card-bills/{id}/carry", post(card_entry::carry))
        .route("/card-bills/{id}/payments", post(card_bill::pay))
        .route(
            "/card-bill-payments/{id}",
            delete(card_bill::remove_payment),
        )
        .route(
            "/accounts/{id}/bill-to-close/{month}",
            get(card_bill::to_close),
        )
        .route("/payables", get(payable::list))
        .route("/accounts/{id}/purge", post(account::purge))
        .route("/accounts/{id}/transfer", post(account::transfer))
        .route(
            "/transactions",
            post(transaction::register).get(transaction::list),
        )
        .route(
            "/transactions/{id}",
            get(transaction::get)
                .patch(transaction::update)
                .delete(transaction::remove),
        )
        .route("/categories", post(category::register).get(category::list))
        .route(
            "/categories/{id}",
            get(category::get)
                .patch(category::update)
                .delete(category::remove),
        )
        .route("/finance/reports/categories", get(category::report))
        .route("/finance/reports/expenses", get(expense_report::report))
        .route(
            "/finance/reports/contracts-totals",
            get(contracts_totals::totals),
        )
        .route(
            "/finance/reports/harvest-position",
            get(harvest_position::position),
        )
        .route(
            "/harvest-closings",
            post(harvest_closing::close).get(harvest_closing::list),
        )
        .route("/harvest-closings/preview", get(harvest_closing::preview))
        .route("/harvest-closings/{id}", get(harvest_closing::get))
        .route(
            "/harvest-closings/{id}/reopen",
            post(harvest_closing::reopen),
        )
        .route(
            "/finance/reports/receiving-capacity",
            get(receiving_capacity::capacity),
        )
        .route("/titles", post(title::register).get(title::list))
        .route(
            "/titles/{id}",
            get(title::get).patch(title::update).delete(title::remove),
        )
        .route("/titles/{id}/purge", post(title::purge))
        .route(
            "/offsets",
            post(encontro::register).get(encontro_list::list),
        )
        .route("/offsets/export.csv", get(encontro_list::export))
        .route("/offsets/encontro-authors", get(encontro_list::authors))
        .route(
            "/titles/{id}/encontro-candidates",
            get(encontro::candidates),
        )
        .route(
            "/partner-credits/{id}/use",
            post(partner_credit::use_on_bill),
        )
        .route(
            "/partner-credits/{id}/return",
            post(partner_credit::give_back),
        )
        .route(
            "/partner-credits/{id}/moves/{move_id}",
            delete(partner_credit::undo),
        )
        .route(
            "/settlements",
            post(settlement::register).get(settlement::list),
        )
        .route(
            "/settlements/{id}",
            get(settlement::get)
                .patch(settlement::update)
                .delete(settlement::remove),
        )
        .route(
            "/board-prices",
            post(board_price::register).get(board_price::list),
        )
        .route(
            "/board-prices/{id}",
            get(board_price::get).delete(board_price::remove),
        )
        .route(
            "/finance/settings",
            get(settings::get).patch(settings::update),
        )
        .route("/finance/default-due", get(settings::default_due))
        .route("/contracts", post(contract::register).get(contract::list))
        .route("/contracts/next-number", get(contract::next_number))
        .route("/contracts/notices", get(contract::notices))
        .route("/contracts/{id}/notice-seen", post(contract::notice_seen))
        .route(
            "/contracts/{id}",
            get(contract::get)
                .patch(contract::update)
                .delete(contract::remove),
        )
        .route("/contracts/{id}/close", post(contract::close))
        .route("/contracts/{id}/advances", post(contract_advance::register))
        .route(
            "/contracts/{id}/advances/link",
            post(contract_advance::link),
        )
        .route(
            "/contracts/{id}/advances/linkable-transactions",
            get(contract_advance::linkable),
        )
        .route(
            "/contract-advances/{id}/reverse",
            post(contract_advance::reverse),
        )
        .route(
            "/contracts/{id}/advance-returns",
            post(contract_advance::give_back),
        )
        .route(
            "/contract-advance-returns/{id}/reverse",
            post(contract_advance::undo_return),
        )
        .route(
            "/titles/{id}/advance-deductions",
            post(contract_advance::deduct),
        )
        .route("/contracts/{id}/reopen", post(contract::reopen))
        .route("/contracts/{id}/restore", post(contract::restore))
        .route("/contracts/{id}/tolerance", post(contract::tolerance))
        .route(
            "/contracts/{id}/tolerance-percent",
            post(contract::tolerance_percent),
        )
        .route(
            "/partner-contracts",
            post(partner_contract::register).get(partner_contract::list),
        )
        .route(
            "/partner-contracts/next-number",
            get(partner_contract::next_number),
        )
        .route("/partner-contracts/sellers", get(partner_contract::sellers))
        .route(
            "/partner-contracts/eligible-sellers",
            get(partner_contract::eligible_sellers),
        )
        .route(
            "/partner-contracts/linkable",
            get(partner_contract::linkable),
        )
        .route(
            "/partner-contracts/seller-balance",
            get(partner_contract::seller_balance),
        )
        .route(
            "/partner-contracts/{id}",
            get(partner_contract::get)
                .patch(partner_contract::update)
                .delete(partner_contract::remove),
        )
        .route(
            "/partner-contracts/{id}/attachments",
            post(partner_contract_attachment::send)
                .layer(DefaultBodyLimit::max(contract_attachment::BODY_LIMIT)),
        )
        .route(
            "/partner-contracts/{id}/attachments/{attachment_id}",
            get(partner_contract_attachment::file)
                .patch(partner_contract_attachment::update)
                .delete(partner_contract_attachment::remove),
        )
        .route(
            "/partner-contracts/{id}/attachments/{attachment_id}/preview",
            get(partner_contract_attachment::preview),
        )
        .route(
            "/partner-contracts/{id}/close",
            post(partner_contract::close),
        )
        .route(
            "/partner-contracts/{id}/reopen",
            post(partner_contract::reopen),
        )
        .route(
            "/contracts/{id}/attachments",
            post(contract_attachment::send)
                .layer(DefaultBodyLimit::max(contract_attachment::BODY_LIMIT)),
        )
        .route(
            "/contracts/{id}/attachments/{attachment_id}",
            get(contract_attachment::file).delete(contract_attachment::remove),
        )
        .route(
            "/contracts/{id}/attachments/{attachment_id}/preview",
            get(contract_attachment::preview),
        )
        .route("/fixations", post(fixation::register).get(fixation::list))
        .route(
            "/fixations/{id}",
            get(fixation::get).delete(fixation::remove),
        )
        .route(
            "/contract-links",
            post(contract_link::register).get(contract_link::list),
        )
        .route(
            "/contract-links/{id}",
            get(contract_link::get)
                .patch(contract_link::update)
                .delete(contract_link::remove),
        )
        .route("/purchases", post(purchase::register).get(purchase::list))
        .route(
            "/purchases/{id}",
            get(purchase::get).patch(purchase::update),
        )
        .route("/sales", get(sale::list))
        .route("/sales/{id}", get(sale::get).patch(sale::update))
        .route("/sales/{id}/cancel", post(sale::cancel))
        .route("/sales/{id}/allocations", put(sale::set_allocations))
        .route(
            "/sales/{id}/allocation-suggestion",
            get(sale::allocation_suggestion),
        )
        .route("/company-withdrawals", get(company_withdrawal::list))
        .route(
            "/company-withdrawals/{id}",
            patch(company_withdrawal::update),
        )
        .route("/withdrawals", get(withdrawal::list))
        .route(
            "/withdrawals/{id}",
            get(withdrawal::get).patch(withdrawal::update),
        )
        .route("/withdrawals/{id}/cancel", post(withdrawal::cancel))
        .route(
            "/withdrawals/{id}/partner-contract",
            put(withdrawal::link_partner_contract).delete(withdrawal::unlink_partner_contract),
        )
        .route(
            "/input-purchases",
            post(input_purchase::register).get(input_purchase::list),
        )
        .route("/input-purchases/alike", get(input_purchase::alike))
        .route("/input-purchases/{id}", get(input_purchase::get))
        .route("/input-purchases/{id}/undo", post(input_purchase::undo))
        .route(
            "/input-purchases/{id}/receipts",
            post(input_purchase::receive),
        )
        .route(
            "/input-purchases/{id}/closings",
            post(input_purchase::close_rest),
        )
        .route(
            "/input-purchases/{id}/closings/{closing_id}/reopen",
            post(input_purchase::reopen_rest),
        )
        .route(
            "/employee-payments",
            post(employee_payment::register).get(employee_payment::list),
        )
        .route("/employee-payments/summary", get(employee_payment::summary))
        .route(
            "/employee-payments/advance-split",
            get(employee_payment::advance_split),
        )
        .route(
            "/employee-payments/month-salary",
            get(employee_payment::month_salary),
        )
        .route("/employee-payments/{id}", get(employee_payment::get))
        .route(
            "/employee-payments/{id}/cancel",
            post(employee_payment::cancel),
        )
        .route(
            "/employee-payments/{id}/deduct-advances",
            post(employee_payment::deduct_advances),
        )
        .route(
            "/employee-payments/{id}/salary-lines",
            put(employee_payment::set_salary_lines),
        )
        .route(
            "/repeating-salary-lines/{employee_id}",
            get(repeating_salary_lines::get).put(repeating_salary_lines::set),
        )
        .route("/freights", post(freight::register).get(freight::list))
        .route(
            "/freights/{id}",
            get(freight::get)
                .patch(freight::update)
                .delete(freight::remove),
        )
        .route("/broker-debits", get(broker_debit::list))
        .route("/broker-debits/{id}", get(broker_debit::get))
        .route("/broker-debits/{id}/confirm", post(broker_debit::confirm))
        .route("/broker-debits/{id}/decline", post(broker_debit::decline))
        .route("/commissions", get(commission::list))
        .route("/commissions/{id}", get(commission::get))
        .route("/quality-standards", get(quality_standard::list))
        .route(
            "/quality-standards/{product_id}",
            get(quality_standard::get).patch(quality_standard::update),
        );
    #[cfg(test)]
    let routes = routes.route(
        "/offered/titles/{id}/paid-by-other",
        post(paid_by_other::register_offered),
    );
    routes
        .with_state(Arc::new(finance))
        .merge(cash_forecast::cash_forecast_router(pool))
}

/// The service contracts' routes (ADR 0034 D2, D8). `app` mounts this router behind its
/// company-kind gate with `SERVICE_COMPANY_KINDS`, so a farm gets 404 on all of them.
#[allow(clippy::too_many_arguments)]
pub fn service_contracts_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
) -> Router {
    let finance = Finance {
        repositories: repositories(&pool),
        ports: Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
        file_storage,
        competence: Arc::new(crate::infra::database::competence::PgCompetence::new(
            pool.clone(),
        )),
    };
    Router::new()
        .route(
            "/service-contracts",
            post(service_contract::register).get(service_contract::list),
        )
        .route(
            "/service-contracts/next-number",
            get(service_contract::next_number),
        )
        .route(
            "/service-contracts/{id}",
            get(service_contract::get)
                .patch(service_contract::update)
                .delete(service_contract::remove),
        )
        .route(
            "/service-contracts/{id}/close",
            post(service_contract::close),
        )
        .route(
            "/service-contracts/{id}/reopen",
            post(service_contract::reopen),
        )
        .route(
            "/service-contracts/{id}/tickets",
            get(service_contract::link_list).post(service_contract::link_register),
        )
        .route(
            "/service-contracts/{id}/tickets/{ticket_id}",
            delete(service_contract::link_remove),
        )
        .route(
            "/service-contracts/{id}/ticket-suggestions",
            get(service_contract::ticket_suggestions),
        )
        .route(
            "/service-contracts/{id}/attachments",
            post(service_contract::attachment_send)
                .layer(DefaultBodyLimit::max(contract_attachment::BODY_LIMIT)),
        )
        .route(
            "/service-contracts/{id}/attachments/{attachment_id}",
            get(service_contract::attachment_file).delete(service_contract::attachment_remove),
        )
        .route(
            "/service-contracts/{id}/attachments/{attachment_id}/preview",
            get(service_contract::attachment_preview),
        )
        .route("/waiver-shortfall-charges", get(shortfall_charge::list))
        .route("/waiver-shortfall-charges/{id}", get(shortfall_charge::get))
        .route(
            "/waiver-shortfall-charges/{id}/approve",
            post(shortfall_charge::approve),
        )
        .route(
            "/waiver-shortfall-charges/{id}/dismiss",
            post(shortfall_charge::dismiss),
        )
        .route(
            "/service-statements",
            post(service_statement::register).get(service_statement::list),
        )
        .route(
            "/service-statements/preview",
            post(service_statement::preview),
        )
        .route("/service-statements/{id}", get(service_statement::get))
        .route(
            "/service-statements/{id}/reverse",
            post(service_statement::reverse),
        )
        .with_state(Arc::new(finance))
}

/// "Não cobrar" on one title (#140 N1, ADR 0042 amendment A2): preview, register and reverse,
/// owner only. `app` derives `key` from its signing secret (HKDF-SHA256, label
/// `not-charged-preview`) and mounts this router with `COMPANY_KINDS`.
#[allow(clippy::too_many_arguments)]
pub fn not_charged_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
    key: NotChargedPreviewKey,
) -> Router {
    let finance = Finance {
        repositories: repositories(&pool),
        ports: Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
        file_storage,
        competence: Arc::new(crate::infra::database::competence::PgCompetence::new(
            pool.clone(),
        )),
    };
    Router::new()
        .route(
            "/titles/{id}/not-charged/preview",
            post(not_charged::preview),
        )
        .route("/titles/{id}/not-charged", post(not_charged::register))
        .route("/offsets/{id}/reverse", post(not_charged::reverse))
        .with_state(Arc::new(not_charged::NotChargedHttp { finance, key }))
}

/// The taxes the company withholds (Funrural and others). `app` mounts this router behind its
/// company-kind gate with `WITHHOLDING_COMPANY_KINDS`, so a farm gets 404 on all of them.
#[allow(clippy::too_many_arguments)]
pub fn withholdings_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
) -> Router {
    let finance = Finance {
        repositories: repositories(&pool),
        ports: Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
        file_storage,
        competence: Arc::new(crate::infra::database::competence::PgCompetence::new(
            pool.clone(),
        )),
    };
    Router::new()
        .route(
            "/withholding-taxes",
            post(withholding::register).get(withholding::list),
        )
        .route(
            "/withholding-taxes/{id}",
            get(withholding::get)
                .patch(withholding::update)
                .delete(withholding::remove),
        )
        .route(
            "/producer-withholdings/{producer_id}",
            get(withholding::producer_get).patch(withholding::producer_update),
        )
        .route("/purchase-withholdings", get(withholding::purchase_list))
        .route("/withholding-notices", get(withholding::notices))
        .route(
            "/purchase-withholdings/recompute-competence",
            post(withholding::recompute_competence),
        )
        .route("/purchase-withholdings/guides", get(withholding::guides))
        .route(
            "/purchase-withholdings/waiting-for-note",
            get(withholding::guides_waiting),
        )
        .route(
            "/purchase-withholdings/waiting-for-note/purchases",
            get(withholding::purchases_waiting),
        )
        .with_state(Arc::new(finance))
}

/// The sócio's position (ADR 0042 D8). `app` mounts this router behind its company-kind gate with
/// `SHAREHOLDER_COMPANY_KINDS`, so a farm gets 404 on all of them.
#[allow(clippy::too_many_arguments)]
pub fn shareholder_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
    owners: Arc<dyn OwnerDirectory>,
) -> Router {
    let finance = Finance {
        repositories: repositories(&pool),
        ports: Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
        file_storage,
        competence: Arc::new(crate::infra::database::competence::PgCompetence::new(
            pool.clone(),
        )),
    };
    let routes = Router::new()
        .route("/shareholder-positions", get(shareholder::list))
        .route("/shareholder-positions/{partner_id}", get(shareholder::get))
        .route(
            "/shareholder-farms",
            get(shareholder::list_farms).put(shareholder::set_farm),
        )
        .route(
            "/shareholder-reference-prices",
            post(shareholder::set_reference_price),
        )
        .route(
            "/shareholder-bill-marks",
            post(shareholder::register_bill_mark),
        )
        .route(
            "/shareholder-bill-marks/{id}/unmark",
            post(shareholder::unmark_bill_mark),
        )
        .with_state(Arc::new(finance));
    with_owner_directory(routes, owners)
}

/// The checks before the body of each route that takes a file sent in parts, one per purpose:
/// `app` runs them when an upload is opened (ADR 0029 D2). The arguments are
/// `documents_router`'s.
#[allow(clippy::too_many_arguments)]
pub fn upload_prechecks(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
    fiscal_notes: Arc<dyn FiscalNoteDirectory>,
    trust_anchors: TrustAnchors,
) -> Vec<(UploadPurpose, Arc<dyn UploadPrecheck>)> {
    let documents = Documents {
        repositories: repositories(&pool),
        ports: Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
        file_storage,
        document_ports: DocumentPorts {
            fiscal_notes,
            nfe: Arc::new(KernelNfeReader::new(trust_anchors)),
        },
    };
    StagedRoute::ALL
        .into_iter()
        .map(|route| {
            let precheck: Arc<dyn UploadPrecheck> =
                Arc::new(RoutePrecheck::new(route, documents.clone()));
            (route.purpose(), precheck)
        })
        .collect()
}

/// The documents routes (ADR 0016). `app` merges this router beside `router` and puts the
/// upload limits and concurrency on `POST /documents` and `POST /documents/{id}/replace`
/// (slice S3); the body limit is set here.
#[allow(clippy::too_many_arguments)]
pub fn documents_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
    fiscal_notes: Arc<dyn FiscalNoteDirectory>,
    trust_anchors: TrustAnchors,
) -> Router {
    let state = document::DocumentsHttp {
        documents: Documents {
            repositories: repositories(&pool),
            ports: Ports {
                partners,
                products,
                harvests,
                tickets,
                stock,
                members,
                plantings,
                purchase_requests,
            },
            file_storage,
            document_ports: DocumentPorts {
                fiscal_notes,
                nfe: Arc::new(KernelNfeReader::new(trust_anchors)),
            },
        },
    };
    Router::new()
        .route(
            "/documents",
            post(document::create)
                .get(document::list)
                .layer(DefaultBodyLimit::max(document::BODY_LIMIT)),
        )
        .route("/documents/duplicates", get(document::duplicates))
        .route(
            "/documents/xml-preview",
            post(document::xml_preview).layer(DefaultBodyLimit::max(document::BODY_LIMIT)),
        )
        .route(
            "/documents/{id}",
            get(document::get).patch(document::update),
        )
        .route(
            "/documents/{id}/replace",
            post(document::replace).layer(DefaultBodyLimit::max(document::BODY_LIMIT)),
        )
        .route("/documents/{id}/links", post(document::link))
        .route("/documents/{id}/links/{link_id}", delete(document::unlink))
        .route("/documents/{id}/file", get(document::file))
        .route("/documents/{id}/preview", get(document::preview))
        .route("/documents/{id}/versions", get(document::versions))
        .route(
            "/documents/{id}/versions/{number}/file",
            get(document::version_file),
        )
        .route("/titles/{id}/documents", get(document::title_documents))
        .route(
            "/settlements/{id}/documents",
            get(document::settlement_documents),
        )
        .with_state(Arc::new(state))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        document::create,
        document::replace,
        document::duplicates,
        document::xml_preview,
        document::list,
        document::get,
        document::update,
        document::link,
        document::unlink,
        document::file,
        document::preview,
        document::versions,
        document::version_file,
        document::title_documents,
        document::settlement_documents,
    ),
    components(schemas(
        document::DocumentMemberData,
        document::DocumentVersionData,
        document::DocumentLinkData,
        document::DocumentCardBillPaymentData,
        document::DivergenceSettlementData,
        document::DivergenceData,
        document::DuplicateWarningData,
        document::DocumentWarningsData,
        document::DocumentData,
        document::DocumentBody,
        document::DocumentListMeta,
        document::DocumentListBody,
        document::DuplicateTargetData,
        document::DuplicateData,
        document::DuplicatesBody,
        document::PossibleDuplicateBody,
        document::ExistingDocumentData,
        document::ExistingDocumentBody,
        document::CreateDocumentForm,
        document::ReplaceDocumentForm,
        document::LinkTargetBody,
        document::LinkDocumentBody,
        document::UnlinkData,
        document::UnlinkBody,
        document::PriorVersionData,
        document::PriorVersionsBody,
        document::OffsetNoteData,
        document::OffsetLinkData,
        document::SettlementDocumentsData,
        document::TitleDocumentGroupsData,
        document::TitleDocumentsBody,
        document::SettlementOnlyDocumentsData,
        document::SettlementDocumentsBody,
        document::XmlPreviewFiscalNoteData,
        document::XmlPreviewData,
        document::XmlPreviewBody,
        document::XmlPreviewForm,
    )),
    modifiers(&ActiveCompanyHeader)
)]
pub struct DocumentsApiDoc;

#[derive(OpenApi)]
#[openapi(
    paths(
        statement::upload,
        statement::set_balance,
        reconciliation::get,
        reconciliation::post_line,
        reconciliation::create_match,
        reconciliation::remove_match,
        period_close::update_settings,
        period_close::close,
        period_close::reopen,
        period_month::list,
        period_month::get,
        period_month::close,
        period_month::reopen,
        period_month::reopened,
        period_month::changed,
    ),
    components(schemas(
        statement::StatementUploadForm,
        statement::DroppedMatchData,
        statement::StatementUploadBody,
        statement::StatementBalanceBody,
        statement::StatementBalanceResultBody,
        reconciliation::StatementLineData,
        reconciliation::SystemRowData,
        reconciliation::StatementMatchData,
        reconciliation::ListTotalData,
        reconciliation::BalancesData,
        reconciliation::CanCloseData,
        reconciliation::AccountPeriodCloseData,
        reconciliation::ReopenedMonthsData,
        reconciliation::ReconciliationAccountData,
        reconciliation::ReconciliationStatementData,
        reconciliation::StatementReconciliationData,
        reconciliation::StatementReconciliationBody,
        reconciliation::StatementMatchResultBody,
        reconciliation::CreateStatementMatchBody,
        reconciliation::PostStatementLineBody,
        period_close::UpdateCloseSettingsBody,
        period_close::AccountCloseSettingsData,
        period_close::AccountCloseSettingsBody,
        period_close::CloseAccountPeriodBody,
        period_close::AccountPeriodCloseBody,
        period_close::ReopenAccountPeriodBody,
        period_close::ReopenedMonthsBody,
        period_month::ChangedMonthData,
        period_month::ChangedMonthsBody,
        period_month::MonthSummaryData,
        period_month::MonthSummariesBody,
        period_month::MonthAccountRefData,
        period_month::MonthStatementData,
        period_month::LiveCloseData,
        period_month::MonthAccountData,
        period_month::MonthLocksData,
        period_month::MonthMarkData,
        period_month::MonthHistoryData,
        period_month::MonthDetailData,
        period_month::MonthDetailBody,
        period_month::ReopenMonthBody,
        period_month::MonthWriteBody,
        period_month::ReopenedPeriodData,
        period_month::ReopenedPeriodsBody,
    )),
    modifiers(&ActiveCompanyHeader)
)]
pub struct StatementsApiDoc;

#[derive(OpenApi)]
#[openapi(
    paths(
        account::register,
        account::list,
        account::get,
        account::update,
        account::remove,
        account::list_removed,
        account::restore,
        account::purge,
        account::transfer,
        card::register,
        card::list,
        card::get,
        card::update,
        card::remove,
        card_bill::list,
        card_bill::get,
        card_bill::pay,
        card_bill::remove_payment,
        card_bill::to_close,
        card_bill::purchase_bills,
        card_entry::charge,
        card_entry::refund,
        card_entry::move_entry,
        card_entry::remove,
        card_entry::carry,
        card_label::list,
        card_preview::preview,
        cash_forecast::forecast,
        card_label::register,
        card_label::update,
        card_label::remove,
        paid_by_other::register,
        paid_by_other::undo,
        payable::list,
        transaction::register,
        transaction::list,
        transaction::get,
        transaction::remove,
        transaction::update,
        category::register,
        category::list,
        category::get,
        category::update,
        category::remove,
        category::report,
        expense_report::report,
        title::register,
        attach_targets::list,
        sharing::list_links,
        sharing::register_link,
        sharing::remove_link,
        sharing::register_offer,
        sharing::remove_offer,
        sharing::list_offered,
        intercompany::register,
        intercompany::list,
        intercompany::get,
        intercompany::remove,
        intercompany::refund,
        intercompany::remove_refund,
        intercompany_not_charged::preview,
        intercompany_not_charged::register,
        intercompany_not_charged::reverse,
        intercompany_both_sides::register,
        intercompany_both_sides::terms,
        intercompany_both_sides::reverse,
        intercompany_both_sides::differing,
        title::list,
        title::get,
        title::update,
        title::remove,
        title::purge,
        encontro::register,
        encontro::candidates,
        encontro_list::list,
        encontro_list::export,
        encontro_list::authors,
        contract_advance::register,
        contract_advance::linkable,
        contract_advance::link,
        contract_advance::deduct,
        contract_advance::reverse,
        contract_advance::give_back,
        contract_advance::undo_return,
        partner_credit::use_on_bill,
        partner_credit::give_back,
        partner_credit::undo,
        settlement::register,
        settlement::list,
        settlement::get,
        settlement::remove,
        settlement::update,
        board_price::register,
        board_price::list,
        board_price::get,
        board_price::remove,
        settings::get,
        settings::default_due,
        settings::update,
        contract::register,
        contract::list,
        contract::next_number,
        contract::get,
        contract::update,
        contract::close,
        contract::reopen,
        contract::notices,
        contract::notice_seen,
        contract::tolerance,
        contract::tolerance_percent,
        contract::remove,
        contract::restore,
        partner_contract::register,
        partner_contract::list,
        partner_contract::next_number,
        partner_contract::sellers,
        partner_contract::eligible_sellers,
        partner_contract::linkable,
        partner_contract_attachment::send,
        partner_contract_attachment::file,
        partner_contract_attachment::preview,
        partner_contract_attachment::update,
        partner_contract_attachment::remove,
        partner_contract::seller_balance,
        partner_contract::get,
        partner_contract::update,
        partner_contract::close,
        partner_contract::reopen,
        partner_contract::remove,
        shareholder::list,
        shareholder::get,
        shareholder::list_farms,
        shareholder::set_farm,
        shareholder::set_reference_price,
        shareholder::register_bill_mark,
        shareholder::unmark_bill_mark,
        not_charged::preview,
        not_charged::register,
        not_charged::reverse,
        service_contract::register,
        service_contract::list,
        service_contract::next_number,
        service_contract::get,
        service_contract::update,
        service_contract::close,
        service_contract::reopen,
        service_contract::remove,
        service_contract::link_list,
        service_contract::link_register,
        service_contract::link_remove,
        service_contract::ticket_suggestions,
        service_contract::attachment_send,
        service_contract::attachment_file,
        service_contract::attachment_preview,
        service_contract::attachment_remove,
        shortfall_charge::list,
        shortfall_charge::get,
        shortfall_charge::approve,
        shortfall_charge::dismiss,
        service_statement::preview,
        service_statement::register,
        service_statement::list,
        service_statement::get,
        service_statement::reverse,
        contract_attachment::send,
        contract_attachment::file,
        contract_attachment::preview,
        contract_attachment::remove,
        fixation::register,
        fixation::list,
        fixation::get,
        fixation::remove,
        contract_link::register,
        contract_link::list,
        contract_link::get,
        contract_link::update,
        contract_link::remove,
        purchase::register,
        purchase::list,
        purchase::get,
        purchase::update,
        sale::list,
        sale::get,
        sale::update,
        sale::cancel,
        sale::set_allocations,
        sale::allocation_suggestion,
        company_withdrawal::list,
        company_withdrawal::update,
        withdrawal::list,
        withdrawal::get,
        withdrawal::update,
        withdrawal::cancel,
        withdrawal::link_partner_contract,
        withdrawal::unlink_partner_contract,
        input_purchase::register,
        input_purchase::list,
        input_purchase::alike,
        input_purchase::get,
        input_purchase::undo,
        input_purchase::receive,
        input_purchase::close_rest,
        input_purchase::reopen_rest,
        contracts_totals::totals,
        harvest_position::position,
        harvest_closing::preview,
        harvest_closing::close,
        harvest_closing::list,
        harvest_closing::get,
        harvest_closing::reopen,
        receiving_capacity::capacity,
        employee_payment::register,
        employee_payment::list,
        employee_payment::summary,
        employee_payment::advance_split,
        employee_payment::month_salary,
        employee_payment::get,
        employee_payment::cancel,
        employee_payment::deduct_advances,
        employee_payment::set_salary_lines,
        repeating_salary_lines::get,
        repeating_salary_lines::set,
        freight::register,
        freight::list,
        freight::get,
        freight::update,
        freight::remove,
        withholding::register,
        withholding::list,
        withholding::get,
        withholding::update,
        withholding::notices,
        withholding::remove,
        withholding::producer_get,
        withholding::producer_update,
        withholding::purchase_list,
        withholding::recompute_competence,
        withholding::guides,
        withholding::guides_waiting,
        withholding::purchases_waiting,
        broker_debit::list,
        broker_debit::get,
        broker_debit::confirm,
        broker_debit::decline,
        commission::list,
        commission::get,
        quality_standard::list,
        quality_standard::get,
        quality_standard::update,
    ),
    components(schemas(
        shareholder::PositionSummaryData,
        shareholder::ShareholderPositionListBody,
        shareholder::TitleLineData,
        shareholder::PayablePurchaseData,
        shareholder::PayableLineData,
        shareholder::PaidBillLineData,
        shareholder::GrainReferencePriceData,
        shareholder::GrainDebtLineData,
        shareholder::NotChargedKind,
        shareholder::NotChargedLineData,
        shareholder::CompanyOwesData,
        shareholder::PaidBillsData,
        shareholder::OpenReceivablesData,
        shareholder::AdvanceLineData,
        shareholder::AdvancesOwedData,
        shareholder::ReturnLineData,
        shareholder::ReturnsData,
        shareholder::GrainDebtsData,
        shareholder::ShareholderOwesData,
        shareholder::PositionNetData,
        shareholder::FarmDebtLineData,
        shareholder::PositionData,
        shareholder::ShareholderPositionBody,
        shareholder::ShareholderFarmChoiceData,
        shareholder::ShareholderFarmData,
        shareholder::ShareholderFarmListBody,
        shareholder::ShareholderFarmBody,
        shareholder::ShareholderFarmInput,
        shareholder::ReferencePriceBody,
        shareholder::ReferencePriceData,
        shareholder::ReferencePriceResponseBody,
        shareholder::BillMarkBody,
        shareholder::UnmarkBillMarkBody,
        shareholder::BillMarkData,
        shareholder::BillMarkResponseBody,
        common::TitleSummaryData,
        common::ContractSummaryData,
        common::ValueLeftData,
        common::RateValueData,
        common::RateBody,
        common::RateData,
        common::DeliveryCommissionData,
        account::BankBody,
        account::RegisterAccountBody,
        account::UpdateAccountBody,
        account::TransferBody,
        account::BankData,
        account::AccountData,
        account::AccountBody,
        account::AccountDetailData,
        account::AccountDetailBody,
        account::AccountTotalsData,
        account::AccountListMeta,
        account::AccountListBody,
        account::TransferData,
        account::TransferResultBody,
        card::OpeningDebtBody,
        card::RegisterCreditBody,
        card::CardBillData,
        card::CreditData,
        card::RegisterCardBody,
        card::UpdateCardBody,
        card::CardData,
        card::CardBody,
        card::CardListBody,
        card_preview::PreviewCardAccountsBody,
        card_preview::CardAccountAnswerBody,
        card_preview::CardAccountCreditBody,
        card_preview::CardAccountGroupData,
        card_preview::CardAccountUndecidedData,
        card_preview::CardAccountBillData,
        card_preview::CardAccountPaymentData,
        card_preview::CardAccountConversionData,
        card_preview::CardAccountPreviewData,
        card_preview::CardAccountsPreviewData,
        card_preview::CardAccountsPreviewBody,
        card_bill::CardBillLineData,
        card_bill::CardBillPaymentData,
        card_bill::CardBillPaymentBody,
        card_bill::PayCardBillBody,
        card_bill::CardBillDetailData,
        card_bill::CardBillDetailBody,
        card_bill::CardBillListBody,
        card_bill::CardBillToCloseData,
        card_bill::CardBillToCloseBody,
        card_bill::CardPurchaseBillData,
        card_bill::CardPurchaseBillsData,
        card_bill::CardPurchaseBillsBody,
        card_bill::CardBillCarryData,
        card_bill::CardReopenedBillData,
        card_entry::RegisterCardChargeBody,
        card_entry::RegisterCardRefundBody,
        card_entry::MoveCardEntryBody,
        card_entry::CarryCardBillBody,
        card_entry::CardEntryData,
        card_entry::CardEntryBody,
        card_label::RegisterCardLabelBody,
        card_label::UpdateCardLabelBody,
        card_label::CardLabelData,
        card_label::CardLabelBody,
        card_label::CardLabelListBody,
        paid_by_other::RegisterPaidByOtherBody,
        paid_by_other::PaidByOtherData,
        paid_by_other::PaidByOtherBody,
        title::InstallmentReimbursementData,
        settlement::SettlementCardLabelData,
        payable::PayableData,
        payable::PayableListBody,
        common::PaymentCardData,
        transaction::RegisterTransactionBody,
        transaction::UpdateTransactionBody,
        transaction::RemoveTransactionBody,
        transaction::TransactionData,
        transaction::TransactionIntercompanyData,
        transaction::TransactionBody,
        transaction::TransactionListBody,
        transaction::TransactionPeriodBalanceData,
        category::RegisterCategoryBody,
        category::UpdateCategoryBody,
        category::CategoryData,
        category::CategoryBody,
        category::CategoryListBody,
        category::CategoryReportLineData,
        category::CategoryReportBody,
        cash_forecast::ForecastAmountsData,
        cash_forecast::ForecastLineData,
        cash_forecast::ForecastPendingData,
        cash_forecast::CashForecastData,
        cash_forecast::CashForecastBody,
        expense_report::ExpenseRangeData,
        expense_report::ExpenseAmountsData,
        expense_report::ExpenseCategoryData,
        expense_report::ExpenseOutsideLineData,
        expense_report::ExpenseOutsideData,
        expense_report::TopSupplierData,
        expense_report::NoPayeeData,
        expense_report::OtherSuppliersData,
        expense_report::ExpenseSuppliersData,
        expense_report::ForgivenAmountsData,
        expense_report::ForgivenCategoryData,
        expense_report::ForgivenOutsideData,
        expense_report::ForgivenData,
        expense_report::ExpenseReportData,
        expense_report::ExpenseReportBody,
        title::InstallmentBody,
        title::RegisterTitleBody,
        title::UpdateTitleBody,
        title::InstallmentData,
        title::TitleData,
        title::NotChargedReversalData,
        title::NotChargedData,
        title::TitleDetailData,
        title::TitleBody,
        title::TitlePaymentAccountPixData,
        title::TitlePaymentAccountBankData,
        title::TitlePaymentAccountHolderData,
        title::TitlePaymentAccountData,
        title::TitleWithPaymentAccountData,
        title::TitleReversalLineData,
        title::TitleReversedPaymentData,
        title::TitleWaitingForNoteData,
        title::TitleWithPaymentAccountBody,
        title::TitleTotalsData,
        title::TitleIndicatorsData,
        title::TitleDocumentsData,
        title::TitleReversalData,
        title::TitleSettlementData,
        title::TitleListMeta,
        title::TitleListBody,
        title::RemovedTitleBody,
        encontro::EncontroPurpose,
        encontro::EncontroSideRefBody,
        encontro::RegisterEncontroBody,
        encontro::EncontroSideData,
        encontro::EncontroData,
        encontro::EncontroBody,
        encontro::EncontroCandidateData,
        encontro::EncontroCandidateListBody,
        settlement::RegisterSettlementBody,
        settlement::RemoveSettlementBody,
        settlement::SettlementBillData,
        settlement::SettlementData,
        settlement::SettlementOffsetData,
        settlement::SettlementIntercompanyData,
        settlement::SettlementBody,
        settlement::SettlementListBody,
        board_price::RegisterBoardPriceBody,
        board_price::BoardPriceData,
        board_price::BoardPriceBody,
        board_price::BoardPriceListBody,
        settings::UpdateSettingsBody,
        settings::SettingsData,
        settings::ShareholderData,
        settings::SettingsBody,
        settings::DefaultTermData,
        settings::DefaultDueData,
        settings::DefaultDueBody,
        settings::SettingsUpdateBody,
        settings::SettingsUpdateMeta,
        contract::BrokerageBody,
        contract::ContractBrokerageData,
        contract::BarterBody,
        contract::BarterPurchaseData,
        contract::BarterData,
        contract::RegisterContractBody,
        contract::UpdateContractBody,
        contract::ContractData,
        contract::ContractBody,
        contract_attachment::AttachmentMemberData,
        contract_attachment::ContractAttachmentData,
        contract_attachment::ContractAttachmentBody,
        contract_attachment::SendContractAttachmentForm,
        contract::ContractListBody,
        contract::ContractNumberData,
        contract::ContractNumberBody,
        partner_contract::RegisterPartnerContractBody,
        service_contract::ServiceLineBody,
        service_contract::RegisterServiceContractBody,
        service_contract::UpdateServiceContractBody,
        service_contract::ServiceContractReopenBody,
        service_contract::ServiceLineData,
        service_contract::ServiceFiguresData,
        service_contract::FlaggedTicketData,
        service_contract::ServiceContractData,
        service_contract::ServiceContractBody,
        service_contract::ServiceContractListBody,
        service_contract::WaiverBalanceData,
        service_contract::ServiceTicketLinkRemovedData,
        service_contract::ServiceTicketLinkRemovedBody,
        service_contract::ReducedShortfallChargeData,
        shortfall_charge::ShortfallReductionData,
        shortfall_charge::ShortfallChargeData,
        shortfall_charge::ShortfallChargeBody,
        shortfall_charge::ShortfallChargeListBody,
        shortfall_charge::ApproveShortfallChargeBody,
        shortfall_charge::DismissShortfallChargeBody,
        service_contract::ServiceContractNumberData,
        service_contract::ServiceContractNumberBody,
        service_contract::TicketSummaryData,
        service_contract::ServiceTicketLinkData,
        service_contract::ServiceTicketLinkListBody,
        service_contract::ServiceTicketLinksBody,
        service_contract::RegisterServiceTicketLinksBody,
        service_contract::ServiceTicketSuggestionsBody,
        service_contract::TicketErrorDetail,
        service_contract::TicketErrorBody,
        service_statement::PreviewServiceStatementBody,
        service_statement::RegisterServiceStatementBody,
        service_statement::StatementItemData,
        service_statement::StatementFlagData,
        service_statement::StatementPreviewData,
        service_statement::StatementPreviewBody,
        service_statement::StatementData,
        service_statement::StatementBody,
        service_statement::StatementListBody,
        partner_contract::UpdatePartnerContractBody,
        partner_contract::PartnerContractVersionBody,
        partner_contract::PartnerContractLoadData,
        partner_contract::PartnerContractData,
        partner_contract::PartnerContractBody,
        partner_contract::PartnerContractListBody,
        partner_contract::PartnerContractNumberData,
        partner_contract::PartnerContractNumberBody,
        partner_contract::PartnerContractSellerData,
        partner_contract::PartnerContractSellersBody,
        partner_contract::EligibleSellerData,
        partner_contract::EligibleSellersBody,
        partner_contract::SellerBalanceData,
        partner_contract::SellerBalanceBody,
        fixation::RegisterFixationBody,
        fixation::RemoveFixationBody,
        fixation::FixationData,
        fixation::FixationBody,
        fixation::FixationListBody,
        contract_link::RegisterContractLinkBody,
        contract_link::UpdateContractLinkBody,
        contract_link::LinkedContractData,
        contract_link::ContractLinkData,
        contract_link::ContractLinkBody,
        contract_link::ContractLinkListBody,
        contract_link::RemovedContractLinkData,
        contract_link::RemovedContractLinkBody,
        purchase::ProducerNoteData,
        purchase::SpotPriceBody,
        purchase::ContractPriceBody,
        purchase::RegisterPurchaseBody,
        purchase::UpdatePurchaseBody,
        purchase::SpotPriceData,
        purchase::PurchaseWithholdingData,
        purchase::PurchaseItemData,
        purchase::PurchaseOverContractData,
        purchase::LateNoteCaseData,
        purchase::LateNoteTaxData,
        purchase::LateNoteData,
        purchase::PurchaseData,
        purchase::PurchaseBody,
        purchase::PurchaseListBody,
        sale::UpdateSaleBody,
        sale::AllocationLineBody,
        sale::SetSaleAllocationsBody,
        sale::SuggestionCandidateData,
        sale::SuggestionLineData,
        sale::AllocationSuggestionData,
        sale::AllocationSuggestionBody,
        sale::SaleItemData,
        sale::SaleAllocationData,
        sale::SaleData,
        sale::SaleBody,
        sale::SaleListBody,
        sale::CancelSaleBody,
        company_withdrawal::UpdateCompanyWithdrawalBody,
        company_withdrawal::CompanyWithdrawalData,
        company_withdrawal::CompanyWithdrawalBody,
        company_withdrawal::CompanyWithdrawalTotals,
        company_withdrawal::CompanyWithdrawalListMeta,
        company_withdrawal::CompanyWithdrawalListBody,
        withdrawal::UpdateWithdrawalBody,
        withdrawal::WithdrawalChargeData,
        withdrawal::WithdrawalData,
        withdrawal::WithdrawalBody,
        withdrawal::WithdrawalPartnerContractData,
        withdrawal::WithdrawalWaiverData,
        withdrawal::WithdrawalWaiverAllocationData,
        withdrawal::LinkPartnerContractBody,
        withdrawal::WithdrawalListBody,
        input_purchase::InputPurchaseFreightBody,
        input_purchase::InputPurchaseItemBody,
        input_purchase::PaidFromBody,
        input_purchase::RegisterInputPurchaseBody,
        input_purchase::UndoInputPurchaseBody,
        input_purchase::RegisterInputReceiptItemBody,
        input_purchase::RegisterInputReceiptBody,
        input_purchase::CloseInputRestBody,
        input_purchase::ReopenInputRestBody,
        input_purchase::InputPurchaseItemData,
        input_purchase::InputUndoData,
        input_purchase::InputReceiptItemData,
        input_purchase::InputReceiptData,
        input_purchase::InputPurchaseClosingData,
        input_purchase::InputPurchaseData,
        input_purchase::InputPurchaseBody,
        input_purchase::InputPurchaseListBody,
        input_purchase::AlikeInputPurchaseData,
        input_purchase::AlikeInputPurchasesData,
        input_purchase::AlikeInputPurchasesBody,
        contracts_totals::TotalsFigureData,
        contracts_totals::TotalsSideData,
        contracts_totals::TotalsOpenData,
        contracts_totals::TotalsClosedData,
        contracts_totals::TotalsBasisData,
        contracts_totals::TotalsSituationData,
        contracts_totals::TotalsProductData,
        contracts_totals::TotalsGroupData,
        contracts_totals::ContractsTotalsBody,
        harvest_position::OwnerBalanceData,
        harvest_position::ProductPositionData,
        harvest_position::HarvestPositionTotals,
        harvest_position::HarvestPositionData,
        harvest_position::HarvestPositionBody,
        partner_contract::LinkableBody,
        partner_contract_attachment::PartnerContractAttachmentData,
        partner_contract_attachment::PartnerContractAttachmentBody,
        partner_contract_attachment::SendPartnerContractAttachmentForm,
        partner_contract_attachment::NameLoadBody,
        partner_contract::LinkableData,
        partner_contract::LinkableWithdrawalData,
        partner_contract::LinkableCurrentData,
        partner_contract::LinkableContractData,
        harvest_position::PartnerContractPositionProduct,
        harvest_position::PartnerContractPositionLine,
        harvest_position::PartnerContractPositionTotals,
        harvest_position::HarvestPositionClosingData,
        harvest_closing::ClosingOwnerData,
        harvest_closing::ClosingTicketData,
        harvest_closing::ClosingProductData,
        harvest_closing::ClosingTotals,
        harvest_closing::HarvestClosingData,
        harvest_closing::OutsideStockData,
        harvest_closing::PreviewProductData,
        harvest_closing::HarvestClosingPreviewData,
        harvest_closing::HarvestClosingBody,
        harvest_closing::HarvestClosingPreviewBody,
        harvest_closing::HarvestClosingListBody,
        harvest_closing::ClosingProductBody,
        harvest_closing::CloseHarvestBody,
        harvest_closing::ReopenHarvestClosingBody,
        receiving_capacity::AccountBalanceData,
        receiving_capacity::ThirdPartyGrainData,
        receiving_capacity::ServiceClientData,
        receiving_capacity::ProductCapacityData,
        receiving_capacity::MissingBoardPriceData,
        receiving_capacity::PaymentTermsData,
        receiving_capacity::ReceivingCapacityData,
        receiving_capacity::ReceivingCapacityBody,
        employee_payment::RegisterEmployeePaymentBody,
        employee_payment::EmployeePaymentData,
        employee_payment::AdvanceCarryData,
        employee_payment::AdvanceDeductionData,
        employee_payment::OtherMonthAdvanceData,
        employee_payment::EmployeePaymentBody,
        employee_payment::SalaryLineData,
        employee_payment::SalaryLineBody,
        employee_payment::SetSalaryLinesBody,
        repeating_salary_lines::RepeatingLineData,
        repeating_salary_lines::RepeatingPeriodData,
        repeating_salary_lines::RepeatingSalaryLinesData,
        repeating_salary_lines::RepeatingSalaryLinesBody,
        repeating_salary_lines::RepeatingLineBody,
        repeating_salary_lines::SetRepeatingSalaryLinesBody,
        employee_payment::RegisteredEmployeePaymentBody,
        employee_payment::SalaryDuplicateData,
        employee_payment::SalaryDuplicateOutcomeData,
        employee_payment::EmployeePaymentTotals,
        employee_payment::EmployeePaymentListMeta,
        employee_payment::EmployeePaymentListBody,
        employee_payment::EmployeeMonthData,
        employee_payment::EmployeePaymentSummaryBody,
        employee_payment::AdvanceSplitPartData,
        employee_payment::AdvanceSplitData,
        employee_payment::NoDeductionReasonData,
        employee_payment::AdvanceSplitBody,
        employee_payment::MonthSalaryData,
        employee_payment::MonthSalaryBody,
        freight::FreightPaymentBody,
        freight::RegisterFreightBody,
        freight::UpdateFreightBody,
        freight::FreightPaymentData,
        freight::FreightData,
        freight::FreightBody,
        freight::FreightListBody,
        withholding::RegisterWithholdingTaxBody,
        withholding::UpdateWithholdingTaxBody,
        withholding::WithholdingTaxData,
        withholding::WithholdingTaxBody,
        withholding::WithholdingTaxUpdateBody,
        withholding::WithholdingNoticeData,
        withholding::WithholdingNoticesBody,
        withholding::WithholdingTaxUpdateMeta,
        withholding::WithholdingTaxListBody,
        withholding::ProducerWithholdingTaxData,
        withholding::ProducerWithholdingsData,
        withholding::ProducerWithholdingsBody,
        withholding::ProducerWithholdingSettingBody,
        withholding::UpdateProducerWithholdingsBody,
        withholding::WithheldAmountData,
        withholding::WithheldTotalData,
        withholding::WithheldAmountListMeta,
        withholding::WithheldAmountListBody,
        withholding::RecomputeCompetenceBody,
        withholding::RecomputeAmountData,
        withholding::RecomputeItemData,
        withholding::RecomputeMonthData,
        withholding::RecomputeGuideAmountsData,
        withholding::RecomputeGuideData,
        withholding::IgnoredNoteData,
        withholding::RecomputeSummaryData,
        withholding::RecomputeCompetenceData,
        withholding::RecomputeCompetenceResultBody,
        withholding::WithholdingGuideData,
        withholding::WithholdingGuideListMeta,
        withholding::WithholdingGuideListBody,
        withholding::GuideWaitingForNoteData,
        withholding::GuideWaitingForNoteListMeta,
        withholding::GuideWaitingForNoteListBody,
        withholding::PurchaseWaitingForNoteData,
        withholding::PurchaseWaitingForNoteListBody,
        purchase::CompetenceWarningData,
        broker_debit::BrokerDebitChangeData,
        broker_debit::BrokerDebitData,
        broker_debit::BrokerDebitEventData,
        broker_debit::BrokerDebitDetailData,
        broker_debit::BrokerDebitBody,
        broker_debit::BrokerDebitListBody,
        broker_debit::ConfirmBrokerDebitBody,
        broker_debit::DeclineBrokerDebitBody,
        commission::CommissionData,
        commission::CommissionBody,
        commission::CommissionTotalsData,
        commission::CommissionListMeta,
        commission::CommissionListBody,
        quality_standard::QualityLimitBody,
        quality_standard::QualityItemBody,
        quality_standard::UpdateQualityStandardBody,
        quality_standard::QualityLimitData,
        quality_standard::QualityItemData,
        quality_standard::QualityStandardData,
        quality_standard::QualityStandardBody,
        quality_standard::QualityStandardListBody,
        attach_targets::AttachTargetsBody,
        sharing::OtherCompanyData,
        sharing::LinkAccountData,
        sharing::SharingLinkData,
        sharing::SharingLinkBody,
        sharing::SharingLinkListBody,
        sharing::OfferedAccountData,
        sharing::OfferedAccountListBody,
        sharing::RegisterSharingLinkBody,
        sharing::RegisterAccountOfferBody,
        intercompany::RegisterIntercompanyPaymentBody,
        intercompany::RemoveIntercompanyPaymentBody,
        intercompany::IntercompanyExpenseData,
        intercompany::IntercompanyAccountData,
        intercompany::IntercompanyPaymentData,
        intercompany::RegisterIntercompanyRefundBody,
        intercompany::IntercompanyRefundData,
        intercompany::IntercompanyRefundBody,
        intercompany::IntercompanyPaymentBody,
        intercompany::IntercompanyPaymentListBody,
        intercompany_not_charged::IntercompanySettlementKind,
        intercompany_not_charged::IntercompanySettlementPreviewBody,
        intercompany_not_charged::RegisterIntercompanySettlementBody,
        intercompany_not_charged::ReverseIntercompanySettlementBody,
        intercompany_not_charged::IntercompanySettlementThisCompanyData,
        intercompany_not_charged::IntercompanySettlementOtherCompanyData,
        intercompany_not_charged::IntercompanySettlementPreviewData,
        intercompany_not_charged::IntercompanySettlementPreviewResponseBody,
        intercompany_not_charged::IntercompanySettlementReversalData,
        intercompany_not_charged::IntercompanySettlementData,
        intercompany_not_charged::IntercompanySettlementBody,
        intercompany_both_sides::SettleBothSidesBody,
        intercompany_both_sides::SettledBothSidesData,
        intercompany_both_sides::SettledBothSidesBody,
        intercompany_both_sides::ReverseBothSidesBody,
        intercompany_both_sides::OtherCompanyAccountData,
        intercompany_both_sides::BothSidesTermsData,
        intercompany_both_sides::BothSidesTermsBody,
        intercompany_both_sides::DifferingBalanceData,
        intercompany_both_sides::DifferingBalanceListBody,
        attach_targets::AttachTargetsData,
        attach_targets::AttachTargetData,
        attach_targets::AttachLabelData,
        attach_targets::TitleLabelData,
        attach_targets::SettlementLabelData,
        attach_targets::ContractLabelData,
        not_charged::NotChargedBody,
        not_charged::RegisterNotChargedBody,
        not_charged::ReverseOffsetBody,
        not_charged::NotChargedPreviewTitleData,
        not_charged::NotChargedInstallmentData,
        not_charged::NotChargedLiveCommissionData,
        not_charged::NotChargedBrokerPayableData,
        not_charged::NotChargedCommissionData,
        not_charged::NotChargedPreviewData,
        not_charged::NotChargedPreviewBody,
        not_charged::NotChargedTitleBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "finance", description = "Accounts, payables and receivables, contracts, the lousa, purchases, sales, withdrawals, input purchases, freight, the taxes withheld on purchases, and the brokers' commissions"))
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
mod attach_targets_tests;
#[cfg(test)]
mod document_tests;
#[cfg(test)]
mod intercompany_tests;
#[cfg(test)]
mod money_retry_tests;
#[cfg(test)]
mod not_charged_http_tests;
#[cfg(test)]
mod not_charged_retry_tests;
#[cfg(test)]
mod partner_credit_tests;
#[cfg(test)]
mod qa_intercompany_tests;
#[cfg(test)]
mod qa_service_tests;
#[cfg(test)]
mod register_retry_tests;
#[cfg(test)]
mod sharing_tests;
#[cfg(test)]
mod shortfall_charge_tests;
#[cfg(test)]
mod staged_upload_tests;
#[cfg(test)]
mod statement_http_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod title_from_fiscal_note_tests;
#[cfg(test)]
mod title_retry_tests;
#[cfg(test)]
mod unsaved_commit_tests;

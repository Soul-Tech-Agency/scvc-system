mod import;
mod invoice;
mod invoice_future_delivery;
mod invoice_input_purchase_draft;
mod invoice_purchase_draft;
mod invoice_recipients;
mod invoice_ticket;
mod number_voiding;
mod partner_tax_profile;
mod product_tax;
mod profile;
mod tax_profile;
mod tax_rule;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch, post, put};
use shared_kernel::http::error_response;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::gateways::certificate_cipher::CertificateCipher;
use crate::application::gateways::certificate_reader::CertificateReader;
use crate::application::gateways::nfe_gateway::NfeGateway;
use crate::application::gateways::note_reader::NoteReader;
use crate::application::ports::tax_rule_history::{TaxRuleHistory, UnwiredTaxRuleHistory};
use crate::application::usecases::import::ImportDeps;
use crate::application::usecases::import::confirm::ConfirmImportUseCase;
use crate::application::usecases::import::content::ImportFileContentUseCase;
use crate::application::usecases::import::create::CreateImportUseCase;
use crate::application::usecases::import::discard::DiscardImportUseCase;
use crate::application::usecases::import::get::GetImportUseCase;
use crate::application::usecases::import::list::ListImportsUseCase;
use crate::application::usecases::import::patch::PatchImportFileUseCase;
use crate::application::usecases::import::summary::ImportSummaryUseCase;
use crate::application::usecases::import::upload::UploadImportFileUseCase;
use crate::application::usecases::invoice::attach::AttachInvoiceUseCase;
use crate::application::usecases::invoice::cancel::CancelInvoiceUseCase;
use crate::application::usecases::invoice::correct::CorrectInvoiceUseCase;
use crate::application::usecases::invoice::correction_file::DownloadCorrectionUseCase;
use crate::application::usecases::invoice::correction_preview::PreviewCorrectionUseCase;
use crate::application::usecases::invoice::download::DownloadInvoiceUseCase;
use crate::application::usecases::invoice::future_delivery::FutureDeliveryUseCase;
use crate::application::usecases::invoice::get::GetInvoiceUseCase;
use crate::application::usecases::invoice::input_purchase_draft::InputPurchaseDraftUseCase;
use crate::application::usecases::invoice::issue::IssueInvoiceUseCase;
use crate::application::usecases::invoice::issuing::IssuingDeps;
use crate::application::usecases::invoice::list::ListInvoicesUseCase;
use crate::application::usecases::invoice::partner_draft::PartnerDraftUseCase;
use crate::application::usecases::invoice::preview::PreviewInvoiceUseCase;
use crate::application::usecases::invoice::purchase_draft::{
    PurchaseDraftDeps, PurchaseDraftUseCase,
};
use crate::application::usecases::invoice::purge::PurgeInvoiceUseCase;
use crate::application::usecases::invoice::recipients::ListRecipientsUseCase;
use crate::application::usecases::invoice::remove::RemoveInvoiceUseCase;
use crate::application::usecases::invoice::retry::RetryInvoiceUseCase;
use crate::application::usecases::invoice::ticket::{TieTicketUseCase, UntieTicketUseCase};
use crate::application::usecases::invoice::update::UpdateInvoiceUseCase;
use crate::application::usecases::number_voiding::download::DownloadVoidingUseCase;
use crate::application::usecases::number_voiding::list::ListVoidingsUseCase;
use crate::application::usecases::number_voiding::preview::PreviewVoidingUseCase;
use crate::application::usecases::number_voiding::register::VoidNumbersUseCase;
use crate::application::usecases::partner_tax_profile::get::GetPartnerTaxProfileUseCase;
use crate::application::usecases::partner_tax_profile::list::ListPartnerTaxProfilesUseCase;
use crate::application::usecases::partner_tax_profile::update::UpdatePartnerTaxProfileUseCase;
use crate::application::usecases::product_tax::get::GetProductTaxUseCase;
use crate::application::usecases::product_tax::list::ListProductTaxesUseCase;
use crate::application::usecases::product_tax::update::UpdateProductTaxUseCase;
use crate::application::usecases::profile::get::GetProfileUseCase;
use crate::application::usecases::profile::set_certificate::SetCertificateUseCase;
use crate::application::usecases::profile::set_environment::SetEnvironmentUseCase;
use crate::application::usecases::profile::update::UpdateProfileUseCase;
use crate::application::usecases::tax_profile::get::GetTaxProfileUseCase;
use crate::application::usecases::tax_profile::list::ListTaxProfilesUseCase;
use crate::application::usecases::tax_profile::register::RegisterTaxProfileUseCase;
use crate::application::usecases::tax_profile::remove::RemoveTaxProfileUseCase;
use crate::application::usecases::tax_profile::update::UpdateTaxProfileUseCase;
use crate::application::usecases::tax_rule::get::GetTaxRuleUseCase;
use crate::application::usecases::tax_rule::list::ListTaxRulesUseCase;
use crate::application::usecases::tax_rule::register::RegisterTaxRuleUseCase;
use crate::application::usecases::tax_rule::remove::RemoveTaxRuleUseCase;
use crate::application::usecases::tax_rule::update::UpdateTaxRuleUseCase;
use crate::application::usecases::tax_rule::versions::{
    ListTaxRuleVersionsUseCase, RegisterTaxRuleVersionUseCase, RemoveTaxRuleVersionUseCase,
    TaxRuleHistoryUseCase, UpdateTaxRuleVersionUseCase,
};
use crate::enterprise::value_objects::import::UPLOAD_BODY_LIMIT;
use crate::infra::database::customer_tax_profile_repository::PgCustomerTaxProfileRepository;
use crate::infra::database::fiscal_profile_repository::PgFiscalProfileRepository;
use crate::infra::database::import_repository::PgImportRepository;
use crate::infra::database::invoice_repository::PgInvoiceRepository;
use crate::infra::database::partner_tax_profile_repository::PgPartnerTaxProfileRepository;
use crate::infra::database::product_tax_repository::PgProductTaxRepository;
use crate::infra::database::tax_rule_repository::PgTaxRuleRepository;
use crate::infra::{FiscalGateways, FiscalPorts};

const BAD_REQUEST: &str = "Requisição inválida.";
const UPLOAD_LIMIT: usize = 7 * 1024 * 1024;
const CERTIFICATE_BODY_LIMIT: usize = 128 * 1024;

fn bad_request() -> Response {
    error_response(StatusCode::BAD_REQUEST, "bad_request", BAD_REQUEST)
}

struct UseCases {
    get_profile: GetProfileUseCase,
    update_profile: UpdateProfileUseCase,
    set_certificate: SetCertificateUseCase,
    set_environment: SetEnvironmentUseCase,
    get_product_tax: GetProductTaxUseCase,
    list_product_taxes: ListProductTaxesUseCase,
    update_product_tax: UpdateProductTaxUseCase,
    register_tax_profile: RegisterTaxProfileUseCase,
    get_tax_profile: GetTaxProfileUseCase,
    list_tax_profiles: ListTaxProfilesUseCase,
    update_tax_profile: UpdateTaxProfileUseCase,
    remove_tax_profile: RemoveTaxProfileUseCase,
    get_partner_tax_profile: GetPartnerTaxProfileUseCase,
    list_partner_tax_profiles: ListPartnerTaxProfilesUseCase,
    update_partner_tax_profile: UpdatePartnerTaxProfileUseCase,
    register_tax_rule: RegisterTaxRuleUseCase,
    get_tax_rule: GetTaxRuleUseCase,
    list_tax_rules: ListTaxRulesUseCase,
    update_tax_rule: UpdateTaxRuleUseCase,
    remove_tax_rule: RemoveTaxRuleUseCase,
    list_tax_rule_versions: ListTaxRuleVersionsUseCase,
    register_tax_rule_version: RegisterTaxRuleVersionUseCase,
    update_tax_rule_version: UpdateTaxRuleVersionUseCase,
    remove_tax_rule_version: RemoveTaxRuleVersionUseCase,
    tax_rule_history: TaxRuleHistoryUseCase,
    attach_invoice: AttachInvoiceUseCase,
    issue_invoice: IssueInvoiceUseCase,
    retry_invoice: RetryInvoiceUseCase,
    preview_invoice: PreviewInvoiceUseCase,
    list_recipients: ListRecipientsUseCase,
    cancel_invoice: CancelInvoiceUseCase,
    correct_invoice: CorrectInvoiceUseCase,
    preview_correction: PreviewCorrectionUseCase,
    download_correction: DownloadCorrectionUseCase,
    void_numbers: VoidNumbersUseCase,
    preview_voiding: PreviewVoidingUseCase,
    list_voidings: ListVoidingsUseCase,
    download_voiding: DownloadVoidingUseCase,
    get_invoice: GetInvoiceUseCase,
    list_invoices: ListInvoicesUseCase,
    download_invoice: DownloadInvoiceUseCase,
    update_invoice: UpdateInvoiceUseCase,
    remove_invoice: RemoveInvoiceUseCase,
    purge_invoice: PurgeInvoiceUseCase,
    future_delivery: FutureDeliveryUseCase,
    input_purchase_draft: InputPurchaseDraftUseCase,
    partner_draft: PartnerDraftUseCase,
}

type FiscalState = axum::extract::State<Arc<UseCases>>;

pub struct Engines {
    pub nfe: Arc<dyn NfeGateway>,
    pub cipher: Arc<dyn CertificateCipher>,
    pub reader: Arc<dyn CertificateReader>,
    pub notes: Arc<dyn NoteReader>,
}

pub fn import_deps(
    pool: &PgPool,
    ports: &FiscalPorts,
    notes: Arc<dyn NoteReader>,
    file_storage: Arc<dyn FileStorage>,
) -> ImportDeps {
    ImportDeps {
        imports: Arc::new(
            PgImportRepository::new(pool.clone()).with_closed_months(ports.closed_months.clone()),
        ),
        invoices: Arc::new(
            PgInvoiceRepository::new(pool.clone()).with_closed_months(ports.closed_months.clone()),
        ),
        storage: file_storage,
        reader: notes,
        companies: ports.companies.clone(),
        partners: ports.partners.clone(),
        finance: ports.finance.clone(),
        documents: ports.documents.clone(),
        keys: ports.keys.clone(),
    }
}

fn import_router(deps: Arc<ImportDeps>) -> Router {
    let usecases = import::ImportUseCases {
        create: CreateImportUseCase::new(deps.clone()),
        list: ListImportsUseCase::new(deps.clone()),
        get: GetImportUseCase::new(deps.clone()),
        upload: UploadImportFileUseCase::new(deps.clone()),
        patch: PatchImportFileUseCase::new(deps.clone()),
        content: ImportFileContentUseCase::new(deps.clone()),
        discard: DiscardImportUseCase::new(deps.clone()),
        confirm: ConfirmImportUseCase::new(deps.clone()),
        summary: ImportSummaryUseCase::new(deps),
    };
    Router::new()
        .route("/invoice-imports", post(import::create).get(import::list))
        .route(
            "/invoice-imports/{id}",
            get(import::get).delete(import::discard),
        )
        .route(
            "/invoice-imports/{id}/files",
            post(import::upload).layer(DefaultBodyLimit::max(UPLOAD_BODY_LIMIT)),
        )
        .route(
            "/invoice-imports/{id}/files/{file_id}",
            patch(import::patch).delete(import::discard_file),
        )
        .route(
            "/invoice-imports/{id}/files/{file_id}/content",
            get(import::content),
        )
        .route("/invoice-imports/{id}/confirm", post(import::confirm))
        .route("/invoice-imports/{id}/summary.csv", get(import::summary))
        .with_state(Arc::new(usecases))
}

pub fn issuing_deps(pool: &PgPool, ports: &FiscalPorts, engines: &Engines) -> IssuingDeps {
    IssuingDeps {
        profiles: Arc::new(PgFiscalProfileRepository::new(pool.clone())),
        invoices: Arc::new(
            PgInvoiceRepository::new(pool.clone()).with_closed_months(ports.closed_months.clone()),
        ),
        product_taxes: Arc::new(PgProductTaxRepository::new(pool.clone())),
        tax_profiles: Arc::new(PgCustomerTaxProfileRepository::new(pool.clone())),
        partner_tax_profiles: Arc::new(PgPartnerTaxProfileRepository::new(pool.clone())),
        tax_rules: Arc::new(PgTaxRuleRepository::new(pool.clone())),
        finance: ports.finance.clone(),
        partners: ports.partners.clone(),
        catalog: ports.products.clone(),
        tickets: ports.tickets.clone(),
        companies: ports.companies.clone(),
        gateway: engines.nfe.clone(),
        cipher: engines.cipher.clone(),
    }
}

pub fn router(
    pool: PgPool,
    ports: FiscalPorts,
    gateways: FiscalGateways,
    file_storage: Arc<dyn FileStorage>,
    retention_purge: bool,
) -> Router {
    router_with_history(
        pool,
        ports,
        gateways,
        file_storage,
        retention_purge,
        Arc::new(UnwiredTaxRuleHistory),
    )
}

pub fn router_with_history(
    pool: PgPool,
    ports: FiscalPorts,
    gateways: FiscalGateways,
    file_storage: Arc<dyn FileStorage>,
    retention_purge: bool,
    history: Arc<dyn TaxRuleHistory>,
) -> Router {
    router_with(
        pool,
        ports,
        gateways.engines(),
        file_storage,
        retention_purge,
        history,
    )
}

/// A note's scale ticket, for the companies that have a scale (`INVOICE_TICKET_COMPANY_KINDS`).
pub fn invoice_tickets_router(pool: PgPool, ports: FiscalPorts) -> Router {
    let invoices = Arc::new(PgInvoiceRepository::new(pool).with_closed_months(ports.closed_months));
    let usecases = invoice_ticket::TicketUseCases {
        tie: TieTicketUseCase::new(
            invoices.clone(),
            ports.finance.clone(),
            ports.companies,
            ports.tickets,
        ),
        untie: UntieTicketUseCase::new(invoices, ports.finance),
    };
    Router::new()
        .route(
            "/invoices/{id}/ticket",
            put(invoice_ticket::set).delete(invoice_ticket::remove),
        )
        .with_state(Arc::new(usecases))
}

/// What a note fills in the purchase of its grain, for the companies that buy it
/// (`PURCHASE_DRAFT_COMPANY_KINDS`).
pub fn purchase_draft_router(
    pool: PgPool,
    ports: FiscalPorts,
    gateways: FiscalGateways,
    file_storage: Arc<dyn FileStorage>,
) -> Router {
    let usecase = PurchaseDraftUseCase::new(PurchaseDraftDeps {
        invoices: Arc::new(
            PgInvoiceRepository::new(pool.clone()).with_closed_months(ports.closed_months),
        ),
        product_taxes: Arc::new(PgProductTaxRepository::new(pool)),
        partners: ports.partners,
        finance: ports.finance,
        companies: ports.companies,
        catalog: ports.products,
        tickets: ports.tickets,
        reader: gateways.engines().notes,
        storage: file_storage,
    });
    Router::new()
        .route(
            "/invoices/{id}/purchase-draft",
            get(invoice_purchase_draft::get),
        )
        .with_state(Arc::new(usecase))
}

fn router_with(
    pool: PgPool,
    ports: FiscalPorts,
    engines: Engines,
    file_storage: Arc<dyn FileStorage>,
    retention_purge: bool,
    history: Arc<dyn TaxRuleHistory>,
) -> Router {
    let deps = Arc::new(issuing_deps(&pool, &ports, &engines));
    let imports = import_router(Arc::new(import_deps(
        &pool,
        &ports,
        engines.notes.clone(),
        file_storage.clone(),
    )));
    let profiles = deps.profiles.clone();
    let invoices = deps.invoices.clone();
    let product_taxes = deps.product_taxes.clone();
    let tax_profiles = deps.tax_profiles.clone();
    let partner_tax_profiles = deps.partner_tax_profiles.clone();
    let tax_rules = deps.tax_rules.clone();

    let usecases = UseCases {
        get_profile: GetProfileUseCase::new(profiles.clone(), ports.companies.clone()),
        update_profile: UpdateProfileUseCase::new(
            profiles.clone(),
            invoices.clone(),
            ports.companies.clone(),
        ),
        set_certificate: SetCertificateUseCase::new(
            profiles.clone(),
            ports.companies.clone(),
            engines.reader.clone(),
            engines.cipher.clone(),
        ),
        set_environment: SetEnvironmentUseCase::new(profiles, ports.companies.clone()),
        get_product_tax: GetProductTaxUseCase::new(product_taxes.clone(), ports.products.clone()),
        list_product_taxes: ListProductTaxesUseCase::new(
            product_taxes.clone(),
            ports.products.clone(),
        ),
        update_product_tax: UpdateProductTaxUseCase::new(product_taxes, ports.products.clone()),
        register_tax_profile: RegisterTaxProfileUseCase::new(tax_profiles.clone()),
        get_tax_profile: GetTaxProfileUseCase::new(tax_profiles.clone()),
        list_tax_profiles: ListTaxProfilesUseCase::new(tax_profiles.clone()),
        update_tax_profile: UpdateTaxProfileUseCase::new(tax_profiles.clone()),
        remove_tax_profile: RemoveTaxProfileUseCase::new(tax_profiles.clone()),
        get_partner_tax_profile: GetPartnerTaxProfileUseCase::new(
            partner_tax_profiles.clone(),
            tax_profiles.clone(),
            ports.partners.clone(),
        ),
        list_partner_tax_profiles: ListPartnerTaxProfilesUseCase::new(
            partner_tax_profiles.clone(),
            tax_profiles.clone(),
            ports.partners.clone(),
        ),
        update_partner_tax_profile: UpdatePartnerTaxProfileUseCase::new(
            partner_tax_profiles,
            tax_profiles.clone(),
            ports.partners.clone(),
        ),
        register_tax_rule: RegisterTaxRuleUseCase::new(tax_rules.clone(), tax_profiles.clone()),
        get_tax_rule: GetTaxRuleUseCase::new(tax_rules.clone(), tax_profiles.clone()),
        list_tax_rules: ListTaxRulesUseCase::new(tax_rules.clone(), tax_profiles.clone()),
        update_tax_rule: UpdateTaxRuleUseCase::new(tax_rules.clone(), tax_profiles),
        remove_tax_rule: RemoveTaxRuleUseCase::new(tax_rules.clone()),
        list_tax_rule_versions: ListTaxRuleVersionsUseCase::new(tax_rules.clone()),
        register_tax_rule_version: RegisterTaxRuleVersionUseCase::new(tax_rules.clone()),
        update_tax_rule_version: UpdateTaxRuleVersionUseCase::new(tax_rules.clone()),
        remove_tax_rule_version: RemoveTaxRuleVersionUseCase::new(tax_rules.clone()),
        tax_rule_history: TaxRuleHistoryUseCase::new(tax_rules.clone(), history),
        attach_invoice: AttachInvoiceUseCase::new(
            invoices.clone(),
            ports.finance.clone(),
            engines.notes.clone(),
            ports.companies.clone(),
            file_storage.clone(),
        ),
        issue_invoice: IssueInvoiceUseCase::new(deps.clone()),
        retry_invoice: RetryInvoiceUseCase::new(deps.clone()),
        preview_invoice: PreviewInvoiceUseCase::new(deps.clone()),
        list_recipients: ListRecipientsUseCase::new(deps.clone()),
        cancel_invoice: CancelInvoiceUseCase::new(deps.clone()),
        correct_invoice: CorrectInvoiceUseCase::new(deps.clone()),
        preview_correction: PreviewCorrectionUseCase::new(deps.clone()),
        download_correction: DownloadCorrectionUseCase::new(invoices.clone()),
        void_numbers: VoidNumbersUseCase::new(deps.clone()),
        preview_voiding: PreviewVoidingUseCase::new(deps.clone()),
        list_voidings: ListVoidingsUseCase::new(invoices.clone(), ports.members.clone()),
        download_voiding: DownloadVoidingUseCase::new(invoices.clone()),
        get_invoice: GetInvoiceUseCase::new(
            invoices.clone(),
            tax_rules.clone(),
            ports.finance.clone(),
            ports.partners.clone(),
            ports.members.clone(),
            ports.tickets.clone(),
            file_storage.clone(),
            retention_purge,
        ),
        list_invoices: ListInvoicesUseCase::new(
            invoices.clone(),
            tax_rules,
            ports.finance.clone(),
            ports.partners.clone(),
        ),
        download_invoice: DownloadInvoiceUseCase::new(
            invoices.clone(),
            engines.nfe.clone(),
            file_storage.clone(),
            ports.finance.clone(),
        ),
        update_invoice: UpdateInvoiceUseCase::new(
            invoices.clone(),
            ports.finance.clone(),
            ports.tickets.clone(),
        ),
        remove_invoice: RemoveInvoiceUseCase::new(invoices.clone(), ports.finance.clone()),
        purge_invoice: PurgeInvoiceUseCase::new(invoices.clone()),
        future_delivery: FutureDeliveryUseCase::new(
            invoices.clone(),
            ports.finance.clone(),
            ports.companies.clone(),
            file_storage.clone(),
        ),
        input_purchase_draft: InputPurchaseDraftUseCase::new(PurchaseDraftDeps {
            invoices: invoices.clone(),
            product_taxes: deps.product_taxes.clone(),
            partners: ports.partners.clone(),
            finance: ports.finance.clone(),
            companies: ports.companies.clone(),
            catalog: ports.products.clone(),
            tickets: ports.tickets.clone(),
            reader: engines.notes.clone(),
            storage: file_storage.clone(),
        }),
        partner_draft: PartnerDraftUseCase::new(
            invoices,
            ports.partners.clone(),
            ports.finance.clone(),
            engines.notes.clone(),
            file_storage,
        ),
    };

    Router::new()
        .route("/fiscal-profile", get(profile::get).patch(profile::update))
        .route(
            "/fiscal-profile/certificate",
            post(profile::set_certificate).layer(DefaultBodyLimit::max(CERTIFICATE_BODY_LIMIT)),
        )
        .route(
            "/fiscal-profile/environment",
            post(profile::set_environment),
        )
        .route("/product-taxes", get(product_tax::list))
        .route(
            "/product-taxes/{product_id}",
            get(product_tax::get).patch(product_tax::update),
        )
        .route(
            "/tax-profiles",
            post(tax_profile::register).get(tax_profile::list),
        )
        .route(
            "/tax-profiles/{id}",
            get(tax_profile::get)
                .patch(tax_profile::update)
                .delete(tax_profile::remove),
        )
        .route("/partner-tax-profiles", get(partner_tax_profile::list))
        .route(
            "/partner-tax-profiles/{partner_id}",
            get(partner_tax_profile::get).patch(partner_tax_profile::update),
        )
        .route("/tax-rules", post(tax_rule::register).get(tax_rule::list))
        .route(
            "/tax-rules/{id}",
            get(tax_rule::get)
                .patch(tax_rule::update)
                .delete(tax_rule::remove),
        )
        .route(
            "/tax-rules/{id}/versions",
            get(tax_rule::versions).post(tax_rule::register_version),
        )
        .route(
            "/tax-rules/{id}/versions/{version_id}",
            axum::routing::patch(tax_rule::update_version).delete(tax_rule::remove_version),
        )
        .route("/tax-rules/{id}/history", get(tax_rule::history))
        .route(
            "/invoices",
            post(invoice::attach)
                .layer(DefaultBodyLimit::max(UPLOAD_LIMIT))
                .get(invoice::list),
        )
        .route("/invoices/issue", post(invoice::issue))
        .route("/invoices/issue/preview", post(invoice::issue_preview))
        .route("/invoices/issue/recipients", get(invoice_recipients::list))
        .route(
            "/invoices/{id}",
            get(invoice::get)
                .patch(invoice::update)
                .delete(invoice::remove),
        )
        .route("/invoices/{id}/retry", post(invoice::retry))
        .route("/invoices/{id}/retry/preview", post(invoice::retry_preview))
        .route("/invoices/{id}/cancel", post(invoice::cancel))
        .route("/invoices/{id}/corrections", post(invoice::correct))
        .route(
            "/invoices/{id}/corrections/preview",
            post(invoice::correct_preview),
        )
        .route(
            "/invoices/{id}/corrections/{sequence}/xml",
            get(invoice::correction_xml),
        )
        .route("/invoices/{id}/purge", post(invoice::purge))
        .route("/invoices/{id}/xml", get(invoice::xml))
        .route("/invoices/{id}/pdf", get(invoice::pdf))
        .route("/invoices/{id}/partner-draft", get(invoice::partner_draft))
        .route(
            "/invoices/{id}/future-delivery",
            get(invoice_future_delivery::get),
        )
        .route(
            "/invoices/{id}/input-purchase-draft",
            get(invoice_input_purchase_draft::get),
        )
        .route(
            "/number-voidings",
            post(number_voiding::register).get(number_voiding::list),
        )
        .route("/number-voidings/preview", post(number_voiding::preview))
        .route("/number-voidings/{id}/xml", get(number_voiding::xml))
        .with_state(Arc::new(usecases))
        .merge(imports)
}

#[derive(OpenApi)]
#[openapi(
    paths(
        profile::get,
        profile::update,
        profile::set_certificate,
        profile::set_environment,
        product_tax::list,
        product_tax::get,
        product_tax::update,
        tax_profile::register,
        tax_profile::list,
        tax_profile::get,
        tax_profile::update,
        tax_profile::remove,
        partner_tax_profile::list,
        partner_tax_profile::get,
        partner_tax_profile::update,
        import::create,
        import::list,
        import::get,
        import::upload,
        import::patch,
        import::content,
        import::discard,
        import::discard_file,
        import::confirm,
        import::summary,
        tax_rule::register,
        tax_rule::list,
        tax_rule::get,
        tax_rule::update,
        tax_rule::remove,
        tax_rule::versions,
        tax_rule::register_version,
        tax_rule::update_version,
        tax_rule::remove_version,
        tax_rule::history,
        invoice::attach,
        invoice::issue,
        invoice::issue_preview,
        invoice_recipients::list,
        invoice::retry_preview,
        invoice::list,
        invoice::get,
        invoice::update,
        invoice::remove,
        invoice::retry,
        invoice::cancel,
        invoice::correct,
        invoice::correct_preview,
        invoice::correction_xml,
        number_voiding::register,
        number_voiding::preview,
        number_voiding::list,
        number_voiding::xml,
        invoice::purge,
        invoice::xml,
        invoice::pdf,
        invoice::partner_draft,
        invoice_future_delivery::get,
        invoice_input_purchase_draft::get,
        invoice_purchase_draft::get,
        invoice_ticket::set,
        invoice_ticket::remove,
    ),
    components(schemas(
        profile::AddressBody,
        profile::UpdateProfileBody,
        profile::CertificateForm,
        profile::SetEnvironmentBody,
        profile::CertificateData,
        profile::ProfileData,
        profile::ProfileBody,
        product_tax::UpdateProductTaxBody,
        product_tax::ProductTaxData,
        product_tax::ProductTaxBody,
        product_tax::ProductTaxListBody,
        tax_profile::TaxProfileNameBody,
        tax_profile::UpdateTaxProfileBody,
        tax_profile::TaxProfileData,
        tax_profile::TaxProfileBody,
        tax_profile::TaxProfileListBody,
        partner_tax_profile::UpdatePartnerTaxProfileBody,
        partner_tax_profile::PartnerTaxProfileData,
        partner_tax_profile::PartnerTaxProfileBody,
        partner_tax_profile::PartnerTaxProfileListBody,
        tax_rule::RegisterTaxRuleBody,
        tax_rule::UpdateTaxRuleBody,
        tax_rule::TaxRuleData,
        tax_rule::TaxRuleBody,
        tax_rule::TaxRuleListBody,
        tax_rule::TaxRuleVersionData,
        tax_rule::RegisterTaxRuleVersionBody,
        tax_rule::UpdateTaxRuleVersionBody,
        tax_rule::TaxRuleVersionBody,
        tax_rule::TaxRuleVersionListBody,
        tax_rule::TaxRuleChangeData,
        tax_rule::TaxRuleHistoryBody,
        invoice::AttachInvoiceForm,
        invoice::IssueInvoiceBody,
        invoice::RetryInvoiceBody,
        invoice::IssuePreviewBody,
        invoice::RetryPreviewBody,
        invoice::InvoicePreviewTaxRule,
        invoice::InvoicePreviewData,
        invoice::InvoicePreviewVehicle,
        invoice::VehicleBody,
        invoice::InvoicePreviewBody,
        invoice::CancelInvoiceBody,
        invoice::CorrectInvoiceBody,
        invoice::CorrectionPreviewRequestBody,
        invoice::InvoiceCorrectionData,
        invoice::InvoiceCorrectionBody,
        invoice::InvoiceCorrectionItemData,
        invoice::CorrectionPreviewData,
        invoice::CorrectionPreviewBody,
        number_voiding::VoidNumbersBody,
        number_voiding::VoidingPreviewRequestBody,
        number_voiding::NumberVoidingData,
        number_voiding::NumberVoidingBody,
        number_voiding::NumberVoidingItemData,
        number_voiding::NumberVoidingListBody,
        number_voiding::VoidingNoteData,
        number_voiding::VoidingPreviewData,
        number_voiding::VoidingPreviewBody,
        invoice::UpdateInvoiceBody,
        invoice::SefazAnswerData,
        invoice::InvoiceCancellationData,
        invoice::IssueData,
        invoice::InvoiceFileData,
        invoice::InvoiceData,
        invoice::InvoiceBody,
        invoice::InvoiceListBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "fiscal", description = "Fiscal profile, A1 certificate, tax rules, and invoices (NF-e issued and received)"))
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

pub fn double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    serde::Deserialize::deserialize(deserializer).map(Some)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request};
    use chrono::{TimeDelta, Utc};
    use serde_json::{Value, json};
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::certificate_reader::CertificateFacts;
    use crate::application::gateways::fakes::certificate_cipher::FakeCertificateCipher;
    use crate::application::gateways::fakes::certificate_reader::FakeCertificateReader;
    use crate::application::gateways::fakes::nfe_gateway::{
        Call, FakeNfeGateway, authorized, reply,
    };
    use crate::application::gateways::fakes::note_reader::FakeNoteReader;
    use crate::application::gateways::nfe_gateway::CancelReply;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::document_directory::FakeDocumentDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::integration_key_directory::FakeIntegrationKeyDirectory;
    use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, PFX_PASSWORD, access_key, partner, sale, taxes,
    };
    use crate::enterprise::value_objects::invoice::IssueStatus;
    use crate::infra::database::testing::{migrate, outbox_types};

    const BOUNDARY: &str = "fiscal-boundary";

    struct Api {
        router: Router,
        company_id: Uuid,
        user_id: Uuid,
        sale_id: Uuid,
        buyer_id: Uuid,
        product_id: Uuid,
    }

    async fn api(pool: &PgPool) -> Api {
        api_with(pool, Arc::new(FakeNfeGateway::authorizing())).await
    }

    async fn api_with(pool: &PgPool, gateway: Arc<FakeNfeGateway>) -> Api {
        migrate(pool).await;
        let (company_id, sale_id, buyer_id, product_id) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let ports = FiscalPorts {
            finance: Arc::new(
                FakeFinanceDirectory::default()
                    .with_sale(company_id, sale(sale_id, buyer_id, product_id)),
            ),
            partners: Arc::new(FakePartnerDirectory::default().with(
                company_id,
                partner(
                    buyer_id,
                    "João da Silva",
                    FARMER_CPF,
                    Some("9087654321"),
                    "PR",
                ),
            )),
            companies: Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
            products: Arc::new(FakeProductCatalog::default().with(company_id, product_id, "Milho")),
            tickets: Arc::new(FakeTicketDirectory::default()),
            documents: Arc::new(FakeDocumentDirectory::default()),
            members: Arc::new(FakeMemberDirectory::default()),
            keys: Arc::new(FakeIntegrationKeyDirectory::default()),
            closed_months: Arc::new(
                crate::application::ports::fakes::closed_months::FakeClosedMonths::default(),
            ),
        };
        let engines = Engines {
            nfe: gateway,
            cipher: Arc::new(FakeCertificateCipher),
            reader: Arc::new(FakeCertificateReader::new(
                CertificateFacts {
                    owner: "CEREALISTA BOA SAFRA LTDA".to_string(),
                    expires_at: Utc::now() + TimeDelta::days(300),
                    cnpj: Some(COMPANY_CNPJ.to_string()),
                    cpf: None,
                },
                PFX_PASSWORD,
            )),
            notes: Arc::new(FakeNoteReader::default()),
        };
        Api {
            router: router_with(
                pool.clone(),
                ports,
                engines,
                Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
                false,
                Arc::new(UnwiredTaxRuleHistory),
            ),
            company_id,
            user_id: Uuid::now_v7(),
            sale_id,
            buyer_id,
            product_id,
        }
    }

    fn multipart(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (name, value) in parts {
            body.extend_from_slice(
                format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"")
                    .as_bytes(),
            );
            if matches!(*name, "file" | "xml" | "pdf") {
                body.extend_from_slice(
                    format!("; filename=\"{name}.bin\"\r\nContent-Type: application/octet-stream")
                        .as_bytes(),
                );
            }
            body.extend_from_slice(b"\r\n\r\n");
            body.extend_from_slice(value);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        body
    }

    impl Api {
        fn company(&self, company_id: Uuid) -> Api {
            Api {
                router: self.router.clone(),
                company_id,
                user_id: self.user_id,
                sale_id: self.sale_id,
                buyer_id: self.buyer_id,
                product_id: self.product_id,
            }
        }

        async fn send(
            &self,
            granted: Option<&[&str]>,
            method: Method,
            uri: &str,
            content_type: &str,
            body: Body,
        ) -> (StatusCode, Vec<u8>) {
            let request = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", content_type)
                .body(body)
                .unwrap();
            self.request(granted, request).await
        }

        async fn request(
            &self,
            granted: Option<&[&str]>,
            mut request: Request<Body>,
        ) -> (StatusCode, Vec<u8>) {
            let extensions = request.extensions_mut();
            extensions.insert(Caller::new(None, CallerKind::User(self.user_id)));
            extensions.insert(Actor::user(
                None,
                self.user_id,
                self.company_id,
                granted.is_none(),
                granted
                    .unwrap_or_default()
                    .iter()
                    .map(|permission| permission.to_string())
                    .collect::<BTreeSet<_>>(),
            ));
            let response = self.router.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, bytes.to_vec())
        }

        async fn call(
            &self,
            granted: Option<&[&str]>,
            method: Method,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let (status, bytes) = self
                .send(
                    granted,
                    method,
                    uri,
                    "application/json",
                    body.map_or_else(Body::empty, |body| Body::from(body.to_string())),
                )
                .await;
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn owner(
            &self,
            method: Method,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            self.call(None, method, uri, body).await
        }

        async fn form(&self, uri: &str, parts: &[(&str, &[u8])]) -> (StatusCode, Value) {
            let (status, bytes) = self
                .send(
                    None,
                    Method::POST,
                    uri,
                    &format!("multipart/form-data; boundary={BOUNDARY}"),
                    Body::from(multipart(parts)),
                )
                .await;
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn attach(
            &self,
            granted: Option<&[&str]>,
            key: &str,
            parts: &[(&str, &[u8])],
        ) -> (StatusCode, Value) {
            let request = Request::builder()
                .method(Method::POST)
                .uri("/invoices")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .header("idempotency-key", key)
                .body(Body::from(multipart(parts)))
                .unwrap();
            let (status, bytes) = self.request(granted, request).await;
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn ready(&self) {
            let (status, body) = self
                .owner(
                    Method::PATCH,
                    "/fiscal-profile",
                    Some(json!({
                        "legal_name": "Cerealista Boa Safra Ltda",
                        "state_registration": "9012345678",
                        "tax_regime": "normal",
                        "address": {
                            "street": "Rodovia PR 317", "number": "km 12", "district": "Zona Rural",
                            "city": "Toledo", "city_code": "4127700", "state": "PR", "zip": "85900000"
                        },
                        "series": 1,
                        "last_homologation_number": 0,
                        "last_production_number": 0,
                        "payment_means": "15"
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let (status, body) = self
                .form(
                    "/fiscal-profile/certificate",
                    &[
                        ("file", b"pfx-bytes"),
                        ("password", PFX_PASSWORD.as_bytes()),
                    ],
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }

        async fn producer_rule(&self) -> Value {
            let (_, profiles) = self.owner(Method::GET, "/tax-profiles", None).await;
            let producer = profiles["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|profile| profile["system_key"] == "rural_producer")
                .unwrap()["id"]
                .clone();
            let (status, rule) = self
                .owner(
                    Method::POST,
                    "/tax-rules",
                    Some(json!({
                        "name": "Venda a produtor rural dentro do estado",
                        "operation": "sale",
                        "profile_id": producer,
                        "destination": "in_state",
                        "nature": "Venda de produção do estabelecimento",
                        "cfop": "5101",
                        "taxes": taxes()
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{rule}");
            rule["data"].clone()
        }
    }

    #[test]
    fn every_operation_needs_the_active_company_and_has_a_fiscal_id() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                assert_eq!(
                    operation["parameters"][0]["$ref"], COMPANY_HEADER,
                    "{method} {path}"
                );
                assert!(
                    operation["operationId"]
                        .as_str()
                        .unwrap()
                        .starts_with("fiscal_"),
                    "{method} {path}"
                );
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_is_issued_downloaded_and_canceled_through_the_api(pool: PgPool) {
        let api = api(&pool).await;
        api.ready().await;
        let rule = api.producer_rule().await;
        let (status, _) = api
            .owner(
                Method::PATCH,
                &format!("/product-taxes/{}", api.product_id),
                Some(json!({ "ncm": "1005.90.10" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK);

        let (status, issued) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id, "additional_info": "Pedido 123" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        assert_eq!(issued["data"]["issue"]["status"], "authorized");
        assert_eq!(issued["data"]["issue"]["environment"], "homologation");
        assert_eq!(issued["data"]["issue"]["tax_rule_id"], rule["id"]);
        let id = issued["data"]["id"].as_str().unwrap().to_string();

        let (status, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(found["data"]["recipient_name"], "João da Silva");
        assert!(found["data"]["recipient_id"].is_string());
        assert_eq!(found["data"]["issue"]["tax_rule_name"], rule["name"]);
        assert_eq!(found["data"]["issue"]["answers"][0]["code"], "100");
        let (status, pdf) = api
            .send(
                None,
                Method::GET,
                &format!("/invoices/{id}/pdf"),
                "application/json",
                Body::empty(),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(pdf, b"%PDF-danfe");
        let (status, xml) = api
            .send(
                None,
                Method::GET,
                &format!("/invoices/{id}/xml"),
                "application/json",
                Body::empty(),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(xml, b"<nfeProc>autorizada</nfeProc>");

        let (status, again) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(again["error"]["code"], "sale_already_invoiced");

        let (status, canceled) = api
            .owner(
                Method::POST,
                &format!("/invoices/{id}/cancel"),
                Some(json!({ "reason": "Venda desfeita a pedido do comprador" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{canceled}");
        assert_eq!(canceled["data"]["issue"]["status"], "canceled");

        let (_, listed) = api
            .owner(
                Method::GET,
                &format!(
                    "/invoices?direction=issued&operation=sale&operation_id={}",
                    api.sale_id
                ),
                None,
            )
            .await;
        assert_eq!(listed["meta"]["total"], 1);
        let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(profile["data"]["next_number"], 2);
        assert_eq!(profile["data"]["next_number_locked"], true);
        assert_eq!(profile["data"]["next_production_number_locked"], false);
        assert_eq!(profile["data"]["payment_means"], "15");
        assert_eq!(profile["data"]["document"], COMPANY_CNPJ);
        assert!(profile["data"]["certificate"]["owner"].is_string());
        assert!(!profile.to_string().contains(PFX_PASSWORD));
    }

    #[sqlx::test(migrations = false)]
    async fn a_series_change_through_the_api_asks_the_last_number_again_and_unlocks_the_counter(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        ready_to_issue(&api).await;

        let (status, changed) = api
            .owner(
                Method::PATCH,
                "/fiscal-profile",
                Some(json!({ "series": 2 })),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{changed}");
        assert_eq!(changed["data"]["series"], 2);
        assert_eq!(changed["data"]["next_number"], Value::Null);
        assert_eq!(changed["data"]["next_production_number"], Value::Null);
        assert_eq!(changed["data"]["next_number_locked"], false);
        assert_eq!(changed["data"]["next_production_number_locked"], false);
        let (status, refused) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "nfe_data_pending");
        let (status, refused) = api
            .owner(
                Method::POST,
                "/fiscal-profile/environment",
                Some(json!({ "environment": "production" })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "production_issuing_closed");

        let (status, filled) = api
            .owner(
                Method::PATCH,
                "/fiscal-profile",
                Some(json!({ "last_homologation_number": 40 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{filled}");
        assert_eq!(filled["data"]["next_number"], 41);
        assert_eq!(filled["data"]["next_number_locked"], false);
        let id = issued_id(&api).await;
        let (_, note) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(note["data"]["series"], "2");
        assert_eq!(note["data"]["number"], "41");
        let (_, after) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(after["data"]["next_number"], 42);
        assert_eq!(after["data"]["next_number_locked"], true);
        let (status, locked_again) = api
            .owner(
                Method::PATCH,
                "/fiscal-profile",
                Some(json!({ "last_homologation_number": 50 })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{locked_again}");
        assert_eq!(locked_again["error"]["code"], "next_number_locked");
    }

    #[sqlx::test(migrations = false)]
    async fn without_a_rule_for_the_scope_the_note_is_refused_with_the_missing_rule(pool: PgPool) {
        let api = api(&pool).await;
        api.ready().await;
        api.owner(
            Method::PATCH,
            &format!("/product-taxes/{}", api.product_id),
            Some(json!({ "ncm": "10059010" })),
        )
        .await;

        let (status, body) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id })),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "tax_rule_missing");
        assert_eq!(
            body["error"]["message"],
            "Não há regra fiscal para venda a Produtor rural dentro do estado. Cadastre-a com o seu contador."
        );
        let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(profile["data"]["next_number"], 1);
        assert_eq!(profile["data"]["next_number_locked"], false);
    }

    #[sqlx::test(migrations = false)]
    async fn a_received_note_is_attached_once_per_access_key(pool: PgPool) {
        let api = api(&pool).await;
        let key = access_key(77);
        let parts: [(&str, &[u8]); 8] = [
            ("pdf", b"%PDF-1.4 nota"),
            ("kind", b"nfe"),
            ("access_key", key.as_str().as_bytes()),
            ("number", b"123"),
            ("issuer_name", b"Ana Souza"),
            ("issuer_document", FARMER_CPF.as_bytes()),
            ("issued_on", b"2026-10-01"),
            ("total", b"2196000"),
        ];

        let (status, attached) = api.form("/invoices", &parts).await;
        let (again, conflict) = api.form("/invoices", &parts).await;
        let (unknown, _) = api.form("/invoices", &[("foo", b"bar")]).await;

        assert_eq!(status, StatusCode::CREATED, "{attached}");
        assert_eq!(attached["data"]["direction"], "received");
        assert_eq!(again, StatusCode::CONFLICT, "{conflict}");
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        let id = attached["data"]["id"].as_str().unwrap();
        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(found["data"]["files"][0]["kind"], "received_pdf");
        let (status, _) = api
            .owner(Method::DELETE, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = api
            .owner(Method::POST, &format!("/invoices/{id}/purge"), None)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    fn typed_note<'a>(pdf: &'a [u8], number: &'a [u8]) -> Vec<(&'a str, &'a [u8])> {
        vec![
            ("pdf", pdf),
            ("kind", b"other"),
            ("number", number),
            ("issuer_name", b"Ana Souza"),
            ("issuer_document", FARMER_CPF.as_bytes()),
            ("issued_on", b"2026-10-01"),
            ("total", b"2196000"),
        ]
    }

    /// What a note's page shows that the note alone doesn't tell.
    fn shown(answer: &Value) -> Vec<Value> {
        [
            "files",
            "source",
            "signature",
            "company_role",
            "recipient_id",
            "recipient_name",
            "retained_until",
        ]
        .iter()
        .map(|field| answer["data"][field].clone())
        .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn the_answers_show_a_received_note_as_its_page_does(pool: PgPool) {
        let api = api(&pool).await;
        let key = Uuid::now_v7().to_string();
        let parts = typed_note(b"%PDF-1.4 nota", b"123");
        let edit = |number: &str| Some(json!({ "number": number }));

        let (_, attached) = api.attach(None, &key, &parts).await;
        let uri = format!("/invoices/{}", attached["data"]["id"].as_str().unwrap());
        let (_, page) = api.owner(Method::GET, &uri, None).await;
        let (_, edited) = api.owner(Method::PATCH, &uri, edit("124")).await;
        let (saved, blind) = api
            .call(Some(&["invoice:update"]), Method::PATCH, &uri, edit("125"))
            .await;
        let (_, removed) = api.owner(Method::DELETE, &uri, None).await;

        assert_eq!(page["data"]["files"][0]["kind"], "received_pdf");
        for answer in [&attached, &edited, &removed] {
            assert_eq!(shown(answer), shown(&page), "{answer}");
        }
        assert_eq!(saved, StatusCode::OK, "{blind}");
        assert_eq!(blind["data"]["number"], "125");
        assert_eq!(blind["data"]["files"], json!([]));
    }

    async fn notes_and_keys(pool: &PgPool) -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM fiscal.invoices),
                    (SELECT count(*) FROM fiscal.write_idempotency)",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_sent_again_with_its_key_is_attached_once(pool: PgPool) {
        let api = api(&pool).await;
        let key = Uuid::now_v7().to_string();
        let parts = typed_note(b"%PDF-1.4 nota", b"123");

        let (mut first, mut second) = tokio::join!(
            api.attach(None, &key, &parts),
            api.attach(None, &key, &parts)
        );
        let (later, mut repeated) = api.attach(None, &key, &parts).await;

        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
        for answer in [&mut first.1, &mut second.1, &mut repeated] {
            assert!(answer["data"]["created_at"].take().is_string());
        }
        assert_eq!(first.1, second.1);
        assert_eq!((later, &repeated), (StatusCode::OK, &first.1));
        assert_eq!(repeated["restored"], false);
        assert_eq!(repeated["ignored"], json!([]));
        assert_eq!(notes_and_keys(&pool).await, (1, 1));

        for other in [
            typed_note(b"%PDF-1.4 outra", b"123"),
            typed_note(b"%PDF-1.4 nota", b"124"),
        ] {
            let (status, reused) = api.attach(None, &key, &other).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reused["error"]["code"], "idempotency_key_reused");
        }
        let (denied, _) = api.attach(Some(&[]), &key, &parts).await;
        let (malformed, _) = api.attach(None, "abc", &parts).await;
        assert_eq!(denied, StatusCode::FORBIDDEN);
        assert_eq!(malformed, StatusCode::BAD_REQUEST);

        let uri = format!("/invoices/{}", repeated["data"]["id"].as_str().unwrap());
        let (removed, _) = api.owner(Method::DELETE, &uri, None).await;
        assert_eq!(removed, StatusCode::OK);
        let (status, gone) = api.attach(None, &key, &parts).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(gone["error"]["code"], "idempotency_record_removed");
        assert_eq!(notes_and_keys(&pool).await, (1, 1));
    }

    #[sqlx::test(migrations = false)]
    async fn a_refused_note_leaves_its_key_free(pool: PgPool) {
        let api = api(&pool).await;
        let key = Uuid::now_v7().to_string();
        for _ in 0..2 {
            let (status, refused) = api
                .attach(None, &key, &typed_note(b"not a pdf", b"123"))
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(refused["error"]["field"], "pdf");
        }
        assert_eq!(notes_and_keys(&pool).await, (0, 0));

        let (status, _) = api
            .attach(None, &key, &typed_note(b"%PDF-1.4 nota", b"123"))
            .await;

        assert_eq!(status, StatusCode::CREATED);
    }

    #[sqlx::test(migrations = false)]
    async fn an_access_key_already_attached_leaves_the_key_free(pool: PgPool) {
        let api = api(&pool).await;
        let access_key = access_key(78);
        let mut parts = typed_note(b"%PDF-1.4 nota", b"123");
        parts[1] = ("kind", b"nfe");
        parts.push(("access_key", access_key.as_str().as_bytes()));
        let (first, second) = (Uuid::now_v7().to_string(), Uuid::now_v7().to_string());

        let (created, note) = api.attach(None, &first, &parts).await;
        let (again, conflict) = api.attach(None, &second, &parts).await;

        assert_eq!(created, StatusCode::CREATED, "{note}");
        assert_eq!(again, StatusCode::CONFLICT, "{conflict}");
        assert_eq!(notes_and_keys(&pool).await, (1, 1));
        parts[2] = ("number", b"124");
        parts.pop();
        parts[1] = ("kind", b"other");
        let (saved, _) = api.attach(None, &second, &parts).await;
        assert_eq!(saved, StatusCode::CREATED);
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_changed_since_is_answered_only_to_who_reads_the_notes(pool: PgPool) {
        let api = api(&pool).await;
        let key = Uuid::now_v7().to_string();
        let parts = typed_note(b"%PDF-1.4 nota", b"123");
        let blind: Option<&[&str]> = Some(&["invoice:create"]);
        let (created, note) = api.attach(blind, &key, &parts).await;
        let (unchanged, _) = api.attach(blind, &key, &parts).await;
        let uri = format!("/invoices/{}", note["data"]["id"].as_str().unwrap());
        let (changed, _) = api
            .owner(Method::PATCH, &uri, Some(json!({ "number": "999" })))
            .await;

        let (repeated, only_its_id) = api.attach(blind, &key, &parts).await;
        let (shown, now) = api
            .attach(Some(&["invoice:create", "invoice:read"]), &key, &parts)
            .await;

        assert_eq!(created, StatusCode::CREATED);
        assert_eq!(unchanged, StatusCode::OK);
        assert_eq!(changed, StatusCode::OK);
        assert_eq!(repeated, StatusCode::OK);
        assert_eq!(
            only_its_id,
            json!({ "data": { "id": note["data"]["id"] }, "restored": false, "ignored": [] })
        );
        assert_eq!(shown, StatusCode::OK);
        assert_eq!(now["data"]["number"], "999");
    }

    #[sqlx::test(migrations = false)]
    async fn a_restored_note_is_shown_to_who_reads_the_notes_or_sent_it_as_it_is(pool: PgPool) {
        let api = api(&pool).await;
        let access_key = access_key(79);
        let note = |issuer: &'static str| {
            let mut parts = typed_note(b"%PDF-1.4 nota", b"123");
            parts[1] = ("kind", b"nfe");
            parts[3] = ("issuer_name", issuer.as_bytes());
            parts.push(("access_key", access_key.as_str().as_bytes()));
            parts
        };
        let key = || Uuid::now_v7().to_string();
        let (_, created) = api.attach(None, &key(), &note("Ana Souza")).await;
        let id = &created["data"]["id"];
        let uri = format!("/invoices/{}", id.as_str().unwrap());
        let blind: &[&str] = &["invoice:create"];
        let reader: &[&str] = &["invoice:create", "invoice:read"];

        for (granted, issuer, shown) in [
            (blind, "Ana Souza", true),
            (blind, "Outro emitente", false),
            (reader, "Outro emitente", true),
        ] {
            let key = key();
            let (removed, _) = api.owner(Method::DELETE, &uri, None).await;
            let (status, restored) = api.attach(Some(granted), &key, &note(issuer)).await;
            let (again, repeated) = api.attach(Some(granted), &key, &note(issuer)).await;

            assert_eq!(removed, StatusCode::OK);
            assert_eq!(status, StatusCode::OK, "{restored}");
            assert_eq!(restored["restored"], true);
            assert_eq!(&restored["data"]["id"], id);
            if shown {
                assert_eq!(restored["ignored"], json!(["fields", "pdf"]));
                assert_eq!(restored["data"]["issuer_name"], "Ana Souza");
            } else {
                assert_eq!(restored["ignored"], json!(["fields"]));
                assert_eq!(restored["data"], json!({ "id": id }));
            }
            assert_eq!(again, StatusCode::OK, "{repeated}");
            assert_eq!(repeated["restored"], false);
            assert_eq!(repeated["data"], restored["data"]);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_patch_bodies_refuse_unknown_fields(pool: PgPool) {
        let api = api(&pool).await;
        let id = Uuid::now_v7();

        for (uri, body) in [
            (
                "/fiscal-profile".to_string(),
                json!({ "environment": "production" }),
            ),
            (
                format!("/product-taxes/{id}"),
                json!({ "product_name": "x" }),
            ),
            (
                format!("/tax-profiles/{id}"),
                json!({ "system_key": "taxpayer" }),
            ),
            (
                format!("/partner-tax-profiles/{id}"),
                json!({ "source": "set" }),
            ),
            (format!("/tax-rules/{id}"), json!({ "company_id": id })),
            (format!("/invoices/{id}"), json!({ "status": "canceled" })),
        ] {
            let (status, answer) = api.owner(Method::PATCH, &uri, Some(body)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
            assert_eq!(answer["error"]["code"], "bad_request", "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn only_an_owner_changes_the_profile_and_the_rest_asks_its_permission(pool: PgPool) {
        let api = api(&pool).await;
        api.ready().await;
        let everything: &[&str] = crate::PERMISSIONS;

        for (method, uri, body) in [
            (Method::PATCH, "/fiscal-profile", Some(json!({}))),
            (
                Method::POST,
                "/fiscal-profile/environment",
                Some(json!({ "environment": "production" })),
            ),
        ] {
            let (status, _) = api.call(Some(everything), method.clone(), uri, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        }
        for (method, uri, permission) in [
            (Method::GET, "/fiscal-profile", "fiscal_profile:read"),
            (Method::GET, "/tax-profiles", "tax_profile:read"),
            (Method::GET, "/tax-rules", "tax_rule:read"),
            (Method::GET, "/product-taxes", "product_tax:read"),
            (
                Method::GET,
                "/partner-tax-profiles",
                "partner_tax_profile:read",
            ),
            (Method::GET, "/invoices", "invoice:read"),
        ] {
            let (denied, _) = api.call(Some(&[]), method.clone(), uri, None).await;
            let (allowed, _) = api
                .call(Some(&[permission]), method.clone(), uri, None)
                .await;
            assert_eq!(denied, StatusCode::FORBIDDEN, "{uri}");
            assert_eq!(allowed, StatusCode::OK, "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_certificate_upload_asks_for_a_form_with_known_parts_and_a_small_pfx(pool: PgPool) {
        let api = api(&pool).await;
        api.ready().await;
        let uri = "/fiscal-profile/certificate";
        let password = PFX_PASSWORD.as_bytes();

        let (not_multipart, _) = api
            .send(
                None,
                Method::POST,
                uri,
                "application/json",
                Body::from("{}"),
            )
            .await;
        let (unknown, _) = api
            .form(
                uri,
                &[("file", b"pfx"), ("password", password), ("foo", b"x")],
            )
            .await;
        let (no_file, no_file_body) = api.form(uri, &[("password", password)]).await;
        let (no_password, no_password_body) = api.form(uri, &[("file", b"pfx")]).await;
        let (wrong, wrong_body) = api
            .form(uri, &[("file", b"pfx"), ("password", b"errada")])
            .await;
        let big = vec![7u8; 64 * 1024 + 1];
        let (too_big, too_big_body) = api
            .form(uri, &[("file", big.as_slice()), ("password", password)])
            .await;
        let limit = vec![7u8; 64 * 1024];
        let (at_limit, _) = api
            .form(uri, &[("file", limit.as_slice()), ("password", password)])
            .await;
        let huge = vec![7u8; 8 * 1024 * 1024];
        let (over_body_limit, _) = api
            .form(uri, &[("file", huge.as_slice()), ("password", password)])
            .await;

        assert_eq!(not_multipart, StatusCode::BAD_REQUEST);
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(no_file, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(no_file_body["error"]["field"], "file");
        assert_eq!(no_password, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(no_password_body["error"]["field"], "password");
        assert_eq!(wrong, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(wrong_body["error"]["field"], "password");
        assert_eq!(too_big, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(too_big_body["error"]["field"], "file");
        assert_eq!(at_limit, StatusCode::OK);
        assert_eq!(over_body_limit, StatusCode::BAD_REQUEST);
        for body in [&no_file_body, &no_password_body, &wrong_body, &too_big_body] {
            assert!(!body.to_string().contains(PFX_PASSWORD));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_certificate_password_over_256_characters_is_refused_before_the_file_is_opened(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        api.ready().await;
        let uri = "/fiscal-profile/certificate";
        let at_limit = "a".repeat(256);
        let over = "a".repeat(257);
        let huge = "a".repeat(100 * 1024);
        let multibyte = "ç".repeat(257);

        let (at_limit_status, at_limit_body) = api
            .form(uri, &[("file", b"pfx"), ("password", at_limit.as_bytes())])
            .await;
        let (over_status, over_body) = api
            .form(uri, &[("file", b"pfx"), ("password", over.as_bytes())])
            .await;
        let (huge_status, huge_body) = api
            .form(uri, &[("file", b"pfx"), ("password", huge.as_bytes())])
            .await;
        let (multibyte_status, multibyte_body) = api
            .form(uri, &[("file", b"pfx"), ("password", multibyte.as_bytes())])
            .await;

        assert_eq!(at_limit_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            at_limit_body["error"]["message"],
            "Não foi possível abrir o certificado. Confira o arquivo e a senha."
        );
        for (status, body) in [
            (over_status, over_body),
            (huge_status, huge_body),
            (multibyte_status, multibyte_body),
        ] {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(
                body,
                json!({ "error": {
                    "code": "invalid",
                    "message": "A senha do certificado pode ter no máximo 256 caracteres.",
                    "field": "password"
                } })
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_certificate_never_comes_back_in_any_answer_of_the_module(pool: PgPool) {
        let api = api(&pool).await;
        api.ready().await;
        let rule = api.producer_rule().await;
        api.owner(
            Method::PATCH,
            &format!("/product-taxes/{}", api.product_id),
            Some(json!({ "ncm": "10059010" })),
        )
        .await;
        let (_, issued) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id })),
            )
            .await;

        let mut seen = vec![rule.to_string(), issued.to_string()];
        for uri in [
            "/fiscal-profile",
            "/invoices",
            "/tax-rules",
            "/tax-profiles",
        ] {
            let (status, body) = api.owner(Method::GET, uri, None).await;
            assert_eq!(status, StatusCode::OK, "{uri}");
            seen.push(body.to_string());
        }
        let (_, body) = api
            .owner(
                Method::POST,
                "/fiscal-profile/environment",
                Some(json!({ "environment": "production" })),
            )
            .await;
        seen.push(body.to_string());

        for text in seen {
            assert!(!text.contains(PFX_PASSWORD));
            assert!(!text.contains("pfx"));
            assert!(!text.contains("sealed"));
            assert!(!text.contains("password"));
        }
    }

    async fn answer_to_an_endless_upload(
        api: &Api,
        granted: &[&str],
        uri: &str,
        part: &str,
        wait: std::time::Duration,
    ) -> Option<String> {
        let actor = Actor::user(
            None,
            api.user_id,
            api.company_id,
            false,
            granted
                .iter()
                .map(|permission| permission.to_string())
                .collect(),
        );
        let router = api
            .router
            .clone()
            .layer(axum::Extension(actor))
            .layer(axum::Extension(Caller::new(
                None,
                CallerKind::User(api.user_id),
            )));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await });
        let connection = tokio::net::TcpStream::connect(address).await.unwrap();
        let head = format!(
            "POST {uri} HTTP/1.1\r\nhost: localhost\r\n\
             content-type: multipart/form-data; boundary={BOUNDARY}\r\n\
             content-length: 100000\r\n\r\n\
             --{BOUNDARY}\r\ncontent-disposition: form-data; name=\"{part}\"; \
             filename=\"{part}.bin\"\r\n\r\n"
        );
        let mut sent = 0;
        while sent < head.len() {
            connection.writable().await.unwrap();
            match connection.try_write(&head.as_bytes()[sent..]) {
                Ok(written) => sent += written,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => panic!("the upload could not be sent: {error}"),
            }
        }
        let answer = tokio::time::timeout(wait, async {
            let mut answer = vec![0; 4096];
            loop {
                connection.readable().await.unwrap();
                match connection.try_read(&mut answer) {
                    Ok(read) => return String::from_utf8_lossy(&answer[..read]).into_owned(),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => panic!("the answer could not be read: {error}"),
                }
            }
        })
        .await
        .ok();
        server.abort();
        answer
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_without_invoice_create_is_refused_before_the_upload_is_read(pool: PgPool) {
        let api = api(&pool).await;

        let answer = answer_to_an_endless_upload(
            &api,
            &["invoice:read", "invoice:update"],
            "/invoices",
            "pdf",
            std::time::Duration::from_secs(5),
        )
        .await
        .expect("no answer while the body was still coming");

        assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_with_invoice_create_has_the_upload_read_until_it_ends(pool: PgPool) {
        let api = api(&pool).await;

        let answer = answer_to_an_endless_upload(
            &api,
            &["invoice:create"],
            "/invoices",
            "pdf",
            std::time::Duration::from_millis(300),
        )
        .await;

        assert_eq!(answer, None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_who_is_not_the_owner_is_refused_before_the_certificate_is_read(pool: PgPool) {
        let api = api(&pool).await;

        let answer = answer_to_an_endless_upload(
            &api,
            crate::PERMISSIONS,
            "/fiscal-profile/certificate",
            "file",
            std::time::Duration::from_secs(5),
        )
        .await
        .expect("no answer while the body was still coming");

        assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    }

    fn forbidden_body() -> Value {
        json!({ "error": {
            "code": "forbidden",
            "message": "Você não tem permissão para esta ação."
        } })
    }

    #[sqlx::test(migrations = false)]
    async fn a_caller_without_the_right_gets_403_whatever_the_body_is(pool: PgPool) {
        let api = api(&pool).await;
        let form = format!("multipart/form-data; boundary={BOUNDARY}");
        let bodies = [
            ("application/json", Body::from("{}")),
            ("application/json", Body::empty()),
            ("text/plain", Body::from("not a form")),
            (form.as_str(), Body::empty()),
            (
                form.as_str(),
                Body::from(multipart(&[("pdf", b"%PDF-1.4")])),
            ),
        ];

        for (content_type, body) in bodies {
            let (status, bytes) = api
                .send(
                    Some(&["invoice:read", "invoice:update"]),
                    Method::POST,
                    "/invoices",
                    content_type,
                    body,
                )
                .await;

            assert_eq!(status, StatusCode::FORBIDDEN, "{content_type}");
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                forbidden_body()
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_caller_who_may_upload_still_gets_400_for_a_body_that_is_not_a_form(pool: PgPool) {
        let api = api(&pool).await;

        for granted in [Some(&["invoice:create"][..]), None] {
            let (status, _) = api
                .send(
                    granted,
                    Method::POST,
                    "/invoices",
                    "application/json",
                    Body::from("{}"),
                )
                .await;

            assert_eq!(status, StatusCode::BAD_REQUEST, "{granted:?}");
        }
        let (owner, _) = api
            .send(
                None,
                Method::POST,
                "/fiscal-profile/certificate",
                "application/json",
                Body::from("{}"),
            )
            .await;
        assert_eq!(owner, StatusCode::BAD_REQUEST);
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_with_exactly_invoice_create_is_not_stopped_by_the_early_check(pool: PgPool) {
        let api = api(&pool).await;

        let (status, bytes) = api
            .send(
                Some(&["invoice:create"]),
                Method::POST,
                "/invoices",
                &format!("multipart/form-data; boundary={BOUNDARY}"),
                Body::from(multipart(&[("pdf", b"%PDF-1.4")])),
            )
            .await;

        assert_ne!(
            status,
            StatusCode::FORBIDDEN,
            "{}",
            String::from_utf8_lossy(&bytes)
        );
        assert_ne!(status, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test(migrations = false)]
    async fn an_import_only_member_attaches_without_a_link_and_never_issues(pool: PgPool) {
        let api = api(&pool).await;
        let form = format!("multipart/form-data; boundary={BOUNDARY}");
        let operation_id = Uuid::now_v7().to_string();

        let (linked, linked_body) = api
            .send(
                Some(&["invoice_import:create"]),
                Method::POST,
                "/invoices",
                &form,
                Body::from(multipart(&[
                    ("operation_id", operation_id.as_bytes()),
                    ("pdf", b"%PDF-1.4"),
                ])),
            )
            .await;
        let (unlinked, unlinked_body) = api
            .send(
                Some(&["invoice_import:create"]),
                Method::POST,
                "/invoices",
                &form,
                Body::from(multipart(&[("pdf", b"%PDF-1.4")])),
            )
            .await;
        let (issue, issue_body) = api
            .call(
                Some(&["invoice_import:create"]),
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id })),
            )
            .await;

        let linked_body: Value = serde_json::from_slice(&linked_body).unwrap();
        assert_eq!(linked, StatusCode::FORBIDDEN, "{linked_body}");
        assert_eq!(linked_body["error"]["code"], "invoice_link_not_allowed");
        assert_eq!(linked_body["error"]["field"], "operation_id");
        assert_ne!(
            unlinked,
            StatusCode::FORBIDDEN,
            "{}",
            String::from_utf8_lossy(&unlinked_body)
        );
        assert_eq!(issue, StatusCode::FORBIDDEN, "{issue_body}");
        assert_eq!(issue_body["error"]["code"], "forbidden");
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_owner_reaches_the_certificate_whatever_the_body_is(pool: PgPool) {
        let api = api(&pool).await;
        let form = format!("multipart/form-data; boundary={BOUNDARY}");

        for (content_type, body) in [
            ("application/json", Body::from("{}")),
            (form.as_str(), Body::empty()),
            (
                form.as_str(),
                Body::from(multipart(&[
                    ("file", b"pfx-bytes"),
                    ("password", PFX_PASSWORD.as_bytes()),
                ])),
            ),
        ] {
            let (status, bytes) = api
                .send(
                    Some(crate::PERMISSIONS),
                    Method::POST,
                    "/fiscal-profile/certificate",
                    content_type,
                    body,
                )
                .await;

            assert_eq!(status, StatusCode::FORBIDDEN, "{content_type}");
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                forbidden_body()
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_certificate_and_the_purge_stay_with_the_owner_whatever_the_permissions(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let everything: &[&str] = crate::PERMISSIONS;
        let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
        let parts: [(&str, &[u8]); 2] = [("file", b"pfx"), ("password", PFX_PASSWORD.as_bytes())];

        let (certificate, _) = api
            .send(
                Some(everything),
                Method::POST,
                "/fiscal-profile/certificate",
                &content_type,
                Body::from(multipart(&parts)),
            )
            .await;
        let (purge, _) = api
            .call(
                Some(everything),
                Method::POST,
                &format!("/invoices/{}/purge", Uuid::now_v7()),
                None,
            )
            .await;

        assert_eq!(certificate, StatusCode::FORBIDDEN);
        assert_eq!(purge, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn every_invoice_route_needs_its_permission_before_anything_else(pool: PgPool) {
        let api = api(&pool).await;
        let id = Uuid::now_v7();
        let routes = [
            (
                Method::POST,
                "/invoices/issue".to_string(),
                Some(json!({ "sale_id": api.sale_id })),
                "invoice:create",
            ),
            (
                Method::POST,
                format!("/invoices/{id}/retry"),
                None,
                "invoice:create",
            ),
            (
                Method::POST,
                "/invoices/issue/preview".to_string(),
                Some(json!({ "sale_id": api.sale_id })),
                "invoice:create",
            ),
            (
                Method::POST,
                format!("/invoices/{id}/retry/preview"),
                None,
                "invoice:create",
            ),
            (
                Method::POST,
                format!("/invoices/{id}/cancel"),
                Some(json!({ "reason": "Venda desfeita a pedido do comprador" })),
                "invoice:update",
            ),
            (
                Method::POST,
                format!("/invoices/{id}/corrections"),
                Some(json!({ "text": LETTER, "expected_sequence": 1 })),
                "invoice:update",
            ),
            (
                Method::POST,
                format!("/invoices/{id}/corrections/preview"),
                Some(json!({ "text": LETTER })),
                "invoice:update",
            ),
            (
                Method::GET,
                format!("/invoices/{id}/corrections/1/xml"),
                None,
                "invoice:read",
            ),
            (
                Method::POST,
                "/number-voidings".to_string(),
                Some(json!({
                    "first_number": 1, "last_number": 1, "reason": SKIPPED,
                    "preview_sha256": "outra"
                })),
                "invoice:update",
            ),
            (
                Method::POST,
                "/number-voidings/preview".to_string(),
                Some(json!({ "first_number": 1, "last_number": 1, "reason": SKIPPED })),
                "invoice:update",
            ),
            (
                Method::GET,
                "/number-voidings".to_string(),
                None,
                "invoice:read",
            ),
            (
                Method::GET,
                format!("/number-voidings/{id}/xml"),
                None,
                "invoice:read",
            ),
            (
                Method::PATCH,
                format!("/invoices/{id}"),
                Some(json!({})),
                "invoice:update",
            ),
            (
                Method::DELETE,
                format!("/invoices/{id}"),
                None,
                "invoice:delete",
            ),
            (Method::GET, format!("/invoices/{id}"), None, "invoice:read"),
            (
                Method::GET,
                format!("/invoices/{id}/xml"),
                None,
                "invoice:read",
            ),
            (
                Method::GET,
                format!("/invoices/{id}/pdf"),
                None,
                "invoice:read",
            ),
        ];

        for (method, uri, body, permission) in routes {
            let others: Vec<&str> = crate::PERMISSIONS
                .iter()
                .copied()
                .filter(|granted| *granted != permission)
                .collect();
            let (denied, _) = api
                .call(Some(&others), method.clone(), &uri, body.clone())
                .await;
            let (allowed, _) = api
                .call(Some(&[permission]), method.clone(), &uri, body)
                .await;

            assert_eq!(denied, StatusCode::FORBIDDEN, "{method} {uri}");
            assert_ne!(allowed, StatusCode::FORBIDDEN, "{method} {uri}");
            assert_ne!(allowed, StatusCode::UNAUTHORIZED, "{method} {uri}");
        }
    }

    async fn issued_and_canceled(api: &Api, pool: &PgPool) {
        let id = issued_id(api).await;
        reaches(pool, &id, "authorized").await;
        let (status, body) = api
            .owner(
                Method::POST,
                &format!("/invoices/{id}/cancel"),
                Some(json!({ "reason": CANCEL_REASON })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    #[sqlx::test(migrations = false)]
    async fn a_last_number_below_a_note_of_the_series_is_refused_in_its_environment(pool: PgPool) {
        for (environment, name, last, next) in [
            (
                "homologation",
                "homologação",
                "last_homologation_number",
                "next_number",
            ),
            (
                "production",
                "produção",
                "last_production_number",
                "next_production_number",
            ),
        ] {
            let api = api(&pool).await;
            ready_to_issue(&api).await;
            if environment == "production" {
                sqlx::query("UPDATE fiscal.profiles SET environment = $1")
                    .bind(environment)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            issued_and_canceled(&api, &pool).await;
            issued_and_canceled(&api, &pool).await;
            let save = |body: Value| api.owner(Method::PATCH, "/fiscal-profile", Some(body));
            let (status, body) = save(json!({ "series": 2 })).await;
            assert_eq!(status, StatusCode::OK, "{body}");

            for number in [0, 1] {
                let (status, body) = save(json!({ "series": 1, last: number })).await;
                assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
                assert_eq!(
                    body["error"],
                    json!({
                        "code": "invalid",
                        "field": last,
                        "message": format!(
                            "Este sistema já tem a nota nº 2 nesta série em {name}. \
                             Informe um número igual ou maior."
                        )
                    })
                );
            }
            let (_, kept) = api.owner(Method::GET, "/fiscal-profile", None).await;
            assert_eq!(kept["data"]["series"], 2);
            assert_eq!(kept["data"][next], Value::Null);

            let (status, body) = save(json!({ "series": 1 })).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let (status, body) = save(json!({ last: 1 })).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
            assert_eq!(body["error"]["field"], last);

            let (status, body) = save(json!({ last: 2 })).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(body["data"][next], 3);
            let id = issued_id(&api).await;
            let (_, note) = api
                .owner(Method::GET, &format!("/invoices/{id}"), None)
                .await;
            assert_eq!(note["data"]["series"], "1");
            assert_eq!(note["data"]["number"], "3");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn two_saves_at_once_keep_the_counter_above_the_notes_of_its_series(pool: PgPool) {
        let api = api(&pool).await;
        ready_to_issue(&api).await;
        issued_and_canceled(&api, &pool).await;
        issued_and_canceled(&api, &pool).await;
        let save = |body: Value| api.owner(Method::PATCH, "/fiscal-profile", Some(body));
        assert_eq!(save(json!({ "series": 2 })).await.0, StatusCode::OK);

        let ((low, _), (right, _)) = tokio::join!(
            save(json!({ "series": 1, "last_homologation_number": 0 })),
            save(json!({ "series": 1, "last_homologation_number": 2 })),
        );

        assert_eq!(low, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(right, StatusCode::OK);
        let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(profile["data"]["next_number"], 3);
    }

    #[sqlx::test(migrations = false)]
    async fn two_requests_for_the_same_sale_at_once_issue_one_note(pool: PgPool) {
        let api = api(&pool).await;
        api.ready().await;
        api.producer_rule().await;
        api.owner(
            Method::PATCH,
            &format!("/product-taxes/{}", api.product_id),
            Some(json!({ "ncm": "10059010" })),
        )
        .await;
        let body = || Some(json!({ "sale_id": api.sale_id }));

        let ((first, _), (second, second_body)) = tokio::join!(
            api.owner(Method::POST, "/invoices/issue", body()),
            api.owner(Method::POST, "/invoices/issue", body()),
        );

        let mut statuses = [first, second];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::CREATED, StatusCode::UNPROCESSABLE_ENTITY],
            "{second_body}"
        );
        let (_, listed) = api
            .owner(
                Method::GET,
                &format!("/invoices?operation=sale&operation_id={}", api.sale_id),
                None,
            )
            .await;
        assert_eq!(listed["meta"]["total"], 1);
        let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(profile["data"]["next_number"], 2);
    }

    const CANCEL_REASON: &str = "Venda desfeita a pedido do comprador";

    async fn ready_to_issue(api: &Api) {
        api.ready().await;
        api.producer_rule().await;
        let (status, _) = api
            .owner(
                Method::PATCH,
                &format!("/product-taxes/{}", api.product_id),
                Some(json!({ "ncm": "10059010" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn issued_id(api: &Api) -> String {
        let (status, issued) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        issued["data"]["id"].as_str().unwrap().to_string()
    }

    async fn reaches(pool: &PgPool, id: &str, wanted: &str) {
        let id = Uuid::parse_str(id).unwrap();
        for _ in 0..2_000 {
            let status: String = sqlx::query_scalar(
                "SELECT status FROM fiscal.issued_invoices WHERE invoice_id = $1",
            )
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
            if status == wanted {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!("the note never reached {wanted}");
    }

    async fn files_of(pool: &PgPool, id: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT kind FROM fiscal.invoice_files WHERE invoice_id = $1 ORDER BY kind",
        )
        .bind(Uuid::parse_str(id).unwrap())
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn events(pool: &PgPool) -> usize {
        outbox_types(pool).await.len()
    }

    #[sqlx::test(migrations = false)]
    async fn an_issue_that_ends_before_sefaz_answers_is_still_saved_with_its_files_and_audit(
        pool: PgPool,
    ) {
        let gateway = Arc::new(FakeNfeGateway::authorizing());
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let before = events(&pool).await;
        let hold = gateway.hold_next_transmission();

        tokio::select! {
            _ = api.owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id })),
            ) => panic!("the issue ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        let (_, waiting) = api
            .owner(
                Method::GET,
                &format!("/invoices?operation=sale&operation_id={}", api.sale_id),
                None,
            )
            .await;
        let id = waiting["data"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(waiting["data"][0]["issue"]["status"], "processing");
        hold.answer();
        reaches(&pool, &id, "authorized").await;

        assert_eq!(
            files_of(&pool, &id).await,
            ["authorized_xml", "danfe", "signed_xml"]
        );
        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(found["data"]["issue"]["answers"][0]["code"], "100");
        assert_eq!(events(&pool).await - before, 6);
        let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(profile["data"]["next_number"], 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_cancellation_that_ends_before_sefaz_answers_is_still_saved_with_its_event_and_audit(
        pool: PgPool,
    ) {
        let gateway = Arc::new(FakeNfeGateway::authorizing());
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        let before = events(&pool).await;
        let hold = gateway.hold_next_cancellation();
        let uri = format!("/invoices/{id}/cancel");

        tokio::select! {
            _ = api.owner(
                Method::POST,
                &uri,
                Some(json!({ "reason": CANCEL_REASON })),
            ) => panic!("the cancellation ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        let (_, waiting) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(waiting["data"]["issue"]["status"], "authorized");
        hold.answer();
        reaches(&pool, &id, "canceled").await;

        assert_eq!(
            files_of(&pool, &id).await,
            ["authorized_xml", "cancellation_xml", "danfe", "signed_xml"]
        );
        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(
            found["data"]["issue"]["cancellation"]["reason"],
            CANCEL_REASON
        );
        assert_eq!(events(&pool).await - before, 4);
    }

    const LETTER: &str = "A transportadora correta é a Boa Viagem";

    #[sqlx::test(migrations = false)]
    async fn letters_are_previewed_sent_listed_newest_first_and_downloaded(pool: PgPool) {
        let gateway = Arc::new(FakeNfeGateway::authorizing().correcting(
            crate::application::gateways::nfe_gateway::CorrectionReply::Refused {
                code: "501".to_string(),
                message: "Rejeição: Prazo superior ao permitido".to_string(),
            },
        ));
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        let uri = format!("/invoices/{id}/corrections");
        let send = |body: Value| api.owner(Method::POST, &uri, Some(body));

        let (unseen, malformed) = send(json!({ "text": LETTER })).await;
        assert_eq!(unseen, StatusCode::BAD_REQUEST);
        assert_eq!(malformed["error"]["code"], "bad_request");
        let (refused, refusal) = send(json!({ "text": LETTER, "expected_sequence": 1 })).await;
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refusal["error"]["code"], "correction_rejected");
        assert_eq!(
            refusal["error"]["message"],
            "Rejeição: Prazo superior ao permitido"
        );

        let (_, preview) = api
            .owner(
                Method::POST,
                &format!("{uri}/preview"),
                Some(json!({ "text": format!(" {LETTER} ") })),
            )
            .await;
        assert_eq!(preview["data"]["expected_sequence"], 1, "{preview}");
        assert_eq!(preview["data"]["text"], LETTER);
        assert!(preview["data"]["in_force"].is_null());

        let (stale, conflict) = send(json!({ "text": LETTER, "expected_sequence": 2 })).await;
        assert_eq!(stale, StatusCode::CONFLICT);
        assert_eq!(conflict["error"]["code"], "correction_preview_changed");
        let (short, invalid) = send(json!({ "text": "curto", "expected_sequence": 1 })).await;
        assert_eq!(short, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(invalid["error"]["field"], "text");
        let (created, letter) = send(json!({ "text": LETTER, "expected_sequence": 1 })).await;
        assert_eq!(created, StatusCode::CREATED, "{letter}");
        assert_eq!(letter["data"]["status"], "registered");

        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        let letters = found["data"]["corrections"].as_array().unwrap();
        assert_eq!(found["data"]["issue"]["status"], "authorized");
        assert_eq!(letters.len(), 2);
        assert_eq!(
            (&letters[0]["sequence"], &letters[0]["in_force"]),
            (&json!(1), &json!(true))
        );
        assert_eq!(letters[0]["late"], false);
        assert_eq!(letters[0]["protocol"], "141260000000088");
        assert_eq!(letters[1]["status"], "rejected");
        assert_eq!(
            letters[1]["message"],
            "Rejeição: Prazo superior ao permitido"
        );
        assert_eq!(letters[1]["sequence"], 1);
        assert_eq!(letters[1]["in_force"], false);
        let (missing, _) = api.owner(Method::GET, &format!("{uri}/2/xml"), None).await;
        assert_eq!(missing, StatusCode::NOT_FOUND);
        let (ready, _) = api.owner(Method::GET, &format!("{uri}/1/xml"), None).await;
        assert_eq!(ready, StatusCode::OK);
        let sends = gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Correct { .. }))
            .count();
        assert_eq!(sends, 2);
    }

    const SKIPPED: &str = "Nota rejeitada que não será reenviada";
    const ROUNDS: usize = 60;

    #[sqlx::test(migrations = false)]
    async fn a_rejected_notes_number_is_previewed_voided_listed_and_downloaded(pool: PgPool) {
        let gateway = Arc::new(FakeNfeGateway::default().transmitting(reply(
            IssueStatus::Rejected,
            "539",
            None,
        )));
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        let (_, note) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        let number: i64 = note["data"]["number"].as_str().unwrap().parse().unwrap();
        let body =
            |last: i64| json!({ "first_number": number, "last_number": last, "reason": SKIPPED });

        let (ahead, refusal) = api
            .owner(
                Method::POST,
                "/number-voidings/preview",
                Some(body(number + 1)),
            )
            .await;
        assert_eq!(ahead, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refusal["error"]["code"], "numbers_not_skipped");
        let (unseen, malformed) = api
            .owner(Method::POST, "/number-voidings", Some(body(number)))
            .await;
        assert_eq!(unseen, StatusCode::BAD_REQUEST);
        assert_eq!(malformed["error"]["code"], "bad_request");

        let (status, preview) = api
            .owner(Method::POST, "/number-voidings/preview", Some(body(number)))
            .await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        assert_eq!(preview["data"]["count"], 1);
        assert_eq!(preview["data"]["next_number"], number + 1);
        assert_eq!(preview["data"]["rejected_notes"][0]["id"], id);
        assert_eq!(
            preview["data"]["rejected_notes"][0]["recipient_name"],
            "João da Silva"
        );

        let mut asked = body(number);
        asked["preview_sha256"] = preview["data"]["preview_sha256"].clone();
        let (created, voiding) = api
            .owner(Method::POST, "/number-voidings", Some(asked.clone()))
            .await;
        assert_eq!(created, StatusCode::CREATED, "{voiding}");
        assert_eq!(voiding["data"]["status"], "registered");
        let (again, conflict) = api
            .owner(Method::POST, "/number-voidings", Some(asked))
            .await;
        assert_eq!(again, StatusCode::CONFLICT);
        assert_eq!(conflict["error"]["code"], "voiding_preview_changed");

        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(found["data"]["issue"]["status"], "voided");
        let (retry, refused) = api
            .owner(
                Method::POST,
                &format!("/invoices/{id}/retry"),
                Some(json!({})),
            )
            .await;
        assert_eq!(retry, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "invoice_not_rejected");

        let (_, listed) = api.owner(Method::GET, "/number-voidings", None).await;
        assert_eq!(listed["meta"]["total"], 1, "{listed}");
        assert_eq!(listed["data"][0]["protocol"], "141260000000102");
        assert_eq!(listed["data"][0]["late"], false);
        let xml = format!(
            "/number-voidings/{}/xml",
            listed["data"][0]["id"].as_str().unwrap()
        );
        assert_eq!(api.owner(Method::GET, &xml, None).await.0, StatusCode::OK);
        let sends = gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::VoidNumbers { .. }))
            .count();
        assert_eq!(sends, 1);
    }

    async fn previewed(api: &Api, first: i64, last: i64) -> Value {
        let mut body = json!({ "first_number": first, "last_number": last, "reason": SKIPPED });
        let (status, preview) = api
            .owner(Method::POST, "/number-voidings/preview", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        body["preview_sha256"] = preview["data"]["preview_sha256"].clone();
        body
    }

    async fn void_numbers(api: &Api, first: i64, last: i64) {
        let body = previewed(api, first, last).await;
        let (status, voiding) = api
            .owner(Method::POST, "/number-voidings", Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{voiding}");
    }

    #[sqlx::test(migrations = false)]
    async fn a_last_number_never_goes_back_into_voided_numbers(pool: PgPool) {
        for back_from_another_series in [false, true] {
            for second_range in [false, true] {
                let api = api(&pool).await;
                ready_to_issue(&api).await;
                let save = |body: Value| api.owner(Method::PATCH, "/fiscal-profile", Some(body));
                let (status, body) = save(json!({ "last_homologation_number": 20 })).await;
                assert_eq!(status, StatusCode::OK, "{body}");
                void_numbers(&api, 10, 12).await;
                let highest = if second_range {
                    void_numbers(&api, 13, 15).await;
                    15
                } else {
                    12
                };
                if back_from_another_series {
                    let (status, body) = save(json!({ "series": 2 })).await;
                    assert_eq!(status, StatusCode::OK, "{body}");
                }

                for last in 9..highest {
                    let (status, body) =
                        save(json!({ "series": 1, "last_homologation_number": last })).await;
                    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{last}: {body}");
                    assert_eq!(
                        body["error"],
                        json!({
                            "code": "invalid",
                            "field": "last_homologation_number",
                            "message": format!(
                                "O número {} desta série já foi inutilizado ou está sendo \
                                 inutilizado em homologação. O último número usado precisa ser \
                                 {highest} ou maior.",
                                last + 1
                            )
                        })
                    );
                }
                for last in [0, 5, 8, highest] {
                    let (status, body) =
                        save(json!({ "series": 1, "last_homologation_number": last })).await;
                    assert_eq!(status, StatusCode::OK, "{body}");
                    assert_eq!(body["data"]["next_number"], last + 1);
                }
                let id = issued_id(&api).await;
                let (_, note) = api
                    .owner(Method::GET, &format!("/invoices/{id}"), None)
                    .await;
                assert_eq!(note["data"]["number"], (highest + 1).to_string());
            }
        }
    }

    fn rejecting(notes: usize) -> Arc<FakeNfeGateway> {
        Arc::new((0..notes).fold(FakeNfeGateway::default(), |gateway, _| {
            gateway.transmitting(reply(IssueStatus::Rejected, "539", None))
        }))
    }

    async fn issued_numbers(api: &Api, pool: &PgPool, notes: usize) -> Vec<i64> {
        let mut numbers = Vec::new();
        for _ in 0..notes {
            let id = issued_id(api).await;
            reaches(pool, &id, "rejected").await;
            let (_, note) = api
                .owner(Method::GET, &format!("/invoices/{id}"), None)
                .await;
            numbers.push(note["data"]["number"].as_str().unwrap().parse().unwrap());
        }
        numbers
    }

    #[sqlx::test(migrations = false)]
    async fn no_issue_takes_a_voided_number_after_a_typed_one(pool: PgPool) {
        for (typed, refused, wanted) in [
            (5, false, [6, 7, 8, 9, 16, 17]),
            (9, true, [21, 22, 23, 24, 25, 26]),
            (15, false, [16, 17, 18, 19, 20, 21]),
        ] {
            let api = api_with(&pool, rejecting(wanted.len())).await;
            ready_to_issue(&api).await;
            let save = |last: i64| {
                api.owner(
                    Method::PATCH,
                    "/fiscal-profile",
                    Some(json!({ "last_homologation_number": last })),
                )
            };
            assert_eq!(save(20).await.0, StatusCode::OK);
            void_numbers(&api, 10, 12).await;
            void_numbers(&api, 13, 15).await;

            let (status, body) = save(typed).await;
            assert_eq!(
                status == StatusCode::UNPROCESSABLE_ENTITY,
                refused,
                "{typed}: {body}"
            );

            assert_eq!(issued_numbers(&api, &pool, wanted.len()).await, wanted);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_number_typed_during_a_voiding_never_leads_an_issue_into_it(pool: PgPool) {
        for round in 0..16_usize {
            let typed = if round % 2 == 0 { 5 } else { 9 };
            let api = api_with(&pool, rejecting(6)).await;
            ready_to_issue(&api).await;
            let save = |last: i64| {
                api.owner(
                    Method::PATCH,
                    "/fiscal-profile",
                    Some(json!({ "last_homologation_number": last })),
                )
            };
            assert_eq!(save(20).await.0, StatusCode::OK);
            let request = previewed(&api, 10, 15).await;

            let ((saved, body), (sent, voiding)) = tokio::join!(save(typed), async {
                for _ in 0..round {
                    tokio::task::yield_now().await;
                }
                api.owner(Method::POST, "/number-voidings", Some(request))
                    .await
            });

            assert!(!saved.is_server_error(), "{body}");
            assert!(!sent.is_server_error(), "{voiding}");
            let numbers = issued_numbers(&api, &pool, 6).await;
            if sent == StatusCode::CREATED {
                assert!(
                    numbers.iter().all(|number| !(10..=15).contains(number)),
                    "round {round}: {numbers:?}"
                );
            } else {
                assert_eq!(saved, StatusCode::OK, "{body}");
                assert_eq!(numbers[0], typed + 1);
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_issue_jumps_over_neighboring_voided_ranges(pool: PgPool) {
        for (counter, taken) in [(9, 9), (10, 16), (12, 16), (13, 16), (15, 16), (16, 16)] {
            let api = api(&pool).await;
            ready_to_issue(&api).await;
            let (status, body) = api
                .owner(
                    Method::PATCH,
                    "/fiscal-profile",
                    Some(json!({ "last_homologation_number": 20 })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            void_numbers(&api, 10, 12).await;
            void_numbers(&api, 13, 15).await;
            sqlx::query("UPDATE fiscal.profiles SET next_number = $1 WHERE company_id = $2")
                .bind(counter)
                .bind(api.company_id)
                .execute(&pool)
                .await
                .unwrap();

            let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
            assert_eq!(profile["data"]["next_number"], taken, "{counter}");
            let (status, preview) = api
                .owner(
                    Method::POST,
                    "/invoices/issue/preview",
                    Some(json!({ "sale_id": api.sale_id })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{preview}");
            assert_eq!(preview["data"]["expected_number"], taken);
            let id = issued_id(&api).await;
            let (_, note) = api
                .owner(Method::GET, &format!("/invoices/{id}"), None)
                .await;
            assert_eq!(note["data"]["number"], taken.to_string(), "{counter}");
            let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
            let after = if taken == 9 { 16 } else { taken + 1 };
            assert_eq!(profile["data"]["next_number"], after, "{counter}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_last_number_typed_during_a_voiding_never_points_to_its_numbers(pool: PgPool) {
        let api = api(&pool).await;
        ready_to_issue(&api).await;
        let save = |last: i64| {
            api.owner(
                Method::PATCH,
                "/fiscal-profile",
                Some(json!({ "last_homologation_number": last })),
            )
        };
        let (mut typed, mut voided) = (0, 0);
        for round in 0..24_i64 {
            let first = round * 10 + 1;
            let (status, body) = save(first + 8).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let request = previewed(&api, first, first + 4).await;

            let ((saved, back), (sent, voiding)) = tokio::join!(save(first), async {
                for _ in 0..round {
                    tokio::task::yield_now().await;
                }
                api.owner(Method::POST, "/number-voidings", Some(request))
                    .await
            });

            assert!(
                matches!(
                    saved,
                    StatusCode::OK | StatusCode::UNPROCESSABLE_ENTITY | StatusCode::CONFLICT
                ),
                "{back}"
            );
            let next: i64 =
                sqlx::query_scalar("SELECT next_number FROM fiscal.profiles WHERE company_id = $1")
                    .bind(api.company_id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            if sent == StatusCode::CREATED {
                voided += 1;
                assert_eq!(next, first + 9, "{back}");
            } else {
                typed += 1;
                assert_eq!(
                    voiding["error"]["code"], "voiding_preview_changed",
                    "{voiding}"
                );
                assert_eq!((saved, next), (StatusCode::OK, first + 1));
            }
        }
        assert_eq!(typed + voided, 24);
    }

    #[sqlx::test(migrations = false)]
    async fn a_voiding_and_a_retry_of_the_same_note_never_deadlock(pool: PgPool) {
        let api = api_with(&pool, rejecting(2 * ROUNDS)).await;
        ready_to_issue(&api).await;
        for round in 0..ROUNDS {
            let id = issued_id(&api).await;
            reaches(&pool, &id, "rejected").await;
            let (_, note) = api
                .owner(Method::GET, &format!("/invoices/{id}"), None)
                .await;
            let number: i64 = note["data"]["number"].as_str().unwrap().parse().unwrap();
            let request = previewed(&api, number, number).await;
            let void = || api.owner(Method::POST, "/number-voidings", Some(request.clone()));
            let uri = format!("/invoices/{id}/retry");

            let answers: [(StatusCode, Value); 3] = tokio::join!(
                void(),
                void(),
                api.owner(Method::POST, &uri, Some(json!({}))),
            )
            .into();

            for (status, body) in &answers {
                assert!(!status.is_server_error(), "round {round}: {body}");
            }
            let live: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM fiscal.number_voidings
                 WHERE status <> 'rejected' AND first_number = $1",
            )
            .bind(number)
            .fetch_one(&pool)
            .await
            .unwrap();
            let status: String = sqlx::query_scalar(
                "SELECT status FROM fiscal.issued_invoices WHERE invoice_id = $1",
            )
            .bind(Uuid::parse_str(&id).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(status, if live == 1 { "voided" } else { "rejected" });
        }
    }

    #[sqlx::test(migrations = false)]
    async fn two_cancellations_at_once_cancel_the_note_once(pool: PgPool) {
        const SECOND: &str = "Outro motivo informado depois";
        let gateway = Arc::new(FakeNfeGateway::authorizing());
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        let before = events(&pool).await;
        let hold = gateway.hold_next_cancellation();
        let uri = format!("/invoices/{id}/cancel");

        let (first, second) = tokio::join!(
            api.owner(Method::POST, &uri, Some(json!({ "reason": CANCEL_REASON }))),
            async {
                hold.asked().await;
                let second = api
                    .owner(Method::POST, &uri, Some(json!({ "reason": SECOND })))
                    .await;
                hold.answer();
                second
            },
        );

        assert_eq!(first.0, StatusCode::OK, "{}", first.1);
        assert_eq!(second.0, StatusCode::BAD_GATEWAY, "{}", second.1);
        assert_eq!(second.1["error"]["code"], "cancel_status_unknown");
        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(found["data"]["issue"]["status"], "canceled");
        assert_eq!(
            found["data"]["issue"]["cancellation"]["reason"],
            CANCEL_REASON
        );
        assert_eq!(events(&pool).await - before, 4);
        let cancels = gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Cancel { .. }))
            .count();
        assert_eq!(cancels, 1);
        let rows: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.invoice_cancellations WHERE invoice_id = $1",
        )
        .bind(Uuid::parse_str(&id).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(rows, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_lost_cancellation_answer_is_kept_and_sefaz_is_asked_before_the_next_cancellation(
        pool: PgPool,
    ) {
        let gateway = Arc::new(
            FakeNfeGateway::authorizing()
                .failing_cancellation()
                .failing_cancellation_status()
                .answering_cancellation_status(
                    crate::application::gateways::fakes::nfe_gateway::registered_cancellation(),
                ),
        );
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        let uri = format!("/invoices/{id}/cancel");

        let (lost, lost_body) = api
            .owner(Method::POST, &uri, Some(json!({ "reason": CANCEL_REASON })))
            .await;
        assert_eq!(lost, StatusCode::BAD_GATEWAY, "{lost_body}");
        assert_eq!(lost_body["error"]["code"], "gateway_error");
        assert_eq!(
            unanswered_reason(&pool, &id).await.as_deref(),
            Some(CANCEL_REASON)
        );
        let (_, marked) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert!(
            marked["data"]["issue"]["cancellation_pending_since"].is_string(),
            "{marked}"
        );
        let (_, listed) = api
            .owner(Method::GET, "/invoices?direction=issued", None)
            .await;
        assert!(listed["data"][0]["issue"]["cancellation_pending_since"].is_string());
        sqlx::query(
            "UPDATE fiscal.issued_invoices
             SET unanswered_cancel_sent_at = unanswered_cancel_sent_at - interval '10 minutes'
             WHERE invoice_id = $1",
        )
        .bind(Uuid::parse_str(&id).unwrap())
        .execute(&pool)
        .await
        .unwrap();

        let (unknown, unknown_body) = api
            .owner(Method::POST, &uri, Some(json!({ "reason": CANCEL_REASON })))
            .await;
        assert_eq!(unknown, StatusCode::BAD_GATEWAY, "{unknown_body}");
        assert_eq!(unknown_body["error"]["code"], "cancel_status_unknown");
        assert_eq!(
            unknown_body["error"]["message"],
            "Não foi possível confirmar com a SEFAZ se o cancelamento anterior foi registrado. Tente de novo em alguns minutos."
        );
        assert_eq!(
            unanswered_reason(&pool, &id).await.as_deref(),
            Some(CANCEL_REASON)
        );

        let (settled, settled_body) = api
            .owner(Method::POST, &uri, Some(json!({ "reason": CANCEL_REASON })))
            .await;
        assert_eq!(settled, StatusCode::OK, "{settled_body}");
        assert_eq!(settled_body["data"]["issue"]["status"], "canceled");
        assert_eq!(
            settled_body["data"]["issue"]["cancellation"]["reason"],
            CANCEL_REASON
        );
        assert!(settled_body["data"]["issue"]["cancellation_pending_since"].is_null());
        assert_eq!(unanswered_reason(&pool, &id).await, None);
        assert_eq!(
            files_of(&pool, &id).await,
            ["authorized_xml", "cancellation_xml", "danfe", "signed_xml"]
        );
        let cancels = gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Cancel { .. }))
            .count();
        assert_eq!(cancels, 1);
    }

    async fn unanswered_reason(pool: &PgPool, id: &str) -> Option<String> {
        sqlx::query_scalar(
            "SELECT unanswered_cancel_reason FROM fiscal.issued_invoices WHERE invoice_id = $1",
        )
        .bind(Uuid::parse_str(id).unwrap())
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_issue_and_its_preview_take_vehicles_and_refuse_more_than_twenty(pool: PgPool) {
        let gateway = Arc::new(FakeNfeGateway::authorizing());
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;

        let (status, previewed) = api
            .owner(
                Method::POST,
                "/invoices/issue/preview",
                Some(json!({ "sale_id": api.sale_id, "vehicles": [] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{previewed}");
        assert_eq!(previewed["data"]["vehicles"], json!([]));

        let (status, refused) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({
                    "sale_id": api.sale_id,
                    "vehicles": (0..21)
                        .map(|index| json!({ "plate": format!("ABC{index:04}"), "uf": "SP" }))
                        .collect::<Vec<_>>(),
                })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "invalid");
        assert_eq!(refused["error"]["field"], "vehicles");

        let (status, unknown) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({
                    "sale_id": api.sale_id,
                    "vehicles": [{ "plate": "ABC1D23", "uf": "SP", "rntc": "1" }],
                })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{unknown}");
    }

    fn cancel_answer(accepted: bool) -> CancelReply {
        CancelReply {
            accepted,
            code: if accepted { "135" } else { "573" }.to_string(),
            message: if accepted {
                "Evento registrado e vinculado a NF-e"
            } else {
                "Rejeição: Duplicidade de evento"
            }
            .to_string(),
            protocol: accepted.then(|| "135260000000009".to_string()),
            answered_at: Utc::now() + TimeDelta::seconds(if accepted { 2 } else { 1 }),
            event_xml: accepted.then(|| "<procEventoNFe/>".to_string()),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_refusal_keeps_its_answer_clears_its_mark_and_the_note_can_be_canceled_after(
        pool: PgPool,
    ) {
        let gateway = Arc::new(
            FakeNfeGateway::authorizing()
                .canceling_in_turn(cancel_answer(false))
                .canceling_in_turn(cancel_answer(true)),
        );
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        let before = events(&pool).await;
        let uri = format!("/invoices/{id}/cancel");

        let refused = api
            .owner(Method::POST, &uri, Some(json!({ "reason": CANCEL_REASON })))
            .await;
        assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", refused.1);
        assert_eq!(refused.1["error"]["code"], "cancel_rejected");
        assert_eq!(unanswered_reason(&pool, &id).await, None);

        let accepted = api
            .owner(Method::POST, &uri, Some(json!({ "reason": CANCEL_REASON })))
            .await;
        assert_eq!(accepted.0, StatusCode::OK, "{}", accepted.1);
        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(found["data"]["issue"]["status"], "canceled");
        assert_eq!(
            found["data"]["issue"]["answers"].as_array().unwrap().len(),
            3
        );
        assert_eq!(unanswered_reason(&pool, &id).await, None);
        assert_eq!(events(&pool).await - before, 8);
    }

    #[sqlx::test(migrations = false)]
    async fn the_answers_show_an_issued_note_as_its_page_does(pool: PgPool) {
        let gateway = FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(authorized())
            .canceling(cancel_answer(true));
        let api = api_with(&pool, Arc::new(gateway)).await;
        ready_to_issue(&api).await;
        let issue = Some(json!({ "sale_id": api.sale_id }));
        let (_, issued) = api.owner(Method::POST, "/invoices/issue", issue).await;
        let uri = format!("/invoices/{}", issued["data"]["id"].as_str().unwrap());
        let (_, page) = api.owner(Method::GET, &uri, None).await;
        assert_eq!(shown(&issued), shown(&page), "{issued}");
        assert_eq!(issued["data"]["recipient_name"], "João da Silva");

        for (step, body) in [
            ("retry", None),
            ("cancel", Some(json!({ "reason": CANCEL_REASON }))),
        ] {
            let (status, answer) = api
                .owner(Method::POST, &format!("{uri}/{step}"), body)
                .await;
            let (_, page) = api.owner(Method::GET, &uri, None).await;

            assert_eq!(status, StatusCode::OK, "{answer}");
            assert_eq!(shown(&answer), shown(&page), "{answer}");
            assert_ne!(answer["data"]["files"], json!([]), "{step}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn two_retries_at_once_send_the_rejected_note_once(pool: PgPool) {
        let gateway = Arc::new(
            FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
        );
        let api = api_with(&pool, gateway.clone()).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        reaches(&pool, &id, "rejected").await;
        let before = events(&pool).await;
        let uri = format!("/invoices/{id}/retry");

        let (first, second) = tokio::join!(
            api.owner(Method::POST, &uri, None),
            api.owner(Method::POST, &uri, None),
        );

        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(statuses[0], StatusCode::OK, "{} {}", first.1, second.1);
        assert!(
            matches!(
                statuses[1],
                StatusCode::CONFLICT | StatusCode::UNPROCESSABLE_ENTITY
            ),
            "{} {}",
            first.1,
            second.1
        );
        reaches(&pool, &id, "authorized").await;
        let transmissions = gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Transmit))
            .count();
        assert_eq!(transmissions, 2);
        assert_eq!(events(&pool).await - before, 6);
        let (_, found) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(
            found["data"]["issue"]["answers"].as_array().unwrap().len(),
            2
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_retry_takes_no_body_or_the_additional_info_and_nothing_else(pool: PgPool) {
        let api = api(&pool).await;
        let uri = format!("/invoices/{}/retry", Uuid::now_v7());

        let (empty, _) = api.owner(Method::POST, &uri, None).await;
        let (info, _) = api
            .owner(
                Method::POST,
                &uri,
                Some(json!({ "additional_info": "Pedido 9" })),
            )
            .await;
        let (unknown, unknown_body) = api
            .owner(Method::POST, &uri, Some(json!({ "status": "authorized" })))
            .await;
        let (garbage, _) = api
            .send(
                None,
                Method::POST,
                &uri,
                "application/json",
                Body::from("not json"),
            )
            .await;

        assert_eq!(empty, StatusCode::NOT_FOUND);
        assert_eq!(info, StatusCode::NOT_FOUND);
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(unknown_body["error"]["code"], "bad_request");
        assert_eq!(garbage, StatusCode::BAD_REQUEST);
    }

    #[sqlx::test(migrations = false)]
    async fn a_previewed_note_is_issued_with_its_hash_and_refused_once_it_changed(pool: PgPool) {
        let api = api(&pool).await;
        ready_to_issue(&api).await;
        let body = json!({ "sale_id": api.sale_id, "additional_info": "Pedido 123" });

        let (status, preview) = api
            .owner(Method::POST, "/invoices/issue/preview", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        let data = &preview["data"];
        assert_eq!(data["operation"], "issue");
        assert_eq!(data["invoice_id"], Value::Null);
        assert_eq!(data["environment"], "homologation");
        assert_eq!(data["expected_number"], 1);
        assert_eq!(data["buyer_name"], "João da Silva");
        assert!(data["buyer_id"].is_string());
        assert_eq!(
            data["tax_rule"]["name"],
            "Venda a produtor rural dentro do estado"
        );
        assert_eq!(data["document"]["items"][0]["ncm"], "10059010");
        assert!(data["document"].get("number").is_none());
        let hash = data["document_sha256"].as_str().unwrap().to_string();
        let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(profile["data"]["next_number"], 1);
        let (_, listed) = api.owner(Method::GET, "/invoices", None).await;
        assert_eq!(listed["meta"]["total"], 0);

        let (status, refused) = api
            .owner(
                Method::POST,
                "/invoices/issue",
                Some(json!({ "sale_id": api.sale_id, "additional_info": "Pedido 124", "document_sha256": hash })),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{refused}");
        assert_eq!(refused["error"]["code"], "invoice_preview_changed");
        let (_, profile) = api.owner(Method::GET, "/fiscal-profile", None).await;
        assert_eq!(profile["data"]["next_number"], 1);

        let mut issued_body = body;
        issued_body["document_sha256"] = json!(hash);
        let (status, issued) = api
            .owner(Method::POST, "/invoices/issue", Some(issued_body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        assert_eq!(issued["data"]["number"], "1");

        let (status, again) = api
            .owner(
                Method::POST,
                "/invoices/issue/preview",
                Some(json!({ "sale_id": api.sale_id })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(again["error"]["code"], "sale_already_invoiced");
    }

    async fn link_outside_note(api: &Api) {
        let sale_id = api.sale_id.to_string();
        let mut parts = typed_note(b"%PDF-1.4 nota", b"1203");
        parts.push(("operation", b"sale"));
        parts.push(("operation_id", sale_id.as_bytes()));
        let (status, linked) = api.attach(None, &Uuid::now_v7().to_string(), &parts).await;
        assert_eq!(status, StatusCode::CREATED, "{linked}");
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_with_an_outside_note_takes_another_only_when_confirmed(pool: PgPool) {
        let api = api(&pool).await;
        ready_to_issue(&api).await;
        link_outside_note(&api).await;

        for uri in ["/invoices/issue/preview", "/invoices/issue"] {
            let mut body = json!({ "sale_id": api.sale_id });
            let (status, refused) = api.owner(Method::POST, uri, Some(body.clone())).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
            assert_eq!(refused["error"]["code"], "sale_has_outside_note");
            assert_eq!(
                refused["error"]["message"],
                "Esta venda já tem a nota 1203, emitida fora do sistema. Confirme para emitir outra."
            );

            body["confirm_second_note"] = json!(true);
            let (status, answer) = api.owner(Method::POST, uri, Some(body)).await;
            assert!(status.is_success(), "{uri}: {answer}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_rejected_note_goes_again_beside_an_outside_one_only_when_confirmed(pool: PgPool) {
        let gateway = FakeNfeGateway::default()
            .transmitting(reply(IssueStatus::Rejected, "539", None))
            .transmitting(authorized());
        let api = api_with(&pool, Arc::new(gateway)).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;
        reaches(&pool, &id, "rejected").await;
        link_outside_note(&api).await;

        for route in ["retry/preview", "retry"] {
            let uri = format!("/invoices/{id}/{route}");
            let (status, refused) = api.owner(Method::POST, &uri, None).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}: {refused}");
            assert_eq!(refused["error"]["code"], "sale_has_outside_note");

            let yes = json!({ "confirm_second_note": true });
            let (status, answer) = api.owner(Method::POST, &uri, Some(yes)).await;
            assert_eq!(status, StatusCode::OK, "{uri}: {answer}");
        }
        reaches(&pool, &id, "authorized").await;
    }

    #[sqlx::test(migrations = false)]
    async fn who_issues_lists_the_buyers_documents_without_reading_the_customers(pool: PgPool) {
        let api = api(&pool).await;
        let uri = format!("/invoices/issue/recipients?sale_id={}", api.sale_id);

        let (status, listed) = api
            .call(Some(&["invoice:create"]), Method::GET, &uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        assert_eq!(
            listed,
            json!({ "data": { "documents": [{
                "id": api.buyer_id,
                "unit_name": null,
                "document": FARMER_CPF,
                "missing": [],
            }] } })
        );

        let (forbidden, _) = api
            .call(
                Some(&["invoice:read", "partner:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN);
        let (elsewhere, _) = api
            .company(Uuid::now_v7())
            .owner(Method::GET, &uri, None)
            .await;
        assert_eq!(elsewhere, StatusCode::NOT_FOUND);
        let (without_sale, _) = api
            .owner(Method::GET, "/invoices/issue/recipients", None)
            .await;
        assert_eq!(without_sale, StatusCode::BAD_REQUEST);
    }

    #[sqlx::test(migrations = false)]
    async fn the_note_goes_to_the_document_sent_with_the_sale(pool: PgPool) {
        let api = api(&pool).await;
        ready_to_issue(&api).await;

        for uri in ["/invoices/issue/preview", "/invoices/issue"] {
            let to = |id: Uuid| json!({ "sale_id": api.sale_id, "recipient_document_id": id });
            let (status, refused) = api.owner(Method::POST, uri, Some(to(Uuid::now_v7()))).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {refused}");
            assert_eq!(refused["error"]["code"], "not_found");
            assert_eq!(refused["error"]["field"], "recipient_document_id");
            assert_eq!(
                refused["error"]["message"],
                "Este CNPJ não está mais no cadastro. Escolha outro."
            );

            let (status, answer) = api.owner(Method::POST, uri, Some(to(api.buyer_id))).await;
            assert!(status.is_success(), "{uri}: {answer}");
            assert_eq!(
                answer["data"]["recipient_document"],
                if uri.ends_with("preview") {
                    json!({ "id": api.buyer_id, "unit_name": null, "document": FARMER_CPF })
                } else {
                    json!(FARMER_CPF)
                }
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_previews_refuse_unknown_fields_and_the_issue_a_malformed_hash(pool: PgPool) {
        let api = api(&pool).await;
        let id = Uuid::now_v7();

        for (uri, body) in [
            (
                "/invoices/issue/preview".to_string(),
                json!({ "sale_id": api.sale_id, "document_sha256": "0".repeat(64) }),
            ),
            (
                format!("/invoices/{id}/retry/preview"),
                json!({ "document_sha256": "0".repeat(64) }),
            ),
            (
                format!("/invoices/{id}/retry/preview"),
                json!({ "status": "authorized" }),
            ),
        ] {
            let (status, answer) = api.owner(Method::POST, &uri, Some(body)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {answer}");
        }
        let (empty, _) = api
            .owner(Method::POST, &format!("/invoices/{id}/retry/preview"), None)
            .await;
        assert_eq!(empty, StatusCode::NOT_FOUND);

        for (uri, body) in [
            (
                "/invoices/issue".to_string(),
                json!({ "sale_id": api.sale_id, "document_sha256": "ABC" }),
            ),
            (
                format!("/invoices/{id}/retry"),
                json!({ "document_sha256": "A".repeat(64) }),
            ),
        ] {
            let (status, answer) = api.owner(Method::POST, &uri, Some(body)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri} {answer}");
            assert_eq!(answer["error"]["code"], "invalid");
            assert_eq!(answer["error"]["field"], "document_sha256");
        }
    }

    #[test]
    fn every_operation_documents_its_security_and_the_errors_it_can_give() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let mut ids = BTreeSet::new();

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                let responses: BTreeSet<&str> = operation["responses"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect();
                let label = format!("{method} {path}");
                assert!(
                    ids.insert(operation["operationId"].as_str().unwrap().to_string()),
                    "{label}"
                );
                assert!(
                    operation["security"]
                        .as_array()
                        .is_some_and(|security| !security.is_empty()),
                    "{label} has no security"
                );
                assert_eq!(operation["tags"][0], "fiscal", "{label}");
                for status in ["400", "401", "403", "500"] {
                    assert!(responses.contains(status), "{label} lacks {status}");
                }
                assert!(
                    responses.contains("200")
                        || responses.contains("201")
                        || responses.contains("204"),
                    "{label} lacks its success"
                );
                if path.contains('{') && *method != "get" {
                    assert!(
                        responses.contains("404"),
                        "{label} lacks 404 for a record that is not there"
                    );
                }
                if matches!(method.as_str(), "post" | "patch") {
                    assert!(
                        operation["requestBody"].is_object()
                            || path.ends_with("/purge")
                            || path.ends_with("/retry")
                            || path.ends_with("/retry/preview")
                            || *path == "/invoice-imports",
                        "{label} has no request body"
                    );
                }
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn every_list_refuses_a_page_size_out_of_bounds(pool: PgPool) {
        let api = api(&pool).await;

        for path in [
            "/tax-profiles",
            "/tax-rules",
            "/product-taxes",
            "/partner-tax-profiles",
            "/invoices",
        ] {
            let (status, body) = api
                .owner(Method::GET, &format!("{path}?per_page=101"), None)
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}");
            assert_eq!(body["error"]["code"], "invalid", "{path}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_cancellation_pending_since_is_null_without_a_mark_and_stays_in_its_company(
        pool: PgPool,
    ) {
        let gateway = Arc::new(FakeNfeGateway::authorizing().failing_cancellation());
        let api = api_with(&pool, gateway).await;
        ready_to_issue(&api).await;
        let id = issued_id(&api).await;

        let (_, plain) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert!(plain["data"]["issue"]["cancellation_pending_since"].is_null());
        assert!(
            plain["data"]["issue"]
                .as_object()
                .unwrap()
                .contains_key("cancellation_pending_since")
        );

        let (lost, _) = api
            .owner(
                Method::POST,
                &format!("/invoices/{id}/cancel"),
                Some(json!({ "reason": CANCEL_REASON })),
            )
            .await;
        assert_eq!(lost, StatusCode::BAD_GATEWAY);
        let (_, marked) = api
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert!(marked["data"]["issue"]["cancellation_pending_since"].is_string());

        let other = api.company(Uuid::now_v7());
        let (status, body) = other
            .owner(Method::GET, &format!("/invoices/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        let (_, listed) = other
            .owner(Method::GET, "/invoices?direction=issued", None)
            .await;
        assert!(listed["data"].as_array().unwrap().is_empty(), "{listed}");
        assert!(!listed.to_string().contains("cancellation_pending_since"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_record_of_another_company_is_not_found(pool: PgPool) {
        let api = api(&pool).await;
        let other = api.company(Uuid::now_v7());
        let rule = api.producer_rule().await;
        let (_, attached) = api
            .form(
                "/invoices",
                &[
                    ("pdf", b"%PDF-1.4"),
                    ("kind", b"other"),
                    ("number", b"9"),
                    ("issuer_name", b"Ana"),
                    ("issuer_document", FARMER_CPF.as_bytes()),
                    ("issued_on", b"2026-10-01"),
                    ("total", b"100"),
                ],
            )
            .await;
        let (rule_id, invoice_id) = (
            rule["id"].as_str().unwrap().to_string(),
            attached["data"]["id"].as_str().unwrap().to_string(),
        );

        for (method, uri) in [
            (Method::GET, format!("/tax-rules/{rule_id}")),
            (Method::DELETE, format!("/tax-rules/{rule_id}")),
            (
                Method::GET,
                format!("/tax-profiles/{}", rule["profile_id"].as_str().unwrap()),
            ),
            (Method::GET, format!("/invoices/{invoice_id}")),
            (Method::DELETE, format!("/invoices/{invoice_id}")),
            (Method::GET, format!("/invoices/{invoice_id}/pdf")),
            (
                Method::GET,
                format!("/partner-tax-profiles/{}", api.buyer_id),
            ),
            (Method::GET, "/fiscal-profile".to_string()),
        ] {
            let (status, answer) = other.owner(method.clone(), &uri, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
            assert_eq!(answer["error"]["code"], "not_found", "{method} {uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_version_routes_keep_the_rules_of_dates_last_version_and_company(pool: PgPool) {
        let api = api(&pool).await;
        let other = api.company(Uuid::now_v7());
        let rule = api.producer_rule().await;
        let id = rule["id"].as_str().unwrap().to_string();
        let tomorrow = (Utc::now() + TimeDelta::days(1))
            .format("%Y-%m-%d")
            .to_string();
        let yesterday = (Utc::now() - TimeDelta::days(2))
            .format("%Y-%m-%d")
            .to_string();
        let version = |valid_from: &str| {
            json!({
                "valid_from": valid_from,
                "nature": "Venda de produção do estabelecimento",
                "cfop": "5102",
                "taxes": taxes()
            })
        };

        let (status, body) = api
            .owner(
                Method::POST,
                &format!("/tax-rules/{id}/versions"),
                Some(version(&yesterday)),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "valid_from");

        let (status, created) = api
            .owner(
                Method::POST,
                &format!("/tax-rules/{id}/versions"),
                Some(version(&tomorrow)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let (status, again) = api
            .owner(
                Method::POST,
                &format!("/tax-rules/{id}/versions"),
                Some(version(&tomorrow)),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{again}");

        let (_, listed) = api
            .owner(Method::GET, &format!("/tax-rules/{id}/versions"), None)
            .await;
        let versions = listed["data"].as_array().unwrap();
        assert_eq!(versions.len(), 2);
        assert!(versions[0]["valid_from"].is_null());
        assert_eq!(versions[1]["valid_from"], tomorrow);
        let (_, shown) = api
            .owner(Method::GET, &format!("/tax-rules/{id}"), None)
            .await;
        assert_eq!(shown["data"]["next_change_on"], tomorrow);
        assert_eq!(shown["data"]["current_version"]["cfop"], "5101");

        let first = versions[0]["id"].as_str().unwrap().to_string();
        let second = created["data"]["id"].as_str().unwrap().to_string();
        let (status, _) = api
            .owner(
                Method::DELETE,
                &format!("/tax-rules/{id}/versions/{second}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, last) = api
            .owner(
                Method::DELETE,
                &format!("/tax-rules/{id}/versions/{first}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{last}");
        assert_eq!(last["error"]["code"], "tax_rule_last_version");

        for (method, uri) in [
            (Method::GET, format!("/tax-rules/{id}/versions")),
            (Method::DELETE, format!("/tax-rules/{id}/versions/{first}")),
            (Method::GET, format!("/tax-rules/{id}/history")),
        ] {
            let (status, answer) = other.owner(method.clone(), &uri, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
            assert_eq!(answer["error"]["code"], "not_found", "{method} {uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_history_answers_404_before_reading_the_audit_and_refuses_pages_above_100(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let rule = api.producer_rule().await;
        let id = rule["id"].as_str().unwrap().to_string();

        let (status, answer) = api
            .owner(
                Method::GET,
                &format!("/tax-rules/{}/history", Uuid::now_v7()),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
        assert_eq!(answer["error"]["code"], "not_found");

        let (status, answer) = api
            .owner(
                Method::GET,
                &format!("/tax-rules/{id}/history?per_page=101"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "invalid");

        let (status, answer) = api
            .owner(Method::GET, &format!("/tax-rules/{id}/history"), None)
            .await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{answer}");
    }
}
